//! Translation Memory Engine

use std::sync::Arc;
use uuid::Uuid;

use crate::db::{Database, TmRepository};
use crate::models::{
    DiffResult, DiffOp, DiffOpType, LanguageCode, TmMatch, TmMatchType, TmSourceType, TranslationUnit, VoiceCompat,
    VoiceScope};

use super::context::ContextMatcher;
use super::fuzzy::{DiffType, FuzzyConfig, FuzzyMatcher};

/// TM Engine configuration
#[derive(Debug, Clone)]
pub struct TmEngineConfig {
    /// Fuzzy match threshold (50-99)
    pub fuzzy_threshold: u8,
    /// Maximum results to return
    pub max_results: usize,
    /// Batch size for fuzzy matching
    pub fuzzy_batch_size: usize,
}

impl Default for TmEngineConfig {
    fn default() -> Self {
        Self {
            fuzzy_threshold: 75,
            max_results: 10,
            fuzzy_batch_size: 1000,
        }
    }
}

/// Context for TM lookup
#[derive(Debug, Clone)]
pub struct TmContext {
    /// Preceding segment source text
    pub preceding_source: Option<String>,
    /// Following segment source text
    pub following_source: Option<String>,
    /// Project ID
    pub project_id: Uuid,
    /// Whether to include client/project TM
    pub include_project_tm: bool,
    /// Fuzzy threshold override
    pub fuzzy_threshold: Option<u8>,
    /// Maximum results
    pub max_results: Option<usize>,
    /// Voice scope to judge matches against.
    ///
    /// `None` — the default for every caller predating the voice model, and for
    /// every project with `voice.enabled == false` — means the engine behaves
    /// exactly as it did before: nothing is demoted and nothing is reordered.
    pub voice: Option<VoiceLookup>,
}

/// What the engine needs to judge a match's voice, when voice is enabled.
///
/// Optional by design, which is what makes the backward-compatibility
/// guarantee cheap to honour: a caller whose project has `voice.enabled ==
/// false` passes `None` and no scope comparison is ever made.
#[derive(Debug, Clone)]
pub struct VoiceLookup {
    /// Voice scope of the segment being looked up.
    pub scope: VoiceScope,
    /// Subtracted from 100 when an exact match is out of voice.
    pub out_of_scope_penalty: u8,
}

/// TM Engine - core TM matching logic
pub struct TmEngine {
    db: Arc<Database>,
    config: TmEngineConfig,
    context_matcher: ContextMatcher,
}

impl TmEngine {
    pub fn new(db: Arc<Database>, config: TmEngineConfig) -> Self {
        Self {
            db,
            config,
            context_matcher: ContextMatcher::new(),
        }
    }

