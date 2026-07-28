use clap::Args;
use uuid::Uuid;
use housecat_core::services::pretranslate::{self, PreTranslationSettings};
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

/// The CLI's own JSON output shape, kept as-is for existing callers: it names
/// the skip counter `skipped` and has no `mt_translations` field, unlike the
/// IPC result the desktop returns.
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
        // Strict parsing, matching the desktop command: a malformed TM ID is an
        // error rather than being silently dropped from the lookup set.
        let tm_uuids: Vec<Uuid> = self
            .tm_ids
            .split(',')
            .map(|s| Uuid::parse_str(s.trim()))
            .collect::<Result<Vec<_>, _>>()?;

        let settings = PreTranslationSettings {
            tm_threshold: self.threshold,
            only_untranslated: self.only_untranslated,
            lock_after: self.lock,
            target_status: self.status.clone(),
            // The CLI has no flags for these; it always applied any exact or
            // fuzzy match and never ran MT, which is the desktop default.
            apply_exact_matches: true,
            apply_fuzzy_matches: true,
            apply_mt: false,
            mt_provider: None,
        };

        let core = pretranslate::pretranslate_project(&rt.db, project_uuid, &tm_uuids, &settings)
            .map_err(|e| anyhow::anyhow!("{}", e))?;

        let result = PretranslateResult {
            total_segments: core.total_segments,
            processed_segments: core.processed_segments,
            exact_matches: core.exact_matches,
            fuzzy_matches: core.fuzzy_matches,
            skipped: core.skipped_segments,
            errors: core.errors,
        };

        println!("{}", serde_json::to_string_pretty(&result)?);
        Ok(())
    }
}
