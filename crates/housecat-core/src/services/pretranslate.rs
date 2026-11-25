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

use crate::core::{TmContext, TmEngine, TmEngineConfig, VoiceLookup};
use crate::db::{Commit, Database, DbError, ProjectRepository, SegmentRepository, TmRepository};
use crate::models::translation_unit::TmMatchType;
use crate::models::{MatchInfo, MatchType, SegmentStatus};
use crate::services::tm_match::VoiceScopeResolver;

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

/// Decide what to do with a candidate match.
///
/// This keys on the match **type**, never on `score >= 100`. The distinction is
/// the whole point of Milestone B step B6: an out-of-voice exact scores 85 by
/// default, so a score test would quietly file it under "fuzzy" and auto-apply
/// Miyako's phase-1 line into her phase-3 scene — the exact failure the feature
/// exists to prevent.
///
/// The mapping:
///
/// - context and in-voice exacts are exact, subject to `apply_exact_matches`;
/// - an out-of-voice exact is **skipped outright**. Pre-translation is
///   unattended auto-application, and a demoted match must not auto-apply *at
///   all* — not as exact, and not as a fuzzy match either. It is demoted, not
///   dropped: the translator still sees it in the TM panel, where the decision
///   is theirs to make;
/// - a fuzzy match at or above the threshold is fuzzy, subject to
///   `apply_fuzzy_matches`; below the threshold it is skipped.
///
/// `score` remains a parameter because the fuzzy threshold is still a score
/// test; it is simply no longer what decides the *class*.
pub fn classify_match(
    match_type: TmMatchType,
    score: u8,
    settings: &PreTranslationSettings,
) -> MatchDecision {
    match match_type {
        TmMatchType::ContextDouble | TmMatchType::ContextSingle | TmMatchType::Exact => {
            if settings.apply_exact_matches {
                MatchDecision::ApplyExact
            } else {
                MatchDecision::Skip
            }
        }
        TmMatchType::ExactOutOfVoice => MatchDecision::Skip,
        TmMatchType::Fuzzy => {
            if score >= settings.tm_threshold && settings.apply_fuzzy_matches {
                MatchDecision::ApplyFuzzy
            } else {
                MatchDecision::Skip
            }
        }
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
/// Segments that are locked, or whose target is present (`target_present`,
/// which includes a deliberately empty target) when
/// `settings.only_untranslated` is set, are counted as skipped and left
/// untouched. For every remaining segment the best TM match is looked up and
/// applied when [`classify_match`] says so and the unit carries nonempty
/// target text. A repository failure while writing one segment is recorded in
/// `errors` and the run continues.
pub fn pretranslate_project(
    db: &Arc<Database>,
    project_id: Uuid,
    tm_ids: &[Uuid],
    settings: &PreTranslationSettings,
) -> Result<PreTranslationResult, PretranslateError> {
    pretranslate_project_with(db, project_id, tm_ids, settings, Commit::Write)
}

/// [`pretranslate_project`], written or previewed. With [`Commit::RollBack`]
/// every segment is looked up and classified exactly as a real run would and
/// the counts say what would be applied, but no segment is written, no usage
/// is recorded and nothing is locked. (A real run records each unit's use as
/// it goes, and use is a tie-breaker between otherwise equal matches, so in
/// a project where one unit wins repeatedly a later tie can fall differently;
/// the counts do not change.)
pub fn pretranslate_project_with(
    db: &Arc<Database>,
    project_id: Uuid,
    tm_ids: &[Uuid],
    settings: &PreTranslationSettings,
    commit: Commit,
) -> Result<PreTranslationResult, PretranslateError> {
    let write = !commit.is_preview();
    let project_repo = ProjectRepository::new(db);
    let project = project_repo
        .get_project(&project_id)?
        .ok_or(PretranslateError::ProjectNotFound)?;

    // The memories to pre-translate from: those the caller named, or — when
    // it named none — the project's own, from `project_tm_links` in priority
    // order. `settings.tm_ids` is a mirror and is never read here.
    let resolved;
    let tm_ids = if tm_ids.is_empty() {
        let conn = db.get()?;
        resolved = crate::services::project_resources::project_tm_ids(&conn, &project_id)?;
        resolved.as_slice()
    } else {
        tm_ids
    };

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

    // Config backward-compatibility guarantee: while `voice.enabled` is false —
    // the default — the resolver is never consulted, so pre-translation issues
    // exactly the queries it issued before Milestone B.
    let voice_settings = project.settings.voice.clone();
    let mut voice_resolver = VoiceScopeResolver::new(db);

    for segment in &segments {
        // Recipient eligibility is presence, not text: a present target — a
        // deliberately blanked line included — is translated and is protected
        // when `only_untranslated` is set. Only an absent target is filled.
        if settings.only_untranslated && segment.target_present {
            result.skipped_segments += 1;
            continue;
        }

        // Skip locked segments
        if segment.locked {
            result.skipped_segments += 1;
            continue;
        }

        // Pre-translation is the one path that applies a match with nobody
        // looking, so it is the path that most needs voice scoping: without it
        // the engine would hand back a plain 100% for an out-of-voice TU and it
        // would be written straight into the segment.
        let voice = if voice_settings.enabled {
            Some(VoiceLookup {
                scope: voice_resolver.scope_for_segment(segment)?,
                out_of_scope_penalty: voice_settings.out_of_scope_penalty,
            })
        } else {
            None
        };

        let context = TmContext {
            preceding_source: None, // Could enhance with actual context
            following_source: None,
            project_id,
            include_project_tm: true,
            fuzzy_threshold: Some(settings.tm_threshold),
            max_results: Some(1),
            voice,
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
            let decision = classify_match(best_match.match_type, best_match.score, settings);

            // A donor must carry nonempty target text, by the same admission
            // rule TM writes use. Applying an empty unit would mint a
            // present-empty target nobody asked for.
            let donor_has_text = !best_match.tu.target.trim().is_empty();

            if decision != MatchDecision::Skip && donor_has_text {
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
                    from_client_tm: best_match.tm_source.is_some_and(|origin| origin.is_quarantined()),
                    original_source: if is_fuzzy {
                        Some(best_match.tu.source.clone())
                    } else {
                        None
                    },
                };

                let stored = if write {
                    segment_repo.update_segment_with_match(
                        &segment.id,
                        &best_match.tu.target,
                        target_status,
                        Some(match_info),
                    )
                } else {
                    Ok(())
                };
                if let Err(e) = stored {
                    // Counted as neither processed nor skipped, as before.
                    result.errors.push(format!("Segment {}: {}", segment.index, e));
                    continue;
                }

                // The unit was used. `usage_count` is in the `ORDER BY` of
                // both retrieval queries and had never been incremented by
                // anything, so the ordering term was dead. A failure to
                // record it must not fail a pre-translation that already
                // wrote the segment, so it is recorded like the lock below.
                if write {
                    if let Err(e) = TmRepository::new(db).record_tu_usage(&best_match.tu.id) {
                        result
                            .errors
                            .push(format!("Segment {}: recording TM usage: {}", segment.index, e));
                    }
                }

                result.processed_segments += 1;
                if is_fuzzy {
                    result.fuzzy_matches += 1;
                } else {
                    result.exact_matches += 1;
                }
                applied = true;

                // Lock if requested
                if settings.lock_after && write {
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
        assert_eq!(
            classify_match(TmMatchType::Exact, 100, &s),
            MatchDecision::ApplyExact
        );
        assert_eq!(
            classify_match(TmMatchType::ContextSingle, 101, &s),
            MatchDecision::ApplyExact
        );
        assert_eq!(
            classify_match(TmMatchType::ContextDouble, 102, &s),
            MatchDecision::ApplyExact
        );
    }

    #[test]
    fn scores_between_threshold_and_100_are_fuzzy() {
        let s = settings();
        assert_eq!(
            classify_match(TmMatchType::Fuzzy, 99, &s),
            MatchDecision::ApplyFuzzy
        );
        assert_eq!(
            classify_match(TmMatchType::Fuzzy, 75, &s),
            MatchDecision::ApplyFuzzy
        );
    }

    #[test]
    fn scores_below_threshold_are_skipped() {
        let s = settings();
        assert_eq!(
            classify_match(TmMatchType::Fuzzy, 74, &s),
            MatchDecision::Skip
        );
        assert_eq!(classify_match(TmMatchType::Fuzzy, 0, &s), MatchDecision::Skip);
    }

    #[test]
    fn threshold_is_honored() {
        let s = PreTranslationSettings {
            tm_threshold: 90,
            ..PreTranslationSettings::default()
        };
        assert_eq!(
            classify_match(TmMatchType::Fuzzy, 89, &s),
            MatchDecision::Skip
        );
        assert_eq!(
            classify_match(TmMatchType::Fuzzy, 90, &s),
            MatchDecision::ApplyFuzzy
        );
    }

    #[test]
    fn disabling_exact_matches_skips_only_exact() {
        let s = PreTranslationSettings {
            apply_exact_matches: false,
            ..PreTranslationSettings::default()
        };
        assert_eq!(
            classify_match(TmMatchType::Exact, 100, &s),
            MatchDecision::Skip
        );
        assert_eq!(
            classify_match(TmMatchType::ContextDouble, 102, &s),
            MatchDecision::Skip
        );
        assert_eq!(
            classify_match(TmMatchType::Fuzzy, 80, &s),
            MatchDecision::ApplyFuzzy
        );
    }

    #[test]
    fn disabling_fuzzy_matches_skips_only_fuzzy() {
        let s = PreTranslationSettings {
            apply_fuzzy_matches: false,
            ..PreTranslationSettings::default()
        };
        assert_eq!(
            classify_match(TmMatchType::Fuzzy, 80, &s),
            MatchDecision::Skip
        );
        assert_eq!(
            classify_match(TmMatchType::Exact, 100, &s),
            MatchDecision::ApplyExact
        );
    }

    // ---------------------------------------------------------
    // The out-of-voice exact: classified by type, never by score.
    // ---------------------------------------------------------

    /// The bug this signature change exists to close. An out-of-voice exact
    /// scores 85 by default, squarely inside the fuzzy band, so the old
    /// `score >= 100` test would have auto-applied it as a fuzzy match.
    #[test]
    fn an_out_of_voice_exact_is_never_auto_applied() {
        let s = settings();
        assert_eq!(s.tm_threshold, 75, "85 sits inside the default fuzzy band");

        assert_eq!(
            classify_match(TmMatchType::ExactOutOfVoice, 85, &s),
            MatchDecision::Skip
        );
        // Not even with both classes explicitly enabled, and at any score a
        // penalty could produce.
        for score in [100, 99, 85, 75, 50, 0] {
            assert_eq!(
                classify_match(TmMatchType::ExactOutOfVoice, score, &s),
                MatchDecision::Skip,
                "score {score} must not rescue a demoted exact"
            );
        }
    }

    /// Score alone no longer decides the class: the same 100 is exact or
    /// skipped depending only on the type.
    #[test]
    fn the_same_score_classifies_differently_by_type() {
        let s = settings();
        assert_eq!(
            classify_match(TmMatchType::Exact, 100, &s),
            MatchDecision::ApplyExact
        );
        assert_eq!(
            classify_match(TmMatchType::ExactOutOfVoice, 100, &s),
            MatchDecision::Skip
        );
    }

    /// `lock_after` locks whatever pre-translation applied. Since a demoted
    /// exact is never applied, it can never be locked either — which is also
    /// what keeps `ProjectSettings::auto_lock_100` safe if it is ever wired up,
    /// alongside `TmMatchType::is_auto_appliable`.
    #[test]
    fn nothing_auto_appliable_includes_an_out_of_voice_exact() {
        assert!(TmMatchType::Exact.is_auto_appliable());
        assert!(TmMatchType::ContextSingle.is_auto_appliable());
        assert!(TmMatchType::ContextDouble.is_auto_appliable());
        assert!(!TmMatchType::ExactOutOfVoice.is_auto_appliable());
        assert!(!TmMatchType::Fuzzy.is_auto_appliable());
    }

    #[test]
    fn target_status_falls_back_to_draft() {
        assert_eq!(parse_target_status("translated"), SegmentStatus::Translated);
        assert_eq!(parse_target_status("reviewed"), SegmentStatus::Reviewed);
        assert_eq!(parse_target_status("draft"), SegmentStatus::Draft);
        assert_eq!(parse_target_status("nonsense"), SegmentStatus::Draft);
    }

    // ---------------------------------------------------------
    // Target presence (packet L08-03): recipients must be absent,
    // donors must carry nonempty text.
    // ---------------------------------------------------------

    mod presence {
        use super::*;
        use crate::db::{SegmentRepository, TmRepository};
        use crate::models::operation_v2::TargetState;
        use crate::models::{LanguageCode, Segment, TranslationMemory, TranslationUnit};

        fn en() -> LanguageCode {
            LanguageCode::new_unchecked("en")
        }

        fn fr() -> LanguageCode {
            LanguageCode::new_unchecked("fr")
        }

        struct Fixture {
            db: Arc<Database>,
            project: Uuid,
            file: Uuid,
            tm: Uuid,
        }

        fn fixture(donor_target: &str) -> Fixture {
            let db = Arc::new(Database::in_memory().unwrap());
            let project = Uuid::new_v4();
            let file = Uuid::new_v4();
            {
                let conn = db.get().unwrap();
                conn.execute(
                    "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
                     VALUES (?,'Presence','en','fr','.','{}')",
                    [project.to_string()],
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO project_files (id,project_id,filename,format,relative_path)
                     VALUES (?,?,'fixture.xlf','xliff','fixture.xlf')",
                    rusqlite::params![file.to_string(), project.to_string()],
                )
                .unwrap();
            }
            let tm_repo = TmRepository::new(&db);
            let tm = TranslationMemory::new_master("Donor TM".to_string(), en(), fr());
            tm_repo.create_tm(&tm).unwrap();
            let tu = TranslationUnit::new(tm.id, en(), fr(), "Hello".into(), donor_target.into());
            tm_repo.add_tu(&tu).unwrap();
            Fixture { db, project, file, tm: tm.id }
        }

        /// Test setup writes the pair explicitly; nothing derives it.
        fn seed_segment(fixture: &Fixture, index: u32, state: TargetState) -> Uuid {
            let mut segment = Segment::new(fixture.file, fixture.project, index, "Hello".into());
            segment.set_target_state(state);
            segment.status = SegmentStatus::Draft;
            SegmentRepository::new(&fixture.db).create_segment(&segment).unwrap();
            segment.id
        }

        fn pair(fixture: &Fixture, id: Uuid) -> (String, bool) {
            let segment = SegmentRepository::new(&fixture.db)
                .get_segment(&id)
                .unwrap()
                .unwrap();
            (segment.target, segment.target_present)
        }

        #[test]
        fn present_empty_recipient_is_protected_and_absent_recipient_is_filled() {
            let fixture = fixture("Bonjour");
            let absent = seed_segment(&fixture, 0, TargetState::absent());
            let present_empty = seed_segment(&fixture, 1, TargetState::present(String::new()));
            let translated = seed_segment(&fixture, 2, TargetState::present("Salut".into()));

            let result = pretranslate_project(
                &fixture.db,
                fixture.project,
                &[fixture.tm],
                &PreTranslationSettings::default(),
            )
            .unwrap();

            assert_eq!(pair(&fixture, absent), ("Bonjour".to_string(), true));
            assert_eq!(
                pair(&fixture, present_empty),
                (String::new(), true),
                "a deliberately blanked line is a present target and not a recipient"
            );
            assert_eq!(pair(&fixture, translated), ("Salut".to_string(), true));
            assert_eq!(result.processed_segments, 1);
            assert_eq!(result.skipped_segments, 2);
        }

        #[test]
        fn donor_without_target_text_is_refused() {
            let fixture = fixture("");
            let absent = seed_segment(&fixture, 0, TargetState::absent());

            let result = pretranslate_project(
                &fixture.db,
                fixture.project,
                &[fixture.tm],
                &PreTranslationSettings::default(),
            )
            .unwrap();

            assert_eq!(
                pair(&fixture, absent),
                (String::new(), false),
                "an empty-target unit must never be applied, not even as (\"\", true)"
            );
            assert_eq!(result.processed_segments, 0);
            assert_eq!(result.skipped_segments, 1);
            assert!(result.errors.is_empty());
        }

        #[test]
        fn whitespace_only_donor_is_refused_like_tm_write_admission() {
            let fixture = fixture("   ");
            let absent = seed_segment(&fixture, 0, TargetState::absent());
            pretranslate_project(
                &fixture.db,
                fixture.project,
                &[fixture.tm],
                &PreTranslationSettings::default(),
            )
            .unwrap();
            assert_eq!(pair(&fixture, absent), (String::new(), false));
        }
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

#[cfg(test)]
mod link_and_usage_tests {
    //! L04-06 items 3 and 5: pre-translation resolves the project's memories
    //! from `project_tm_links`, and applying a match records the use.

    use super::*;

    use crate::db::test_support::{insert_test_file, insert_test_project};
    use crate::db::{SegmentRepository, TmRepository};
    use crate::models::{LanguageCode, Segment, TmType, TranslationMemory, TranslationUnit};

    /// A project with one absent-target segment, and a linked project memory
    /// holding an exact match for it. Returns `(db, project, tm, tu, segment)`.
    fn fixture() -> (Arc<Database>, Uuid, Uuid, Uuid, Uuid) {
        let db = Arc::new(Database::in_memory().unwrap());
        let project_id = insert_test_project(&db);
        let file_id = insert_test_file(&db, &project_id);

        let mut tm = TranslationMemory::new_master(
            "Project".to_string(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
        );
        tm.tm_type = TmType::Project;
        let tm_repo = TmRepository::new(&db);
        tm_repo.create_tm(&tm).unwrap();
        let tu = TranslationUnit::new(
            tm.id,
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
            "きらい".to_string(),
            "I hate you.".to_string(),
        );
        tm_repo.add_tu(&tu).unwrap();

        let segment = Segment::new(file_id, project_id, 0, "きらい".to_string());
        SegmentRepository::new(&db)
            .bulk_insert_segments(std::slice::from_ref(&segment))
            .unwrap();

        (db, project_id, tm.id, tu.id, segment.id)
    }

    fn usage_count(db: &Database, tu_id: &Uuid) -> i64 {
        db.get()
            .unwrap()
            .query_row(
                "SELECT usage_count FROM translation_units WHERE id = ?",
                [tu_id.to_string()],
                |row| row.get(0),
            )
            .unwrap()
    }

    fn target_of(db: &Database, segment_id: &Uuid) -> (String, bool) {
        db.get()
            .unwrap()
            .query_row(
                "SELECT target, target_present FROM segments WHERE id = ?",
                [segment_id.to_string()],
                |row| Ok((row.get(0)?, row.get::<_, i64>(1)? != 0)),
            )
            .unwrap()
    }

    /// Item 3: the caller names no memory, and pre-translation uses the
    /// project's links rather than nothing.
    #[test]
    fn pretranslation_with_no_named_memories_uses_the_projects_links() {
        let (db, project, tm, _, segment) = fixture();
        crate::services::project_resources::link_tm(&db, &project, &tm, None, false).unwrap();

        let result = pretranslate_project(&db, project, &[], &PreTranslationSettings::default())
            .unwrap();

        assert_eq!(result.processed_segments, 1, "{result:?}");
        assert_eq!(result.exact_matches, 1);
        assert_eq!(target_of(&db, &segment), ("I hate you.".to_string(), true));
    }

    #[test]
    fn pretranslation_with_no_links_and_no_named_memories_applies_nothing() {
        let (db, project, _, _, segment) = fixture();

        let result = pretranslate_project(&db, project, &[], &PreTranslationSettings::default())
            .unwrap();

        assert_eq!(result.processed_segments, 0, "{result:?}");
        assert_eq!(result.skipped_segments, 1);
        assert_eq!(target_of(&db, &segment), (String::new(), false));
    }

    /// Item 5: `usage_count` is in the `ORDER BY` of both retrieval queries
    /// and had never been incremented by anything. Applying a match through
    /// pre-translation records the use exactly once.
    #[test]
    fn applying_a_match_records_the_use_exactly_once() {
        let (db, project, tm, tu, _) = fixture();
        crate::services::project_resources::link_tm(&db, &project, &tm, None, false).unwrap();
        assert_eq!(usage_count(&db, &tu), 0, "nothing has used it yet");

        pretranslate_project(&db, project, &[], &PreTranslationSettings::default()).unwrap();
        assert_eq!(usage_count(&db, &tu), 1);

        // A second run finds the target present and skips it, so nothing is
        // applied and nothing is counted.
        let second =
            pretranslate_project(&db, project, &[], &PreTranslationSettings::default()).unwrap();
        assert_eq!(second.processed_segments, 0);
        assert_eq!(usage_count(&db, &tu), 1, "a skipped segment is not a use");
    }

    /// A match the settings refuse is not a use.
    #[test]
    fn a_match_that_is_not_applied_is_not_a_use() {
        let (db, project, tm, tu, _) = fixture();
        crate::services::project_resources::link_tm(&db, &project, &tm, None, false).unwrap();

        pretranslate_project(
            &db,
            project,
            &[],
            &PreTranslationSettings {
                apply_exact_matches: false,
                ..PreTranslationSettings::default()
            },
        )
        .unwrap();

        assert_eq!(usage_count(&db, &tu), 0);
    }
}