    /// Find TM matches for a segment
    pub fn find_matches(
        &self,
        source_text: &str,
        source_lang: &LanguageCode,
        target_lang: &LanguageCode,
        tm_ids: &[Uuid],
        context: &TmContext,
    ) -> Result<Vec<TmMatch>, TmEngineError> {
        if tm_ids.is_empty() || source_text.is_empty() {
            return Ok(Vec::new());
        }

        let repo = TmRepository::new(&self.db);
        let mut all_matches = Vec::new();

        let threshold = context.fuzzy_threshold.unwrap_or(self.config.fuzzy_threshold);
        let max_results = context.max_results.unwrap_or(self.config.max_results);

        // 1. Check for context matches (102%, 101%)
        if context.preceding_source.is_some() {
            let source_hash = crate::models::translation_unit::hash_text(
                &crate::models::translation_unit::normalize_text(source_text)
            );
            
            if let Some(ref prev) = context.preceding_source {
                let prev_hash = crate::models::translation_unit::hash_text(
                    &crate::models::translation_unit::normalize_text(prev)
                );
                
                // Look for context matches
                let context_tus = repo.find_by_context_hash(
                    tm_ids,
                    source_hash,
                    prev_hash,
                    source_lang.as_str(),
                    target_lang.as_str(),
                )?;

                let context_matches = self.context_matcher.find_context_matches(
                    &context_tus,
                    source_text,
                    context.preceding_source.as_deref(),
                    context.following_source.as_deref(),
                    false, // TODO: determine from TM type
                );

                all_matches.extend(context_matches);
            }
        }

        // 2. Check for exact matches (100%)
        let source_hash = crate::models::translation_unit::hash_text(
            &crate::models::translation_unit::normalize_text(source_text)
        );
        
        let exact_tus = repo.find_by_hash(
            tm_ids,
            source_hash,
            source_lang.as_str(),
            target_lang.as_str(),
        )?;

        for tu in exact_tus {
            // Skip if already added as context match
            if all_matches.iter().any(|m| m.tu.id == tu.id) {
                continue;
            }

            // The only voice judgement in the engine, and it defers entirely
            // to VoiceScope::compare. Legacy data cannot be demoted: a
            // pre-existing TU has NULL voice keys and a pre-migration segment
            // has no speaker, and either makes the comparison something other
            // than OutOfScope.
            let out_of_voice_penalty = context.voice.as_ref().and_then(|voice| {
                (VoiceScope::compare(&voice.scope, &tu.voice_scope())
                    == VoiceCompat::OutOfScope)
                    .then_some(voice.out_of_scope_penalty)
            });

            let (score, match_type, original_score, penalty_applied) = match out_of_voice_penalty {
                // Demoted, not dropped: the translator still sees that the
                // words match, and original_score keeps the 100 that was earned.
                Some(penalty) => (
                    100u8.saturating_sub(penalty),
                    TmMatchType::ExactOutOfVoice,
                    Some(100),
                    Some(penalty),
                ),
                None => (100, TmMatchType::Exact, None, None),
            };

            all_matches.push(TmMatch {
                tu,
                score,
                match_type,
                differences: None,
                from_project_tm: false,
                original_score,
                penalty_applied,
                tm_source: None,
            });
        }

        // 3. Check for fuzzy matches (< 100%)
        if threshold < 100 && all_matches.len() < max_results {
            let fuzzy_matches = self.find_fuzzy_matches(
                source_text,
                source_lang,
                target_lang,
                tm_ids,
                threshold,
                max_results - all_matches.len(),
            )?;

            // Filter out any that are already in matches
            for fm in fuzzy_matches {
                if !all_matches.iter().any(|m| m.tu.id == fm.tu.id) {
                    all_matches.push(fm);
                }
            }
        }

        // Context > exact > out-of-voice exact > fuzzy, then by score, then by
        // how well the voice fits. The tiebreak is constant when voice is off,
        // so a stable sort leaves that ordering exactly as it was.
        all_matches.sort_by(|a, b| {
            a.match_type
                .sort_rank()
                .cmp(&b.match_type.sort_rank())
                .then(b.score.cmp(&a.score))
                .then(
                    voice_tiebreak(a, context.voice.as_ref())
                        .cmp(&voice_tiebreak(b, context.voice.as_ref())),
                )
        });

        // Limit results
        all_matches.truncate(max_results);

        // Every match says which kind of memory it came from, so a client
        // TM's match can be shown as quarantined.
        let mut origins: std::collections::HashMap<Uuid, Option<TmSourceType>> = std::collections::HashMap::new();
        for found in &mut all_matches {
            let origin = match origins.get(&found.tu.tm_id) {
                Some(origin) => *origin,
                None => {
                    let origin = repo.get_tm(&found.tu.tm_id)?.map(|tm| tm.tm_type.match_origin());
                    origins.insert(found.tu.tm_id, origin);
                    origin
                }
            };
            found.tm_source = origin;
        }

        Ok(all_matches)
    }

