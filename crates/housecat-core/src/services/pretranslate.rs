//! Pre-translation orchestration.
//!
//! Batch-applies TM matches to a project's segments. This is the single
//! implementation behind the desktop `pretranslate_project` IPC command and
//! the headless `pretranslate` subcommand, so the two cannot drift apart.
//!
//! Behavior is defined by the desktop command as it shipped: the desktop is
//! what users run today, so where the older CLI copy disagreed, the desktop
//! semantics win and the CLI-only knobs are expressed as options that default
//! to desktop behavior.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::{TmContext, TmEngine, TmEngineConfig};
use crate::db::{Database, DbError, ProjectRepository, SegmentRepository};
use crate::models::translation_unit::TmMatchType;
use crate::models::{MatchInfo, MatchType, SegmentStatus};

/// Errors that can occur while pre-translating a project.
#[derive(Debug, thiserror::Error)]
pub enum PretranslateError {
    /// No project exists with the requested id.
    ///
    /// The message is load-bearing: it is what the desktop command returned
    /// to the frontend before this logic was lifted into core.
    #[error("Project not found")]
    ProjectNotFound,

    /// A repository call failed.
    #[error(transparent)]
    Database(#[from] DbError),
}

/// Pre-translation settings.
///
/// This is the exact shape the frontend sends as the `settings` argument of
/// the `pretranslate_project` IPC command; field names and types must not
/// change.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreTranslationSettings {
    /// Apply TM matches above this threshold
    pub tm_threshold: u8,
    /// Include 100% exact matches
    pub apply_exact_matches: bool,
    /// Include fuzzy matches (above threshold)
    pub apply_fuzzy_matches: bool,
    /// Include MT when no TM match found
    pub apply_mt: bool,
    /// MT provider to use: "deepl", "openai", "openai_compatible", or "ollama"
    pub mt_provider: Option<String>,
    /// Only process untranslated segments
    pub only_untranslated: bool,
    /// Lock segments after pre-translation
    pub lock_after: bool,
    /// Status to set for pre-translated segments
    pub target_status: String,
}

impl Default for PreTranslationSettings {
    fn default() -> Self {
        Self {
            tm_threshold: 75,
            apply_exact_matches: true,
            apply_fuzzy_matches: true,
            apply_mt: false,
            mt_provider: None,
            only_untranslated: true,
            lock_after: false,
            target_status: "draft".to_string(),
        }
    }
}

/// Result of pre-translation.
///
/// Serialized straight back to the frontend by the IPC command; field names
/// must not change.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreTranslationResult {
    pub total_segments: u32,
    pub processed_segments: u32,
    pub exact_matches: u32,
    pub fuzzy_matches: u32,
    pub mt_translations: u32,
    pub skipped_segments: u32,
    pub errors: Vec<String>,
}

/// What to do with the best TM match found for a segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchDecision {
    /// Apply it and count it as an exact (100%+, including context) match.
    ApplyExact,
    /// Apply it and count it as a fuzzy match.
    ApplyFuzzy,
    /// Leave the segment alone.
    Skip,
}

/// Decide what to do with a candidate match of `score`.
///
/// A score of 100 or more is exact (101/102 context matches included); a score
/// at or above the threshold but below 100 is fuzzy; anything else is skipped.
/// Either class can additionally be turned off by the settings.
///
/// Known gap (Milestone B, step B6): this keys on the score, not on the match
/// type. Once voice-scoped matching starts producing
/// [`TmMatchType::ExactOutOfVoice`] — which scores below 100 by design — this
/// must key on the type instead, so a demoted exact is never auto-applied as
/// exact. Nothing produces that variant yet, so today's behavior is unchanged.
pub fn classify_match(score: u8, settings: &PreTranslationSettings) -> MatchDecision {
    if score >= 100 {
        if settings.apply_exact_matches {
            MatchDecision::ApplyExact
        } else {
            MatchDecision::Skip
        }
    } else if score >= settings.tm_threshold {
        if settings.apply_fuzzy_matches {
            MatchDecision::ApplyFuzzy
        } else {
            MatchDecision::Skip
        }
    } else {
        MatchDecision::Skip
    }
}

