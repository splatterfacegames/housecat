//! Byron kits: read-only import, kit diff, and translator returns.
//!
//! A *kit* is a `.byron` interchange folder that Byron exported for a
//! translator. This module is everything HouseCat does with one:
//!
//! * [`import_kit`] reads it and builds HouseCat's own glossary, voice phases,
//!   human-decided phase boundaries and segments (one per Byron chunk, with
//!   the chunk id stored beside the segment);
//! * [`diff_kit`] compares the imported kit with a newer one and names the
//!   delivered segments the changes touch;
//! * [`add_note`] / [`export_translator_returns`] collect a translator's
//!   notes and write them in Byron's translator-returns v1 format.
//!
//! # Rules this module keeps
//!
//! **Byron is the only writer of `.byron` data.** Nothing here opens a file
//! under a kit for writing. [`import_kit`] hashes the kit folder before and
//! after and fails if the two differ, and every path this module writes to is
//! checked by [`refuse_byron_destination`] first.
//!
//! **HouseCat has no reveal-gating and no private-lane code.** What a kit may
//! contain was decided in Byron at export. This module never filters by story
//! position, never interprets the kit's export bound beyond storing it for
//! display, and never reads Byron's author-only lanes: `read_kit` refuses a
//! folder that has them, and the refusal is passed through unchanged.
//!
//! **Chunk ids are Byron's.** They are copied from `read_kit` and stored;
//! nothing here derives one from text.
//!
//! **Phase boundaries stay human-decided.** A kit's phases carry story
//! positions the author set. They become boundaries only through
//! [`crate::services::voice::mark_phase_boundary`], anchored by comparing
//! positions, never by reading segment text.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use byron_core::Position;
use byron_formats::kit::{affected_chunks, read_kit, Kit};
use byron_formats::returns::{write_translator_notes, TranslatorNoteRow};
use byron_formats::wire::WireFact;
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::db::{Database, DbError, GlossaryRepository, ProjectRepository, SegmentRepository};
use crate::models::{
    DecidedBy, FileFormat, FileStats, Glossary, ProjectFile, Segment, SegmentStatus,
};
use crate::services::character::{self, CardImport};
use crate::services::voice::{self, MarkPhaseBoundary};

/// Errors from the Byron kit service.
#[derive(Debug, thiserror::Error)]
pub enum ByronKitError {
    #[error(transparent)]
    Database(#[from] DbError),
    #[error("database operation failed: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// `byron-formats` refused the folder. The text is Byron's, unchanged.
    #[error("{0}")]
    Kit(String),
    #[error("project {0} does not exist")]
    ProjectNotFound(Uuid),
    #[error("kit {0} is not imported in this database")]
    KitNotFound(Uuid),
    #[error("this kit is already imported into the project as {0}")]
    AlreadyImported(Uuid),
    #[error("the kit folder {path} changed during import (hash {before} became {after}); HouseCat must never write into a kit")]
    KitMutated {
        path: String,
        before: String,
        after: String,
    },
    #[error("the imported kit at {path} is no longer what was imported (hash {stored} is now {current}); point at an unchanged copy")]
    ImportedKitChanged {
        path: String,
        stored: String,
        current: String,
    },
    /// The folder a kit was imported from is not where `kit_path` says. That
    /// is the ordinary state of a project restored from an archive on another
    /// machine, so it is its own error and never reported as a changed kit.
    #[error("the kit folder {path} is not on this machine, and a kit diff has to read the kit as it was imported. Bindings, records, notes and the returns export work without it. Point the kit at an unchanged copy with `housecat-headless byron relocate-kit {kit_id} <folder>`; the copy is checked against the imported hash {stored}")]
    KitFolderMissing {
        kit_id: Uuid,
        path: String,
        stored: String,
    },
    #[error("refusing to write {0}: it is inside a Byron folder, and Byron is the only writer of .byron data")]
    DestinationInsideByron(String),
    #[error("{kind} {id} is not in the imported kit")]
    UnknownTarget { kind: &'static str, id: String },
    #[error("segment {0} did not come from a Byron kit")]
    SegmentNotFromKit(Uuid),
    #[error("note {0} does not exist")]
    NoteNotFound(String),
    #[error("note text must be 1 to {max} bytes, got {got}")]
    NoteLength { got: usize, max: usize },
    #[error("glossary import failed: {0}")]
    Glossary(String),
    #[error("voice import failed: {0}")]
    Voice(String),
    #[error("{action} {path}: {source}")]
    Io {
        action: &'static str,
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("stored kit data is invalid: {0}")]
    Stored(String),
    #[error("recording a scene's source failed: {0}")]
    Source(String),
    #[error("translator returns could not be written: {0}")]
    Returns(String),
}

type Result<T> = std::result::Result<T, ByronKitError>;

fn io_err(action: &'static str, path: &Path) -> impl FnOnce(std::io::Error) -> ByronKitError {
    let path = path.display().to_string();
    move |source| ByronKitError::Io {
        action,
        path,
        source,
    }
}

fn kit_err(error: anyhow::Error) -> ByronKitError {
    ByronKitError::Kit(format!("{error:#}"))
}

// ============================================================
// Read-only guards
// ============================================================

/// SHA-256 over a folder: every file's relative path (forward slashes,
/// sorted) and bytes. Two calls agree exactly when no file was added,
/// removed, renamed or changed in between.
pub fn tree_sha256(root: &Path) -> Result<String> {
    let mut files = Vec::new();
    collect_files(root, root, &mut files)?;
    files.sort();
    let mut hasher = Sha256::new();
    for rel in &files {
        let bytes = std::fs::read(root.join(rel)).map_err(io_err("reading", &root.join(rel)))?;
        hasher.update(rel.as_bytes());
        hasher.update([0u8]);
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<()> {
    for entry in std::fs::read_dir(dir).map_err(io_err("listing", dir))? {
        let entry = entry.map_err(io_err("listing", dir))?;
        let path = entry.path();
        let file_type = entry.file_type().map_err(io_err("inspecting", &path))?;
        if file_type.is_dir() {
            collect_files(root, &path, out)?;
        } else {
            let rel = path
                .strip_prefix(root)
                .map_err(|_| ByronKitError::Stored(format!("{} escaped its root", path.display())))?;
            out.push(
                rel.components()
                    .map(|component| component.as_os_str().to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .join("/"),
            );
        }
    }
    Ok(())
}

/// Refuse a path HouseCat is about to write if it lies inside a Byron folder.
///
/// A folder counts as Byron's when its name ends in `.byron`, or when it (or
/// any ancestor of the destination) holds a `byron.json` manifest. `kits` are
/// the roots of kits this database has imported, which are refused whatever
/// they are called.
pub fn refuse_byron_destination(destination: &Path, kits: &[PathBuf]) -> Result<()> {
    let absolute = absolute_path(destination);
    let refuse = || ByronKitError::DestinationInsideByron(destination.display().to_string());
    for kit in kits {
        if absolute.starts_with(absolute_path(kit)) {
            return Err(refuse());
        }
    }
    // The destination itself may not exist yet; its ancestors decide.
    for ancestor in absolute.ancestors().skip(1) {
        let named_byron = ancestor
            .file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase().ends_with(".byron"))
            .unwrap_or(false);
        if named_byron || ancestor.join("byron.json").is_file() {
            return Err(refuse());
        }
    }
    Ok(())
}

/// An absolute, `.`/`..`-free form of `path` that does not require the path
/// to exist (so a not-yet-written destination can be checked).
fn absolute_path(path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    // Resolve the longest existing prefix so symlinked or short-named
    // ancestors compare equal, then re-attach what does not exist yet.
    let mut existing = joined.clone();
    let mut tail = Vec::new();
    while !existing.exists() {
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name.to_os_string());
                existing = parent.to_path_buf();
            }
            _ => break,
        }
    }
    let mut resolved = existing.canonicalize().unwrap_or(existing);
    for name in tail.into_iter().rev() {
        resolved.push(name);
    }
    let mut normal = PathBuf::new();
    for component in resolved.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normal.pop();
            }
            other => normal.push(other.as_os_str()),
        }
    }
    normal
}