    /// Find fuzzy matches
    fn find_fuzzy_matches(
        &self,
        source_text: &str,
        source_lang: &LanguageCode,
        target_lang: &LanguageCode,
        tm_ids: &[Uuid],
        threshold: u8,
        max_results: usize,
    ) -> Result<Vec<TmMatch>, TmEngineError> {
        let repo = TmRepository::new(&self.db);
        let mut all_tus = Vec::new();
        let mut offset = 0;

        // Load TUs in batches
        loop {
            let batch = repo.get_tus_for_fuzzy(
                tm_ids,
                source_lang.as_str(),
                target_lang.as_str(),
                offset,
                self.config.fuzzy_batch_size,
            )?;

            if batch.is_empty() {
                break;
            }

            all_tus.extend(batch);
            offset += self.config.fuzzy_batch_size;

            // Limit total TUs to prevent memory issues
            if all_tus.len() > 100_000 {
                break;
            }
        }

        if all_tus.is_empty() {
            return Ok(Vec::new());
        }

        // Create candidates list
        let candidates: Vec<String> = all_tus.iter().map(|tu| tu.source.clone()).collect();

        // Configure fuzzy matcher with current threshold
        let fuzzy_config = FuzzyConfig {
            threshold,
            max_results,
            ..Default::default()
        };
        let matcher = FuzzyMatcher::new(fuzzy_config);

        // Find matches
        let fuzzy_results = matcher.find_matches(source_text, &candidates);

        // Convert to TmMatch
        let matches: Vec<TmMatch> = fuzzy_results
            .into_iter()
            .filter(|fm| fm.score < 100) // Exclude exact matches
            .map(|fm| {
                let tu = all_tus[fm.index].clone();
                let differences = fm.diff.map(|diff| {
                    let diff_html = diff.iter().map(|t| {
                        match t.diff_type {
                            DiffType::Equal => t.text.clone(),
                            DiffType::Insert => format!("<ins>{}</ins>", t.text),
                            DiffType::Delete => format!("<del>{}</del>", t.text),
                        }
                    }).collect::<Vec<_>>().join(" ");

                    DiffResult {
                        operations: diff.into_iter().map(|t| DiffOp {
                            op_type: match t.diff_type {
                                DiffType::Equal => DiffOpType::Equal,
                                DiffType::Insert => DiffOpType::Insert,
                                DiffType::Delete => DiffOpType::Delete,
                            },
                            text: t.text,
                        }).collect(),
                        diff_html,
                    }
                });

                TmMatch {
                    tu,
                    score: fm.score,
                    match_type: TmMatchType::Fuzzy,
                    differences,
                    from_project_tm: false,
                    original_score: None,
                    penalty_applied: None,
                    tm_source: None,
                }
            })
            .collect();

        Ok(matches)
    }

    /// Concordance search
    pub fn concordance_search(
        &self,
        query: &str,
        source_lang: &LanguageCode,
        target_lang: &LanguageCode,
        tm_ids: &[Uuid],
        limit: usize,
    ) -> Result<Vec<TranslationUnit>, TmEngineError> {
        let repo = TmRepository::new(&self.db);
        let results = repo.concordance_search(
            tm_ids,
            query,
            source_lang.as_str(),
            target_lang.as_str(),
            limit,
        )?;
        Ok(results)
    }

    /// Add TU to TM
    pub fn add_tu(&self, tu: &TranslationUnit) -> Result<(), TmEngineError> {
        let repo = TmRepository::new(&self.db);
        repo.add_tu(tu)?;
        Ok(())
    }

    /// Update TU
    pub fn update_tu(&self, tu: &TranslationUnit) -> Result<(), TmEngineError> {
        let repo = TmRepository::new(&self.db);
        repo.update_tu(tu)?;
        Ok(())
    }

    /// Record TU usage
    pub fn record_tu_usage(&self, tu_id: &Uuid) -> Result<(), TmEngineError> {
        let repo = TmRepository::new(&self.db);
        repo.record_tu_usage(tu_id)?;
        Ok(())
    }
}

