//! Translation Memory Engine

use std::sync::Arc;
use uuid::Uuid;

use crate::db::{Database, TmRepository};
use crate::models::{
    DiffResult, DiffOp, DiffOpType, LanguageCode, TmMatch, TmMatchType, TranslationUnit,
};

use super::context::ContextMatcher;
use super::fuzzy::{FuzzyConfig, FuzzyMatcher, DiffType};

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
}

/// TM Engine - core TM matching logic
pub struct TmEngine {
    db: Arc<Database>,
    config: TmEngineConfig,
    fuzzy_matcher: FuzzyMatcher,
    context_matcher: ContextMatcher,
}

impl TmEngine {
    pub fn new(db: Arc<Database>, config: TmEngineConfig) -> Self {
        let fuzzy_config = FuzzyConfig {
            threshold: config.fuzzy_threshold,
            max_results: config.max_results,
            ..Default::default()
        };

        Self {
            db,
            config,
            fuzzy_matcher: FuzzyMatcher::new(fuzzy_config),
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

            all_matches.push(TmMatch {
                tu,
                score: 100,
                match_type: TmMatchType::Exact,
                differences: None,
                from_project_tm: false,
                original_score: None,
                penalty_applied: None,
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

        // Sort by score (context > exact > fuzzy)
        all_matches.sort_by(|a, b| {
            let type_order = |m: &TmMatch| match m.match_type {
                TmMatchType::ContextDouble => 0,
                TmMatchType::ContextSingle => 1,
                TmMatchType::Exact => 2,
                TmMatchType::Fuzzy => 3,
            };

            type_order(a)
                .cmp(&type_order(b))
                .then(b.score.cmp(&a.score))
        });

        // Limit results
        all_matches.truncate(max_results);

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

    #[test]
    fn test_tm_engine_config() {
        let config = TmEngineConfig::default();
        assert_eq!(config.fuzzy_threshold, 75);
        assert_eq!(config.max_results, 10);
    }
}