// ============================================================
// Import
// ============================================================

/// One scene of the kit, as it landed in the project.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitFileReport {
    pub file_id: Uuid,
    /// The scene's path inside the kit, e.g. `prose/book-01/ch-000001/scene-0001.md`.
    pub kit_rel_path: String,
    pub scene_id: String,
    pub position: String,
    pub segments: usize,
}

/// A phase boundary the import recorded.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitBoundaryReport {
    pub boundary_id: Uuid,
    pub file_id: Uuid,
    pub entity_id: String,
    pub phase_id: String,
    /// The phase's start as the kit states it (`b.c.s`).
    pub phase_from: String,
    /// Position of the segment the boundary is anchored at (`b.c.s.p`).
    pub anchor_position: String,
    pub anchor_segment_id: Uuid,
}

/// What [`import_kit`] did.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitImportReport {
    pub kit_id: Uuid,
    pub label: String,
    /// The kit's export bound exactly as Byron serialised it. Stored for
    /// display; HouseCat does not act on it.
    pub scope: serde_json::Value,
    pub generator: String,
    pub tree_sha256: String,
    pub glossary_id: Option<Uuid>,
    pub glossary_entries: usize,
    pub characters: usize,
    pub phases: usize,
    pub boundaries: Vec<KitBoundaryReport>,
    pub files: Vec<KitFileReport>,
    pub segments: usize,
    pub entities: usize,
    pub aliases: usize,
    pub facts: usize,
}

