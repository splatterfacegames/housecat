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

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::{TmContext, TmEngine, TmEngineConfig, TmEngineError};
use crate::db::Database;
use crate::models::{LanguageCode, LanguageError};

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

/// Find TM matches for a segment.
///
/// Returns matches ordered by the product's hierarchy: 102% context-double,
/// then 101% context-single, then 100% exact, then fuzzy — each tier ordered
/// by descending score — capped at [`DEFAULT_MAX_RESULTS`].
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
}
