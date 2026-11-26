//! Deterministic project sync-bundle foundation (journey H-41).
//!
//! Exports and imports portable, deterministic JSON sync bundles
//! (`housecat-sync-v1`, sorted keys, content SHA-256) carrying translations,
//! statuses, locks, notes, glossary entries, and character cards — with
//! language-pair verification, portable file/section keys, 3-way baseline
//! ancestry (`housecat:sync_baseline`), optimistic-concurrency revision
//! advancement, and explicit conflict policies so teammates or devices never
//! silently clobber diverged edits.
//!
//! **Open product choice (left for Jetha):** cloud / relay transport and
//! hosting backend (local LAN, Git remote, S3/R2, or dedicated sync server).
//! This module provides the transport-agnostic deterministic bundle format and
//! conflict-aware 3-way merge engine.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use uuid::Uuid;

use crate::db::{
    CharacterCardRepository, Database, DbError, GlossaryRepository, ProjectRepository,
    SegmentRepository,
};
use crate::models::{
    CharacterCard, Glossary, GlossaryEntry, NoteType, ProjectFile, Segment, SegmentNote,
    SegmentStatus, TermStatus,
};
use crate::services::byron_kit;
use crate::services::cards;
use crate::services::project_resources;

pub const SYNC_BUNDLE_FORMAT: &str = "housecat-sync-v1";
pub const META_SYNC_BASELINE_KEY: &str = "housecat:sync_baseline";

#[derive(Debug, Error)]
pub enum SyncError {
    #[error("database error: {0}")]
    Database(#[from] DbError),
    #[error("project {0} not found")]
    ProjectNotFound(Uuid),
    #[error("sync bundle file {0} does not exist")]
    FileMissing(String),
    #[error("invalid sync bundle: {0}")]
    InvalidBundle(String),
    #[error(
        "sync bundle language pair ({bundle_src} -> {bundle_tgt}) does not match project ({project_src} -> {project_tgt})"
    )]
    LanguageMismatch {
        bundle_src: String,
        bundle_tgt: String,
        project_src: String,
        project_tgt: String,
    },
    #[error("invalid conflict policy `{0}` (use flag_review, keep_local, or take_incoming)")]
    InvalidPolicy(String),
    #[error("{0}")]
    ByronGuard(String),
    #[error("refusing to write through symlink at {0}")]
    SymlinkDestination(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("service error: {0}")]
    Service(String),
}

pub type Result<T> = std::result::Result<T, SyncError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    /// Keep local target, set segment status to `rejected`, and attach a
    /// warning note carrying the incoming translation so neither side is lost.
    FlagReview,
    /// Keep the local translation untouched and report the conflict.
    KeepLocal,
    /// Overwrite the local translation with the incoming bundle's translation.
    TakeIncoming,
}

impl ConflictPolicy {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "flag_review" => Ok(Self::FlagReview),
            "keep_local" => Ok(Self::KeepLocal),
            "take_incoming" => Ok(Self::TakeIncoming),
            other => Err(SyncError::InvalidPolicy(other.to_string())),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::FlagReview => "flag_review",
            Self::KeepLocal => "keep_local",
            Self::TakeIncoming => "take_incoming",
        }
    }
}

/// Snapshot of the last shared state recorded for a segment so repeated syncs
/// distinguish a clean teammate update (one-sided change from baseline) from
/// a stale replay (incoming equals baseline) and a true two-sided conflict.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct SyncBaseline {
    target: String,
    target_present: bool,
    status: SegmentStatus,
    locked: bool,
}

impl SyncBaseline {
    fn from_segment(s: &Segment) -> Self {
        Self {
            target: s.target.clone(),
            target_present: s.target_present,
            status: s.status,
            locked: s.locked,
        }
    }

    fn from_incoming(s: &SyncSegmentEntry) -> Self {
        Self {
            target: s.target.clone(),
            target_present: s.target_present,
            status: s.status,
            locked: s.locked,
        }
    }
}