/// Import a Byron kit into `project_id`. The kit folder is only read.
pub fn import_kit(db: &Database, project_id: Uuid, kit_path: &Path) -> Result<KitImportReport> {
    let project_repo = ProjectRepository::new(db);
    let project = project_repo
        .get_project(&project_id)?
        .ok_or(ByronKitError::ProjectNotFound(project_id))?;

    let before = tree_sha256(kit_path)?;
    let kit = read_kit(kit_path).map_err(kit_err)?;

    if let Some(existing) = find_kit_by_hash(db, project_id, &before)? {
        return Err(ByronKitError::AlreadyImported(existing));
    }

    let kit_root = absolute_path(kit_path);
    let label = kit_root
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "kit".to_string());
    let kit_id = Uuid::new_v4();
    let scope = serde_json::to_value(&kit.scope)
        .map_err(|error| ByronKitError::Stored(format!("kit scope: {error}")))?;

    // The project's own copies of the scene prose live under the project
    // directory, which must not itself be inside a Byron folder.
    let project_dir = PathBuf::from(&project.path);
    // The copy folder drops a `.byron` suffix: a folder with that name is
    // Byron's by definition, and HouseCat's copy is not.
    let copy_name = label
        .strip_suffix(".byron")
        .filter(|stem| !stem.is_empty())
        .unwrap_or(&label)
        .to_string();
    let copy_root = project_dir.join("byron-kits").join(&copy_name);
    refuse_byron_destination(&copy_root.join("x"), std::slice::from_ref(&kit_root))?;

    // --- Glossary (TBX), through HouseCat's own TBX importer.
    let glossary_file = kit_root.join("glossary.tbx");
    let (glossary_id, glossary_entries) = if glossary_file.is_file() {
        let glossary = Glossary::new(
            format!("Byron kit: {label}"),
            project.source_lang.clone(),
            project.target_lang.clone(),
        );
        GlossaryRepository::new(db).create_glossary(&glossary)?;
        let count = crate::services::glossary_io::import_tbx(db, glossary.id, &glossary_file)
            .map_err(|error| ByronKitError::Glossary(error.to_string()))?;
        crate::services::project_resources::link_glossary(db, &project_id, &glossary.id, None)
            .map_err(|error| ByronKitError::Glossary(error.to_string()))?;
        (Some(glossary.id), count)
    } else {
        (None, 0)
    };

    {
        let conn = db.get()?;
        conn.execute(
            "INSERT INTO byron_kits
             (id, project_id, kit_path, label, scope_json, generator, tree_sha256, glossary_id, imported_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                kit_id.to_string(),
                project_id.to_string(),
                kit_root.to_string_lossy(),
                label,
                scope.to_string(),
                kit.generator,
                before,
                glossary_id.map(|id| id.to_string()),
                Utc::now().to_rfc3339(),
            ],
        )?;
    }

    store_records(db, kit_id, &kit)?;

    // --- Voice: one HouseCat phase per kit phase, the card stored verbatim.
    let mut phase_ids: BTreeMap<(String, String), (Uuid, Uuid)> = BTreeMap::new();
    let mut characters = std::collections::BTreeSet::new();
    let mut order_within_entity: BTreeMap<String, i32> = BTreeMap::new();
    for kit_phase in &kit.phases {
        let entity = kit_phase.phase.entity.clone();
        let order = order_within_entity.entry(entity.clone()).or_insert(0);
        let display_name = kit
            .surface_forms(&entity)
            .into_iter()
            .next()
            .unwrap_or_else(|| entity.clone());
        let imported = character::import_sillytavern_card(
            db,
            &kit_phase.raw,
            &CardImport {
                character_key: Some(entity.clone()),
                character_name: card_name(&kit_phase.card).or(Some(display_name)),
                phase_key: Some(kit_phase.phase.id.clone()),
                phase_name: Some(kit_phase.phase.label.clone()),
                phase_index: Some(*order),
                project_id: Some(project_id),
                ..CardImport::default()
            },
        )
        .map_err(|error| ByronKitError::Voice(error.to_string()))?;
        *order += 1;
        characters.insert(imported.character.id);
        phase_ids.insert(
            (entity, kit_phase.phase.id.clone()),
            (imported.character.id, imported.phase.id),
        );
    }

    // --- Prose: one file per scene, one segment per Byron chunk.
    let segment_repo = SegmentRepository::new(db);
    let mut files = Vec::new();
    let mut placed: Vec<(Uuid, Vec<(Position, Uuid)>)> = Vec::new();
    let mut total_segments = 0usize;
    for scene in &kit.scenes {
        let relative_path = PathBuf::from("byron-kits").join(&copy_name).join(&scene.rel_path);
        let destination = project_dir.join(&relative_path);
        refuse_byron_destination(&destination, std::slice::from_ref(&kit_root))?;
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent).map_err(io_err("creating", parent))?;
        }
        let source_file = kit_root.join(&scene.rel_path);
        let bytes = std::fs::read(&source_file).map_err(io_err("reading", &source_file))?;
        std::fs::write(&destination, &bytes).map_err(io_err("writing", &destination))?;

        let filename = Path::new(&scene.rel_path)
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| scene.rel_path.clone());
        let now = Utc::now();
        let mut metadata = std::collections::HashMap::new();
        metadata.insert("byron_kit_id".to_string(), kit_id.to_string());
        metadata.insert("byron_scene_id".to_string(), scene.meta.scene_id.clone());
        metadata.insert("byron_position".to_string(), scene.position.to_string());
        metadata.insert("byron_rel_path".to_string(), scene.rel_path.clone());
        let file = ProjectFile {
            id: Uuid::new_v4(),
            project_id,
            filename,
            format: FileFormat::Markdown,
            relative_path,
            imported_at: now,
            modified_at: now,
            stats: FileStats {
                total_segments: scene.chunks.len() as u32,
                translated_segments: 0,
                total_words: 0,
                translated_words: 0,
            },
            metadata,
        };
        // The scene's bytes are recorded with its file row, as every import
        // records its source, so the project can be backed up.
        let store = crate::db::archive_store::AssetStore::for_database(db);
        crate::services::assets::AssetProducers::new(db, &store)
            .add_file_with_source(&file, &bytes)
            .map_err(|error| ByronKitError::Source(error.to_string()))?;

        let segments: Vec<Segment> = scene
            .chunks
            .iter()
            .enumerate()
            .map(|(index, chunk)| {
                let mut segment =
                    Segment::new(file.id, project_id, index as u32, chunk.text.clone());
                segment.metadata.original_id = Some(chunk.id.clone());
                segment
            })
            .collect();
        segment_repo.bulk_insert_segments(&segments)?;
        {
            let mut conn = db.get()?;
            let tx = conn.transaction()?;
            for (segment, chunk) in segments.iter().zip(&scene.chunks) {
                tx.execute(
                    "INSERT INTO byron_segment_chunks (segment_id, kit_id, chunk_id, position, scene_id)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        segment.id.to_string(),
                        kit_id.to_string(),
                        chunk.id,
                        chunk.position.to_string(),
                        scene.meta.scene_id,
                    ],
                )?;
            }
            tx.commit()?;
        }

        total_segments += segments.len();
        placed.push((
            file.id,
            segments
                .iter()
                .zip(&scene.chunks)
                .map(|(segment, chunk)| (chunk.position.clone(), segment.id))
                .collect(),
        ));
        files.push(KitFileReport {
            file_id: file.id,
            kit_rel_path: scene.rel_path.clone(),
            scene_id: scene.meta.scene_id.clone(),
            position: scene.position.to_string(),
            segments: segments.len(),
        });
    }

    // --- Phase boundaries: positions the author set, anchored by position.
    let mut boundaries = Vec::new();
    for kit_phase in &kit.phases {
        let Some((character_id, phase_id)) = phase_ids
            .get(&(kit_phase.phase.entity.clone(), kit_phase.phase.id.clone()))
            .copied()
        else {
            continue;
        };
        let from = parse_position(&kit_phase.phase.from)?;
        let until = kit_phase
            .phase
            .until
            .as_deref()
            .map(parse_position)
            .transpose()?;
        for (file_id, segments) in &placed {
            // The first segment the phase covers in this file: at or after
            // `from`, and before `until` (phases are `[from, until)`).
            let anchor = segments.iter().find(|(position, _)| {
                *position >= from && until.as_ref().map_or(true, |until| position < until)
            });
            let Some((anchor_position, anchor_segment)) = anchor else {
                continue;
            };
            let result = voice::mark_phase_boundary(
                db,
                &MarkPhaseBoundary {
                    project_id,
                    character_id,
                    phase_id,
                    file_id: *file_id,
                    from_segment_id: *anchor_segment,
                    note: Some(format!(
                        "Byron kit {label}: phase {} ({}) from {}",
                        kit_phase.phase.id, kit_phase.phase.label, kit_phase.phase.from
                    )),
                    decided_by: DecidedBy::Human,
                },
            )
            .map_err(|error| ByronKitError::Voice(error.to_string()))?;
            boundaries.push(KitBoundaryReport {
                boundary_id: result.boundary_id,
                file_id: *file_id,
                entity_id: kit_phase.phase.entity.clone(),
                phase_id: kit_phase.phase.id.clone(),
                phase_from: kit_phase.phase.from.clone(),
                anchor_position: anchor_position.to_string(),
                anchor_segment_id: *anchor_segment,
            });
        }
    }

    // --- The proof that none of the above wrote into the kit.
    let after = tree_sha256(kit_path)?;
    if after != before {
        return Err(ByronKitError::KitMutated {
            path: kit_path.display().to_string(),
            before,
            after,
        });
    }

    Ok(KitImportReport {
        kit_id,
        label,
        scope,
        generator: kit.generator.clone(),
        tree_sha256: before,
        glossary_id,
        glossary_entries,
        characters: characters.len(),
        phases: phase_ids.len(),
        boundaries,
        files,
        segments: total_segments,
        entities: kit.entities.len(),
        aliases: kit.aliases.len(),
        facts: kit.facts.len(),
    })
}

fn parse_position(text: &str) -> Result<Position> {
    Position::parse(text)
        .map_err(|error| ByronKitError::Kit(format!("position {text:?}: {error}")))
}

