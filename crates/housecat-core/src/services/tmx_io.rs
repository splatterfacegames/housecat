//! TMX import/export shared by the desktop shell and the headless binary.
//!
//! The logic used to live inline in the Tauri command handler, which emitted
//! progress to the webview from the middle of the work, and again (minus the
//! progress) in the CLI. Both now call this service; progress is delivered
//! through a caller-supplied reporter, so nothing here knows or cares whether
//! a UI is listening.

use std::path::Path;

use uuid::Uuid;

use crate::db::{Commit, Database, DbError, TmRepository};
use crate::models::{LanguageCode, TmType, TranslationUnit, TuMetadata};
use crate::parser::{ParsedTm, ParsedTu, ParserError, TmMetadata, TmParser, TmxParser};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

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

    #[error("Master translation memories cannot be exported")]
    ExportForbidden,

    #[error("TMX output could not be committed: {0}")]
    Output(#[from] std::io::Error),
}

// A versioned TU-level extension preserves HouseCat semantics without treating
// foreign database IDs or derived hashes as portable authority.
const PORTABLE_PROPERTY: &str = "x-housecat:unit-v1";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PortableUnit {
    version: u8,
    context_prev: Option<String>,
    context_next: Option<String>,
    created_at: DateTime<Utc>,
    modified_at: DateTime<Utc>,
    last_used_at: Option<DateTime<Utc>>,
    usage_count: u32,
    origin: Option<String>,
    quality: Option<u8>,
    #[serde(deserialize_with = "deserialize_metadata")]
    metadata: TuMetadata,
    voice_character_key: Option<String>,
    voice_phase_key: Option<String>,
}

fn deserialize_metadata<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<TuMetadata, D::Error> {
    TuMetadata::from_preserved_json(serde_json::Value::deserialize(deserializer)?)
        .map_err(serde::de::Error::custom)
}

fn imported_unit(tm_id: Uuid, parsed: &ParsedTu) -> Result<TranslationUnit, TmxIoError> {
    let mut unit = TranslationUnit::new(
        tm_id,
        LanguageCode::new_unchecked(&parsed.source_lang),
        LanguageCode::new_unchecked(&parsed.target_lang),
        parsed.source.clone(),
        parsed.target.clone(),
    );
    if let Some(payload) = parsed.properties.get(PORTABLE_PROPERTY) {
        let portable: PortableUnit = serde_json::from_str(payload).map_err(ParserError::from)?;
        if portable.version != 1 || portable.quality.is_some_and(|q| !(1..=5).contains(&q)) {
            return Err(
                ParserError::InvalidFormat("Unsupported HouseCat TU metadata".into()).into(),
            );
        }
        unit.set_context(portable.context_prev, portable.context_next);
        unit.created_at = portable.created_at;
        unit.modified_at = portable.modified_at;
        unit.last_used_at = portable.last_used_at;
        unit.usage_count = portable.usage_count;
        unit.origin = portable.origin;
        unit.quality = portable.quality;
        unit.metadata = portable.metadata;
        unit.voice_character_key = portable.voice_character_key;
        unit.voice_phase_key = portable.voice_phase_key;
    }
    for (key, value) in &parsed.properties {
        if key != PORTABLE_PROPERTY {
            unit.metadata.properties.insert(key.clone(), value.clone());
        }
    }
    let parse_date = |date: &str| -> Result<DateTime<Utc>, TmxIoError> {
        DateTime::parse_from_rfc3339(date)
            .map(|d| d.with_timezone(&Utc))
            .or_else(|_| {
                chrono::NaiveDateTime::parse_from_str(date, "%Y%m%dT%H%M%SZ").map(|d| d.and_utc())
            })
            .map_err(|_| ParserError::InvalidFormat("Invalid TMX unit timestamp".into()).into())
    };
    if !parsed.properties.contains_key(PORTABLE_PROPERTY) {
        if let Some(date) = parsed.creation_date.as_deref() {
            unit.created_at = parse_date(date)?;
        }
        if let Some(date) = parsed.change_date.as_deref() {
            unit.modified_at = parse_date(date)?;
        }
    }
    unit.created_by = parsed.created_by.clone();
    Ok(unit)
}

