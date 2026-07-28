//! TMX import/export shared by the desktop shell and the headless binary.
//!
//! The logic used to live inline in the Tauri command handler, which emitted
//! progress to the webview from the middle of the work, and again (minus the
//! progress) in the CLI. Both now call this service; progress is delivered
//! through a caller-supplied reporter, so nothing here knows or cares whether
//! a UI is listening.

use std::path::Path;

use uuid::Uuid;

use crate::db::{Database, DbError, TmRepository};
use crate::models::{LanguageCode, TranslationUnit};
use crate::parser::{ParsedTm, ParsedTu, ParserError, TmMetadata, TmParser, TmxParser};

/// Number of units converted/inserted between progress reports.
const BATCH_SIZE: usize = 500;

/// Progress report emitted while a TMX import runs.
///
/// Mirrors the `tm-import-progress` IPC payload field-for-field; the Tauri
/// shell forwards it verbatim.
#[derive(Debug, Clone)]
pub struct ImportProgress {
    /// Current number of units processed.
    pub processed: usize,
    /// Total number of units to process.
    pub total: usize,
    /// Percentage complete (0-100).
    pub percentage: u8,
    /// Status message.
    pub message: String,
}

/// Errors that can occur during TMX import or export.
#[derive(Debug, thiserror::Error)]
pub enum TmxIoError {
    /// Reading or writing the TMX file failed.
    #[error(transparent)]
    Parser(#[from] ParserError),

    /// A database operation failed.
    #[error(transparent)]
    Database(#[from] DbError),

    /// The requested translation memory does not exist.
    #[error("TM not found")]
    TmNotFound,
}

/// Report progress if the caller asked for it.
fn report(progress: Option<&dyn Fn(ImportProgress)>, update: ImportProgress) {
    if let Some(f) = progress {
        f(update);
    }
}

/// Import a TMX file into the translation memory `tm_id`.
///
/// Returns the number of translation units read from the file. `progress`, if
/// supplied, is called at each phase boundary and once per batch while
/// converting and inserting.
pub fn import_tmx(
    db: &Database,
    tm_id: Uuid,
    path: &Path,
    progress: Option<&dyn Fn(ImportProgress)>,
) -> Result<usize, TmxIoError> {
    report(
        progress,
        ImportProgress {
            processed: 0,
            total: 0,
            percentage: 0,
            message: "Parsing TMX file...".to_string(),
        },
    );

    let parsed = TmxParser::new().parse_file(path)?;
    let total = parsed.units.len();

    report(
        progress,
        ImportProgress {
            processed: 0,
            total,
            percentage: 5,
            message: format!("Parsed {} translation units", total),
        },
    );

    // Convert to internal format in batches with progress
    let mut all_tus: Vec<TranslationUnit> = Vec::with_capacity(total);

    for (i, tu) in parsed.units.iter().enumerate() {
        all_tus.push(TranslationUnit::new(
            tm_id,
            LanguageCode::new_unchecked(&tu.source_lang),
            LanguageCode::new_unchecked(&tu.target_lang),
            tu.source.clone(),
            tu.target.clone(),
        ));

        // Report progress every BATCH_SIZE units
        if (i + 1) % BATCH_SIZE == 0 || i + 1 == total {
            let percentage = ((i + 1) as f64 / total as f64 * 45.0 + 5.0) as u8; // 5-50%
            report(
                progress,
                ImportProgress {
                    processed: i + 1,
                    total,
                    percentage,
                    message: format!("Converting {} of {} units...", i + 1, total),
                },
            );
        }
    }

    report(
        progress,
        ImportProgress {
            processed: total,
            total,
            percentage: 50,
            message: "Inserting into database...".to_string(),
        },
    );

    let repo = TmRepository::new(db);

    // Insert in batches with progress
    let mut inserted = 0;
    for chunk in all_tus.chunks(BATCH_SIZE) {
        repo.bulk_insert_tus(chunk)?;
        inserted += chunk.len();

        let percentage = (50.0 + (inserted as f64 / total as f64 * 50.0)) as u8; // 50-100%
        report(
            progress,
            ImportProgress {
                processed: inserted,
                total,
                percentage,
                message: format!("Inserted {} of {} units...", inserted, total),
            },
        );
    }

    report(
        progress,
        ImportProgress {
            processed: total,
            total,
            percentage: 100,
            message: format!("Import complete: {} units added", total),
        },
    );

    Ok(total)
}

/// Export the translation memory `tm_id` to a TMX file at `path`.
pub fn export_tmx(db: &Database, tm_id: Uuid, path: &Path) -> Result<(), TmxIoError> {
    let repo = TmRepository::new(db);
    let tm = repo.get_tm(&tm_id)?.ok_or(TmxIoError::TmNotFound)?;

    // Get all TUs (simplified - would need pagination for large TMs)
    let tus = repo.get_tus_for_fuzzy(
        &[tm_id],
        tm.source_lang.as_str(),
        tm.target_lang.as_str(),
        0,
        100000,
    )?;

    let parsed_tm = ParsedTm {
        units: tus
            .iter()
            .map(|tu| ParsedTu {
                source: tu.source.clone(),
                target: tu.target.clone(),
                source_lang: tu.source_lang.to_string(),
                target_lang: tu.target_lang.to_string(),
                creation_date: Some(tu.created_at.to_rfc3339()),
                created_by: tu.created_by.clone(),
                change_date: Some(tu.modified_at.to_rfc3339()),
                properties: std::collections::HashMap::new(),
            })
            .collect(),
        source_lang: Some(tm.source_lang.to_string()),
        target_lang: Some(tm.target_lang.to_string()),
        metadata: TmMetadata {
            creation_tool: Some("HouseCat".to_string()),
            src_lang: Some(tm.source_lang.to_string()),
            ..Default::default()
        },
    };

    TmxParser::new().write_file(path, &parsed_tm)?;
    Ok(())
}