/// TM Engine errors
#[derive(Debug, thiserror::Error)]
pub enum TmEngineError {
    #[error("Database error: {0}")]
    Database(#[from] crate::db::DbError),

    #[error("Invalid configuration: {0}")]
    InvalidConfig(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::models::{TranslationMemory, VoiceSettings};

    #[test]
    fn test_tm_engine_config() {
        let config = TmEngineConfig::default();
        assert_eq!(config.fuzzy_threshold, 75);
        assert_eq!(config.max_results, 10);
    }

    // =====================================================================
    // The Miyako test — B6's gate.
    //
    // One TM holding the same source three times: scoped to Miyako's phase 1,
    // scoped to her phase 3, and voice-neutral. A 100% match from a character's
    // phase 1 must not auto-apply to her phase 3; that is the entire reason
    // this feature exists.
    // =====================================================================

    const SOURCE: &str = "きらい";

    fn ja() -> LanguageCode {
        LanguageCode::new_unchecked("ja-JP")
    }

    fn en() -> LanguageCode {
        LanguageCode::new_unchecked("en-US")
    }

    /// One TM holding the same source three times, at three different scopes.
    /// Returns the engine, the TM id, and the ids of the (phase-1, phase-3,
    /// voice-neutral) TUs.
    fn miyako_corpus() -> (TmEngine, Uuid, Uuid, Uuid, Uuid) {
        let db = Arc::new(Database::in_memory().unwrap());
        let repo = TmRepository::new(&db);

        let tm = TranslationMemory::new_master("Miyako TM".to_string(), ja(), en());
        repo.create_tm(&tm).unwrap();

        let mut tus = Vec::new();
        for (target, scope) in [
            ("I don't like it...", VoiceScope::new("miyako", "p1-shy")),
            ("I HATE it.", VoiceScope::new("miyako", "p3-yandere")),
            ("Dislike.", VoiceScope::none()),
        ] {
            let mut tu = TranslationUnit::new(
                tm.id,
                ja(),
                en(),
                SOURCE.to_string(),
                target.to_string(),
            );
            tu.voice_character_key = scope.character_key.clone();
            tu.voice_phase_key = scope.phase_key.clone();
            tus.push(tu);
        }
        repo.bulk_insert_tus(&tus).unwrap();

        let engine = TmEngine::new(Arc::clone(&db), TmEngineConfig::default());
        (engine, tm.id, tus[0].id, tus[1].id, tus[2].id)
    }

    /// A lookup context with no context strings, so only the exact and fuzzy
    /// tiers are exercised.
    fn lookup(voice: Option<VoiceLookup>) -> TmContext {
        TmContext {
            preceding_source: None,
            following_source: None,
            project_id: Uuid::nil(),
            include_project_tm: true,
            fuzzy_threshold: None,
            max_results: Some(10),
            voice,
        }
    }

    /// Every match says what kind of memory it came from; a client TM's
    /// says `client`, so it can be shown as quarantined.
    #[test]
    fn a_match_carries_the_origin_of_its_memory() {
        let db = Arc::new(Database::in_memory().unwrap());
        let repo = TmRepository::new(&db);
        let master = TranslationMemory::new_master("Mine".to_string(), ja(), en());
        let mut client = TranslationMemory::new_master("Theirs".to_string(), ja(), en());
        client.tm_type = crate::models::TmType::Client;
        repo.create_tm(&master).unwrap();
        repo.create_tm(&client).unwrap();
        repo.bulk_insert_tus(&[
            TranslationUnit::new(master.id, ja(), en(), SOURCE.to_string(), "Mine.".to_string()),
            TranslationUnit::new(client.id, ja(), en(), SOURCE.to_string(), "Theirs.".to_string()),
        ])
        .unwrap();
        let engine = TmEngine::new(Arc::clone(&db), TmEngineConfig::default());
        let matches = engine.find_matches(SOURCE, &ja(), &en(), &[master.id, client.id], &lookup(None)).unwrap();
        assert_eq!(matches.len(), 2);
        for found in &matches {
            let expected = if found.tu.tm_id == client.id { TmSourceType::Client } else { TmSourceType::Master };
            assert_eq!(found.tm_source, Some(expected));
        }
        assert!(matches.iter().any(|m| m.tm_source.is_some_and(|origin| origin.is_quarantined())));
    }

    fn voice_for(scope: VoiceScope) -> Option<VoiceLookup> {
        Some(VoiceLookup {
            scope,
            out_of_scope_penalty: VoiceSettings::default().out_of_scope_penalty,
        })
    }

    fn find(engine: &TmEngine, tm_id: Uuid, context: &TmContext) -> Vec<TmMatch> {
        engine
            .find_matches(SOURCE, &ja(), &en(), &[tm_id], context)
            .unwrap()
    }

    fn of<'a>(matches: &'a [TmMatch], tu_id: Uuid) -> &'a TmMatch {
        matches
            .iter()
            .find(|m| m.tu.id == tu_id)
            .expect("every TU with the same source must still be returned")
    }