fn card_name(card: &serde_json::Value) -> Option<String> {
    card.get("data")
        .and_then(|data| data.get("name"))
        .and_then(|name| name.as_str())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

fn store_records(db: &Database, kit_id: Uuid, kit: &Kit) -> Result<()> {
    let mut conn = db.get()?;
    let tx = conn.transaction()?;
    let json = |value: serde_json::Result<String>| {
        value.map_err(|error| ByronKitError::Stored(format!("kit record: {error}")))
    };
    for entity in &kit.entities {
        tx.execute(
            "INSERT INTO byron_kit_records (kit_id, kind, record_id, row_json, fingerprint)
             VALUES (?1, 'entity', ?2, ?3, NULL)",
            params![
                kit_id.to_string(),
                entity.id.as_str(),
                json(serde_json::to_string(entity))?
            ],
        )?;
    }
    for alias in &kit.aliases {
        tx.execute(
            "INSERT INTO byron_kit_records (kit_id, kind, record_id, row_json, fingerprint)
             VALUES (?1, 'alias', ?2, ?3, NULL)",
            params![kit_id.to_string(), alias.id, json(serde_json::to_string(alias))?],
        )?;
    }
    for fact in &kit.facts {
        tx.execute(
            "INSERT INTO byron_kit_records (kit_id, kind, record_id, row_json, fingerprint)
             VALUES (?1, 'fact', ?2, ?3, ?4)",
            params![
                kit_id.to_string(),
                fact.id,
                json(serde_json::to_string(fact))?,
                byron_formats::returns::fact_fingerprint_from_wire(fact),
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}

fn find_kit_by_hash(db: &Database, project_id: Uuid, hash: &str) -> Result<Option<Uuid>> {
    let conn = db.get()?;
    let id: Option<String> = conn
        .query_row(
            "SELECT id FROM byron_kits WHERE project_id = ?1 AND tree_sha256 = ?2",
            params![project_id.to_string(), hash],
            |row| row.get(0),
        )
        .optional()?;
    id.map(|id| parse_uuid(&id)).transpose()
}

fn parse_uuid(text: &str) -> Result<Uuid> {
    Uuid::parse_str(text).map_err(|error| ByronKitError::Stored(format!("id {text:?}: {error}")))
}

// ============================================================
// Reading back what was imported
// ============================================================

/// An imported kit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedKit {
    pub kit_id: Uuid,
    pub project_id: Uuid,
    pub kit_path: String,
    pub label: String,
    pub scope: serde_json::Value,
    pub generator: String,
    pub tree_sha256: String,
    pub glossary_id: Option<Uuid>,
    pub imported_at: String,
}

/// Kits imported into a project, oldest first.
pub fn list_kits(db: &Database, project_id: Uuid) -> Result<Vec<ImportedKit>> {
    let conn = db.get()?;
    let mut stmt = conn.prepare(
        "SELECT id, project_id, kit_path, label, scope_json, generator, tree_sha256, glossary_id, imported_at
         FROM byron_kits WHERE project_id = ?1 ORDER BY imported_at, id",
    )?;
    let rows = stmt
        .query_map([project_id.to_string()], kit_row)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    rows.into_iter().map(finish_kit_row).collect()
}

/// One imported kit.
pub fn get_kit(db: &Database, kit_id: Uuid) -> Result<ImportedKit> {
    let conn = db.get()?;
    let row = conn
        .query_row(
            "SELECT id, project_id, kit_path, label, scope_json, generator, tree_sha256, glossary_id, imported_at
             FROM byron_kits WHERE id = ?1",
            [kit_id.to_string()],
            kit_row,
        )
        .optional()?
        .ok_or(ByronKitError::KitNotFound(kit_id))?;
    finish_kit_row(row)
}

type RawKitRow = (
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    String,
);

fn kit_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RawKitRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
        row.get(7)?,
        row.get(8)?,
    ))
}

fn finish_kit_row(row: RawKitRow) -> Result<ImportedKit> {
    Ok(ImportedKit {
        kit_id: parse_uuid(&row.0)?,
        project_id: parse_uuid(&row.1)?,
        kit_path: row.2,
        label: row.3,
        scope: serde_json::from_str(&row.4)
            .map_err(|error| ByronKitError::Stored(format!("kit scope: {error}")))?,
        generator: row.5,
        tree_sha256: row.6,
        glossary_id: row.7.as_deref().map(parse_uuid).transpose()?,
        imported_at: row.8,
    })
}

/// A segment and the Byron chunk it came from.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitSegment {
    pub segment_id: Uuid,
    pub file_id: Uuid,
    pub index: u32,
    pub chunk_id: String,
    pub position: String,
    pub scene_id: String,
    pub status: SegmentStatus,
    /// The segment's source text, so a screen can show the line beside its
    /// chunk id.
    pub source: String,
}

/// A phase as HouseCat holds it after import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KitPhaseSnapshot {
    pub entity_id: String,
    pub phase_id: String,
    pub label: String,
}

/// What HouseCat's database holds for a kit, in the terms the kit uses. A
/// round-trip test compares this with what `read_kit` yields.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitSnapshot {
    pub kit: ImportedKit,
    /// Chunk ids in file and segment order.
    pub chunk_ids: Vec<String>,
    /// Every glossary source form (terms and their synonyms), sorted, deduped.
    pub glossary_terms: Vec<String>,
    /// Phases sorted by entity then narrative order.
    pub phases: Vec<KitPhaseSnapshot>,
    pub fact_ids: Vec<String>,
    pub entity_ids: Vec<String>,
    pub notes: usize,
}

/// Segments of a kit in kit order (scene position, then chunk order).
pub fn list_kit_segments(db: &Database, kit_id: Uuid) -> Result<Vec<KitSegment>> {
    let conn = db.get()?;
    let mut stmt = conn.prepare(
        "SELECT s.id, s.file_id, s.idx, c.chunk_id, c.position, c.scene_id, s.status, s.source
         FROM byron_segment_chunks c
         JOIN segments s ON s.id = c.segment_id
         WHERE c.kit_id = ?1",
    )?;
    let rows = stmt
        .query_map([kit_id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, u32>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
            ))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut segments = Vec::with_capacity(rows.len());
    for (segment_id, file_id, index, chunk_id, position, scene_id, status, source) in rows {
        let status: SegmentStatus = serde_json::from_value(serde_json::Value::String(status.clone()))
            .map_err(|error| ByronKitError::Stored(format!("segment status {status:?}: {error}")))?;
        segments.push((
            parse_position(&position)?,
            KitSegment {
                segment_id: parse_uuid(&segment_id)?,
                file_id: parse_uuid(&file_id)?,
                index,
                chunk_id,
                position,
                scene_id,
                status,
                source,
            },
        ));
    }
    segments.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.index.cmp(&b.1.index)));
    Ok(segments.into_iter().map(|(_, segment)| segment).collect())
}