fn exported_unit(unit: &TranslationUnit) -> Result<ParsedTu, TmxIoError> {
    let portable = PortableUnit {
        version: 1,
        context_prev: unit.context_prev.clone(),
        context_next: unit.context_next.clone(),
        created_at: unit.created_at,
        modified_at: unit.modified_at,
        last_used_at: unit.last_used_at,
        usage_count: unit.usage_count,
        origin: unit.origin.clone(),
        quality: unit.quality,
        metadata: unit.metadata.clone(),
        voice_character_key: unit.voice_character_key.clone(),
        voice_phase_key: unit.voice_phase_key.clone(),
    };
    let mut properties = unit.metadata.properties.clone();
    // Converting through Value sorts nested property maps as well as the
    // parser's outer map, making equivalent snapshots deterministic.
    let value = serde_json::to_value(portable).map_err(ParserError::from)?;
    properties.insert(
        PORTABLE_PROPERTY.into(),
        serde_json::to_string(&value).map_err(ParserError::from)?,
    );
    Ok(ParsedTu {
        source: unit.source.clone(),
        target: unit.target.clone(),
        source_lang: unit.source_lang.to_string(),
        target_lang: unit.target_lang.to_string(),
        creation_date: Some(unit.created_at.format("%Y%m%dT%H%M%SZ").to_string()),
        created_by: unit.created_by.clone(),
        change_date: Some(unit.modified_at.format("%Y%m%dT%H%M%SZ").to_string()),
        properties,
    })
}

/// Report progress if the caller asked for it.
fn report(progress: Option<&dyn Fn(ImportProgress)>, update: ImportProgress) {
    if let Some(f) = progress {
        f(update);
    }
}

/// Import a TMX file into the translation memory `tm_id`.
///
/// Returns the number of translation units **added** to the memory. A unit
/// the memory already holds is not added again (see
/// [`TmxImportOptions::skip_existing`] for what "already holds" means), so
/// this can be less than the number in the file; [`import_tmx_with`] reports
/// both. `progress`, if
/// supplied, is called at each phase boundary and once per batch while
/// converting and inserting.
pub fn import_tmx(
    db: &Database,
    tm_id: Uuid,
    path: &Path,
    progress: Option<&dyn Fn(ImportProgress)>,
) -> Result<usize, TmxIoError> {
    let options = TmxImportOptions { commit: Commit::Write, skip_existing: true };
    Ok(import_tmx_with(db, tm_id, path, progress, options)?.imported)
}

/// How [`import_tmx_with`] treats what it read.
#[derive(Debug, Clone, Copy, Default)]
pub struct TmxImportOptions {
    /// Keep the import or roll it back (a preview).
    pub commit: Commit,
    /// Leave out a unit the memory already holds. "Already holds" is: the
    /// same source and target languages, source text, target text, both
    /// context neighbours and both voice keys. Dates, author, origin, quality,
    /// usage and TMX properties are not compared: a unit that differs from a
    /// stored one only in those is skipped and the stored unit keeps its own.
    /// The same source with a different target is a different unit and is
    /// added. This is what makes importing the
    /// same file a second time add nothing. [`import_tmx`], which the
    /// desktop app, the CLI and the registry action all reach, sets it.
    pub skip_existing: bool,
}

/// What [`import_tmx_with`] did, or with a rollback what it would do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TmxImportReport {
    /// Units in the file.
    pub read: usize,
    /// Units added to the memory.
    pub imported: usize,
    /// Units left out because the memory already held them.
    pub skipped: usize,
}

/// What makes two units the same unit for [`TmxImportOptions::skip_existing`].
pub(crate) type UnitKey = (String, String, String, String, Option<String>, Option<String>, Option<String>, Option<String>);

pub(crate) fn unit_key(unit: &TranslationUnit) -> UnitKey {
    (
        unit.source_lang.as_str().to_string(),
        unit.target_lang.as_str().to_string(),
        unit.source.clone(),
        unit.target.clone(),
        unit.context_prev.clone(),
        unit.context_next.clone(),
        unit.voice_character_key.clone(),
        unit.voice_phase_key.clone(),
    )
}