    /// (a) A phase-3 segment gets `Exact` for the phase-3 TU and
    /// `ExactOutOfVoice` for the phase-1 TU. The phase-1 match is demoted, not
    /// dropped: it is still in the list, still carries its original 100, and is
    /// still visible to the translator.
    #[test]
    fn miyako_phase_three_segment_demotes_the_phase_one_exact() {
        let (engine, tm_id, p1, p3, neutral) = miyako_corpus();

        let matches = find(
            &engine,
            tm_id,
            &lookup(voice_for(VoiceScope::new("miyako", "p3-yandere"))),
        );
        assert_eq!(matches.len(), 3, "demoted, not dropped");

        let in_voice = of(&matches, p3);
        assert_eq!(in_voice.match_type, TmMatchType::Exact);
        assert_eq!(in_voice.score, 100);
        assert_eq!(in_voice.original_score, None);
        assert_eq!(in_voice.penalty_applied, None);

        let out_of_voice = of(&matches, p1);
        assert_eq!(out_of_voice.match_type, TmMatchType::ExactOutOfVoice);
        assert_eq!(out_of_voice.score, 85, "100 - out_of_scope_penalty");
        assert_eq!(out_of_voice.original_score, Some(100));
        assert_eq!(out_of_voice.penalty_applied, Some(15));

        // A voice-neutral TU is usable by anyone and is never demoted.
        let neutral = of(&matches, neutral);
        assert_eq!(neutral.match_type, TmMatchType::Exact);
        assert_eq!(neutral.score, 100);

        // Sort order: both true exacts outrank the demoted one, which still
        // surfaces above where any fuzzy match would appear.
        assert_eq!(matches[2].tu.id, p1);
        assert!(matches[..2].iter().all(|m| m.match_type == TmMatchType::Exact));
    }

    /// A different character is out of voice too, not just a different phase.
    #[test]
    fn miyako_another_characters_exact_is_demoted() {
        let (engine, tm_id, p1, p3, _neutral) = miyako_corpus();

        let matches = find(
            &engine,
            tm_id,
            &lookup(voice_for(VoiceScope::new("kaoru", "p1-shy"))),
        );

        assert_eq!(of(&matches, p1).match_type, TmMatchType::ExactOutOfVoice);
        assert_eq!(of(&matches, p3).match_type, TmMatchType::ExactOutOfVoice);
    }

    /// Same character with the phase merely unconfirmed is not a conflict, so
    /// nothing is demoted. Only an outright voice conflict costs a match.
    #[test]
    fn miyako_with_an_unconfirmed_phase_demotes_nothing() {
        let (engine, tm_id, p1, p3, _neutral) = miyako_corpus();

        let matches = find(
            &engine,
            tm_id,
            &lookup(voice_for(VoiceScope::character("miyako"))),
        );

        assert_eq!(of(&matches, p1).match_type, TmMatchType::Exact);
        assert_eq!(of(&matches, p3).match_type, TmMatchType::Exact);
        assert!(matches.iter().all(|m| m.score == 100));
    }

    /// (b) A segment with no speaker gets plain `Exact` for all three, and
    /// (c) with voice disabled the output is byte-identical.
    ///
    /// Both halves are asserted against the *same* corpus — one where a demotion
    /// would otherwise fire — and the two runs take genuinely different code
    /// paths through the engine (`voice: Some(empty scope)` versus `voice: None`)
    /// yet must serialize to exactly the same bytes.
    #[test]
    fn miyako_speakerless_segment_and_disabled_voice_are_byte_identical() {
        let (engine, tm_id, _p1, _p3, _neutral) = miyako_corpus();

        // (b) Voice on, but the segment has no attributed speaker.
        let speakerless = find(&engine, tm_id, &lookup(voice_for(VoiceScope::none())));

        // (c) Voice off. The query scope that *would* demote is irrelevant
        // because the engine must not even look: this is the pre-Milestone-B
        // behavior, reproduced exactly.
        let disabled = find(&engine, tm_id, &lookup(None));

        for matches in [&speakerless, &disabled] {
            assert_eq!(matches.len(), 3);
            for m in matches.iter() {
                assert_eq!(m.match_type, TmMatchType::Exact);
                assert_eq!(m.score, 100);
                assert_eq!(m.original_score, None);
                assert_eq!(m.penalty_applied, None);
            }
        }

        assert_eq!(
            serde_json::to_string(&speakerless).unwrap(),
            serde_json::to_string(&disabled).unwrap(),
            "voice-disabled output must be byte-identical to the pre-change behavior"
        );
    }