/// See [`KitSnapshot`].
pub fn kit_snapshot(db: &Database, kit_id: Uuid) -> Result<KitSnapshot> {
    let kit = get_kit(db, kit_id)?;
    let chunk_ids = list_kit_segments(db, kit_id)?
        .into_iter()
        .map(|segment| segment.chunk_id)
        .collect();

    let mut glossary_terms = std::collections::BTreeSet::new();
    if let Some(glossary_id) = kit.glossary_id {
        for entry in GlossaryRepository::new(db).list_entries(&glossary_id)? {
            glossary_terms.insert(entry.source_term);
            glossary_terms.extend(entry.source_synonyms);
        }
    }

    let record_ids = |kind: &str| -> Result<Vec<String>> {
        let conn = db.get()?;
        let mut stmt = conn.prepare(
            "SELECT record_id FROM byron_kit_records WHERE kit_id = ?1 AND kind = ?2 ORDER BY record_id",
        )?;
        let ids = stmt
            .query_map(params![kit_id.to_string(), kind], |row| row.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(ids)
    };
    let entity_ids = record_ids("entity")?;

    let mut phases = Vec::new();
    for entity_id in &entity_ids {
        let Some(found) = character::get_character_by_key(db, entity_id)
            .map_err(|error| ByronKitError::Voice(error.to_string()))?
        else {
            continue;
        };
        let mut listed = character::list_phases(db, &found.id)
            .map_err(|error| ByronKitError::Voice(error.to_string()))?;
        listed.sort_by_key(|phase| phase.phase_index);
        for phase in listed {
            phases.push(KitPhaseSnapshot {
                entity_id: entity_id.clone(),
                phase_id: phase.key,
                label: phase.name,
            });
        }
    }

    let notes = list_notes(db, kit.project_id)?
        .into_iter()
        .filter(|note| note.kit_id == kit_id)
        .count();

    Ok(KitSnapshot {
        kit,
        chunk_ids,
        glossary_terms: glossary_terms.into_iter().collect(),
        phases,
        fact_ids: record_ids("fact")?,
        entity_ids,
        notes,
    })
}

/// One row of the reference panel: a fact, entity or alias as delivered.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitRecord {
    pub kind: String,
    pub id: String,
    pub row: serde_json::Value,
}

/// The kit's entities, aliases and facts as delivered, for a reference panel.
pub fn list_kit_records(db: &Database, kit_id: Uuid) -> Result<Vec<KitRecord>> {
    get_kit(db, kit_id)?;
    let conn = db.get()?;
    let mut stmt = conn.prepare(
        "SELECT kind, record_id, row_json FROM byron_kit_records WHERE kit_id = ?1 ORDER BY kind, record_id",
    )?;
    let rows = stmt
        .query_map([kit_id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    rows.into_iter()
        .map(|(kind, id, row)| {
            Ok(KitRecord {
                kind,
                id,
                row: serde_json::from_str(&row)
                    .map_err(|error| ByronKitError::Stored(format!("kit record: {error}")))?,
            })
        })
        .collect()
}

// ============================================================
// Kit diff
// ============================================================

/// A HouseCat segment a newer kit's changes touch.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AffectedSegment {
    pub segment_id: Uuid,
    pub file_id: Uuid,
    pub index: u32,
    pub chunk_id: String,
    pub position: String,
    /// `false` when the chunk exists only in the old kit: its prose was
    /// rewritten or withdrawn, so this segment no longer has a counterpart.
    pub in_new_kit: bool,
    pub status: SegmentStatus,
    /// Translated, reviewed or approved: work that has gone out or is ready to.
    pub delivered: bool,
    /// Byron's reasons, verbatim (`~ facts <id>`, `~ prose <path>`, ...).
    pub reasons: Vec<String>,
}

/// The result of [`diff_kit`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitDiffReport {
    pub kit_id: Uuid,
    pub old_kit: String,
    pub new_kit: String,
    /// Byron's structural diff, one line per change.
    pub changes: Vec<String>,
    /// How Byron decides a chunk is affected by a changed fact, alias or
    /// entity. Stated so nobody reads the list as exact.
    pub matching: &'static str,
    /// Every imported segment the changes touch, in kit order.
    pub affected: Vec<AffectedSegment>,
    /// The subset of `affected` that is delivered work.
    pub affected_delivered: Vec<Uuid>,
    /// Chunks of the new kit that have no segment here yet.
    pub new_chunks_without_segment: Vec<String>,
}

/// Whether a segment counts as delivered work for a kit diff.
pub fn is_delivered(status: SegmentStatus) -> bool {
    matches!(
        status,
        SegmentStatus::Translated | SegmentStatus::Reviewed | SegmentStatus::Approved
    )
}

/// Compare the imported kit `kit_id` with the newer kit at `new_kit_path` and
/// name the segments its changes touch. Both folders are only read, and
/// nothing in the database changes.
pub fn diff_kit(db: &Database, kit_id: Uuid, new_kit_path: &Path) -> Result<KitDiffReport> {
    let imported = get_kit(db, kit_id)?;
    let old_path = PathBuf::from(&imported.kit_path);
    // The diff is the one reader of the imported folder after import. A
    // project archive carries the kit's rows, not the folder, so on another
    // machine `kit_path` names nothing: say that, rather than fail listing it
    // or call it a changed kit.
    if !old_path.is_dir() {
        return Err(ByronKitError::KitFolderMissing {
            kit_id,
            path: imported.kit_path.clone(),
            stored: imported.tree_sha256.clone(),
        });
    }
    let current = tree_sha256(&old_path)?;
    if current != imported.tree_sha256 {
        return Err(ByronKitError::ImportedKitChanged {
            path: imported.kit_path.clone(),
            stored: imported.tree_sha256.clone(),
            current,
        });
    }
    let new_before = tree_sha256(new_kit_path)?;

    let old = read_kit(&old_path).map_err(kit_err)?;
    let new = read_kit(new_kit_path).map_err(kit_err)?;
    let changes = byron_formats::diff_kits(&old_path, new_kit_path).map_err(kit_err)?;
    let affected_chunks = affected_chunks(&old, &new).map_err(kit_err)?;

    let segments = list_kit_segments(db, kit_id)?;
    let by_chunk: BTreeMap<&str, &KitSegment> = segments
        .iter()
        .map(|segment| (segment.chunk_id.as_str(), segment))
        .collect();

    let mut affected = Vec::new();
    let mut new_chunks_without_segment = Vec::new();
    for chunk in &affected_chunks {
        match by_chunk.get(chunk.chunk_id.as_str()) {
            Some(segment) => affected.push((
                chunk.position.clone(),
                AffectedSegment {
                    segment_id: segment.segment_id,
                    file_id: segment.file_id,
                    index: segment.index,
                    chunk_id: chunk.chunk_id.clone(),
                    position: chunk.position.to_string(),
                    in_new_kit: chunk.in_new_kit,
                    status: segment.status,
                    delivered: is_delivered(segment.status),
                    reasons: chunk
                        .reasons
                        .iter()
                        .map(|reason| format!("{} {} {}", reason.change, reason.table, reason.id))
                        .collect(),
                },
            )),
            None if chunk.in_new_kit => new_chunks_without_segment.push(chunk.chunk_id.clone()),
            None => {}
        }
    }
    affected.sort_by(|a, b| a.0.cmp(&b.0));
    let affected: Vec<AffectedSegment> = affected.into_iter().map(|(_, segment)| segment).collect();
    let affected_delivered = affected
        .iter()
        .filter(|segment| segment.delivered)
        .map(|segment| segment.segment_id)
        .collect();

    for (path, before) in [(&old_path, &imported.tree_sha256), (&new_kit_path.to_path_buf(), &new_before)] {
        let after = tree_sha256(path)?;
        if &after != before {
            return Err(ByronKitError::KitMutated {
                path: path.display().to_string(),
                before: before.clone(),
                after,
            });
        }
    }

    Ok(KitDiffReport {
        kit_id,
        old_kit: imported.kit_path,
        new_kit: new_kit_path.display().to_string(),
        changes: changes
            .iter()
            .map(|entry| format!("{} {} {}", entry.change, entry.table, entry.id))
            .collect(),
        matching: "Byron maps a changed fact, alias or entity to the chunks whose text contains \
                   one of that entity's surface forms (a plain substring match), and a changed \
                   scene to the chunk ids that appeared or disappeared in it.",
        affected,
        affected_delivered,
        new_chunks_without_segment,
    })
}

