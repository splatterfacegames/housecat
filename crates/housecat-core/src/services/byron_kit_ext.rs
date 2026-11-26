//! Extended Byron kit services:
//!
//! * **X-01 Story Lines projection** ([`kit_story_lines`]): extracts a kit's
//!   threads, spans, beats, shared scenes, kit bound, withheld labels, and
//!   load-bearing / foreshadow notes for the translator UI (`ThreadMap`).
//! * **H-36 Kit upgrade / carry-over** ([`upgrade_kit`]): imports a newer
//!   Byron kit read-only, carries translations/status/notes across unchanged
//!   chunk IDs, flags chunks implicated by kit changes for review, and leaves
//!   every kit folder byte-identical.
//! * **Byron-kit QA checks (`byron#83–#86`)** ([`check_kit_qa`]): kit glossary
//!   check, alias window check, register check, and marker-coverage check on
//!   translated Byron kit segments.
//!
//! Like [`crate::services::byron_kit`], this module never writes into any kit
//! folder and contains no reveal-gating or private-lane code.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use byron_core::Position;
use byron_formats::kit::{read_kit, Kit};
use byron_formats::wire::{WireAlias, WireNode, WireThread};
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::db::{Database, GlossaryRepository, ProjectRepository, SegmentRepository};
use crate::models::{NoteType, Segment, SegmentNote, SegmentStatus, TermStatus};
use crate::services::byron_kit::{
    self, ByronKitError, ImportedKit, KitSegment, NoteTarget,
};

type Result<T> = std::result::Result<T, ByronKitError>;

// ============================================================
// X-01: Story Lines projection (for ThreadMap / Translator.png)
// ============================================================

/// One scene on the translator's Story Lines map.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryLineScene {
    pub scene_id: String,
    pub position: String,
    pub title: String,
    pub rel_path: String,
    pub file_id: Option<Uuid>,
    pub segment_count: usize,
    pub translated_count: usize,
    pub thread_ids: Vec<String>,
    /// True when two or more story threads meet in this scene.
    pub shared: bool,
}

/// One beat (marker or anchor) along a story thread.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryLineBeat {
    pub marker_id: String,
    pub chunk_id: String,
    pub segment_id: Option<Uuid>,
    pub scene_id: Option<String>,
    pub position: String,
    pub kind: String,
    pub fact_id: Option<String>,
    pub note: String,
    pub load_bearing: bool,
}

/// A foreshadowing or load-bearing note surfaced for the translator.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryLineNote {
    pub marker_id: String,
    pub chunk_id: String,
    pub segment_id: Option<Uuid>,
    pub scene_id: Option<String>,
    pub position: String,
    pub kind: String,
    pub thread_id: Option<String>,
    pub fact_id: Option<String>,
    pub note: String,
    pub load_bearing: bool,
}

/// One story thread projected from the kit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryLineThread {
    pub id: String,
    pub title: String,
    pub status: String,
    pub opened_at: Option<String>,
    pub paid_at: Option<String>,
    pub max_gap: Option<u32>,
    pub load_bearing: bool,
    pub entities: Vec<String>,
    pub notes: String,
    /// Earliest story position where this thread appears (opened_at or first beat).
    pub span_start: Option<String>,
    /// Latest story position where this thread appears within the kit bound.
    pub span_end: Option<String>,
    pub beats: Vec<StoryLineBeat>,
    pub foreshadow_notes: Vec<StoryLineNote>,
}

/// A scene where two or more threads intersect.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharedSceneInfo {
    pub scene_id: String,
    pub position: String,
    pub title: String,
    pub thread_ids: Vec<String>,
}

/// An entity whose true canonical name was withheld at kit export time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WithheldLabel {
    pub entity_id: String,
    pub display_label: String,
    pub kind: Option<String>,
}

/// Complete X-01 Story Lines projection for one imported Byron kit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitStoryLines {
    pub kit_id: Uuid,
    pub label: String,
    pub scope: Value,
    /// Display string of the kit's export bound (derived purely from `scope` JSON).
    pub bound_label: String,
    /// True when the original kit folder was readable on disk and matched its recorded hash.
    pub kit_folder_available: bool,
    pub scenes: Vec<StoryLineScene>,
    pub threads: Vec<StoryLineThread>,
    pub shared_scenes: Vec<SharedSceneInfo>,
    pub withheld_labels: Vec<WithheldLabel>,
    pub load_bearing_notes: Vec<StoryLineNote>,
}

/// Format the kit's serialized scope JSON as a display label without interpreting
/// Byron's reveal semantics.
fn format_bound_label(scope: &Value) -> String {
    if let Some(obj) = scope.as_object() {
        for (variant, inner) in obj {
            if let Some(pos) = inner.get("upto") {
                if let Some(s) = pos.as_str() {
                    return format!("{variant} @ {s}");
                }
                if let (Some(b), Some(c), Some(sc)) = (
                    pos.get("book").and_then(Value::as_u64),
                    pos.get("chapter").and_then(Value::as_u64),
                    pos.get("scene").and_then(Value::as_u64),
                ) {
                    if let Some(p) = pos.get("para").and_then(Value::as_u64) {
                        return format!("{variant} @ {b}.{c}.{sc}.{p}");
                    }
                    return format!("{variant} @ {b}.{c}.{sc}");
                }
            }
        }
        if let Some(kind) = obj.get("kind").and_then(Value::as_str) {
            if let Some(pos) = obj.get("position").and_then(Value::as_str) {
                return format!("{kind} @ {pos}");
            }
            return kind.to_string();
        }
    }
    scope.to_string()
}

fn read_jsonl_file<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Vec<T>> {
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(path).map_err(|source| ByronKitError::Io {
        action: "reading",
        path: path.display().to_string(),
        source,
    })?;
    let mut rows = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let item: T = serde_json::from_str(trimmed).map_err(|error| {
            ByronKitError::Kit(format!("{} line {}: {error}", path.display(), idx + 1))
        })?;
        rows.push(item);
    }
    Ok(rows)
}

fn open_verified_kit_folder(imported: &ImportedKit) -> Result<Option<(PathBuf, Kit)>> {
    let kit_path = PathBuf::from(&imported.kit_path);
    if !kit_path.is_dir() {
        return Ok(None);
    }
    let before = byron_kit::tree_sha256(&kit_path)?;
    if before != imported.tree_sha256 {
        return Err(ByronKitError::ImportedKitChanged {
            path: imported.kit_path.clone(),
            stored: imported.tree_sha256.clone(),
            current: before,
        });
    }
    let kit = read_kit(&kit_path).map_err(|e| ByronKitError::Kit(format!("{e:#}")))?;
    Ok(Some((kit_path, kit)))
}