    /// Turning voice off must undo the demotion, not merely soften it. Same
    /// corpus, same demoting query scope, `voice: None`.
    #[test]
    fn disabling_voice_removes_the_demotion_entirely() {
        let (engine, tm_id, p1, _p3, _neutral) = miyako_corpus();

        let enabled = find(
            &engine,
            tm_id,
            &lookup(voice_for(VoiceScope::new("miyako", "p3-yandere"))),
        );
        let disabled = find(&engine, tm_id, &lookup(None));

        assert_eq!(of(&enabled, p1).match_type, TmMatchType::ExactOutOfVoice);
        assert_eq!(of(&disabled, p1).match_type, TmMatchType::Exact);
        assert_ne!(
            serde_json::to_string(&enabled).unwrap(),
            serde_json::to_string(&disabled).unwrap(),
        );
    }

    /// Backward compatibility, data guarantee: a corpus of legacy-shaped TUs
    /// (NULL voice keys) is untouched however tightly the query is scoped.
    #[test]
    fn legacy_voice_neutral_corpus_is_never_demoted() {
        let db = Arc::new(Database::in_memory().unwrap());
        let repo = TmRepository::new(&db);
        let tm = TranslationMemory::new_master("Legacy TM".to_string(), ja(), en());
        repo.create_tm(&tm).unwrap();
        let tu = TranslationUnit::new(tm.id, ja(), en(), SOURCE.to_string(), "Dislike.".into());
        repo.add_tu(&tu).unwrap();

        let engine = TmEngine::new(Arc::clone(&db), TmEngineConfig::default());
        let matches = find(
            &engine,
            tm.id,
            &lookup(voice_for(VoiceScope::new("miyako", "p3-yandere"))),
        );

        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].match_type, TmMatchType::Exact);
        assert_eq!(matches[0].score, 100);
    }

    /// Context matches are in voice by construction and must never be inspected
    /// or reordered. The preceding-context TU here is scoped to phase 1 while
    /// the query is phase 3 — a demotion would fire if the tier were voice-aware
    /// — and it must still come back as a 101% context match at full score.
    #[test]
    fn context_matches_are_untouched_by_voice() {
        let db = Arc::new(Database::in_memory().unwrap());
        let repo = TmRepository::new(&db);
        let tm = TranslationMemory::new_master("Context TM".to_string(), ja(), en());
        repo.create_tm(&tm).unwrap();

        let mut tu = TranslationUnit::with_context(
            tm.id,
            ja(),
            en(),
            SOURCE.to_string(),
            "I don't like it...".to_string(),
            Some("ねえ".to_string()),
            None,
        );
        tu.voice_character_key = Some("miyako".to_string());
        tu.voice_phase_key = Some("p1-shy".to_string());
        repo.add_tu(&tu).unwrap();

        let engine = TmEngine::new(Arc::clone(&db), TmEngineConfig::default());

        let mut context = lookup(voice_for(VoiceScope::new("miyako", "p3-yandere")));
        context.preceding_source = Some("ねえ".to_string());

        let matches = find(&engine, tm.id, &context);

        let best = &matches[0];
        assert_eq!(best.match_type, TmMatchType::ContextSingle);
        assert_eq!(best.score, 101);
        assert_eq!(best.penalty_applied, None);
        assert!(
            !matches
                .iter()
                .any(|m| m.match_type == TmMatchType::ExactOutOfVoice),
            "the same TU must not also come back demoted"
        );
    }
}

/// How well a match's voice fits the query, for ordering within a score tier.
///
/// Constant when the caller supplied no voice, which is what keeps the ordering
/// identical for projects that never enabled it.
fn voice_tiebreak(m: &TmMatch, voice: Option<&VoiceLookup>) -> u8 {
    match m.match_type {
        TmMatchType::ContextDouble | TmMatchType::ContextSingle => 0,
        TmMatchType::Exact | TmMatchType::ExactOutOfVoice | TmMatchType::Fuzzy => match voice {
            None => 0,
            Some(voice) => VoiceScope::compare(&voice.scope, &m.tu.voice_scope()).tiebreak_rank(),
        },
    }
}