fn read_baseline(seg: &Segment) -> Option<SyncBaseline> {
    seg.metadata
        .properties
        .get(META_SYNC_BASELINE_KEY)
        .and_then(|raw| serde_json::from_str::<SyncBaseline>(raw).ok())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncSegmentEntry {
    pub file_key: String,
    pub segment_key: String,
    pub source: String,
    pub target: String,
    pub target_present: bool,
    pub status: SegmentStatus,
    pub locked: bool,
    pub modified_at: String,
    #[serde(default)]
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncGlossaryTerm {
    pub source_term: String,
    pub target_term: String,
    pub status: TermStatus,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncCardEntry {
    pub name: String,
    pub description: String,
    pub personality: String,
    pub scenario: String,
    pub mes_example: String,
    pub creator_notes: String,
    pub revision: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncPayload {
    pub project_name: String,
    pub source_lang: String,
    pub target_lang: String,
    pub segments: Vec<SyncSegmentEntry>,
    pub glossary_terms: Vec<SyncGlossaryTerm>,
    pub character_cards: Vec<SyncCardEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncBundle {
    pub format: String,
    pub content_sha256: String,
    pub payload: SyncPayload,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConflict {
    pub file_key: String,
    pub segment_key: String,
    pub segment_id: Uuid,
    pub source: String,
    pub local_target: String,
    pub incoming_target: String,
    pub resolution: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncExportReport {
    pub project_id: Uuid,
    pub output_path: String,
    pub content_sha256: String,
    pub segments_exported: usize,
    pub glossary_terms_exported: usize,
    pub cards_exported: usize,
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncImportReport {
    pub project_id: Uuid,
    pub bundle_path: String,
    pub content_sha256: String,
    pub policy: String,
    pub segments_updated: usize,
    pub segments_unchanged: usize,
    pub segments_unmatched: usize,
    pub ambiguous_keys: usize,
    pub notes_added: usize,
    pub conflict_count: usize,
    pub conflicts: Vec<SyncConflict>,
    pub glossary_terms_added: usize,
    pub cards_added: usize,
    pub changed: bool,
}

/// Compute a portable file identity independent of machine-specific absolute paths:
/// - Files inside `project_root` keep their normalized relative path (`chapters/ch1.xlf`).
/// - Files referenced in place outside `project_root` (absolute `relative_path`) use their
///   portable `filename` (e.g. `dialogue.xlf`), with ambiguity detection if two files in the
///   same project collide on the same portable key.
fn portable_file_key(project_root: &Path, file: &ProjectFile) -> String {
    if let Ok(stripped) = file.relative_path.strip_prefix(project_root) {
        let s = stripped.to_string_lossy().trim().replace('\\', "/");
        if !s.is_empty() {
            return s;
        }
    }
    if !file.relative_path.is_absolute() {
        let s = file.relative_path.to_string_lossy().trim().replace('\\', "/");
        if !s.is_empty() {
            return s;
        }
    }
    file.filename.trim().to_string()
}

/// Build portable segment keys per file in `idx` order.
/// When a multi-section XLIFF reuses the same `(original_id, source)` across
/// sections inside one project file, include the occurrence index (`#2`, `#3`, …)
/// (plus section context if present) so distinct units are never conflated.
fn build_file_segment_keys(
    project_root: &Path,
    files: &[ProjectFile],
    segments: &[Segment],
) -> (HashMap<Uuid, (String, String)>, HashSet<String>) {
    let mut file_key_counts: HashMap<String, usize> = HashMap::new();
    let mut file_keys: HashMap<Uuid, String> = HashMap::new();
    for f in files {
        let key = portable_file_key(project_root, f);
        *file_key_counts.entry(key.clone()).or_insert(0) += 1;
        file_keys.insert(f.id, key);
    }
    let ambiguous_files: HashSet<String> = file_key_counts
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(k, _)| k)
        .collect();

    // Sort segments deterministically by (file_id, idx, id) before assigning
    // per-file occurrence counters for duplicate original_ids.
    let mut ordered: Vec<&Segment> = segments.iter().collect();
    ordered.sort_by_key(|s| (s.file_id, s.index, s.id));

    let mut occ_counter: HashMap<(Uuid, String, String), usize> = HashMap::new();
    let mut seg_keys: HashMap<Uuid, (String, String)> = HashMap::new();
    for seg in ordered {
        let fkey = file_keys
            .get(&seg.file_id)
            .cloned()
            .unwrap_or_else(|| seg.file_id.to_string());
        let base_skey = match seg
            .metadata
            .original_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(orig) => {
                if let Some(section) = seg
                    .metadata
                    .properties
                    .get("file_original")
                    .or_else(|| seg.metadata.properties.get("section"))
                    .map(String::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    format!("sec:{section}:id:{orig}")
                } else {
                    format!("id:{orig}")
                }
            }
            None => format!("idx:{}", seg.index),
        };
        let counter_key = (seg.file_id, base_skey.clone(), seg.source.clone());
        let occ = occ_counter.entry(counter_key).or_insert(0);
        *occ += 1;
        let final_skey = if *occ == 1 {
            base_skey
        } else {
            format!("{base_skey}#occ:{}", *occ)
        };
        seg_keys.insert(seg.id, (fkey, final_skey));
    }

    (seg_keys, ambiguous_files)
}

fn payload_sha256(payload: &SyncPayload) -> Result<String> {
    let canonical = serde_json::to_vec(payload)?;
    Ok(hex::encode(Sha256::digest(&canonical)))
}

/// Export a deterministic sync bundle (`housecat-sync-v1`) for `project_id`.
pub fn export_sync_bundle(
    db: &Database,
    project_id: Uuid,
    output_path: &Path,
    dry_run: bool,
) -> Result<SyncExportReport> {
    let project_repo = ProjectRepository::new(db);
    let project = project_repo
        .get_project(&project_id)?
        .ok_or(SyncError::ProjectNotFound(project_id))?;

    let kit_roots: Vec<PathBuf> = byron_kit::list_kits(db, project_id)
        .unwrap_or_default()
        .into_iter()
        .map(|k| PathBuf::from(k.kit_path))
        .collect();
    byron_kit::refuse_byron_destination(output_path, &kit_roots)
        .map_err(|e| SyncError::ByronGuard(e.to_string()))?;
    if std::fs::symlink_metadata(output_path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err(SyncError::SymlinkDestination(
            output_path.display().to_string(),
        ));
    }

    let files = project_repo.list_files(&project_id)?;
    let raw_segments = SegmentRepository::new(db).list_segments_by_project(&project_id)?;
    let (seg_keys, _) = build_file_segment_keys(&project.path, &files, &raw_segments);

    let mut segments: Vec<SyncSegmentEntry> = raw_segments
        .iter()
        .map(|s| {
            let (fkey, skey) = seg_keys
                .get(&s.id)
                .cloned()
                .unwrap_or_else(|| (s.file_id.to_string(), format!("idx:{}", s.index)));
            let mut notes: Vec<String> = s.notes.iter().map(|n| n.content.clone()).collect();
            notes.sort();
            notes.dedup();
            SyncSegmentEntry {
                file_key: fkey,
                segment_key: skey,
                source: s.source.clone(),
                target: s.target.clone(),
                target_present: s.target_present,
                status: s.status,
                locked: s.locked,
                modified_at: s.modified_at.to_rfc3339(),
                notes,
            }
        })
        .collect();
    segments.sort_by(|a, b| {
        (&a.file_key, &a.segment_key, &a.source).cmp(&(&b.file_key, &b.segment_key, &b.source))
    });

    let glossary_links = project_resources::list_glossary_links(db, &project_id)
        .map_err(|e| SyncError::Service(e.to_string()))?;
    let glossary_repo = GlossaryRepository::new(db);
    let mut glossary_terms = Vec::new();
    for link in glossary_links {
        for entry in glossary_repo.list_entries(&link.glossary_id)? {
            glossary_terms.push(SyncGlossaryTerm {
                source_term: entry.source_term,
                target_term: entry.target_term,
                status: entry.status,
                notes: entry.notes,
            });
        }
    }
    glossary_terms
        .sort_by(|a, b| (&a.source_term, &a.target_term).cmp(&(&b.source_term, &b.target_term)));
    glossary_terms.dedup();

    let mut character_cards: Vec<SyncCardEntry> = cards::list_cards(db, &project_id)
        .map_err(|e| SyncError::Service(e.to_string()))?
        .into_iter()
        .map(|c| SyncCardEntry {
            name: c.data.name,
            description: c.data.description,
            personality: c.data.personality,
            scenario: c.data.scenario,
            mes_example: c.data.mes_example,
            creator_notes: c.data.creator_notes,
            revision: c.revision,
        })
        .collect();
    character_cards.sort_by(|a, b| a.name.cmp(&b.name));

    let payload = SyncPayload {
        project_name: project.name,
        source_lang: project.source_lang.as_str().to_string(),
        target_lang: project.target_lang.as_str().to_string(),
        segments,
        glossary_terms,
        character_cards,
    };
    let content_sha256 = payload_sha256(&payload)?;
    let bundle = SyncBundle {
        format: SYNC_BUNDLE_FORMAT.to_string(),
        content_sha256: content_sha256.clone(),
        payload,
    };
    let serialized = format!("{}\n", serde_json::to_string_pretty(&bundle)?);

    let existing = std::fs::read_to_string(output_path).ok();
    let changed = existing.as_deref() != Some(serialized.as_str());
    if changed && !dry_run {
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(output_path, &serialized)?;
    }

    // Record baseline on exported translated segments so a future round-trip
    // sync back onto this machine knows what was shared.
    if !dry_run {
        for seg in &raw_segments {
            if seg.target_present {
                let baseline = SyncBaseline::from_segment(seg);
                if read_baseline(seg).as_ref() != Some(&baseline) {
                    write_segment_baseline(db, seg, &baseline)?;
                }
            }
        }
    }

    Ok(SyncExportReport {
        project_id,
        output_path: output_path.display().to_string(),
        content_sha256,
        segments_exported: bundle.payload.segments.len(),
        glossary_terms_exported: bundle.payload.glossary_terms.len(),
        cards_exported: bundle.payload.character_cards.len(),
        changed: changed && !dry_run,
    })
}

fn read_and_verify_bundle(bundle_path: &Path) -> Result<SyncBundle> {
    if !bundle_path.is_file() {
        return Err(SyncError::FileMissing(bundle_path.display().to_string()));
    }
    let raw = std::fs::read_to_string(bundle_path)?;
    let bundle: SyncBundle = serde_json::from_str(&raw)?;
    if bundle.format != SYNC_BUNDLE_FORMAT {
        return Err(SyncError::InvalidBundle(format!(
            "unsupported sync bundle format {:?} (expected {SYNC_BUNDLE_FORMAT:?})",
            bundle.format
        )));
    }
    let computed = payload_sha256(&bundle.payload)?;
    if computed != bundle.content_sha256 {
        return Err(SyncError::InvalidBundle(format!(
            "content_sha256 mismatch (expected {}, computed {computed})",
            bundle.content_sha256
        )));
    }
    Ok(bundle)
}

/// Inspect a sync bundle against `project_id` without writing anything.
pub fn inspect_sync_bundle(
    db: &Database,
    project_id: Uuid,
    bundle_path: &Path,
) -> Result<SyncImportReport> {
    import_sync_bundle(db, project_id, bundle_path, ConflictPolicy::FlagReview, true)
}

/// Import a deterministic sync bundle into `project_id` with language-pair
/// validation, 3-way baseline ancestry, incoming note merge, and explicit
/// conflict detection/resolution.
pub fn import_sync_bundle(
    db: &Database,
    project_id: Uuid,
    bundle_path: &Path,
    policy: ConflictPolicy,
    dry_run: bool,
) -> Result<SyncImportReport> {
    let project_repo = ProjectRepository::new(db);
    let project = project_repo
        .get_project(&project_id)?
        .ok_or(SyncError::ProjectNotFound(project_id))?;
    let bundle = read_and_verify_bundle(bundle_path)?;

    // Verify language pair matches before touching anything.
    if !bundle
        .payload
        .source_lang
        .eq_ignore_ascii_case(project.source_lang.as_str())
        || !bundle
            .payload
            .target_lang
            .eq_ignore_ascii_case(project.target_lang.as_str())
    {
        return Err(SyncError::LanguageMismatch {
            bundle_src: bundle.payload.source_lang,
            bundle_tgt: bundle.payload.target_lang,
            project_src: project.source_lang.as_str().to_string(),
            project_tgt: project.target_lang.as_str().to_string(),
        });
    }

    let files = project_repo.list_files(&project_id)?;
    let seg_repo = SegmentRepository::new(db);
    let local_segments = seg_repo.list_segments_by_project(&project_id)?;
    let (seg_keys, ambiguous_files) =
        build_file_segment_keys(&project.path, &files, &local_segments);

    let mut local_by_key: BTreeMap<(String, String, String), Option<Segment>> = BTreeMap::new();
    for seg in local_segments {
        let (fkey, skey) = seg_keys
            .get(&seg.id)
            .cloned()
            .unwrap_or_else(|| (seg.file_id.to_string(), format!("idx:{}", seg.index)));
        if ambiguous_files.contains(&fkey) {
            // Mark ambiguous file keys explicitly so we never guess between two files.
            local_by_key.insert((fkey, skey, seg.source.clone()), None);
            continue;
        }
        let lookup = (fkey, skey, seg.source.clone());
        match local_by_key.get(&lookup) {
            None => {
                local_by_key.insert(lookup, Some(seg));
            }
            Some(_) => {
                // Duplicate key -> mark ambiguous rather than silently overwriting the first entry.
                local_by_key.insert(lookup, None);
            }
        }
    }

    let mut segments_updated = 0usize;
    let mut segments_unchanged = 0usize;
    let mut segments_unmatched = 0usize;
    let mut ambiguous_keys = 0usize;
    let mut notes_added = 0usize;
    let mut conflicts = Vec::new();
    let mut any_mutation = false;

    for incoming in &bundle.payload.segments {
        let lookup = (
            incoming.file_key.clone(),
            incoming.segment_key.clone(),
            incoming.source.clone(),
        );
        let Some(slot) = local_by_key.get(&lookup) else {
            segments_unmatched += 1;
            continue;
        };
        let Some(local) = slot else {
            ambiguous_keys += 1;
            continue;
        };

        // Merge incoming segment notes (deduped by content) regardless of whether
        // the target changed, so teammate review comments are never dropped.
        let new_notes: Vec<&String> = incoming
            .notes
            .iter()
            .filter(|text| {
                !text.trim().is_empty()
                    && !local.notes.iter().any(|n| n.content.trim() == text.trim())
            })
            .collect();
        if !new_notes.is_empty() {
            any_mutation = true;
            notes_added += new_notes.len();
            if !dry_run {
                for text in &new_notes {
                    let note = SegmentNote {
                        id: Uuid::new_v4(),
                        content: (*text).clone(),
                        author: Some("housecat-sync".into()),
                        created_at: Utc::now(),
                        note_type: NoteType::Comment,
                    };
                    seg_repo.add_segment_note(&local.id, &note)?;
                }
            }
        }

        let local_state = SyncBaseline::from_segment(local);
        let incoming_state = SyncBaseline::from_incoming(incoming);

        // Identical state -> unchanged (ensure baseline is recorded for future 3-way diffs).
        if local_state == incoming_state {
            if !dry_run && local.target_present && read_baseline(local).as_ref() != Some(&local_state)
            {
                write_segment_baseline(db, local, &local_state)?;
            }
            segments_unchanged += 1;
            continue;
        }

        // 3-way ancestry decision using stored `housecat:sync_baseline`.
        let baseline = read_baseline(local);
        enum Decision {
            KeepUnchanged,
            FastForward,
            Conflict,
        }

        let decision = match baseline {
            Some(base) => {
                let local_changed = local_state != base;
                let incoming_changed = incoming_state != base;
                match (local_changed, incoming_changed) {
                    (_, false) => {
                        // Incoming bundle is stale (still equals last shared baseline) -> keep local!
                        Decision::KeepUnchanged
                    }
                    (false, true) => {
                        // Only teammate edited since last shared baseline -> clean fast-forward!
                        Decision::FastForward
                    }
                    (true, true) => {
                        // Both sides changed differently from baseline -> true conflict!
                        Decision::Conflict
                    }
                }
            }
            None => {
                if !incoming.target_present {
                    // Incoming has no translation -> never blank out local work.
                    Decision::KeepUnchanged
                } else if !local.target_present {
                    // Local has no translation yet -> clean fast-forward.
                    Decision::FastForward
                } else {
                    // Both local and incoming have present targets (or differing statuses/locks)
                    // with no prior shared baseline -> conflict.
                    Decision::Conflict
                }
            }
        };

        match decision {
            Decision::KeepUnchanged => {
                segments_unchanged += 1;
            }
            Decision::FastForward => {
                any_mutation = true;
                segments_updated += 1;
                if !dry_run {
                    apply_segment_sync(db, local, incoming)?;
                }
            }
            Decision::Conflict => {
                let resolution = match policy {
                    ConflictPolicy::KeepLocal => "kept_local",
                    ConflictPolicy::TakeIncoming => "took_incoming",
                    ConflictPolicy::FlagReview => "flagged_for_review",
                };
                conflicts.push(SyncConflict {
                    file_key: incoming.file_key.clone(),
                    segment_key: incoming.segment_key.clone(),
                    segment_id: local.id,
                    source: local.source.clone(),
                    local_target: local.target.clone(),
                    incoming_target: incoming.target.clone(),
                    resolution: resolution.to_string(),
                });

                match policy {
                    ConflictPolicy::KeepLocal => {
                        segments_unchanged += 1;
                    }
                    ConflictPolicy::TakeIncoming => {
                        any_mutation = true;
                        segments_updated += 1;
                        if !dry_run {
                            apply_segment_sync(db, local, incoming)?;
                        }
                    }
                    ConflictPolicy::FlagReview => {
                        let conflict_note = format!(
                            "Sync conflict ({}): incoming target was {:?}",
                            &bundle.content_sha256[..12],
                            incoming.target
                        );
                        let already_flagged = local.status == SegmentStatus::Rejected
                            && local.notes.iter().any(|n| n.content == conflict_note);
                        if already_flagged {
                            segments_unchanged += 1;
                        } else {
                            any_mutation = true;
                            segments_updated += 1;
                            if !dry_run {
                                seg_repo.update_segment_status(&local.id, SegmentStatus::Rejected)?;
                                let note = SegmentNote {
                                    id: Uuid::new_v4(),
                                    content: conflict_note,
                                    author: Some("housecat-sync".into()),
                                    created_at: Utc::now(),
                                    note_type: NoteType::Warning,
                                };
                                seg_repo.add_segment_note(&local.id, &note)?;
                                bump_edit_revision(db, local.id)?;
                            }
                        }
                    }
                }
            }
        }
    }

    // Merge incoming glossary terms (add missing only; never delete local terms).
    let glossary_repo = GlossaryRepository::new(db);
    let mut target_glossary_id = project_resources::list_glossary_links(db, &project_id)
        .map_err(|e| SyncError::Service(e.to_string()))?
        .first()
        .map(|l| l.glossary_id);
    let mut existing_terms = match target_glossary_id {
        Some(gid) => glossary_repo.list_entries(&gid)?,
        None => Vec::new(),
    };
    let mut glossary_terms_added = 0usize;
    for term in &bundle.payload.glossary_terms {
        let exists = existing_terms.iter().any(|e| {
            e.source_term == term.source_term
                && e.target_term == term.target_term
                && e.status == term.status
        });
        if exists {
            continue;
        }
        any_mutation = true;
        glossary_terms_added += 1;
        if !dry_run {
            let gid = match target_glossary_id {
                Some(gid) => gid,
                None => {
                    let g = Glossary::new(
                        format!("Sync: {}", project.name),
                        project.source_lang.clone(),
                        project.target_lang.clone(),
                    );
                    glossary_repo.create_glossary(&g)?;
                    project_resources::link_glossary(db, &project_id, &g.id, None)
                        .map_err(|e| SyncError::Service(e.to_string()))?;
                    target_glossary_id = Some(g.id);
                    g.id
                }
            };
            let mut entry =
                GlossaryEntry::new(gid, term.source_term.clone(), term.target_term.clone());
            entry.status = term.status;
            entry.notes = term.notes.clone();
            glossary_repo.add_entry(&entry)?;
            existing_terms.push(entry);
        }
    }

    // Merge incoming character cards (add missing by name; never clobber existing).
    let mut existing_cards = cards::list_cards(db, &project_id)
        .map_err(|e| SyncError::Service(e.to_string()))?;
    let mut cards_added = 0usize;
    for incoming_card in &bundle.payload.character_cards {
        if existing_cards
            .iter()
            .any(|c| c.data.name.eq_ignore_ascii_case(&incoming_card.name))
        {
            continue;
        }
        any_mutation = true;
        cards_added += 1;
        if !dry_run {
            let mut card = CharacterCard::new(project_id, incoming_card.name.clone());
            card.data.description = incoming_card.description.clone();
            card.data.personality = incoming_card.personality.clone();
            card.data.scenario = incoming_card.scenario.clone();
            card.data.mes_example = incoming_card.mes_example.clone();
            card.data.creator_notes = incoming_card.creator_notes.clone();
            CharacterCardRepository::new(db).create_card(&card)?;
            existing_cards.push(card);
        }
    }

    Ok(SyncImportReport {
        project_id,
        bundle_path: bundle_path.display().to_string(),
        content_sha256: bundle.content_sha256,
        policy: policy.as_str().to_string(),
        segments_updated,
        segments_unchanged,
        segments_unmatched,
        ambiguous_keys,
        notes_added,
        conflict_count: conflicts.len(),
        conflicts,
        glossary_terms_added,
        cards_added,
        changed: any_mutation && !dry_run,
    })
}

fn write_segment_baseline(db: &Database, seg: &Segment, baseline: &SyncBaseline) -> Result<()> {
    let mut metadata = seg.metadata.clone();
    metadata
        .properties
        .insert(META_SYNC_BASELINE_KEY.to_string(), serde_json::to_string(baseline)?);
    let metadata_json = serde_json::to_string(&metadata)?;
    let conn = db.get()?;
    conn.execute(
        "UPDATE segments SET metadata = ?2 WHERE id = ?1",
        rusqlite::params![seg.id.to_string(), metadata_json],
    )
    .map_err(DbError::from)?;
    Ok(())
}

fn bump_edit_revision(db: &Database, seg_id: Uuid) -> Result<()> {
    let conn = db.get()?;
    conn.execute(
        "UPDATE segments SET edit_revision = edit_revision + 1 WHERE id = ?1",
        [seg_id.to_string()],
    )
    .map_err(DbError::from)?;
    Ok(())
}

fn apply_segment_sync(db: &Database, local: &Segment, incoming: &SyncSegmentEntry) -> Result<()> {
    let status_str = serde_json::to_value(incoming.status)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "translated".to_string());
    let modified_at = DateTime::parse_from_rfc3339(&incoming.modified_at)
        .map(|dt| dt.with_timezone(&Utc).to_rfc3339())
        .unwrap_or_else(|_| Utc::now().to_rfc3339());
    let baseline = SyncBaseline::from_incoming(incoming);
    let mut metadata = local.metadata.clone();
    metadata
        .properties
        .insert(META_SYNC_BASELINE_KEY.to_string(), serde_json::to_string(&baseline)?);
    let metadata_json = serde_json::to_string(&metadata)?;

    let conn = db.get()?;
    conn.execute(
        "UPDATE segments
         SET target = ?2,
             target_present = ?3,
             status = ?4,
             locked = ?5,
             metadata = ?6,
             modified_at = ?7,
             modified_by = 'housecat-sync',
             edit_revision = edit_revision + 1
         WHERE id = ?1",
        rusqlite::params![
            local.id.to_string(),
            incoming.target,
            if incoming.target_present { 1i64 } else { 0i64 },
            status_str,
            if incoming.locked { 1i64 } else { 0i64 },
            metadata_json,
            modified_at,
        ],
    )
    .map_err(DbError::from)?;
    Ok(())
}