fn verify_kit_hash_unchanged(path: &Path, expected: &str) -> Result<()> {
    let after = byron_kit::tree_sha256(path)?;
    if after != expected {
        return Err(ByronKitError::KitMutated {
            path: path.display().to_string(),
            before: expected.to_string(),
            after,
        });
    }
    Ok(())
}

fn enum_label<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "unknown".to_string())
}

/// Project an imported Byron kit into Story Lines data for Wave 2 `ThreadMap` rendering.
pub fn kit_story_lines(db: &Database, kit_id: Uuid) -> Result<KitStoryLines> {
    let imported = byron_kit::get_kit(db, kit_id)?;
    let kit_segments = byron_kit::list_kit_segments(db, kit_id)?;
    let kit_records = byron_kit::list_kit_records(db, kit_id)?;
    let project_files = ProjectRepository::new(db).list_files(&imported.project_id)?;

    // Map chunk_id -> KitSegment and scene_id -> file_id.
    let seg_by_chunk: HashMap<&str, &KitSegment> = kit_segments
        .iter()
        .map(|s| (s.chunk_id.as_str(), s))
        .collect();
    let mut file_by_scene: HashMap<String, Uuid> = HashMap::new();
    for file in &project_files {
        if file.metadata.get("byron_kit_id").map(String::as_str) == Some(&kit_id.to_string()) {
            if let Some(scene_id) = file.metadata.get("byron_scene_id") {
                file_by_scene.insert(scene_id.clone(), file.id);
            }
        }
    }

    // Count segments and translated segments per scene from DB.
    let mut seg_counts: HashMap<String, (usize, usize)> = HashMap::new();
    let mut fallback_scene_positions: BTreeMap<String, String> = BTreeMap::new();
    for seg in &kit_segments {
        let entry = seg_counts.entry(seg.scene_id.clone()).or_insert((0, 0));
        entry.0 += 1;
        if byron_kit::is_delivered(seg.status) {
            entry.1 += 1;
        }
        fallback_scene_positions
            .entry(seg.scene_id.clone())
            .or_insert_with(|| {
                // Strip paragraph number from b.c.s.p to get scene position b.c.s.
                let parts: Vec<&str> = seg.position.split('.').collect();
                if parts.len() >= 3 {
                    format!("{}.{}.{}", parts[0], parts[1], parts[2])
                } else {
                    seg.position.clone()
                }
            });
    }

    // Collect withheld labels from stored entity records + byron.json generic_names.
    let mut withheld_map: BTreeMap<String, WithheldLabel> = BTreeMap::new();
    let mut entity_kinds: HashMap<String, String> = HashMap::new();
    for rec in &kit_records {
        if rec.kind == "entity" {
            let kind = rec.row.get("kind").and_then(Value::as_str).map(str::to_string);
            if let Some(ref k) = kind {
                entity_kinds.insert(rec.id.clone(), k.clone());
            }
            if let Some(canonical) = rec.row.get("canonical").and_then(Value::as_str) {
                if canonical.starts_with("[unrevealed") {
                    withheld_map.insert(
                        rec.id.clone(),
                        WithheldLabel {
                            entity_id: rec.id.clone(),
                            display_label: canonical.to_string(),
                            kind,
                        },
                    );
                }
            }
        }
    }

    let verified = open_verified_kit_folder(&imported)?;
    let kit_folder_available = verified.is_some();

    let mut wire_threads: Vec<WireThread> = Vec::new();
    let mut wire_nodes: Vec<WireNode> = Vec::new();
    let mut scenes_raw: Vec<(String, String, String, String)> = Vec::new(); // (scene_id, pos, title, rel_path)
    let mut markers = Vec::new();

    if let Some((ref kit_path, ref kit)) = verified {
        wire_threads = read_jsonl_file(&kit_path.join("threads.jsonl"))?;
        wire_nodes = read_jsonl_file(&kit_path.join("plans").join("tree.jsonl"))?;
        markers = kit.markers.clone();

        if let Some(generic) = kit
            .manifest
            .extensions
            .get("generic_names")
            .and_then(Value::as_object)
        {
            for (eid, label_val) in generic {
                if let Some(label) = label_val.as_str() {
                    withheld_map.insert(
                        eid.clone(),
                        WithheldLabel {
                            entity_id: eid.clone(),
                            display_label: label.to_string(),
                            kind: entity_kinds.get(eid).cloned(),
                        },
                    );
                }
            }
        }

        for scene in &kit.scenes {
            scenes_raw.push((
                scene.meta.scene_id.clone(),
                scene.position.to_string(),
                scene.meta.title.clone(),
                scene.rel_path.clone(),
            ));
        }

        verify_kit_hash_unchanged(kit_path, &imported.tree_sha256)?;
    } else {
        // DB-only fallback when kit folder is not on this machine.
        for (scene_id, pos) in &fallback_scene_positions {
            let rel_path = project_files
                .iter()
                .find(|f| f.metadata.get("byron_scene_id").map(String::as_str) == Some(scene_id))
                .and_then(|f| f.metadata.get("byron_rel_path").cloned())
                .unwrap_or_default();
            scenes_raw.push((scene_id.clone(), pos.clone(), scene_id.clone(), rel_path));
        }
        scenes_raw.sort_by(|a, b| {
            let pa = Position::parse(&a.1).ok();
            let pb = Position::parse(&b.1).ok();
            pa.cmp(&pb).then_with(|| a.0.cmp(&b.0))
        });
    }

    // Track which threads touch which scenes (via markers AND plan nodes).
    let mut scene_threads: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for node in &wire_nodes {
        if node.threads.is_empty() {
            continue;
        }
        let Ok(from) = Position::parse(&node.span_from) else {
            continue;
        };
        let until = node
            .span_until
            .as_deref()
            .and_then(|s| Position::parse(s).ok());
        for (scene_id, pos_str, _, _) in &scenes_raw {
            if let Ok(spos) = Position::parse(pos_str) {
                let in_span = spos >= from && until.is_none_or(|u| spos <= u);
                if in_span {
                    let set = scene_threads.entry(scene_id.clone()).or_default();
                    for tid in &node.threads {
                        set.insert(tid.clone());
                    }
                }
            }
        }
    }

    let load_bearing_thread_ids: BTreeSet<&str> = wire_threads
        .iter()
        .filter(|t| t.load_bearing)
        .map(|t| t.id.as_str())
        .collect();

    let mut beats_by_thread: HashMap<String, Vec<StoryLineBeat>> = HashMap::new();
    let mut notes_by_thread: HashMap<String, Vec<StoryLineNote>> = HashMap::new();
    let mut load_bearing_notes: Vec<StoryLineNote> = Vec::new();

    for marker in &markers {
        let kind_str = enum_label(&marker.kind);
        let seg = seg_by_chunk.get(marker.chunk.as_str()).copied();
        let segment_id = seg.map(|s| s.segment_id);
        let scene_id = seg.map(|s| s.scene_id.clone());
        let thread_is_lb = marker
            .thread
            .as_deref()
            .is_some_and(|tid| load_bearing_thread_ids.contains(tid));
        let kind_is_lb = matches!(
            kind_str.to_ascii_lowercase().as_str(),
            "foreshadow" | "foreshadowing" | "payoff" | "reveal" | "setup" | "load_bearing"
        );
        let is_lb = thread_is_lb || kind_is_lb;

        if let (Some(ref tid), Some(ref sid)) = (&marker.thread, &scene_id) {
            scene_threads
                .entry(sid.clone())
                .or_default()
                .insert(tid.clone());
        }

        if let Some(ref tid) = marker.thread {
            beats_by_thread
                .entry(tid.clone())
                .or_default()
                .push(StoryLineBeat {
                    marker_id: marker.id.clone(),
                    chunk_id: marker.chunk.clone(),
                    segment_id,
                    scene_id: scene_id.clone(),
                    position: marker.position.clone(),
                    kind: kind_str.clone(),
                    fact_id: marker.fact.clone(),
                    note: marker.note.clone(),
                    load_bearing: is_lb,
                });
        }

        if is_lb || !marker.note.trim().is_empty() {
            let note = StoryLineNote {
                marker_id: marker.id.clone(),
                chunk_id: marker.chunk.clone(),
                segment_id,
                scene_id,
                position: marker.position.clone(),
                kind: kind_str,
                thread_id: marker.thread.clone(),
                fact_id: marker.fact.clone(),
                note: marker.note.clone(),
                load_bearing: is_lb,
            };
            if let Some(ref tid) = marker.thread {
                notes_by_thread.entry(tid.clone()).or_default().push(note.clone());
            }
            if is_lb {
                load_bearing_notes.push(note);
            }
        }
    }

    // Build threads with sorted beats and computed spans.
    let mut threads: Vec<StoryLineThread> = wire_threads
        .into_iter()
        .map(|t| {
            let mut beats = beats_by_thread.remove(&t.id).unwrap_or_default();
            beats.sort_by(|a, b| {
                let pa = Position::parse(&a.position).ok();
                let pb = Position::parse(&b.position).ok();
                pa.cmp(&pb).then_with(|| a.marker_id.cmp(&b.marker_id))
            });
            let mut positions: Vec<(Position, String)> = Vec::new();
            if let Some(ref opened) = t.opened_at {
                if let Ok(p) = Position::parse(opened) {
                    positions.push((p, opened.clone()));
                }
            }
            if let Some(ref paid) = t.paid_at {
                if let Ok(p) = Position::parse(paid) {
                    positions.push((p, paid.clone()));
                }
            }
            for beat in &beats {
                if let Ok(p) = Position::parse(&beat.position) {
                    positions.push((p, beat.position.clone()));
                }
            }
            positions.sort_by_key(|(p, _)| *p);
            let span_start = positions.first().map(|(_, s)| s.clone());
            let span_end = positions.last().map(|(_, s)| s.clone());
            let foreshadow_notes = notes_by_thread.remove(&t.id).unwrap_or_default();

            StoryLineThread {
                id: t.id,
                title: t.title,
                status: enum_label(&t.status),
                opened_at: t.opened_at,
                paid_at: t.paid_at,
                max_gap: t.max_gap,
                load_bearing: t.load_bearing,
                entities: t.entities,
                notes: t.notes,
                span_start,
                span_end,
                beats,
                foreshadow_notes,
            }
        })
        .collect();
    threads.sort_by(|a, b| a.id.cmp(&b.id));

    // Build scenes and shared_scenes.
    let mut scenes = Vec::with_capacity(scenes_raw.len());
    let mut shared_scenes = Vec::new();
    for (scene_id, position, title, rel_path) in scenes_raw {
        let (segment_count, translated_count) = seg_counts.get(&scene_id).copied().unwrap_or((0, 0));
        let thread_ids: Vec<String> = scene_threads
            .get(&scene_id)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default();
        let shared = thread_ids.len() >= 2;
        if shared {
            shared_scenes.push(SharedSceneInfo {
                scene_id: scene_id.clone(),
                position: position.clone(),
                title: title.clone(),
                thread_ids: thread_ids.clone(),
            });
        }
        scenes.push(StoryLineScene {
            file_id: file_by_scene.get(&scene_id).copied(),
            scene_id,
            position,
            title,
            rel_path,
            segment_count,
            translated_count,
            thread_ids,
            shared,
        });
    }

    load_bearing_notes.sort_by(|a, b| {
        let pa = Position::parse(&a.position).ok();
        let pb = Position::parse(&b.position).ok();
        pa.cmp(&pb).then_with(|| a.marker_id.cmp(&b.marker_id))
    });

    Ok(KitStoryLines {
        kit_id,
        label: imported.label,
        bound_label: format_bound_label(&imported.scope),
        scope: imported.scope,
        kit_folder_available,
        scenes,
        threads,
        shared_scenes,
        withheld_labels: withheld_map.into_values().collect(),
        load_bearing_notes,
    })
}

