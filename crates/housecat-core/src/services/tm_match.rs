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
use crate::db::{Database, DbError, ProjectRepository, SegmentRepository};
use crate::models::{LanguageCode, LanguageError, Segment, TmSourceType, TmType, VoiceScope};
use crate::services::voice::{self, VoiceError};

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

/// The memories a lookup actually searches.
///
/// A caller that names memories gets exactly those. A caller that names none
/// gets **the project's own**, resolved from `project_tm_links` in priority
/// order — the authority, not `settings.tm_ids`. That is what lets an adapter
/// say "search this project" without restating a list it would have had to
/// read out of a settings blob to know.
///
/// An empty list used to mean "search nothing", which is never what anybody
/// wants: `TmEngine::find_matches` returns immediately on it, so the lookup
/// reported "no match" for text that was in the memory all along.
fn resolve_tm_ids(
    db: &Arc<Database>,
    named: &[String],
    project_id: &Uuid,
) -> Result<Vec<Uuid>, TmMatchError> {
    if !named.is_empty() {
        return parse_ids(named);
    }
    let conn = db.get()?;
    Ok(crate::services::project_resources::project_tm_ids(
        &conn, project_id,
    )?)
}

/// A memo in front of [`voice::scope_for_segment`].
///
/// The rule for turning a segment's `speaker_id` / `phase_id` into the portable
/// text keys a TU carries lives in exactly one place — the voice service — and
/// this type does not restate it. All it adds is memoization, and it exists for
/// one reason: **pre-translation resolves a scope for every segment in a
/// project.** Calling the service directly per segment would issue two point
/// lookups per segment, turning a pre-translation run over a 10,000-line script
/// into 20,000 extra queries — a regression on the one path that already walks
/// the whole project.
///
/// The cache key is the `(speaker_id, phase_id)` pair, which is what actually
/// determines the answer. The number of distinct pairs is bounded by the cast
/// list times its phases — a handful — no matter how many segments there are,
/// so the query count is a function of the *cast*, not of the script length.
/// `caching_is_by_speaker_and_phase_not_by_segment` pins that down.
pub(crate) struct VoiceScopeResolver<'a> {
    db: &'a Arc<Database>,
    scopes: HashMap<(Uuid, Option<Uuid>), VoiceScope>,
}

impl<'a> VoiceScopeResolver<'a> {
    pub(crate) fn new(db: &'a Arc<Database>) -> Self {
        Self {
            db,
            scopes: HashMap::new(),
        }
    }