/// The keys of the units `tm_id` already holds that could equal one of
/// `incoming`: those sharing a source hash with it. A memory with nothing in
/// it costs one probe, and a large memory is never read whole.
pub(crate) fn stored_unit_keys(
    conn: &rusqlite::Connection,
    tm_id: Uuid,
    incoming: &[TranslationUnit],
) -> Result<std::collections::HashSet<UnitKey>, rusqlite::Error> {
    let mut keys = std::collections::HashSet::new();
    let holds_any: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM translation_units WHERE tm_id = ?)",
        [tm_id.to_string()],
        |row| row.get(0),
    )?;
    if !holds_any {
        return Ok(keys);
    }
    let mut hashes: Vec<i64> = incoming.iter().map(|unit| unit.source_hash as i64).collect();
    hashes.sort_unstable();
    hashes.dedup();
    // Well under SQLite's bound-parameter limit.
    for chunk in hashes.chunks(500) {
        let placeholders = vec!["?"; chunk.len()].join(", ");
        let mut stmt = conn.prepare(&format!(
            "SELECT source_lang, target_lang, source, target, context_prev, context_next,
                    voice_character_key, voice_phase_key
             FROM translation_units WHERE tm_id = ? AND source_hash IN ({placeholders})"
        ))?;
        let params = std::iter::once(rusqlite::types::Value::Text(tm_id.to_string()))
            .chain(chunk.iter().map(|hash| rusqlite::types::Value::Integer(*hash)));
        let rows = stmt.query_map(rusqlite::params_from_iter(params), |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get(7)?,
            ))
        })?;
        for row in rows {
            keys.insert(row?);
        }
    }
    Ok(keys)
}

/// [`import_tmx`] with a say in whether the import is kept and whether units
/// the memory already holds are added again. One transaction either way.
pub fn import_tmx_with(
    db: &Database,
    tm_id: Uuid,
    path: &Path,
    progress: Option<&dyn Fn(ImportProgress)>,
    options: TmxImportOptions,
) -> Result<TmxImportReport, TmxIoError> {
    let repo = TmRepository::new(db);
    repo.get_tm(&tm_id)?.ok_or(TmxIoError::TmNotFound)?;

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
        all_tus.push(imported_unit(tm_id, tu)?);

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

    // One transaction for the entire parsed import: validation or a late
    // insertion failure must not leave a seemingly successful partial memory.
    // IMMEDIATE, because this transaction reads (what the memory holds)
    // before it writes: a deferred one would fail outright, with no waiting,
    // if another connection committed between the read and the first insert.
    let mut conn = db.get()?;
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(DbError::from)?;
    if options.skip_existing {
        let stored = stored_unit_keys(&tx, tm_id, &all_tus).map_err(DbError::from)?;
        all_tus.retain(|unit| !stored.contains(&unit_key(unit)));
    }
    let imported = crate::db::tm_repo::insert_tus(&tx, &all_tus)?;
    options.commit.finish(tx).map_err(DbError::from)?;

    report(
        progress,
        ImportProgress {
            processed: total,
            total,
            percentage: 100,
            message: format!("Import complete: {} units added", imported),
        },
    );

    Ok(TmxImportReport { read: total, imported, skipped: total - imported })
}

/// Export the translation memory `tm_id` to a TMX file at `path`.
pub fn export_tmx(db: &Database, tm_id: Uuid, path: &Path) -> Result<(), TmxIoError> {
    export_tmx_with(db, tm_id, path, Commit::Write).map(|_| ())
}