// ============================================================
// H-36: Carry translations across to a newer kit by chunk ID
// ============================================================

/// Report returned by [`upgrade_kit`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitUpgradeReport {
    pub old_kit_id: Uuid,
    pub new_kit_id: Option<Uuid>,
    pub old_kit_path: String,
    pub new_kit_path: String,
    pub new_tree_sha256: String,
    /// Unchanged chunks whose translations/status/notes carried across cleanly.
    pub carried_segments: usize,
    /// Carried translations whose chunk was implicated by kit changes (e.g.
    /// fact/alias/phase change) and flagged as `rejected` for translator review.
    pub flagged_for_review: usize,
    /// Chunks present only in the newer kit.
    pub new_segments: usize,
    /// Chunks present only in the older kit (rewritten or withdrawn).
    pub orphaned_segments: usize,
    /// Subset of `orphaned_segments` that carried translated work.
    pub orphaned_delivered: usize,
    /// Translator notes carried across to the newer kit where their target still exists.
    pub carried_notes: usize,
    /// Affected chunk ids mapped to Byron's diff reasons.
    pub affected_reasons: BTreeMap<String, Vec<String>>,
    pub changed: bool,
}

/// Import a newer Byron kit read-only and carry translations, statuses, locks,
/// speaker/phase attributions, and notes across by exact Byron chunk ID.
///
/// * Both kit folders are strictly read-only (tree SHA-256 verified before & after).
/// * Chunks implicated by `diff_kit` (e.g. changed fact, alias, entity, or voice phase)
///   keep their translation text but are flagged as `SegmentStatus::Rejected` with a
///   review note naming Byron's diff reasons so the translator inspects them.
/// * If the newer kit's hash is already imported into the project, succeeds idempotently
///   with `changed: false`.
pub fn upgrade_kit(
    db: &Database,
    old_kit_id: Uuid,
    new_kit_path: &Path,
    dry_run: bool,
) -> Result<KitUpgradeReport> {
    let old_kit = byron_kit::get_kit(db, old_kit_id)?;
    let new_before = byron_kit::tree_sha256(new_kit_path)?;

    // Check if this exact newer kit is already imported into the project (idempotency).
    let existing_kits = byron_kit::list_kits(db, old_kit.project_id)?;
    if let Some(already) = existing_kits.iter().find(|k| k.tree_sha256 == new_before) {
        return Ok(KitUpgradeReport {
            old_kit_id,
            new_kit_id: Some(already.kit_id),
            old_kit_path: old_kit.kit_path,
            new_kit_path: new_kit_path.display().to_string(),
            new_tree_sha256: new_before,
            carried_segments: 0,
            flagged_for_review: 0,
            new_segments: 0,
            orphaned_segments: 0,
            orphaned_delivered: 0,
            carried_notes: 0,
            affected_reasons: BTreeMap::new(),
            changed: false,
        });
    }

    // Read the new kit read-only to validate it before writing anything.
    let new_kit = read_kit(new_kit_path).map_err(|e| ByronKitError::Kit(format!("{e:#}")))?;

    // Compute diff reasons if the old kit folder is available on disk.
    let mut affected_reasons: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let old_path = PathBuf::from(&old_kit.kit_path);
    let old_before = if old_path.is_dir() {
        let hash = byron_kit::tree_sha256(&old_path)?;
        if hash == old_kit.tree_sha256 {
            let diff = byron_kit::diff_kit(db, old_kit_id, new_kit_path)?;
            for seg in diff.affected {
                if seg.in_new_kit && !seg.reasons.is_empty() {
                    affected_reasons.insert(seg.chunk_id, seg.reasons);
                }
            }
            Some(hash)
        } else {
            return Err(ByronKitError::ImportedKitChanged {
                path: old_kit.kit_path.clone(),
                stored: old_kit.tree_sha256.clone(),
                current: hash,
            });
        }
    } else {
        None
    };

    // Load old kit's segments (full DB rows) keyed by chunk_id.
    let seg_repo = SegmentRepository::new(db);
    let old_kit_segments = byron_kit::list_kit_segments(db, old_kit_id)?;
    let mut old_by_chunk: HashMap<String, Segment> = HashMap::new();
    for ks in &old_kit_segments {
        if let Some(full) = seg_repo.get_segment(&ks.segment_id)? {
            old_by_chunk.insert(ks.chunk_id.clone(), full);
        }
    }

    let new_chunk_ids: BTreeSet<String> = new_kit.chunks().map(|c| c.id.clone()).collect();
    let new_fact_ids: BTreeSet<String> = new_kit.facts.iter().map(|f| f.id.clone()).collect();

    let old_notes: Vec<_> = byron_kit::list_notes(db, old_kit.project_id)?
        .into_iter()
        .filter(|n| n.kit_id == old_kit_id)
        .collect();

    let mut carried_segments = 0usize;
    let mut flagged_for_review = 0usize;
    let mut new_segments = 0usize;

    for chunk_id in &new_chunk_ids {
        if let Some(old_seg) = old_by_chunk.get(chunk_id) {
            let has_work = old_seg.target_present
                || !old_seg.target.is_empty()
                || !old_seg.notes.is_empty()
                || old_seg.locked
                || old_seg.status != SegmentStatus::Draft;
            if has_work {
                if affected_reasons.contains_key(chunk_id) {
                    flagged_for_review += 1;
                } else {
                    carried_segments += 1;
                }
            }
        } else {
            new_segments += 1;
        }
    }

    let mut orphaned_segments = 0usize;
    let mut orphaned_delivered = 0usize;
    for (chunk_id, old_seg) in &old_by_chunk {
        if !new_chunk_ids.contains(chunk_id) {
            orphaned_segments += 1;
            if byron_kit::is_delivered(old_seg.status)
                || (old_seg.target_present && !old_seg.target.trim().is_empty())
            {
                orphaned_delivered += 1;
            }
        }
    }

    let eligible_notes: Vec<_> = old_notes
        .iter()
        .filter(|n| match n.target_kind.as_str() {
            "chunk" => new_chunk_ids.contains(&n.target_id),
            "fact" => new_fact_ids.contains(&n.target_id),
            _ => false,
        })
        .collect();

    if dry_run {
        verify_kit_hash_unchanged(new_kit_path, &new_before)?;
        if let Some(ref hash) = old_before {
            verify_kit_hash_unchanged(&old_path, hash)?;
        }
        return Ok(KitUpgradeReport {
            old_kit_id,
            new_kit_id: None,
            old_kit_path: old_kit.kit_path,
            new_kit_path: new_kit_path.display().to_string(),
            new_tree_sha256: new_before,
            carried_segments,
            flagged_for_review,
            new_segments,
            orphaned_segments,
            orphaned_delivered,
            carried_notes: eligible_notes.len(),
            affected_reasons,
            changed: false,
        });
    }

    // Real run: import the newer kit read-only, then carry work across by chunk ID.
    let import_report = byron_kit::import_kit(db, old_kit.project_id, new_kit_path)?;
    let new_kit_id = import_report.kit_id;
    let new_kit_segments = byron_kit::list_kit_segments(db, new_kit_id)?;

    {
        let mut conn = db.get()?;
        let tx = conn.transaction()?;
        let now = Utc::now().to_rfc3339();
        for new_ks in &new_kit_segments {
            let Some(old_seg) = old_by_chunk.get(&new_ks.chunk_id) else {
                continue;
            };
            let has_work = old_seg.target_present
                || !old_seg.target.is_empty()
                || !old_seg.notes.is_empty()
                || old_seg.locked
                || old_seg.status != SegmentStatus::Draft
                || old_seg.speaker_id.is_some();
            if !has_work {
                continue;
            }

            let mut notes = old_seg.notes.clone();
            let target_status = if let Some(reasons) = affected_reasons.get(&new_ks.chunk_id) {
                notes.push(SegmentNote {
                    id: Uuid::new_v4(),
                    author: Some("byron-kit-upgrade".to_string()),
                    content: format!(
                        "Flagged for review after kit upgrade ({}): {}",
                        import_report.label,
                        reasons.join("; ")
                    ),
                    created_at: Utc::now(),
                    note_type: NoteType::Warning,
                });
                SegmentStatus::Rejected
            } else {
                old_seg.status
            };

            let status_str = serde_json::to_value(target_status)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_else(|| "draft".to_string());
            let notes_json = serde_json::to_string(&notes)
                .map_err(|e| ByronKitError::Stored(format!("segment notes: {e}")))?;
            let match_json = old_seg
                .match_info
                .as_ref()
                .map(serde_json::to_string)
                .transpose()
                .map_err(|e| ByronKitError::Stored(format!("match_info: {e}")))?;

            tx.execute(
                "UPDATE segments
                 SET target = ?2,
                     target_present = ?3,
                     status = ?4,
                     locked = ?5,
                     notes = ?6,
                     match_info = ?7,
                     modified_at = ?8,
                     modified_by = COALESCE(?9, 'byron-kit-upgrade'),
                     speaker_raw = COALESCE(speaker_raw, ?10),
                     speaker_id = COALESCE(speaker_id, ?11),
                     speaker_source = COALESCE(speaker_source, ?12)
                 WHERE id = ?1",
                params![
                    new_ks.segment_id.to_string(),
                    old_seg.target,
                    if old_seg.target_present { 1i64 } else { 0i64 },
                    status_str,
                    if old_seg.locked { 1i64 } else { 0i64 },
                    notes_json,
                    match_json,
                    now,
                    old_seg.modified_by,
                    old_seg.speaker_raw,
                    old_seg.speaker_id.map(|id| id.to_string()),
                    old_seg
                        .speaker_source
                        .and_then(|s| serde_json::to_value(s).ok())
                        .and_then(|v| v.as_str().map(str::to_string)),
                ],
            )?;
        }
        tx.commit()?;
    }

    // Carry eligible translator notes across to the new kit.
    let mut carried_notes = 0usize;
    for note in eligible_notes {
        let target = match note.target_kind.as_str() {
            "chunk" => NoteTarget::Chunk(note.target_id.clone()),
            "fact" => NoteTarget::Fact(note.target_id.clone()),
            _ => continue,
        };
        if byron_kit::add_note(db, new_kit_id, &target, &note.note).is_ok() {
            carried_notes += 1;
        }
    }

    // Proof that neither kit folder was modified.
    verify_kit_hash_unchanged(new_kit_path, &new_before)?;
    if let Some(ref hash) = old_before {
        verify_kit_hash_unchanged(&old_path, hash)?;
    }

    Ok(KitUpgradeReport {
        old_kit_id,
        new_kit_id: Some(new_kit_id),
        old_kit_path: old_kit.kit_path,
        new_kit_path: new_kit_path.display().to_string(),
        new_tree_sha256: new_before,
        carried_segments,
        flagged_for_review,
        new_segments,
        orphaned_segments,
        orphaned_delivered,
        carried_notes,
        affected_reasons,
        changed: true,
    })
}