    /// The voice scope of one segment, from cache when the same speaker and
    /// phase have already been seen.
    ///
    /// A segment with no attributed speaker resolves to [`VoiceScope::none`]
    /// without touching the database or the cache, which is both the common case
    /// and the backward-compatible one: [`VoiceScope::compare`] reads it as "no
    /// voice to violate", so an unattributed segment behaves exactly as it did
    /// before Milestone B.
    pub(crate) fn scope_for_segment(&mut self, segment: &Segment) -> Result<VoiceScope, DbError> {
        let Some(speaker_id) = segment.speaker_id else {
            return Ok(VoiceScope::none());
        };

        let key = (speaker_id, segment.phase_id);
        if let Some(cached) = self.scopes.get(&key) {
            return Ok(cached.clone());
        }

        // The one definition of the rule, borrowed rather than copied.
        //
        // `scope_for_segment` reads two rows and validates nothing, so a
        // repository failure is the only error it can produce and the mapping
        // below is lossless in practice. The second arm is structurally
        // unreachable and is there so that a variant added to `VoiceError`
        // later is surfaced with its own message rather than silently swallowed
        // or turned into a panic.
        let scope = voice::scope_for_segment(self.db, segment).map_err(|e| match e {
            VoiceError::Database(err) => err,
            other => DbError::Migration(format!("voice scope resolution: {}", other)),
        })?;

        self.scopes.insert(key, scope.clone());
        Ok(scope)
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
    let project_uuid = Uuid::parse_str(&query.project_id)?;
    let tm_uuids = resolve_tm_ids(db, &query.tm_ids, &project_uuid)?;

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

    let mut matches = engine.find_matches(&query.source_text, &source, &target, &tm_uuids, &context)?;
    label_origins(db, &mut matches)?;
    Ok(matches)
}

/// Say which kind of memory each match came from. The engine leaves
/// `tm_source` unset (and sets `from_project_tm` only on context matches), so
/// without this every front end had to guess, and a project memory's exact
/// match was shown as the master's. An origin the engine did set is kept.
fn label_origins(db: &Arc<Database>, matches: &mut [TmMatch]) -> Result<(), TmMatchError> {
    let repo = crate::db::TmRepository::new(db);
    let mut types: HashMap<Uuid, Option<TmType>> = HashMap::new();
    for found in matches.iter_mut() {
        let tm_type = match types.get(&found.tu.tm_id) {
            Some(known) => *known,
            None => {
                let known = repo.get_tm(&found.tu.tm_id)?.map(|tm| tm.tm_type);
                types.insert(found.tu.tm_id, known);
                known
            }
        };
        let Some(tm_type) = tm_type else { continue };
        if found.tm_source.is_none() {
            found.tm_source = Some(match tm_type {
                TmType::Master => TmSourceType::Master,
                TmType::Project => TmSourceType::Project,
                TmType::Reference => TmSourceType::Reference,
            });
        }
        found.from_project_tm = tm_type == TmType::Project;
    }
    Ok(())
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

    use crate::db::test_support::{insert_test_file, insert_test_project};
    use crate::db::{CharacterRepository, TmRepository};
    use crate::models::{
        Character, CharacterPhase, LanguageCode, Project, TmMatchType, TranslationMemory,
        TranslationUnit, VoiceSettings,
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

    /// Every match says which kind of memory it came from: the same line in
    /// a master and in a project memory comes back once labelled each way.
    #[test]
    fn every_match_names_the_kind_of_memory_it_came_from() {
        let (db, project, master) = voice_fixture(VoiceSettings::default());
        let repo = TmRepository::new(&db);
        let mut working = TranslationMemory::new_master(
            "Working".to_string(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
        );
        working.tm_type = TmType::Project;
        repo.create_tm(&working).unwrap();
        repo.add_tu(&TranslationUnit::new(
            working.id,
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
            "きらい".to_string(),
            "I hate it.".to_string(),
        ))
        .unwrap();

        let matches = find_matches(
            &db,
            &TmMatchQuery {
                tm_ids: vec![master.id.to_string(), working.id.to_string()],
                voice_scope: None,
                ..scoped_query(&project, &master)
            },
        )
        .unwrap();

        let origin = |target: &str| {
            let found = matches.iter().find(|found| found.tu.target == target).expect(target);
            (found.tm_source, found.from_project_tm)
        };
        assert_eq!(origin("I don't like it..."), (Some(TmSourceType::Master), false));
        assert_eq!(origin("I hate it."), (Some(TmSourceType::Project), true));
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

    // ---------------------------------------------------------
    // The resolver is a cache, and the cache is the point.
    // ---------------------------------------------------------

    /// Pre-translation resolves a scope for every segment in the project, so the
    /// resolver must not issue a query per segment. There is no statement
    /// counter to assert against, so this asserts the cache's *observable*
    /// consequence instead: once a `(speaker_id, phase_id)` pair has been
    /// resolved, deleting the character out from under it changes nothing,
    /// because no further lookup happens. A resolver that re-queried — which is
    /// what calling `voice::scope_for_segment` directly per segment would do —
    /// would come back voice-neutral, as the fresh resolver at the end does.
    ///
    /// The cache key is the pair rather than the segment id on purpose: the
    /// number of distinct pairs is bounded by the cast list times its phases, so
    /// the query count scales with the cast, not with the length of the script.
    #[test]
    fn caching_is_by_speaker_and_phase_not_by_segment() {
        let db = Arc::new(Database::in_memory().unwrap());
        let project_id = insert_test_project(&db);
        let file_id = insert_test_file(&db, &project_id);

        let char_repo = CharacterRepository::new(&db);
        let miyako = Character::new("miyako".into(), "Miyako".into());
        char_repo.create_character(&miyako).unwrap();
        let p3 = CharacterPhase::new(miyako.id, "p3-yandere".into(), "Act 3".into(), 2);
        char_repo.create_phase(&p3).unwrap();

        // One "script": many segments, one speaker, one phase.
        let segments: Vec<Segment> = (0..200)
            .map(|i| {
                let mut s = Segment::new(file_id, project_id, i, format!("line {}", i));
                s.speaker_raw = Some("Miyako".into());
                s.speaker_id = Some(miyako.id);
                s.phase_id = Some(p3.id);
                s
            })
            .collect();
        SegmentRepository::new(&db)
            .bulk_insert_segments(&segments)
            .unwrap();

        let mut resolver = VoiceScopeResolver::new(&db);
        let expected = VoiceScope::new("miyako", "p3-yandere");
        for segment in &segments {
            assert_eq!(resolver.scope_for_segment(segment).unwrap(), expected);
        }

        // Pull the rows out from under the resolver. A cached resolver cannot
        // notice; an uncached one could not miss it.
        char_repo.delete_character(&miyako.id).unwrap();

        assert_eq!(
            resolver.scope_for_segment(&segments[0]).unwrap(),
            expected,
            "the resolver re-queried the database instead of using its cache"
        );
        assert_eq!(
            VoiceScopeResolver::new(&db)
                .scope_for_segment(&segments[0])
                .unwrap(),
            VoiceScope::none(),
            "control: without the cache the lookup does hit the database"
        );
    }

    // ---------------------------------------------------------
    // L04-06 item 3: a lookup that names no memory searches the
    // project's own links, in priority order.
    // ---------------------------------------------------------

    /// The frontend, the CLI and the MCP tool can all say "search this
    /// project" without restating a list. An empty `tm_ids` used to mean
    /// "search nothing", which reported "no match" for text that was in the
    /// memory all along.
    #[test]
    fn an_empty_tm_id_list_searches_the_projects_links() {
        let (db, project, tm) = voice_fixture(VoiceSettings::default());
        crate::services::project_resources::link_tm(&db, &project.id, &tm.id, None, false).unwrap();

        let matches = find_matches(
            &db,
            &TmMatchQuery {
                tm_ids: Vec::new(),
                voice_scope: None,
                ..scoped_query(&project, &tm)
            },
        )
        .unwrap();

        assert_eq!(matches.len(), 1, "{matches:?}");
        assert_eq!(matches[0].tu.tm_id, tm.id);
    }

    /// With nothing linked there is genuinely nothing to search, and the
    /// lookup says so rather than inventing a memory.
    #[test]
    fn an_empty_tm_id_list_in_a_project_with_no_links_finds_nothing() {
        let (db, project, tm) = voice_fixture(VoiceSettings::default());

        let matches = find_matches(
            &db,
            &TmMatchQuery {
                tm_ids: Vec::new(),
                voice_scope: None,
                ..scoped_query(&project, &tm)
            },
        )
        .unwrap();

        assert!(matches.is_empty(), "{matches:?}");
    }

    /// A named memory is still exactly what is searched: naming one that is
    /// not linked to the project does not silently become the project's list.
    #[test]
    fn a_named_memory_is_searched_even_when_it_is_not_linked() {
        let (db, project, tm) = voice_fixture(VoiceSettings::default());

        let matches = find_matches(
            &db,
            &TmMatchQuery {
                voice_scope: None,
                ..scoped_query(&project, &tm)
            },
        )
        .unwrap();

        assert_eq!(matches.len(), 1);
    }

    /// A segment with no speaker never reaches the database, cached or not —
    /// which is what keeps pre-translation over an unattributed project issuing
    /// exactly the queries it issued before Milestone B.
    #[test]
    fn an_unattributed_segment_is_resolved_without_any_lookup() {
        let db = Arc::new(Database::in_memory().unwrap());
        let project_id = insert_test_project(&db);
        let file_id = insert_test_file(&db, &project_id);
        let segment = Segment::new(file_id, project_id, 0, "line".into());

        let mut resolver = VoiceScopeResolver::new(&db);
        assert_eq!(
            resolver.scope_for_segment(&segment).unwrap(),
            VoiceScope::none()
        );
        assert!(resolver.scopes.is_empty(), "nothing to cache, nothing cached");
    }
}
