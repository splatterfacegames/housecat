use clap::Args;
use uuid::Uuid;
use std::sync::Arc;
use housecat_core::db::{ProjectRepository, SegmentRepository};
use housecat_core::core::{TmEngine, TmEngineConfig, TmContext};
use housecat_core::models::{LanguageCode, SegmentStatus, MatchInfo, MatchType};
use housecat_core::models::translation_unit::TmMatchType;
use housecat_core::core::segmentation::word_count;
use serde::Serialize;

use super::Runtime;

#[derive(Args)]
pub struct PretranslateArgs {
    /// Project ID
    project_id: String,
    /// Comma-separated TM IDs to use for matching
    #[arg(long)]
    tm_ids: String,
    /// Fuzzy match threshold (default: 75)
    #[arg(long, default_value = "75")]
    threshold: u8,
    /// Only pretranslate untranslated segments
    #[arg(long)]
    only_untranslated: bool,
    /// Lock segments after pre-translation
    #[arg(long)]
    lock: bool,
    /// Status to set for pre-translated segments: draft, translated, reviewed
    #[arg(long, default_value = "draft")]
    status: String,
}

#[derive(Serialize)]
struct PretranslateResult {
    total_segments: u32,
    processed_segments: u32,
    exact_matches: u32,
    fuzzy_matches: u32,
    skipped: u32,
    errors: Vec<String>,
}

impl PretranslateArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        let project_uuid = Uuid::parse_str(&self.project_id)?;
        let tm_uuids: Vec<Uuid> = self.tm_ids.split(',')
            .filter_map(|s| Uuid::parse_str(s.trim()).ok())
            .collect();

        let project_repo = ProjectRepository::new(&rt.db);
        let project = project_repo.get_project(&project_uuid)
            .map_err(|e| anyhow::anyhow!("{}", e))?
            .ok_or_else(|| anyhow::anyhow!("Project not found"))?;

        let segment_repo = SegmentRepository::new(&rt.db);
        let segments = segment_repo.list_segments_by_project(&project_uuid)
            .map_err(|e| anyhow::anyhow!("{}", e))?;

        let config = TmEngineConfig {
            fuzzy_threshold: self.threshold,
            ..Default::default()
        };
        let engine = TmEngine::new(Arc::clone(&rt.db), config);

        let target_status = match self.status.as_str() {
            "translated" => SegmentStatus::Translated,
            "reviewed" => SegmentStatus::Reviewed,
            _ => SegmentStatus::Draft,
        };

        let mut result = PretranslateResult {
            total_segments: segments.len() as u32,
            processed_segments: 0,
            exact_matches: 0,
            fuzzy_matches: 0,
            skipped: 0,
            errors: Vec::new(),
        };

        for segment in &segments {
            if self.only_untranslated && !segment.target.trim().is_empty() {
                result.skipped += 1;
                continue;
            }
            if segment.locked {
                result.skipped += 1;
                continue;
            }

            let context = TmContext {
                preceding_source: None,
                following_source: None,
                project_id: project_uuid,
                include_project_tm: true,
                fuzzy_threshold: Some(self.threshold),
                max_results: Some(1),
            };

            let matches = engine.find_matches(
                &segment.source,
                &project.source_lang,
                &project.target_lang,
                &tm_uuids,
                &context,
            ).unwrap_or_default();

            if let Some(best) = matches.first() {
                let is_exact = best.score >= 100;
                let is_fuzzy = best.score >= self.threshold && best.score < 100;

                if is_exact || is_fuzzy {
                    let match_type = match best.match_type {
                        TmMatchType::ContextDouble => MatchType::ContextDouble,
                        TmMatchType::ContextSingle => MatchType::ContextSingle,
                        TmMatchType::Exact => MatchType::Exact,
                        TmMatchType::Fuzzy => MatchType::Fuzzy,
                    };

                    let match_info = MatchInfo {
                        match_type,
                        score: best.score,
                        tu_id: best.tu.id,
                        tm_id: best.tu.tm_id,
                        from_client_tm: best.from_project_tm,
                        original_source: if is_fuzzy { Some(best.tu.source.clone()) } else { None },
                    };

                    if let Err(e) = segment_repo.update_segment_with_match(
                        &segment.id, &best.tu.target, target_status.clone(), Some(match_info),
                    ) {
                        result.errors.push(format!("Segment {}: {}", segment.index, e));
                        continue;
                    }

                    result.processed_segments += 1;
                    if is_exact {
                        result.exact_matches += 1;
                    } else {
                        result.fuzzy_matches += 1;
                    }

                    if self.lock {
                        let _ = segment_repo.set_segment_locked(&segment.id, true);
                    }
                } else {
                    result.skipped += 1;
                }
            } else {
                result.skipped += 1;
            }
        }

        println!("{}", serde_json::to_string_pretty(&result)?);
        Ok(())
    }
}
