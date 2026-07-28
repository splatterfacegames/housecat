//! Translation-memory match lookup.
//!
//! The desktop shell (`find_tm_matches` / `concordance_search` Tauri commands)
//! and the headless CLI (`tm matches` / `tm concordance`) both used to build a
//! [`TmEngine`] and a [`TmContext`] by hand, which let their behavior drift.
//! Both now call through this module, so there is exactly one definition of
//! what a TM lookup means.
//!
//! The match hierarchy itself — 102% (preceding + following context), 101%
//! (preceding context), 100% exact with Master TM prioritized, then fuzzy at
//! the [`DEFAULT_FUZZY_THRESHOLD`] — lives in [`TmEngine::find_matches`] and is
//! deliberately not reimplemented here. This module only assembles the inputs.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::{TmContext, TmEngine, TmEngineConfig, TmEngineError, VoiceLookup};
use crate::db::{CharacterRepository, Database, DbError, ProjectRepository, SegmentRepository};
use crate::models::{LanguageCode, LanguageError, Segment, VoiceScope};

// Re-exported so callers need only one import to name a lookup and its result.
pub use crate::models::{TmMatch, TranslationUnit};

/// Fuzzy match threshold used when a caller does not specify one.
pub const DEFAULT_FUZZY_THRESHOLD: u8 = 75;

/// Maximum number of matches returned from a lookup.
pub const DEFAULT_MAX_RESULTS: usize = 10;

/// Maximum number of concordance hits returned when a caller does not specify.
pub const DEFAULT_CONCORDANCE_LIMIT: usize = 50;

/// A request for TM matches against one segment.
///
/// `preceding_source` and `following_source` are the source texts of the
/// segments either side of the one being looked up; they are what makes a
/// 101% or 102% context match possible, so callers that have them should
/// always pass them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TmMatchQuery {
    /// Source text of the segment being looked up.
    pub source_text: String,
    /// Source language code (e.g. `"en"`).
    pub source_lang: String,
    /// Target language code (e.g. `"ja"`).
    pub target_lang: String,
    /// TMs to search, as UUID strings.
    pub tm_ids: Vec<String>,
    /// Project the lookup is running in, as a UUID string.
    pub project_id: String,
    /// Source text of the preceding segment (enables 101%/102% matches).
    #[serde(default)]
    pub preceding_source: Option<String>,
    /// Source text of the following segment (enables 102% matches).
    #[serde(default)]
    pub following_source: Option<String>,
    /// Fuzzy threshold override; [`DEFAULT_FUZZY_THRESHOLD`] when `None`.
    #[serde(default)]
    pub fuzzy_threshold: Option<u8>,
    /// Segment being looked up, as a UUID string. When present *and* the
    /// project has `voice.enabled`, its speaker and phase are resolved into a
    /// [`VoiceScope`] and the lookup becomes voice-aware.
    #[serde(default)]
    pub segment_id: Option<String>,
    /// Voice scope stated outright, bypassing segment resolution. Takes
    /// precedence over [`Self::segment_id`]; useful for callers that know the
    /// scope but have no segment row (agents, previews, tests).
    #[serde(default)]
    pub voice_scope: Option<VoiceScope>,
}

/// A concordance (full-text) search across one or more TMs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConcordanceQuery {
    /// Text to search for.
    pub query: String,
    /// Source language code.
    pub source_lang: String,
    /// Target language code.
    pub target_lang: String,
    /// TMs to search, as UUID strings.
    pub tm_ids: Vec<String>,
    /// Result cap; [`DEFAULT_CONCORDANCE_LIMIT`] when `None`.
    #[serde(default)]
    pub limit: Option<usize>,
}