/// [`export_tmx`], written or previewed. Returns how many units the file
/// holds. With [`Commit::RollBack`] every check runs and the units are read
/// and converted, and nothing is written: no file, no staging file.
pub fn export_tmx_with(
    db: &Database,
    tm_id: Uuid,
    path: &Path,
    commit: Commit,
) -> Result<usize, TmxIoError> {
    let repo = TmRepository::new(db);
    let tm = repo.get_tm(&tm_id)?.ok_or(TmxIoError::TmNotFound)?;

    if tm.tm_type == TmType::Master {
        return Err(TmxIoError::ExportForbidden);
    }
    let (tm, tus) = repo
        .export_snapshot(&tm_id)?
        .ok_or(TmxIoError::TmNotFound)?;
    // Recheck policy from the same snapshot as the units, even if a future
    // policy-update API is introduced between the initial check and this read.
    if tm.tm_type == TmType::Master {
        return Err(TmxIoError::ExportForbidden);
    }
    // A mixed-direction memory cannot label every TU with the container's
    // source. TMX *all* makes each TU's first TUV its source.
    let source_lang = if tus.iter().any(|tu| {
        !tu.source_lang
            .as_str()
            .eq_ignore_ascii_case(tm.source_lang.as_str())
    }) {
        "*all*".to_string()
    } else {
        tm.source_lang.to_string()
    };
    let parsed_tm = ParsedTm {
        units: tus
            .iter()
            .map(exported_unit)
            .collect::<Result<Vec<_>, _>>()?,
        source_lang: Some(source_lang.clone()),
        target_lang: Some(tm.target_lang.to_string()),
        metadata: TmMetadata {
            creation_tool: Some("HouseCat".to_string()),
            src_lang: Some(source_lang),
            ..Default::default()
        },
    };
    // Stage in the destination directory, flush/sync, then atomically replace.
    // No failed serialization/write may truncate an existing client artifact.
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let units = parsed_tm.units.len();
    if commit.is_preview() {
        return Ok(units);
    }
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    TmxParser::new().write_to(staged.as_file_mut(), &parsed_tm)?;
    staged.as_file().sync_all()?;
    staged.persist(path).map_err(|e| e.error)?;
    Ok(units)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::TranslationMemory;

    fn memory(db: &Database, master: bool) -> TranslationMemory {
        let mut tm = TranslationMemory::new_master(
            "Export fixture".into(),
            LanguageCode::new_unchecked("en"),
            LanguageCode::new_unchecked("ja"),
        );
        if !master {
            tm.tm_type = TmType::Project;
        }
        TmRepository::new(db).create_tm(&tm).unwrap();
        tm
    }

    #[test]
    fn protected_export_never_creates_or_replaces_an_artifact() {
        let db = Database::in_memory().unwrap();
        let tm = memory(&db, true);
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("memory.tmx");
        assert!(matches!(
            export_tmx(&db, tm.id, &output),
            Err(TmxIoError::ExportForbidden)
        ));
        assert!(!output.exists());
        std::fs::write(&output, b"original artifact").unwrap();
        assert!(matches!(
            export_tmx(&db, tm.id, &output),
            Err(TmxIoError::ExportForbidden)
        ));
        assert_eq!(std::fs::read(&output).unwrap(), b"original artifact");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn exported_metadata_restores_context_voice_and_provenance_with_new_local_identity() {
        let db = Database::in_memory().unwrap();
        let original = memory(&db, false);
        let destination = memory(&db, false);
        let repo = TmRepository::new(&db);
        let mut tu = TranslationUnit::with_context(
            original.id,
            LanguageCode::new_unchecked("en"),
            LanguageCode::new_unchecked("ja"),
            "Hello <friend>".into(),
            "こんにちは & 世界".into(),
            Some("previous".into()),
            Some("next".into()),
        );
        tu.created_by = Some("translator & reviewer".into());
        tu.origin = Some("game/dialogue.lua".into());
        tu.quality = Some(5);
        tu.usage_count = 7;
        tu.last_used_at = Some(tu.created_at);
        tu.voice_character_key = Some("miyako".into());
        tu.voice_phase_key = Some("act-2".into());
        tu.metadata.tags = vec!["approved".into()];
        tu.metadata
            .properties
            .insert("custom".into(), "value & < >".into());
        // Even a colliding user key survives inside the versioned metadata.
        tu.metadata
            .properties
            .insert(PORTABLE_PROPERTY.into(), "user value".into());
        repo.add_tu(&tu).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("memory.tmx");
        export_tmx(&db, original.id, &output).unwrap();
        assert_eq!(import_tmx(&db, destination.id, &output, None).unwrap(), 1);
        let (_, imported) = repo.export_snapshot(&destination.id).unwrap().unwrap();
        let mut actual = serde_json::to_value(&imported[0]).unwrap();
        let expected = serde_json::to_value(&tu).unwrap();
        assert_ne!(imported[0].id, tu.id);
        actual["id"] = expected["id"].clone();
        actual["tm_id"] = expected["tm_id"].clone();
        assert_eq!(actual, expected);
    }

    #[test]
    fn malformed_late_metadata_does_not_partially_import() {
        let db = Database::in_memory().unwrap();
        let tm = memory(&db, false);
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("broken.tmx");
        std::fs::write(&input, r#"<tmx version="1.4"><header srclang="en"/><body>
          <tu><tuv xml:lang="en"><seg>first</seg></tuv><tuv xml:lang="ja"><seg>one</seg></tuv></tu>
          <tu><prop type="x-housecat:unit-v1">not-json</prop><tuv xml:lang="en"><seg>second</seg></tuv><tuv xml:lang="ja"><seg>two</seg></tuv></tu>
        </body></tmx>"#).unwrap();
        assert!(import_tmx(&db, tm.id, &input, None).is_err());
        assert!(TmRepository::new(&db)
            .export_snapshot(&tm.id)
            .unwrap()
            .unwrap()
            .1
            .is_empty());
    }

    #[test]
    fn empty_import_rejects_a_missing_destination_memory() {
        let db = Database::in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("empty.tmx");
        std::fs::write(
            &input,
            r#"<tmx version="1.4"><header srclang="en"/><body></body></tmx>"#,
        )
        .unwrap();

        assert!(matches!(
            import_tmx(&db, Uuid::new_v4(), &input, None),
            Err(TmxIoError::TmNotFound)
        ));
    }

    #[test]
    fn export_includes_more_than_search_limit_and_all_unit_languages() {
        let db = Database::in_memory().unwrap();
        let tm = memory(&db, false);
        let units: Vec<_> = (0..100_001)
            .map(|n| {
                TranslationUnit::new(
                    tm.id,
                    LanguageCode::new_unchecked(if n == 100_000 { "fr" } else { "en" }),
                    LanguageCode::new_unchecked("ja"),
                    format!("source-{n}"),
                    format!("target-{n}"),
                )
            })
            .collect();
        TmRepository::new(&db).bulk_insert_tus(&units).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("large.tmx");
        export_tmx(&db, tm.id, &output).unwrap();
        // Independent event-level count, not HouseCat's own projection parser.
        let mut reader = quick_xml::Reader::from_file(&output).unwrap();
        let mut buf = Vec::new();
        let mut count = 0;
        loop {
            match reader.read_event_into(&mut buf).unwrap() {
                quick_xml::events::Event::Start(e) if e.name().as_ref() == b"tu" => count += 1,
                quick_xml::events::Event::Eof => break,
                _ => {}
            }
            buf.clear();
        }
        assert_eq!(count, 100_001);
        let destination = memory(&db, false);
        assert_eq!(
            import_tmx(&db, destination.id, &output, None).unwrap(),
            100_001
        );
        let (restored, imported) = TmRepository::new(&db)
            .export_snapshot(&destination.id)
            .unwrap()
            .unwrap();
        assert_eq!(restored.entry_count, 100_001);
        let contents = |rows: &[TranslationUnit]| -> std::collections::HashSet<_> {
            rows.iter()
                .map(|tu| {
                    (
                        tu.source.clone(),
                        tu.target.clone(),
                        tu.source_lang.to_string(),
                        tu.target_lang.to_string(),
                    )
                })
                .collect()
        };
        assert_eq!(contents(&imported), contents(&units));
        assert_eq!(
            imported
                .iter()
                .map(|tu| tu.id)
                .collect::<std::collections::HashSet<_>>()
                .len(),
            100_001
        );
    }

    #[test]
    fn failed_publish_removes_staged_file_and_preserves_destination() {
        let db = Database::in_memory().unwrap();
        let tm = memory(&db, false);
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("existing-directory");
        std::fs::create_dir(&output).unwrap();
        std::fs::write(output.join("sentinel"), b"original").unwrap();
        assert!(export_tmx(&db, tm.id, &output).is_err());
        assert_eq!(std::fs::read(output.join("sentinel")).unwrap(), b"original");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn mixed_directions_and_regional_variants_roundtrip_without_reversal_or_loss() {
        let db = Database::in_memory().unwrap();
        let tm = memory(&db, false);
        let destination = memory(&db, false);
        let repo = TmRepository::new(&db);
        let units = vec![
            TranslationUnit::new(
                tm.id,
                LanguageCode::new_unchecked("fr"),
                LanguageCode::new_unchecked("en"),
                "bonjour".into(),
                "hello".into(),
            ),
            TranslationUnit::new(
                tm.id,
                LanguageCode::new_unchecked("en-US"),
                LanguageCode::new_unchecked("en-GB"),
                "color".into(),
                "colour".into(),
            ),
        ];
        repo.bulk_insert_tus(&units).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mixed.tmx");
        export_tmx(&db, tm.id, &path).unwrap();
        assert_eq!(import_tmx(&db, destination.id, &path, None).unwrap(), 2);
        let (_, imported) = repo.export_snapshot(&destination.id).unwrap().unwrap();
        for expected in units {
            assert!(imported.iter().any(|u| u.source == expected.source
                && u.target == expected.target
                && u.source_lang == expected.source_lang
                && u.target_lang == expected.target_lang));
        }
    }

    #[test]
    fn unknown_portable_or_corrupt_stored_metadata_fails_without_data_loss() {
        let db = Database::in_memory().unwrap();
        let tm = memory(&db, false);
        let repo = TmRepository::new(&db);
        let tu = TranslationUnit::new(
            tm.id,
            LanguageCode::new_unchecked("en"),
            LanguageCode::new_unchecked("ja"),
            "source".into(),
            "target".into(),
        );
        let mut parsed = exported_unit(&tu).unwrap();
        let mut portable: serde_json::Value =
            serde_json::from_str(&parsed.properties[PORTABLE_PROPERTY]).unwrap();
        portable["metadata"]["future_field"] = serde_json::json!("must survive");
        parsed
            .properties
            .insert(PORTABLE_PROPERTY.into(), portable.to_string());
        assert!(imported_unit(tm.id, &parsed).is_err());
        repo.add_tu(&tu).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("existing.tmx");
        std::fs::write(&path, b"original artifact").unwrap();
        for invalid in ["not-json", r#"{"future_field":"must survive"}"#] {
            db.get()
                .unwrap()
                .execute(
                    "UPDATE translation_units SET metadata = ? WHERE id = ?",
                    rusqlite::params![invalid, tu.id.to_string()],
                )
                .unwrap();
            assert!(export_tmx(&db, tm.id, &path).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), b"original artifact");
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn late_sql_insert_failure_rolls_back_units_and_entry_count() {
        let db = Database::in_memory().unwrap();
        let tm = memory(&db, false);
        let repo = TmRepository::new(&db);
        db.get()
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER fail_second BEFORE INSERT ON translation_units
            WHEN NEW.source = 'source-500' BEGIN SELECT RAISE(FAIL, 'injected late failure'); END;",
            )
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("two.tmx");
        // Row 501 fails after the old 500-row first batch would have committed.
        let mut xml = String::from(r#"<tmx><header srclang="en"/><body>"#);
        for n in 0..501 {
            xml.push_str(&format!(r#"<tu><tuv xml:lang="en"><seg>source-{n}</seg></tuv><tuv xml:lang="ja"><seg>target-{n}</seg></tuv></tu>"#));
        }
        xml.push_str("</body></tmx>");
        std::fs::write(&path, xml).unwrap();
        assert!(import_tmx(&db, tm.id, &path, None).is_err());
        let (current, units) = repo.export_snapshot(&tm.id).unwrap().unwrap();
        assert_eq!(current.entry_count, 0);
        assert!(units.is_empty());
    }

    fn tmx(units: &[(&str, &str, &str)]) -> String {
        let body: String = units
            .iter()
            .map(|(source, target, extra)| {
                format!(
                    r#"<tu{extra}><tuv xml:lang="en"><seg>{source}</seg></tuv><tuv xml:lang="ja"><seg>{target}</seg></tuv></tu>"#
                )
            })
            .collect();
        format!(r#"<tmx version="1.4"><header srclang="en"/><body>{body}</body></tmx>"#)
    }

    fn import(db: &Database, tm: &TranslationMemory, dir: &Path, name: &str, text: &str) -> TmxImportReport {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        import_tmx_with(
            db,
            tm.id,
            &path,
            None,
            TmxImportOptions { commit: Commit::Write, skip_existing: true },
        )
        .unwrap()
    }

    fn count(db: &Database, tm: &TranslationMemory) -> usize {
        TmRepository::new(db).export_snapshot(&tm.id).unwrap().unwrap().1.len()
    }

    /// What "the memory already holds" means: the same source with another
    /// target is a new unit, an overlap adds only what is new, and a unit
    /// that differs only in metadata is the unit already there.
    #[test]
    fn an_import_skips_only_units_the_memory_already_holds() {
        let db = Database::in_memory().unwrap();
        let tm = memory(&db, false);
        let dir = tempfile::tempdir().unwrap();

        let first = import(&db, &tm, dir.path(), "a.tmx", &tmx(&[("one", "ichi", ""), ("two", "ni", "")]));
        assert_eq!((first.read, first.imported, first.skipped), (2, 2, 0));

        // Same source, different target: a second translation, kept.
        let variant = import(&db, &tm, dir.path(), "b.tmx", &tmx(&[("one", "hitotsu", "")]));
        assert_eq!((variant.imported, variant.skipped), (1, 0));

        // Partial overlap: two known, one new.
        let overlap = import(
            &db,
            &tm,
            dir.path(),
            "c.tmx",
            &tmx(&[("one", "ichi", ""), ("three", "san", ""), ("two", "ni", "")]),
        );
        assert_eq!((overlap.read, overlap.imported, overlap.skipped), (3, 1, 2));
        assert_eq!(count(&db, &tm), 4);

        // Only the metadata differs (author and dates): it is the unit the
        // memory has, so it is skipped and the stored unit keeps its own.
        let stored_author = |db: &Database| -> Option<String> {
            db.get()
                .unwrap()
                .query_row(
                    "SELECT created_by FROM translation_units WHERE tm_id = ? AND source = 'two'",
                    [tm.id.to_string()],
                    |row| row.get(0),
                )
                .unwrap()
        };
        let before = stored_author(&db);
        let metadata = import(
            &db,
            &tm,
            dir.path(),
            "d.tmx",
            &tmx(&[("two", "ni", r#" creationid="someone-else" creationdate="20200101T000000Z""#)]),
        );
        assert_eq!((metadata.imported, metadata.skipped), (0, 1));
        assert_eq!(stored_author(&db), before, "the stored unit was rewritten");
        assert_eq!(count(&db, &tm), 4);
    }

    /// The import reads what the memory holds and then writes. Another
    /// connection committing in between must make it wait, not fail: the
    /// transaction is IMMEDIATE.
    #[test]
    fn an_import_waits_for_a_concurrent_writer_instead_of_failing() {
        let dir = tempfile::tempdir().unwrap();
        let db = std::sync::Arc::new(Database::new(dir.path().join("tm.db")).unwrap());
        let tm = memory(&db, false);
        import(&db, &tm, dir.path(), "seed.tmx", &tmx(&[("one", "ichi", "")]));
        let path = dir.path().join("next.tmx");
        std::fs::write(&path, tmx(&[("one", "ichi", ""), ("two", "ni", "")])).unwrap();

        let (locked, wait) = std::sync::mpsc::channel();
        let writer = {
            let db = std::sync::Arc::clone(&db);
            let tm_id = tm.id;
            std::thread::spawn(move || {
                let mut conn = db.get().unwrap();
                let tx = conn
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .unwrap();
                tx.execute(
                    "UPDATE translation_memories SET description = 'touched' WHERE id = ?",
                    [tm_id.to_string()],
                )
                .unwrap();
                locked.send(()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(400));
                tx.commit().unwrap();
            })
        };
        wait.recv().unwrap();
        let report = import_tmx_with(
            &db,
            tm.id,
            &path,
            None,
            TmxImportOptions { commit: Commit::Write, skip_existing: true },
        )
        .expect("the import waits for the other writer");
        writer.join().unwrap();
        assert_eq!((report.imported, report.skipped), (1, 1));
    }
}