/// Point an imported kit at another copy of the same kit folder.
///
/// `kit_path` is where the kit was read at import. After a restore on another
/// machine, or after the folder moved, nothing is there and [`diff_kit`]
/// cannot read the old kit. This records a new location, and only for a
/// folder whose tree hash equals the one stored at import: the bindings were
/// made against exactly those bytes, so nothing else may stand in for them.
/// The folder is only read. Returns the kit as it now stands.
pub fn relocate_kit(db: &Database, kit_id: Uuid, folder: &Path) -> Result<ImportedKit> {
    let imported = get_kit(db, kit_id)?;
    if !folder.is_dir() {
        return Err(ByronKitError::KitFolderMissing {
            kit_id,
            path: folder.display().to_string(),
            stored: imported.tree_sha256,
        });
    }
    let current = tree_sha256(folder)?;
    if current != imported.tree_sha256 {
        return Err(ByronKitError::ImportedKitChanged {
            path: folder.display().to_string(),
            stored: imported.tree_sha256,
            current,
        });
    }
    let root = absolute_path(folder);
    let conn = db.get()?;
    conn.execute(
        "UPDATE byron_kits SET kit_path = ?2 WHERE id = ?1",
        params![kit_id.to_string(), root.to_string_lossy()],
    )?;
    drop(conn);
    get_kit(db, kit_id)
}

/// Whether `text` is a story position Byron can order. The project archive
/// checks archived chunk rows with this, so a restored kit never holds a
/// position [`list_kit_segments`] would then refuse to sort.
pub(crate) fn is_story_position(text: &str) -> bool {
    Position::parse(text).is_ok()
}

/// The longest note Byron's translator-returns format admits, for the
/// project archive's check of archived notes.
pub(crate) const MAX_NOTE_BYTES: usize = byron_formats::returns::MAX_NOTE_BYTES;

// ============================================================
// Translator notes and returns
// ============================================================

/// What a note is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum NoteTarget {
    /// A fact, by its Byron fact id.
    Fact(String),
    /// A chunk, by its Byron chunk id.
    Chunk(String),
    /// A HouseCat segment; the note targets the chunk it came from.
    Segment(Uuid),
}

/// A stored translator note.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslatorNote {
    /// Stable id, `hc-<uuid>`. It is the id Byron sees.
    pub id: String,
    pub project_id: Uuid,
    pub kit_id: Uuid,
    /// `fact` or `chunk`.
    pub target_kind: String,
    pub target_id: String,
    pub note: String,
    pub segment_id: Option<Uuid>,
    pub position: Option<String>,
    pub excerpt: Option<String>,
    /// For a fact: the fingerprint of the fact as the kit delivered it.
    pub fact_fingerprint: Option<String>,
    pub created_at: String,
}

const EXCERPT_CHARS: usize = 160;

/// Record a note for the author. Notes are immutable: to change one, delete
/// it and add another, which gets a new id.
pub fn add_note(db: &Database, kit_id: Uuid, target: &NoteTarget, note: &str) -> Result<TranslatorNote> {
    let kit = get_kit(db, kit_id)?;
    let max = byron_formats::returns::MAX_NOTE_BYTES;
    if note.is_empty() || note.len() > max {
        return Err(ByronKitError::NoteLength {
            got: note.len(),
            max,
        });
    }

    let conn = db.get()?;
    let chunk_row = |column: &str, value: String| -> Result<Option<(String, String, String, String)>> {
        Ok(conn
            .query_row(
                &format!(
                    "SELECT c.segment_id, c.chunk_id, c.position, s.source
                     FROM byron_segment_chunks c JOIN segments s ON s.id = c.segment_id
                     WHERE c.kit_id = ?1 AND c.{column} = ?2"
                ),
                params![kit_id.to_string(), value],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?)
    };

    let (target_kind, target_id, segment_id, position, excerpt, fingerprint) = match target {
        NoteTarget::Fact(fact_id) => {
            let fingerprint: Option<Option<String>> = conn
                .query_row(
                    "SELECT fingerprint FROM byron_kit_records
                     WHERE kit_id = ?1 AND kind = 'fact' AND record_id = ?2",
                    params![kit_id.to_string(), fact_id],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(fingerprint) = fingerprint else {
                return Err(ByronKitError::UnknownTarget {
                    kind: "fact",
                    id: fact_id.clone(),
                });
            };
            ("fact", fact_id.clone(), None, None, None, fingerprint)
        }
        NoteTarget::Chunk(chunk_id) => {
            let Some((segment_id, chunk_id, position, source)) =
                chunk_row("chunk_id", chunk_id.clone())?
            else {
                return Err(ByronKitError::UnknownTarget {
                    kind: "chunk",
                    id: chunk_id.clone(),
                });
            };
            (
                "chunk",
                chunk_id,
                Some(parse_uuid(&segment_id)?),
                Some(position),
                Some(excerpt_of(&source)),
                None,
            )
        }
        NoteTarget::Segment(segment) => {
            let Some((segment_id, chunk_id, position, source)) =
                chunk_row("segment_id", segment.to_string())?
            else {
                return Err(ByronKitError::SegmentNotFromKit(*segment));
            };
            (
                "chunk",
                chunk_id,
                Some(parse_uuid(&segment_id)?),
                Some(position),
                Some(excerpt_of(&source)),
                None,
            )
        }
    };

    let stored = TranslatorNote {
        id: format!("hc-{}", Uuid::new_v4().simple()),
        project_id: kit.project_id,
        kit_id,
        target_kind: target_kind.to_string(),
        target_id,
        note: note.to_string(),
        segment_id,
        position,
        excerpt,
        fact_fingerprint: fingerprint,
        created_at: Utc::now().to_rfc3339(),
    };
    conn.execute(
        "INSERT INTO byron_notes
         (id, project_id, kit_id, target_kind, target_id, note, segment_id, position, excerpt, fact_fingerprint, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            stored.id,
            stored.project_id.to_string(),
            stored.kit_id.to_string(),
            stored.target_kind,
            stored.target_id,
            stored.note,
            stored.segment_id.map(|id| id.to_string()),
            stored.position,
            stored.excerpt,
            stored.fact_fingerprint,
            stored.created_at,
        ],
    )?;
    Ok(stored)
}

fn excerpt_of(source: &str) -> String {
    source.chars().take(EXCERPT_CHARS).collect()
}

/// A project's notes, oldest first.
pub fn list_notes(db: &Database, project_id: Uuid) -> Result<Vec<TranslatorNote>> {
    let conn = db.get()?;
    let mut stmt = conn.prepare(
        "SELECT id, project_id, kit_id, target_kind, target_id, note, segment_id, position, excerpt, fact_fingerprint, created_at
         FROM byron_notes WHERE project_id = ?1 ORDER BY created_at, id",
    )?;
    let rows = stmt
        .query_map([project_id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, String>(10)?,
            ))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    rows.into_iter()
        .map(|row| {
            Ok(TranslatorNote {
                id: row.0,
                project_id: parse_uuid(&row.1)?,
                kit_id: parse_uuid(&row.2)?,
                target_kind: row.3,
                target_id: row.4,
                note: row.5,
                segment_id: row.6.as_deref().map(parse_uuid).transpose()?,
                position: row.7,
                excerpt: row.8,
                fact_fingerprint: row.9,
                created_at: row.10,
            })
        })
        .collect()
}

/// Delete a note that has not been wanted after all.
/// Whether a note with this id exists. What a dry run of a delete asks.
pub fn note_exists(db: &Database, note_id: &str) -> Result<bool> {
    let conn = db.get()?;
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM byron_notes WHERE id = ?1)",
        [note_id],
        |row| row.get(0),
    )?)
}