// ============================================================
// Byron-kit QA checks (byron#83–#86)
// ============================================================

/// One QA finding produced by Byron-kit domain checks (`byron#83–#86`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitQaFinding {
    /// One of `kit_glossary`, `kit_alias`, `kit_register`, `kit_marker_coverage`.
    pub check_id: String,
    /// `error` or `warning`.
    pub severity: String,
    pub segment_id: Uuid,
    pub chunk_id: String,
    pub position: String,
    pub message: String,
    pub detail: Value,
}

/// Summary report of Byron-kit QA checks (`byron#83–#86`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitQaReport {
    pub kit_id: Uuid,
    pub kit_folder_available: bool,
    pub segments_checked: usize,
    pub total_findings: usize,
    pub by_check: BTreeMap<String, usize>,
    pub findings: Vec<KitQaFinding>,
}

#[derive(Debug, Deserialize)]
struct RegisterEntity {
    entity: String,
    #[serde(default)]
    terms: Vec<RegisterTerm>,
}

#[derive(Debug, Deserialize)]
struct RegisterTerm {
    name: String,
    register: Option<String>,
}

/// Run the four Byron-kit QA checks (`byron#83–#86`) on an imported kit:
///
/// 1. `kit_glossary` (#83): kit glossary term enforcement on translated segments
///    (missing approved target term = error; untranslated pending kit term = warning).
/// 2. `kit_alias` (#84): alias visibility window check (`known_from`..`known_until`)
///    against each segment's story position (premature or expired alias in target = error).
/// 3. `kit_register` (#85): register consistency check using `register.yaml` and alias
///    `register` metadata (conflicting register alias used for the same entity = warning).
/// 4. `kit_marker_coverage` (#86): marker coverage on Byron markers (untranslated or
///    still-draft/stub load-bearing marker chunks = warning).
pub fn check_kit_qa(db: &Database, kit_id: Uuid) -> Result<KitQaReport> {
    let imported = byron_kit::get_kit(db, kit_id)?;
    let kit_segments = byron_kit::list_kit_segments(db, kit_id)?;
    let kit_records = byron_kit::list_kit_records(db, kit_id)?;
    let seg_repo = SegmentRepository::new(db);

    let mut full_segments: Vec<(KitSegment, Segment)> = Vec::with_capacity(kit_segments.len());
    for ks in kit_segments {
        if let Some(seg) = seg_repo.get_segment(&ks.segment_id)? {
            full_segments.push((ks, seg));
        }
    }

    let verified = open_verified_kit_folder(&imported)?;
    let kit_folder_available = verified.is_some();

    let mut findings: Vec<KitQaFinding> = Vec::new();

    // ------------------------------------------------------------
    // #83: Kit glossary check
    // ------------------------------------------------------------
    if let Some(glossary_id) = imported.glossary_id {
        let entries = GlossaryRepository::new(db).list_entries(&glossary_id)?;
        for (ks, seg) in &full_segments {
            if !seg.target_present || seg.target.trim().is_empty() {
                continue;
            }
            for entry in &entries {
                let mut source_forms = vec![entry.source_term.as_str()];
                for syn in &entry.source_synonyms {
                    if !syn.trim().is_empty() {
                        source_forms.push(syn.as_str());
                    }
                }
                let matched_source = source_forms
                    .iter()
                    .find(|form| !form.is_empty() && seg.source.contains(*form))
                    .copied();
                let Some(matched_source) = matched_source else {
                    continue;
                };

                match entry.status {
                    TermStatus::Approved if !entry.target_term.trim().is_empty() => {
                        let mut target_forms = vec![entry.target_term.as_str()];
                        for syn in &entry.target_synonyms {
                            if !syn.trim().is_empty() {
                                target_forms.push(syn.as_str());
                            }
                        }
                        if !target_forms.iter().any(|tf| seg.target.contains(*tf)) {
                            findings.push(KitQaFinding {
                                check_id: "kit_glossary".into(),
                                severity: "error".into(),
                                segment_id: seg.id,
                                chunk_id: ks.chunk_id.clone(),
                                position: ks.position.clone(),
                                message: format!(
                                    "Kit glossary term {:?} requires {:?}, missing from target",
                                    matched_source, entry.target_term
                                ),
                                detail: json!({
                                    "source_term": matched_source,
                                    "expected_target": entry.target_term,
                                    "entry_id": entry.id,
                                }),
                            });
                        }
                    }
                    TermStatus::Pending if entry.target_term.trim().is_empty() => {
                        findings.push(KitQaFinding {
                            check_id: "kit_glossary".into(),
                            severity: "warning".into(),
                            segment_id: seg.id,
                            chunk_id: ks.chunk_id.clone(),
                            position: ks.position.clone(),
                            message: format!(
                                "Kit glossary term {:?} appears in source but has no agreed translation yet",
                                matched_source
                            ),
                            detail: json!({
                                "source_term": matched_source,
                                "entry_id": entry.id,
                                "status": "pending",
                            }),
                        });
                    }
                    TermStatus::Forbidden
                        if !entry.target_term.trim().is_empty()
                            && seg.target.contains(entry.target_term.as_str()) =>
                    {
                        findings.push(KitQaFinding {
                            check_id: "kit_glossary".into(),
                            severity: "error".into(),
                            segment_id: seg.id,
                            chunk_id: ks.chunk_id.clone(),
                            position: ks.position.clone(),
                            message: format!(
                                "Forbidden kit glossary translation {:?} used for {:?}",
                                entry.target_term, matched_source
                            ),
                            detail: json!({
                                "source_term": matched_source,
                                "forbidden_target": entry.target_term,
                                "entry_id": entry.id,
                            }),
                        });
                    }
                    _ => {}
                }
            }
        }
    }

    // ------------------------------------------------------------
    // #84: Alias window check
    // ------------------------------------------------------------
    let aliases: Vec<WireAlias> = kit_records
        .iter()
        .filter(|r| r.kind == "alias")
        .filter_map(|r| serde_json::from_value::<WireAlias>(r.row.clone()).ok())
        .collect();

    // Parse alias windows once.
    let parsed_aliases: Vec<(&WireAlias, Position, Option<Position>)> = aliases
        .iter()
        .filter_map(|a| {
            let from = Position::parse(&a.known_from).ok()?;
            let until = a.known_until.as_deref().and_then(|u| Position::parse(u).ok());
            Some((a, from, until))
        })
        .collect();

    for (ks, seg) in &full_segments {
        if !seg.target_present || seg.target.trim().is_empty() {
            continue;
        }
        let Ok(seg_pos) = Position::parse(&ks.position) else {
            continue;
        };
        for (alias, from, until) in &parsed_aliases {
            if alias.name.trim().is_empty() {
                continue;
            }
            let premature = seg_pos < *from;
            let expired = until.is_some_and(|u| seg_pos >= u);
            if !premature && !expired {
                continue;
            }
            // If the translator introduced an alias in the target that is not yet known
            // (or already expired) at this story position, and it wasn't even in the source:
            if seg.target.contains(alias.name.as_str()) && !seg.source.contains(alias.name.as_str()) {
                let reason = if premature { "premature" } else { "expired" };
                findings.push(KitQaFinding {
                    check_id: "kit_alias".into(),
                    severity: "error".into(),
                    segment_id: seg.id,
                    chunk_id: ks.chunk_id.clone(),
                    position: ks.position.clone(),
                    message: format!(
                        "Alias {:?} for {} is {} at position {} (valid {}..{})",
                        alias.name,
                        alias.entity,
                        reason,
                        ks.position,
                        alias.known_from,
                        alias.known_until.as_deref().unwrap_or("end")
                    ),
                    detail: json!({
                        "entity": alias.entity,
                        "alias_id": alias.id,
                        "alias_name": alias.name,
                        "reason": reason,
                        "known_from": alias.known_from,
                        "known_until": alias.known_until,
                    }),
                });
            }
        }
    }

    // ------------------------------------------------------------
    // #85: Register check (register.yaml + alias.register)
    // ------------------------------------------------------------
    let mut register_by_entity: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for alias in &aliases {
        if let Some(ref reg) = alias.register {
            if !reg.trim().is_empty() && !alias.name.trim().is_empty() {
                register_by_entity
                    .entry(alias.entity.clone())
                    .or_default()
                    .push((alias.name.clone(), reg.clone()));
            }
        }
    }
    if let Some((ref kit_path, _)) = verified {
        let reg_path = kit_path.join("register.yaml");
        if reg_path.is_file() {
            if let Ok(yaml_text) = std::fs::read_to_string(&reg_path) {
                if let Ok(entities) = serde_yaml::from_str::<Vec<RegisterEntity>>(&yaml_text) {
                    for ent in entities {
                        let list = register_by_entity.entry(ent.entity).or_default();
                        for term in ent.terms {
                            if let Some(reg) = term.register {
                                let pair = (term.name, reg);
                                if !list.contains(&pair) {
                                    list.push(pair);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    for (entity, terms) in &register_by_entity {
        if terms.len() < 2 {
            continue;
        }
        for (ks, seg) in &full_segments {
            if !seg.target_present || seg.target.trim().is_empty() {
                continue;
            }
            // Find which registered source forms appear in source.
            let matched_in_source: Vec<&(String, String)> = terms
                .iter()
                .filter(|(name, _)| seg.source.contains(name.as_str()))
                .collect();
            if matched_in_source.is_empty() {
                continue;
            }
            let source_registers: BTreeSet<&str> = matched_in_source
                .iter()
                .map(|(_, reg)| reg.as_str())
                .collect();
            // Flag if the target contains a DIFFERENT register's surface form for this entity
            // that was not in the source.
            for (other_name, other_reg) in terms {
                if source_registers.contains(other_reg.as_str()) {
                    continue;
                }
                if !seg.source.contains(other_name.as_str())
                    && seg.target.contains(other_name.as_str())
                {
                    findings.push(KitQaFinding {
                        check_id: "kit_register".into(),
                        severity: "warning".into(),
                        segment_id: seg.id,
                        chunk_id: ks.chunk_id.clone(),
                        position: ks.position.clone(),
                        message: format!(
                            "Register mismatch for {}: source uses {:?} ({}) but target uses {:?} ({})",
                            entity,
                            matched_in_source[0].0,
                            matched_in_source[0].1,
                            other_name,
                            other_reg
                        ),
                        detail: json!({
                            "entity": entity,
                            "source_term": matched_in_source[0].0,
                            "source_register": matched_in_source[0].1,
                            "target_term": other_name,
                            "target_register": other_reg,
                        }),
                    });
                }
            }
        }
    }

    // ------------------------------------------------------------
    // #86: Marker-coverage check
    // ------------------------------------------------------------
    if let Some((ref kit_path, ref kit)) = verified {
        let seg_by_chunk: HashMap<&str, (&KitSegment, &Segment)> = full_segments
            .iter()
            .map(|(ks, seg)| (ks.chunk_id.as_str(), (ks, seg)))
            .collect();
        for marker in &kit.markers {
            let Some((ks, seg)) = seg_by_chunk.get(marker.chunk.as_str()).copied() else {
                continue;
            };
            let kind_str = enum_label(&marker.kind);
            if !seg.target_present || seg.target.trim().is_empty() {
                findings.push(KitQaFinding {
                    check_id: "kit_marker_coverage".into(),
                    severity: "warning".into(),
                    segment_id: seg.id,
                    chunk_id: ks.chunk_id.clone(),
                    position: ks.position.clone(),
                    message: format!(
                        "Byron marker {} ({}) on chunk {} is untranslated",
                        marker.id, kind_str, marker.chunk
                    ),
                    detail: json!({
                        "marker_id": marker.id,
                        "kind": kind_str,
                        "thread": marker.thread,
                        "fact": marker.fact,
                        "note": marker.note,
                        "reason": "untranslated",
                    }),
                });
            } else if seg.status == SegmentStatus::Draft {
                findings.push(KitQaFinding {
                    check_id: "kit_marker_coverage".into(),
                    severity: "warning".into(),
                    segment_id: seg.id,
                    chunk_id: ks.chunk_id.clone(),
                    position: ks.position.clone(),
                    message: format!(
                        "Byron marker {} ({}) on chunk {} is still in draft status; review load-bearing beat before delivery",
                        marker.id, kind_str, marker.chunk
                    ),
                    detail: json!({
                        "marker_id": marker.id,
                        "kind": kind_str,
                        "thread": marker.thread,
                        "fact": marker.fact,
                        "note": marker.note,
                        "reason": "unconfirmed_draft",
                    }),
                });
            }
        }
        verify_kit_hash_unchanged(kit_path, &imported.tree_sha256)?;
    }

    let mut by_check: BTreeMap<String, usize> = BTreeMap::new();
    for f in &findings {
        *by_check.entry(f.check_id.clone()).or_insert(0) += 1;
    }

    Ok(KitQaReport {
        kit_id,
        kit_folder_available,
        segments_checked: full_segments.len(),
        total_findings: findings.len(),
        by_check,
        findings,
    })
}

// ============================================================
// H-38: Deliver translated prose in Byron's layout
// ============================================================

/// One scene written by [`deliver_byron_layout`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeliveredByronScene {
    pub scene_id: String,
    pub position: String,
    pub rel_path: String,
    pub segments: usize,
    pub translated_segments: usize,
    pub untranslated_segments: usize,
}

/// Report returned by [`deliver_byron_layout`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ByronDeliveryReport {
    pub kit_id: Uuid,
    pub output_dir: String,
    pub target_lang: String,
    pub scenes: Vec<DeliveredByronScene>,
    pub total_segments: usize,
    pub translated_segments: usize,
    pub untranslated_segments: usize,
    pub changed: bool,
}

/// Export translated Byron-kit segments into a clean, fresh Byron-shaped
/// manuscript/scene folder (`prose/book-NN/ch-NNNNNN/scene-NNNN.md` with
/// Byron's single-line JSON frontmatter + `delivery-manifest.json`).
///
/// **Hard rule:** NEVER writes into any `.byron` source kit folder or any
/// folder containing `byron.json` or an imported kit root.
pub fn deliver_byron_layout(
    db: &Database,
    kit_id: Uuid,
    output_dir: &Path,
    dry_run: bool,
) -> Result<ByronDeliveryReport> {
    let imported = byron_kit::get_kit(db, kit_id)?;
    let project_repo = ProjectRepository::new(db);
    let project = project_repo
        .get_project(&imported.project_id)?
        .ok_or(ByronKitError::ProjectNotFound(imported.project_id))?;

    // Guard: refuse output_dir itself or any ancestor that is a .byron folder,
    // holds byron.json, or is an imported kit root.
    let kit_roots: Vec<PathBuf> = byron_kit::list_kits(db, imported.project_id)?
        .into_iter()
        .map(|k| PathBuf::from(k.kit_path))
        .collect();
    byron_kit::refuse_byron_destination(&output_dir.join("prose"), &kit_roots)?;
    let out_name_is_byron = output_dir
        .file_name()
        .is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().ends_with(".byron"));
    if out_name_is_byron || output_dir.join("byron.json").is_file() {
        return Err(ByronKitError::DestinationInsideByron(
            output_dir.display().to_string(),
        ));
    }

    let kit_segments = byron_kit::list_kit_segments(db, kit_id)?;
    let seg_repo = SegmentRepository::new(db);
    let project_files = project_repo.list_files(&imported.project_id)?;

    // Gather scene metadata from project_files (and optional original kit folder if on disk).
    let mut scene_rel_paths: HashMap<String, String> = HashMap::new();
    let mut scene_positions: HashMap<String, String> = HashMap::new();
    for f in &project_files {
        if f.metadata.get("byron_kit_id").map(String::as_str) == Some(&kit_id.to_string()) {
            if let Some(sid) = f.metadata.get("byron_scene_id") {
                if let Some(rel) = f.metadata.get("byron_rel_path") {
                    scene_rel_paths.insert(sid.clone(), rel.clone());
                }
                if let Some(pos) = f.metadata.get("byron_position") {
                    scene_positions.insert(sid.clone(), pos.clone());
                }
            }
        }
    }

    let mut scene_titles: HashMap<String, String> = HashMap::new();
    let mut scene_statuses: HashMap<String, Value> = HashMap::new();
    if let Some((kit_path, kit)) = open_verified_kit_folder(&imported)? {
        for sc in &kit.scenes {
            scene_titles.insert(sc.meta.scene_id.clone(), sc.meta.title.clone());
            if let Ok(st) = serde_json::to_value(sc.meta.status) {
                scene_statuses.insert(sc.meta.scene_id.clone(), st);
            }
            scene_rel_paths
                .entry(sc.meta.scene_id.clone())
                .or_insert_with(|| sc.rel_path.clone());
            scene_positions
                .entry(sc.meta.scene_id.clone())
                .or_insert_with(|| sc.position.to_string());
        }
        verify_kit_hash_unchanged(&kit_path, &imported.tree_sha256)?;
    }

    // Group segments by scene in kit order.
    let mut grouped: Vec<(String, Vec<(KitSegment, Segment)>)> = Vec::new();
    let mut scene_index: HashMap<String, usize> = HashMap::new();
    for ks in kit_segments {
        let Some(full) = seg_repo.get_segment(&ks.segment_id)? else {
            continue;
        };
        if let Some(&idx) = scene_index.get(&ks.scene_id) {
            grouped[idx].1.push((ks, full));
        } else {
            let idx = grouped.len();
            scene_index.insert(ks.scene_id.clone(), idx);
            grouped.push((ks.scene_id.clone(), vec![(ks, full)]));
        }
    }

    let mut planned_files: BTreeMap<String, String> = BTreeMap::new();
    let mut scenes_report = Vec::with_capacity(grouped.len());
    let mut total_segments = 0usize;
    let mut total_translated = 0usize;
    let mut total_untranslated = 0usize;

    for (scene_id, items) in grouped {
        let position = scene_positions
            .get(&scene_id)
            .cloned()
            .unwrap_or_else(|| {
                let parts: Vec<&str> = items[0].0.position.split('.').collect();
                if parts.len() >= 3 {
                    format!("{}.{}.{}", parts[0], parts[1], parts[2])
                } else {
                    items[0].0.position.clone()
                }
            });
        let rel_path = scene_rel_paths
            .get(&scene_id)
            .cloned()
            .unwrap_or_else(|| {
                if let Ok(p) = Position::parse(&position) {
                    format!(
                        "prose/book-{:02}/ch-{:06}/scene-{:04}.md",
                        p.book, p.chapter, p.scene
                    )
                } else {
                    format!("prose/{scene_id}.md")
                }
            });

        let mut translated_count = 0usize;
        let mut untranslated_count = 0usize;
        let mut paragraphs = Vec::with_capacity(items.len());
        for (_, seg) in &items {
            if seg.target_present {
                translated_count += 1;
                paragraphs.push(seg.target.clone());
            } else {
                untranslated_count += 1;
                paragraphs.push(seg.source.clone());
            }
        }

        let title = scene_titles.get(&scene_id).cloned().unwrap_or_default();
        let status = scene_statuses
            .get(&scene_id)
            .cloned()
            .unwrap_or_else(|| json!("draft"));
        let fm = serde_json::to_string(&json!({
            "scene_id": scene_id,
            "position": position,
            "title": title,
            "status": status,
            "target_lang": project.target_lang.as_str(),
            "source_kit": imported.label,
        }))
        .map_err(|e| ByronKitError::Stored(format!("scene frontmatter: {e}")))?;

        let body = format!("---\n{fm}\n---\n\n{}\n", paragraphs.join("\n\n"));
        planned_files.insert(rel_path.clone(), body);

        total_segments += items.len();
        total_translated += translated_count;
        total_untranslated += untranslated_count;

        scenes_report.push(DeliveredByronScene {
            scene_id,
            position,
            rel_path,
            segments: items.len(),
            translated_segments: translated_count,
            untranslated_segments: untranslated_count,
        });
    }

    let manifest = serde_json::to_string_pretty(&json!({
        "format": "housecat-byron-delivery-v1",
        "kit_id": kit_id,
        "kit_label": imported.label,
        "scope": imported.scope,
        "source_lang": project.source_lang.as_str(),
        "target_lang": project.target_lang.as_str(),
        "scenes": scenes_report,
    }))
    .map_err(|e| ByronKitError::Stored(format!("delivery manifest: {e}")))?;
    planned_files.insert("delivery-manifest.json".to_string(), format!("{manifest}\n"));

    let mut changed = false;
    for (rel, content) in &planned_files {
        let dest = output_dir.join(rel);
        // Refuse symlinks at output_dir or any intermediate/leaf destination path
        // so canonical targets can never escape into `.byron` or outside output_dir.
        let mut cur = output_dir.to_path_buf();
        if std::fs::symlink_metadata(&cur)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err(ByronKitError::DestinationInsideByron(format!(
                "refusing to write through symlink {}",
                cur.display()
            )));
        }
        for comp in Path::new(rel).components() {
            cur.push(comp);
            if std::fs::symlink_metadata(&cur)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
            {
                return Err(ByronKitError::DestinationInsideByron(format!(
                    "refusing to write through symlink {}",
                    cur.display()
                )));
            }
        }
        byron_kit::refuse_byron_destination(&dest, &kit_roots)?;
        let existing = std::fs::read_to_string(&dest).ok();
        if existing.as_deref() != Some(content.as_str()) {
            changed = true;
            if !dry_run {
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent).map_err(|source| ByronKitError::Io {
                        action: "creating",
                        path: parent.display().to_string(),
                        source,
                    })?;
                }
                std::fs::write(&dest, content).map_err(|source| ByronKitError::Io {
                    action: "writing",
                    path: dest.display().to_string(),
                    source,
                })?;
            }
        }
    }

    Ok(ByronDeliveryReport {
        kit_id,
        output_dir: output_dir.display().to_string(),
        target_lang: project.target_lang.as_str().to_string(),
        scenes: scenes_report,
        total_segments,
        translated_segments: total_translated,
        untranslated_segments: total_untranslated,
        changed: changed && !dry_run,
    })
}