/// Map the target status name from the settings onto a [`SegmentStatus`].
///
/// Unknown names fall back to `Draft`, matching what both callers did.
fn parse_target_status(name: &str) -> SegmentStatus {
    match name {
        "translated" => SegmentStatus::Translated,
        "reviewed" => SegmentStatus::Reviewed,
        _ => SegmentStatus::Draft,
    }
}

/// Pre-translate every segment of a project from the given translation memories.
///
/// Segments that are locked, or already translated when
/// `settings.only_untranslated` is set, are counted as skipped and left
/// untouched. For every remaining segment the best TM match is looked up and
/// applied when [`classify_match`] says so. A repository failure while writing
/// one segment is recorded in `errors` and the run continues.
pub fn pretranslate_project(
    db: &Arc<Database>,
    project_id: Uuid,
    tm_ids: &[Uuid],
    settings: &PreTranslationSettings,
) -> Result<PreTranslationResult, PretranslateError> {
    let project_repo = ProjectRepository::new(db);
    let project = project_repo
        .get_project(&project_id)?
        .ok_or(PretranslateError::ProjectNotFound)?;

    let segment_repo = SegmentRepository::new(db);
    let segments = segment_repo.list_segments_by_project(&project_id)?;

    let config = TmEngineConfig {
        fuzzy_threshold: settings.tm_threshold,
        ..Default::default()
    };
    let engine = TmEngine::new(Arc::clone(db), config);

    let mut result = PreTranslationResult {
        total_segments: segments.len() as u32,
        processed_segments: 0,
        exact_matches: 0,
        fuzzy_matches: 0,
        mt_translations: 0,
        skipped_segments: 0,
        errors: vec![],
    };

    let target_status = parse_target_status(&settings.target_status);

    for segment in &segments {
        // Skip if already translated and only_untranslated is set
        if settings.only_untranslated && !segment.target.trim().is_empty() {
            result.skipped_segments += 1;
            continue;
        }

        // Skip locked segments
        if segment.locked {
            result.skipped_segments += 1;
            continue;
        }

        let context = TmContext {
            preceding_source: None, // Could enhance with actual context
            following_source: None,
            project_id,
            include_project_tm: true,
            fuzzy_threshold: Some(settings.tm_threshold),
            max_results: Some(1),
        };

        // A lookup failure is treated as "no match", not as a run failure.
        let matches = engine
            .find_matches(
                &segment.source,
                &project.source_lang,
                &project.target_lang,
                tm_ids,
                &context,
            )
            .unwrap_or_default();

        let mut applied = false;

        if let Some(best_match) = matches.first() {
            let decision = classify_match(best_match.score, settings);

            if decision != MatchDecision::Skip {
                let match_type = match best_match.match_type {
                    TmMatchType::ContextDouble => MatchType::ContextDouble,
                    TmMatchType::ContextSingle => MatchType::ContextSingle,
                    TmMatchType::Exact => MatchType::Exact,
                    TmMatchType::ExactOutOfVoice => MatchType::ExactOutOfVoice,
                    TmMatchType::Fuzzy => MatchType::Fuzzy,
                };

                let is_fuzzy = decision == MatchDecision::ApplyFuzzy;

                let match_info = MatchInfo {
                    match_type,
                    score: best_match.score,
                    tu_id: best_match.tu.id,
                    tm_id: best_match.tu.tm_id,
                    from_client_tm: best_match.from_project_tm,
                    original_source: if is_fuzzy {
                        Some(best_match.tu.source.clone())
                    } else {
                        None
                    },
                };

                if let Err(e) = segment_repo.update_segment_with_match(
                    &segment.id,
                    &best_match.tu.target,
                    target_status,
                    Some(match_info),
                ) {
                    // Counted as neither processed nor skipped, as before.
                    result.errors.push(format!("Segment {}: {}", segment.index, e));
                    continue;
                }

                result.processed_segments += 1;
                if is_fuzzy {
                    result.fuzzy_matches += 1;
                } else {
                    result.exact_matches += 1;
                }
                applied = true;

                // Lock if requested
                if settings.lock_after {
                    let _ = segment_repo.set_segment_locked(&segment.id, true);
                }
            }
        }

        if !applied {
            // MT fallback is not implemented: it needs async HTTP calls and API
            // key management. `settings.apply_mt` / `settings.mt_provider` are
            // accepted for compatibility but the segment counts as skipped
            // either way, and `mt_translations` stays 0.
            result.skipped_segments += 1;
        }
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> PreTranslationSettings {
        PreTranslationSettings::default()
    }

    #[test]
    fn exact_and_context_scores_are_exact_matches() {
        let s = settings();
        assert_eq!(classify_match(100, &s), MatchDecision::ApplyExact);
        assert_eq!(classify_match(101, &s), MatchDecision::ApplyExact);
        assert_eq!(classify_match(102, &s), MatchDecision::ApplyExact);
    }

    #[test]
    fn scores_between_threshold_and_100_are_fuzzy() {
        let s = settings();
        assert_eq!(classify_match(99, &s), MatchDecision::ApplyFuzzy);
        assert_eq!(classify_match(75, &s), MatchDecision::ApplyFuzzy);
    }

    #[test]
    fn scores_below_threshold_are_skipped() {
        let s = settings();
        assert_eq!(classify_match(74, &s), MatchDecision::Skip);
        assert_eq!(classify_match(0, &s), MatchDecision::Skip);
    }

    #[test]
    fn threshold_is_honored() {
        let s = PreTranslationSettings {
            tm_threshold: 90,
            ..PreTranslationSettings::default()
        };
        assert_eq!(classify_match(89, &s), MatchDecision::Skip);
        assert_eq!(classify_match(90, &s), MatchDecision::ApplyFuzzy);
    }

    #[test]
    fn disabling_exact_matches_skips_only_exact() {
        let s = PreTranslationSettings {
            apply_exact_matches: false,
            ..PreTranslationSettings::default()
        };
        assert_eq!(classify_match(100, &s), MatchDecision::Skip);
        assert_eq!(classify_match(102, &s), MatchDecision::Skip);
        assert_eq!(classify_match(80, &s), MatchDecision::ApplyFuzzy);
    }

    #[test]
    fn disabling_fuzzy_matches_skips_only_fuzzy() {
        let s = PreTranslationSettings {
            apply_fuzzy_matches: false,
            ..PreTranslationSettings::default()
        };
        assert_eq!(classify_match(80, &s), MatchDecision::Skip);
        assert_eq!(classify_match(100, &s), MatchDecision::ApplyExact);
    }

    #[test]
    fn target_status_falls_back_to_draft() {
        assert_eq!(parse_target_status("translated"), SegmentStatus::Translated);
        assert_eq!(parse_target_status("reviewed"), SegmentStatus::Reviewed);
        assert_eq!(parse_target_status("draft"), SegmentStatus::Draft);
        assert_eq!(parse_target_status("nonsense"), SegmentStatus::Draft);
    }

    #[test]
    fn result_json_shape_is_stable() {
        let json = serde_json::to_value(PreTranslationResult {
            total_segments: 3,
            processed_segments: 2,
            exact_matches: 1,
            fuzzy_matches: 1,
            mt_translations: 0,
            skipped_segments: 1,
            errors: vec!["Segment 1: boom".to_string()],
        })
        .unwrap();

        assert_eq!(
            json,
            serde_json::json!({
                "total_segments": 3,
                "processed_segments": 2,
                "exact_matches": 1,
                "fuzzy_matches": 1,
                "mt_translations": 0,
                "skipped_segments": 1,
                "errors": ["Segment 1: boom"],
            })
        );
    }
}