pub fn delete_note(db: &Database, note_id: &str) -> Result<()> {
    let conn = db.get()?;
    let deleted = conn.execute("DELETE FROM byron_notes WHERE id = ?1", [note_id])?;
    if deleted == 0 {
        return Err(ByronKitError::NoteNotFound(note_id.to_string()));
    }
    Ok(())
}

/// The result of [`export_translator_returns`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReturnsReport {
    pub path: String,
    pub notes: usize,
    pub fact_notes: usize,
    pub chunk_notes: usize,
}

/// Write the kit's notes to `destination` in Byron's translator-returns v1
/// format (UTF-8 JSONL). Byron's own writer validates and writes the file.
///
/// Exporting twice writes the same rows with the same ids, so Byron treats a
/// second import as a no-op.
pub fn export_translator_returns(
    db: &Database,
    kit_id: Uuid,
    destination: &Path,
) -> Result<ReturnsReport> {
    let kit = get_kit(db, kit_id)?;
    let kit_roots: Vec<PathBuf> = list_kits(db, kit.project_id)?
        .into_iter()
        .map(|kit| PathBuf::from(kit.kit_path))
        .collect();
    refuse_byron_destination(destination, &kit_roots)?;

    let notes: Vec<TranslatorNote> = list_notes(db, kit.project_id)?
        .into_iter()
        .filter(|note| note.kit_id == kit_id)
        .collect();

    let mut rows = Vec::with_capacity(notes.len());
    let (mut fact_notes, mut chunk_notes) = (0usize, 0usize);
    for note in &notes {
        let mut source = serde_json::Map::new();
        source.insert("kit".into(), kit.label.clone().into());
        source.insert("scope".into(), kit.scope.clone());
        source.insert("tool".into(), "housecat".into());
        if let Some(position) = &note.position {
            source.insert("position".into(), position.clone().into());
        }
        if let Some(excerpt) = &note.excerpt {
            source.insert("excerpt".into(), excerpt.clone().into());
        }
        let row = match note.target_kind.as_str() {
            "fact" => {
                fact_notes += 1;
                let fact = stored_fact(db, kit_id, &note.target_id)?;
                TranslatorNoteRow::for_fact(note.id.clone(), &fact, note.note.clone())
            }
            "chunk" => {
                chunk_notes += 1;
                TranslatorNoteRow::for_chunk(note.id.clone(), note.target_id.clone(), note.note.clone())
            }
            other => {
                return Err(ByronKitError::Stored(format!(
                    "note {} has target kind {other:?}",
                    note.id
                )))
            }
        };
        rows.push(row.with_source(serde_json::Value::Object(source)));
    }

    if let Some(parent) = destination.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(io_err("creating", parent))?;
        }
    }
    write_translator_notes(destination, &rows)
        .map_err(|error| ByronKitError::Returns(format!("{error:#}")))?;

    Ok(ReturnsReport {
        path: destination.display().to_string(),
        notes: rows.len(),
        fact_notes,
        chunk_notes,
    })
}

