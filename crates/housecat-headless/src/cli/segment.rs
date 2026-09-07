use clap::{Args, Subcommand};
use uuid::Uuid;
use housecat_core::db::SegmentRepository;
use housecat_core::models::{SegmentStatus, SegmentNote, NoteType};

use super::Runtime;

#[derive(Args)]
pub struct SegmentArgs {
    #[command(subcommand)]
    cmd: SegmentCommand,
}

#[derive(Subcommand)]
enum SegmentCommand {
    /// Get a segment by ID
    Get { id: String },
    /// List segments in a project (optionally filtered by status)
    List {
        project_id: String,
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        file_id: Option<String>,
    },
    /// Update a segment's target text
    UpdateTarget {
        id: String,
        target: String,
        #[arg(long, default_value = "draft")]
        status: String,
    },
    /// Confirm a segment (mark reviewed)
    Confirm { id: String },
    /// Lock/unlock a segment
    Lock {
        id: String,
        #[arg(short = 'l', long)]
        lock: bool,
    },
    /// Get segment with surrounding context
    Context { id: String },
    /// Add a note to a segment
    Note {
        segment_id: String,
        content: String,
        #[arg(long, default_value = "comment")]
        note_type: String,
    },
    /// Find and replace across segments
    Find {
        project_id: String,
        /// Text to find
        find: String,
        /// Text to replace with (omit for find-only)
        #[arg(long)]
        replace: Option<String>,
        /// Use regex pattern
        #[arg(long)]
        regex: bool,
        /// Case sensitive
        #[arg(long)]
        case_sensitive: bool,
        /// Search source text too
        #[arg(long)]
        source: bool,
    },
    /// Get project segment stats
    Stats { project_id: String },
}

fn parse_status(s: &str) -> SegmentStatus {
    match s {
        "draft" => SegmentStatus::Draft,
        "translated" => SegmentStatus::Translated,
        "reviewed" => SegmentStatus::Reviewed,
        "approved" => SegmentStatus::Approved,
        "rejected" => SegmentStatus::Rejected,
        _ => SegmentStatus::Draft,
    }
}

impl SegmentArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        let repo = SegmentRepository::new(&rt.db);
        match &self.cmd {
            SegmentCommand::Get { id } => {
                let uuid = Uuid::parse_str(id)?;
                let seg = repo.get_segment(&uuid).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&seg)?);
            }
            SegmentCommand::List { project_id, status, file_id } => {
                let p_uuid = Uuid::parse_str(project_id)?;
                let segments = if let Some(s) = status {
                    repo.list_segments_by_status(&p_uuid, parse_status(s))
                        .map_err(|e| anyhow::anyhow!("{}", e))?
                } else if let Some(fid) = file_id {
                    let f_uuid = Uuid::parse_str(fid)?;
                    repo.list_segments_by_file(&f_uuid)
                        .map_err(|e| anyhow::anyhow!("{}", e))?
                } else {
                    repo.list_segments_by_project(&p_uuid)
                        .map_err(|e| anyhow::anyhow!("{}", e))?
                };
                // For large projects, output a summary by default
                if segments.len() > 50 {
                    let total = segments.len();
                    let translated = segments.iter().filter(|s| !s.target.is_empty()).count();
                    let approved = segments.iter().filter(|s| matches!(s.status, SegmentStatus::Approved)).count();
                    println!("{}", serde_json::json!({
                        "count": total,
                        "translated": translated,
                        "approved": approved,
                        "locked": segments.iter().filter(|s| s.locked).count(),
                    }));
                } else {
                    println!("{}", serde_json::to_string_pretty(&segments)?);
                }
            }
            SegmentCommand::UpdateTarget { id, target, status } => {
                let uuid = Uuid::parse_str(id)?;
                repo.update_segment_target(&uuid, target, parse_status(status))
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "updated": id }));
            }
            SegmentCommand::Confirm { id } => {
                let uuid = Uuid::parse_str(id)?;
                repo.update_segment_status(&uuid, SegmentStatus::Reviewed)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "confirmed": id }));
            }
            SegmentCommand::Lock { id, lock } => {
                let uuid = Uuid::parse_str(id)?;
                repo.set_segment_locked(&uuid, *lock)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "locked": lock, "segment": id }));
            }
            SegmentCommand::Context { id } => {
                let uuid = Uuid::parse_str(id)?;
                let result = repo.get_segment_with_context(&uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?
                    .ok_or_else(|| anyhow::anyhow!("Segment not found"))?;
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "previous": result.0,
                    "current": result.1,
                    "next": result.2,
                }))?);
            }
            SegmentCommand::Note { segment_id, content, note_type } => {
                let uuid = Uuid::parse_str(segment_id)?;
                let kind = match note_type.as_str() {
                    "instruction" => NoteType::Instruction,
                    "warning" => NoteType::Warning,
                    "context" => NoteType::Context,
                    _ => NoteType::Comment,
                };
                let note = SegmentNote::new(content.clone(), kind);
                repo.add_segment_note(&uuid, &note)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&note)?);
            }
            SegmentCommand::Find { project_id, find, replace, regex, case_sensitive, source } => {
                let p_uuid = Uuid::parse_str(project_id)?;
                let segments = repo.list_segments_by_project(&p_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;

                let pattern = if *regex {
                    if *case_sensitive {
                        regex::Regex::new(find)
                    } else {
                        regex::Regex::new(&format!("(?i){}", find))
                    }
                } else {
                    if *case_sensitive {
                        regex::Regex::new(&regex::escape(find))
                    } else {
                        regex::Regex::new(&format!("(?i){}", &regex::escape(find)))
                    }
                }.map_err(|e| anyhow::anyhow!("Invalid pattern: {}", e))?;

                let mut matches = Vec::new();
                let mut replaced = 0u32;
                for segment in &segments {
                    // Search target
                    for m in pattern.find_iter(&segment.target) {
                        matches.push(serde_json::json!({
                            "segment_id": segment.id.to_string(),
                            "segment_index": segment.index,
                            "field": "target",
                            "matched": m.as_str(),
                        }));
                    }
                    // Search source if requested
                    if *source {
                        for m in pattern.find_iter(&segment.source) {
                            matches.push(serde_json::json!({
                                "segment_id": segment.id.to_string(),
                                "segment_index": segment.index,
                                "field": "source",
                                "matched": m.as_str(),
                            }));
                        }
                    }
                    // Apply replacement if --replace given
                    if let Some(repl) = replace {
                        if pattern.is_match(&segment.target) {
                            let new_target = pattern.replace_all(&segment.target, repl.as_str()).to_string();
                            repo.update_segment_target(&segment.id, &new_target, segment.status.clone())
                                .map_err(|e| anyhow::anyhow!("{}", e))?;
                            replaced += 1;
                        }
                    }
                }
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "total_matches": matches.len(),
                    "replaced": replaced,
                    "matches": matches,
                }))?);
            }
            SegmentCommand::Stats { project_id } => {
                let p_uuid = Uuid::parse_str(project_id)?;
                let stats = repo.get_project_stats(&p_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "total": stats.total,
                    "translated": stats.translated,
                    "reviewed": stats.reviewed,
                    "approved": stats.approved,
                    "locked": stats.locked,
                    "progress": stats.progress(),
                }))?);
            }
        }
        Ok(())
    }
}