/// Errors from a TM lookup.
///
/// Every variant is `transparent`: callers surface these to a UI or a shell as
/// `e.to_string()`, and the wrapped errors already describe themselves. Adding
/// a prefix here would change strings the desktop app already displays.
#[derive(Debug, thiserror::Error)]
pub enum TmMatchError {
    /// A source or target language code was not valid.
    #[error(transparent)]
    Language(#[from] LanguageError),

    /// A TM ID or the project ID was not a valid UUID.
    #[error(transparent)]
    InvalidId(#[from] uuid::Error),

    /// The underlying TM engine failed.
    #[error(transparent)]
    Engine(#[from] TmEngineError),

    /// A repository call made while resolving voice scope failed.
    #[error(transparent)]
    Database(#[from] DbError),
}

impl TmMatchQuery {
    /// The threshold this query will actually run at.
    pub fn effective_threshold(&self) -> u8 {
        self.fuzzy_threshold.unwrap_or(DEFAULT_FUZZY_THRESHOLD)
    }
}

impl ConcordanceQuery {
    /// The result cap this query will actually run at.
    pub fn effective_limit(&self) -> usize {
        self.limit.unwrap_or(DEFAULT_CONCORDANCE_LIMIT)
    }
}

/// Parse UUID strings, rejecting the whole request if any one is malformed.
///
/// Strict on purpose: a typo'd TM ID silently searching fewer TMs than the
/// user asked for produces "no match found" for text that is in fact in the
/// TM, which is worse than an error.
fn parse_ids(ids: &[String]) -> Result<Vec<Uuid>, TmMatchError> {
    ids.iter()
        .map(|id| Uuid::parse_str(id).map_err(TmMatchError::from))
        .collect()
}

/// Turns segments into the portable text keys the TM stores.
///
/// A segment carries `speaker_id` and `phase_id` as foreign keys; a translation
/// unit carries `characters.key` and `character_phases.key` as free text,
/// because a TU outlives any project's character rows. This is the join between
/// the two, and it caches, because pre-translation resolves a scope for every
/// segment in a project and the same handful of characters recur throughout.
///
/// Note: this duplicates what `services::voice::scope_for_segment` will be once
/// step B4/B5 lands that module. It is deliberately `pub(crate)` and privately
/// named so that switching the two call sites over to the voice service later is
/// a delete, not a merge.
pub(crate) struct VoiceScopeResolver<'a> {
    db: &'a Arc<Database>,
    character_keys: HashMap<Uuid, Option<String>>,
    phase_keys: HashMap<Uuid, Option<String>>,
}

impl<'a> VoiceScopeResolver<'a> {
    pub(crate) fn new(db: &'a Arc<Database>) -> Self {
        Self {
            db,
            character_keys: HashMap::new(),
            phase_keys: HashMap::new(),
        }
    }

    /// The voice scope of one segment.
    ///
    /// A segment with no attributed speaker resolves to [`VoiceScope::none`],
    /// which [`VoiceScope::compare`] treats as "no voice to violate" — so an
    /// unattributed segment behaves exactly as it did before Milestone B. A
    /// dangling `speaker_id` or `phase_id` likewise resolves to absence rather
    /// than to a guess.
    pub(crate) fn scope_for_segment(&mut self, segment: &Segment) -> Result<VoiceScope, DbError> {
        let Some(speaker_id) = segment.speaker_id else {
            return Ok(VoiceScope::none());
        };

        let repo = CharacterRepository::new(self.db);

        let character_key = match self.character_keys.get(&speaker_id) {
            Some(cached) => cached.clone(),
            None => {
                let key = repo.get_character(&speaker_id)?.map(|c| c.key);
                self.character_keys.insert(speaker_id, key.clone());
                key
            }
        };

        // No character key means no scope at all: a phase without a character is
        // meaningless, and `VoiceScope::compare` treats such a pair as a
        // conflict rather than as neutral.
        let Some(character_key) = character_key else {
            return Ok(VoiceScope::none());
        };

        let phase_key = match segment.phase_id {
            None => None,
            Some(phase_id) => match self.phase_keys.get(&phase_id) {
                Some(cached) => cached.clone(),
                None => {
                    let key = repo.get_phase(&phase_id)?.map(|p| p.key);
                    self.phase_keys.insert(phase_id, key.clone());
                    key
                }
            },
        };

        Ok(VoiceScope {
            character_key: Some(character_key),
            phase_key,
        })
    }
}

/// Decide whether this lookup is voice-aware, and at what scope.
///
/// Two short circuits, in this order, and both matter:
///
/// 1. A query carrying neither `segment_id` nor `voice_scope` is a caller that
///    predates Milestone B. It returns before touching the database, so such a
///    lookup issues exactly the queries it issued before — not one more.
/// 2. `ProjectSettings.voice.enabled` is `false` by default, and while it is
///    false no scope query is issued either.
fn resolve_voice(
    db: &Arc<Database>,
    query: &TmMatchQuery,
    project_id: Uuid,
) -> Result<Option<VoiceLookup>, TmMatchError> {
    if query.segment_id.is_none() && query.voice_scope.is_none() {
        return Ok(None);
    }

    let settings = ProjectRepository::new(db)
        .get_project(&project_id)?
        .map(|p| p.settings.voice)
        .unwrap_or_default();

    if !settings.enabled {
        return Ok(None);
    }

    let scope = match &query.voice_scope {
        Some(scope) => scope.clone(),
        None => {
            // Unwrap-free: short circuit 1 established that at least one of the
            // two is set, and `voice_scope` is `None` on this arm.
            let Some(segment_id) = query.segment_id.as_deref() else {
                return Ok(None);
            };
            let segment_uuid = Uuid::parse_str(segment_id)?;
            match SegmentRepository::new(db).get_segment(&segment_uuid)? {
                Some(segment) => VoiceScopeResolver::new(db).scope_for_segment(&segment)?,
                // An unknown or stale segment id resolves to absence, never to
                // a guess, and never to an error that would fail the lookup.
                None => VoiceScope::none(),
            }
        }
    };

    Ok(Some(VoiceLookup {
        scope,
        out_of_scope_penalty: settings.out_of_scope_penalty,
    }))
}

/// Find TM matches for a segment.
///
/// Returns matches ordered by the product's hierarchy: 102% context-double,
/// then 101% context-single, then 100% exact, then out-of-voice exact, then
/// fuzzy — each tier ordered by descending score — capped at
/// [`DEFAULT_MAX_RESULTS`].
pub fn find_matches(
    db: &Arc<Database>,
    query: &TmMatchQuery,
) -> Result<Vec<TmMatch>, TmMatchError> {
    let source = LanguageCode::new(&query.source_lang)?;
    let target = LanguageCode::new(&query.target_lang)?;
    let tm_uuids = parse_ids(&query.tm_ids)?;
    let project_uuid = Uuid::parse_str(&query.project_id)?;

    let config = TmEngineConfig {
        fuzzy_threshold: query.effective_threshold(),
        ..Default::default()
    };
    let engine = TmEngine::new(Arc::clone(db), config);

    let context = TmContext {
        preceding_source: query.preceding_source.clone(),
        following_source: query.following_source.clone(),
        project_id: project_uuid,
        include_project_tm: true,
        fuzzy_threshold: query.fuzzy_threshold,
        max_results: Some(DEFAULT_MAX_RESULTS),
        voice: resolve_voice(db, query, project_uuid)?,
    };

    let matches = engine.find_matches(&query.source_text, &source, &target, &tm_uuids, &context)?;
    Ok(matches)
}

/// Search TM source and target text for a substring.
pub fn concordance_search(
    db: &Arc<Database>,
    query: &ConcordanceQuery,
) -> Result<Vec<TranslationUnit>, TmMatchError> {
    let source = LanguageCode::new(&query.source_lang)?;
    let target = LanguageCode::new(&query.target_lang)?;
    let tm_uuids = parse_ids(&query.tm_ids)?;

    let engine = TmEngine::new(Arc::clone(db), TmEngineConfig::default());

    let results = engine.concordance_search(
        &query.query,
        &source,
        &target,
        &tm_uuids,
        query.effective_limit(),
    )?;
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::db::TmRepository;
    use crate::models::{
        LanguageCode, Project, TmMatchType, TranslationMemory, TranslationUnit, VoiceSettings,
    };

    fn query() -> TmMatchQuery {
        TmMatchQuery {
            source_text: "Hello".into(),
            source_lang: "en".into(),
            target_lang: "ja".into(),
            tm_ids: Vec::new(),
            project_id: Uuid::nil().to_string(),
            preceding_source: None,
            following_source: None,
            fuzzy_threshold: None,
            segment_id: None,
            voice_scope: None,
        }
    }

    #[test]
    fn threshold_defaults_to_seventy_five() {
        assert_eq!(query().effective_threshold(), 75);
    }

    #[test]
    fn threshold_override_is_respected() {
        let q = TmMatchQuery {
            fuzzy_threshold: Some(90),
            ..query()
        };
        assert_eq!(q.effective_threshold(), 90);
    }

    #[test]
    fn concordance_limit_defaults_to_fifty() {
        let q = ConcordanceQuery {
            query: "cat".into(),
            source_lang: "en".into(),
            target_lang: "ja".into(),
            tm_ids: Vec::new(),
            limit: None,
        };
        assert_eq!(q.effective_limit(), 50);
        assert_eq!(
            ConcordanceQuery {
                limit: Some(5),
                ..q
            }
            .effective_limit(),
            5
        );
    }

    #[test]
    fn parse_ids_rejects_a_malformed_id() {
        let good = Uuid::new_v4().to_string();
        assert_eq!(parse_ids(&[good.clone()]).unwrap().len(), 1);
        assert!(parse_ids(&[good, "not-a-uuid".into()]).is_err());
    }

    #[test]
    fn parse_ids_accepts_an_empty_list() {
        assert!(parse_ids(&[]).unwrap().is_empty());
    }

    /// The IPC surface is unchanged: a payload from a frontend that knows
    /// nothing about voice still deserializes, with both new fields absent.
    #[test]
    fn a_query_without_voice_fields_still_deserializes() {
        let q: TmMatchQuery = serde_json::from_value(serde_json::json!({
            "source_text": "Hello",
            "source_lang": "en",
            "target_lang": "ja",
            "tm_ids": [],
            "project_id": Uuid::nil().to_string(),
        }))
        .unwrap();

        assert!(q.segment_id.is_none());
        assert!(q.voice_scope.is_none());
    }

    // ---------------------------------------------------------
    // The config backward-compatibility guarantee, end to end.
    // ---------------------------------------------------------

    /// One project and one TM holding the same source twice: scoped to Miyako's
    /// phase 1, and voice-neutral. Returns the db, the project and the TM.
    fn voice_fixture(voice: VoiceSettings) -> (Arc<Database>, Project, TranslationMemory) {
        let db = Arc::new(Database::in_memory().unwrap());

        let mut project = Project::new(
            "Tokimeki".to_string(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
            ".".into(),
        );
        project.settings.voice = voice;
        ProjectRepository::new(&db).create_project(&project).unwrap();

        let tm_repo = TmRepository::new(&db);
        let tm = TranslationMemory::new_master(
            "Master".to_string(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
        );
        tm_repo.create_tm(&tm).unwrap();

        let mut scoped = TranslationUnit::new(
            tm.id,
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
            "きらい".to_string(),
            "I don't like it...".to_string(),
        );
        scoped.voice_character_key = Some("miyako".to_string());
        scoped.voice_phase_key = Some("p1-shy".to_string());
        tm_repo.add_tu(&scoped).unwrap();

        (db, project, tm)
    }

    fn scoped_query(project: &Project, tm: &TranslationMemory) -> TmMatchQuery {
        TmMatchQuery {
            source_text: "きらい".into(),
            source_lang: "ja-JP".into(),
            target_lang: "en-US".into(),
            tm_ids: vec![tm.id.to_string()],
            project_id: project.id.to_string(),
            preceding_source: None,
            following_source: None,
            fuzzy_threshold: None,
            segment_id: None,
            voice_scope: Some(VoiceScope::new("miyako", "p3-yandere")),
        }
    }

    /// With `voice.enabled == false` — the default — a query that explicitly
    /// asks for a conflicting scope is still not demoted. The setting wins.
    #[test]
    fn voice_disabled_in_settings_demotes_nothing() {
        let (db, project, tm) = voice_fixture(VoiceSettings::default());
        assert!(!project.settings.voice.enabled, "off by default");

        let matches = find_matches(&db, &scoped_query(&project, &tm)).unwrap();

        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].match_type, TmMatchType::Exact);
        assert_eq!(matches[0].score, 100);
    }

    /// Switching it on is what makes the same lookup demote.
    #[test]
    fn voice_enabled_in_settings_demotes_an_out_of_voice_exact() {
        let (db, project, tm) = voice_fixture(VoiceSettings {
            enabled: true,
            ..VoiceSettings::default()
        });

        let matches = find_matches(&db, &scoped_query(&project, &tm)).unwrap();

        assert_eq!(matches.len(), 1, "demoted, not dropped");
        assert_eq!(matches[0].match_type, TmMatchType::ExactOutOfVoice);
        assert_eq!(matches[0].score, 85);
        assert_eq!(matches[0].original_score, Some(100));
    }

    /// A query with neither voice field is a pre-Milestone-B caller and must be
    /// unaffected even with voice switched on for the project.
    #[test]
    fn a_query_with_no_voice_fields_is_unaffected_by_enabled_voice() {
        let (db, project, tm) = voice_fixture(VoiceSettings {
            enabled: true,
            ..VoiceSettings::default()
        });

        let matches = find_matches(
            &db,
            &TmMatchQuery {
                voice_scope: None,
                ..scoped_query(&project, &tm)
            },
        )
        .unwrap();

        assert_eq!(matches[0].match_type, TmMatchType::Exact);
        assert_eq!(matches[0].score, 100);
    }

    /// A segment id that no longer exists resolves to absence, not to an error
    /// and not to a guess.
    #[test]
    fn an_unknown_segment_id_resolves_to_an_unscoped_lookup() {
        let (db, project, tm) = voice_fixture(VoiceSettings {
            enabled: true,
            ..VoiceSettings::default()
        });

        let matches = find_matches(
            &db,
            &TmMatchQuery {
                voice_scope: None,
                segment_id: Some(Uuid::new_v4().to_string()),
                ..scoped_query(&project, &tm)
            },
        )
        .unwrap();

        assert_eq!(matches[0].match_type, TmMatchType::Exact);
    }
}