fn stored_fact(db: &Database, kit_id: Uuid, fact_id: &str) -> Result<WireFact> {
    let conn = db.get()?;
    let row: Option<String> = conn
        .query_row(
            "SELECT row_json FROM byron_kit_records
             WHERE kit_id = ?1 AND kind = 'fact' AND record_id = ?2",
            params![kit_id.to_string(), fact_id],
            |row| row.get(0),
        )
        .optional()?;
    let row = row.ok_or_else(|| ByronKitError::UnknownTarget {
        kind: "fact",
        id: fact_id.to_string(),
    })?;
    serde_json::from_str(&row).map_err(|error| ByronKitError::Stored(format!("fact {fact_id}: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_destination_under_a_dot_byron_folder_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let kit = dir.path().join("story.byron");
        std::fs::create_dir_all(kit.join("prose")).unwrap();
        for destination in [
            kit.join("returns.jsonl"),
            kit.join("prose").join("returns.jsonl"),
            kit.join("new-folder").join("deep").join("returns.jsonl"),
        ] {
            assert!(
                matches!(
                    refuse_byron_destination(&destination, &[]),
                    Err(ByronKitError::DestinationInsideByron(_))
                ),
                "{}",
                destination.display()
            );
        }
        refuse_byron_destination(&dir.path().join("returns.jsonl"), &[]).unwrap();
    }

    #[test]
    fn a_destination_under_a_folder_with_a_byron_manifest_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let kit = dir.path().join("plain-name");
        std::fs::create_dir_all(&kit).unwrap();
        std::fs::write(kit.join("byron.json"), "{}").unwrap();
        assert!(refuse_byron_destination(&kit.join("out.jsonl"), &[]).is_err());
        assert!(refuse_byron_destination(&kit.join("a").join("out.jsonl"), &[]).is_err());
    }

    #[test]
    fn a_destination_under_an_imported_kit_root_is_refused_whatever_it_is_called() {
        let dir = tempfile::tempdir().unwrap();
        let kit = dir.path().join("handover");
        std::fs::create_dir_all(&kit).unwrap();
        assert!(refuse_byron_destination(&kit.join("out.jsonl"), &[kit.clone()]).is_err());
        refuse_byron_destination(&dir.path().join("out.jsonl"), &[kit]).unwrap();
    }

    #[test]
    fn the_tree_hash_sees_content_names_and_new_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("a")).unwrap();
        std::fs::write(dir.path().join("a").join("one.txt"), "one").unwrap();
        let first = tree_sha256(dir.path()).unwrap();
        assert_eq!(first, tree_sha256(dir.path()).unwrap());

        std::fs::write(dir.path().join("a").join("one.txt"), "two").unwrap();
        let changed = tree_sha256(dir.path()).unwrap();
        assert_ne!(first, changed);

        std::fs::write(dir.path().join("a").join("one.txt"), "one").unwrap();
        assert_eq!(first, tree_sha256(dir.path()).unwrap());

        std::fs::write(dir.path().join("extra.txt"), "").unwrap();
        assert_ne!(first, tree_sha256(dir.path()).unwrap());
    }

    /// The module doc promises no reveal-gating and no private-lane code.
    /// This reads the production half of this file and fails if either
    /// arrives: Byron's scope type may be serialised for display and nothing
    /// else, and the author-only lanes may not be named at all.
    #[test]
    fn no_scope_logic_and_no_private_lane_code() {
        let source = include_str!("byron_kit.rs");
        let production = source
            .split("#[cfg(test)]")
            .next()
            .expect("production half");
        for forbidden in [
            "Scope::",
            "byron_core::Scope",
            "Redaction",
            "upto",
            "notebook",
            "review/",
            "proposals",
            "byron_core::Store",
            "export_series",
            "import_series",
        ] {
            assert!(
                !production.contains(forbidden),
                "services::byron_kit must not contain {forbidden:?}"
            );
        }
        // Reading a kit goes through byron-formats and nowhere else.
        assert!(production.contains("read_kit(kit_path)"));
    }

    /// Phase boundaries from a kit go through the one writer.
    #[test]
    fn boundaries_are_written_only_through_mark_phase_boundary() {
        let source = include_str!("byron_kit.rs");
        let production = source.split("#[cfg(test)]").next().unwrap();
        assert!(production.contains("voice::mark_phase_boundary("));
        assert!(!production.contains("upsert_boundary"));
        assert!(!production.contains("character_phase_boundaries"));
    }
}

// ============================================================
// Previews and checks for dry runs (services::actions)
// ============================================================

/// What [`import_kit`] would do with a kit folder, without doing it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitImportPreview {
    pub label: String,
    pub scope: serde_json::Value,
    pub generator: String,
    pub tree_sha256: String,
    /// The kit id, when this exact kit is already imported into the project.
    pub already_imported: Option<Uuid>,
    pub scenes: usize,
    pub segments: usize,
    pub phases: usize,
    pub has_glossary: bool,
}

/// Read a kit folder and report what importing it would bring in. Nothing is
/// written, to the database or anywhere else.
pub fn preview_import_kit(db: &Database, project_id: Uuid, kit_path: &Path) -> Result<KitImportPreview> {
    ProjectRepository::new(db)
        .get_project(&project_id)?
        .ok_or(ByronKitError::ProjectNotFound(project_id))?;
    let tree = tree_sha256(kit_path)?;
    let kit = read_kit(kit_path).map_err(kit_err)?;
    let kit_root = absolute_path(kit_path);
    Ok(KitImportPreview {
        label: kit_root
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "kit".to_string()),
        scope: serde_json::to_value(&kit.scope)
            .map_err(|error| ByronKitError::Stored(format!("kit scope: {error}")))?,
        generator: kit.generator.clone(),
        already_imported: find_kit_by_hash(db, project_id, &tree)?,
        tree_sha256: tree,
        scenes: kit.scenes.len(),
        segments: kit.scenes.iter().map(|scene| scene.chunks.len()).sum(),
        phases: kit.phases.len(),
        has_glossary: kit_root.join("glossary.tbx").is_file(),
    })
}

/// Resolve what a note would be about, as `(target_kind, target_id)`, with
/// the same refusals [`add_note`] makes. Writes nothing.
pub fn check_note_target(db: &Database, kit_id: Uuid, target: &NoteTarget) -> Result<(String, String)> {
    get_kit(db, kit_id)?;
    let conn = db.get()?;
    match target {
        NoteTarget::Fact(fact_id) => {
            let known: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM byron_kit_records
                 WHERE kit_id = ?1 AND kind = 'fact' AND record_id = ?2)",
                params![kit_id.to_string(), fact_id],
                |row| row.get(0),
            )?;
            if !known {
                return Err(ByronKitError::UnknownTarget { kind: "fact", id: fact_id.clone() });
            }
            Ok(("fact".into(), fact_id.clone()))
        }
        NoteTarget::Chunk(chunk_id) => {
            let known: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM byron_segment_chunks WHERE kit_id = ?1 AND chunk_id = ?2)",
                params![kit_id.to_string(), chunk_id],
                |row| row.get(0),
            )?;
            if !known {
                return Err(ByronKitError::UnknownTarget { kind: "chunk", id: chunk_id.clone() });
            }
            Ok(("chunk".into(), chunk_id.clone()))
        }
        NoteTarget::Segment(segment_id) => {
            let chunk: Option<String> = conn
                .query_row(
                    "SELECT chunk_id FROM byron_segment_chunks WHERE kit_id = ?1 AND segment_id = ?2",
                    params![kit_id.to_string(), segment_id.to_string()],
                    |row| row.get(0),
                )
                .optional()?;
            chunk
                .map(|chunk| ("chunk".to_string(), chunk))
                .ok_or(ByronKitError::SegmentNotFromKit(*segment_id))
        }
    }
}

/// What [`export_translator_returns`] would write, with the same refusals.
/// Writes nothing and creates no directory.
pub fn preview_translator_returns(db: &Database, kit_id: Uuid, destination: &Path) -> Result<ReturnsReport> {
    let kit = get_kit(db, kit_id)?;
    let kit_roots: Vec<PathBuf> = list_kits(db, kit.project_id)?
        .into_iter()
        .map(|kit| PathBuf::from(kit.kit_path))
        .collect();
    refuse_byron_destination(destination, &kit_roots)?;
    let notes: Vec<TranslatorNote> = list_notes(db, kit.project_id)?
        .into_iter()
        .filter(|note| note.kit_id == kit_id)
        .collect();
    Ok(ReturnsReport {
        path: destination.display().to_string(),
        notes: notes.len(),
        fact_notes: notes.iter().filter(|note| note.target_kind == "fact").count(),
        chunk_notes: notes.iter().filter(|note| note.target_kind == "chunk").count(),
    })
}
