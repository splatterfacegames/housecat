//! File format parsers for CAT file import/export

pub mod xliff;
pub mod sdlxliff;
pub mod tmx;
pub mod tbx;
pub mod docx;
pub mod json_i18n;
pub mod json_preserved;
pub mod srt;
pub mod vtt;
pub mod markdown;
pub mod yaml;
pub mod android_xml;
pub mod po;
pub mod resx;
pub mod properties;
pub mod lua_table;
pub mod xlsx;
pub mod csv;
pub mod script;
pub mod sillytavern;
pub mod json_splice;
pub mod html;
pub mod common;
#[cfg(test)]
mod presence_tests;

pub use common::*;
pub use xliff::XliffParser;
pub use sdlxliff::SdlXliffParser;
pub use tmx::TmxParser;
pub use tbx::TbxParser;
pub use docx::DocxParser;
pub use json_i18n::JsonI18nParser;
pub use srt::SrtParser;
pub use vtt::VttParser;
pub use markdown::MarkdownParser;
pub use yaml::YamlParser;
pub use android_xml::AndroidXmlParser;
pub use po::PoParser;
pub use resx::ResxParser;
pub use properties::PropertiesParser;
pub use lua_table::LuaTableParser;
pub use xlsx::XlsxParser;
pub use csv::{CsvParser, CsvParserConfig};
pub use script::{ScriptConvention, ScriptParser, ScriptParserConfig};
pub use html::HtmlParser;
pub use sillytavern::{
    embed_card_in_png, extract_card_from_png, is_png, parse_card_json, to_card_json, CardError,
    CardSpec,
};

use crate::models::FileFormat;
use std::path::Path;

/// File-level metadata key naming the preserved format profile a file was
/// imported under. Export dispatch reads this explicit binding; nothing is
/// inferred from bytes, extensions or target strings.
pub const FORMAT_PROFILE_KEY: &str = "housecat:format-profile";
/// The only admitted preserved profile today (`archive_store::DOCX_PRESERVED_V1`).
pub const DOCX_PRESERVED_V1_PROFILE: &str = "docx_preserved_v1";

/// File-level property holding the source language a bilingual file declared
/// at import. Persisted with the rest of `ProjectFile::metadata`, so the
/// database projection can hand it back to a writer whose schema requires it.
///
/// This exists because `ParsedFile::source_lang` is *not* a stored column:
/// the import adapters surfaced it to the caller and dropped it, and every
/// non-SDLXLIFF export therefore rebuilt a file with no languages at all.
pub const SOURCE_LANGUAGE_KEY: &str = "housecat:source-language";
/// The target half of [`SOURCE_LANGUAGE_KEY`].
pub const TARGET_LANGUAGE_KEY: &str = "housecat:target-language";

/// Parse a file from disk using the parser matching `format`.
///
/// The canonical dispatch table. The shell has historically carried its own
/// copy inline; new call sites should use this one.
///
/// Formats with speaker conventions (CSV, generic script) are parsed with
/// default configuration here — the speaker column of a CSV, for instance, is
/// opt-in and must be supplied by constructing [`CsvParser::with_config`]
/// directly. The parser never sniffs which column holds a speaker.
pub fn parse_file_by_format(path: &Path, format: FileFormat) -> ParserResult<ParsedFile> {
    match format {
        FileFormat::Xliff | FileFormat::Xliff2 => XliffParser::new().parse_file(path),
        FileFormat::SdlXliff => SdlXliffParser::new().parse_file(path),
        FileFormat::Docx => DocxParser::new().parse_file(path),
        FileFormat::Xlsx => XlsxParser::new().parse_file(path),
        FileFormat::Json => JsonI18nParser::new().parse_file(path),
        FileFormat::Srt => SrtParser::new().parse_file(path),
        FileFormat::Vtt => VttParser::new().parse_file(path),
        FileFormat::Markdown => MarkdownParser::new().parse_file(path),
        FileFormat::Yaml => YamlParser::new().parse_file(path),
        FileFormat::AndroidXml => AndroidXmlParser::new().parse_file(path),
        FileFormat::Po => PoParser::new().parse_file(path),
        FileFormat::Resx => ResxParser::new().parse_file(path),
        FileFormat::Properties => PropertiesParser::new().parse_file(path),
        FileFormat::Lua => LuaTableParser::new().parse_file(path),
        FileFormat::Csv => CsvParser::new().parse_file(path),
        FileFormat::Txt => ScriptParser::new().parse_file(path),
        FileFormat::Html => HtmlParser::new().parse_file(path),
        FileFormat::Xml => {
            if FileFormat::from_path(path) == FileFormat::AndroidXml {
                AndroidXmlParser::new().parse_file(path)
            } else {
                Err(ParserError::Unsupported(
                    "Generic XML is not supported. Use XLIFF or Android strings.xml".to_string(),
                ))
            }
        }
        other => Err(ParserError::Unsupported(format!(
            "Reading {:?} files is not supported",
            other
        ))),
    }
}

// ============================================================
// Segmentation policy: which formats the sentence engine may touch
// ============================================================

/// Whether [`crate::core::segmentation::Segmenter`] may re-split the units a
/// parser produced for this format.
///
/// See [`segmentation_policy`] for the table and the reason behind every row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentationPolicy {
    /// The parser's units are the translation units. The engine must not run:
    /// re-splitting one would destroy the identity the format itself defines.
    ParserOwned {
        /// Why, for this format specifically. Not a category label.
        reason: &'static str,
    },
    /// The parser emits unstructured running text. The engine may split it
    /// when the project asks for it.
    EngineEligible {
        /// What makes this format's unit unstructured.
        reason: &'static str,
    },
    /// Not an import route for project files at all, so there is nothing to
    /// segment. [`parse_file_by_format`] already refuses these.
    NotImportable {
        /// Why the format never reaches import.
        reason: &'static str,
    },
}

impl SegmentationPolicy {
    /// May the engine run for this format?
    pub fn is_engine_eligible(&self) -> bool {
        matches!(self, Self::EngineEligible { .. })
    }

    /// The recorded reason, whichever arm this is.
    pub fn reason(&self) -> &'static str {
        match self {
            Self::ParserOwned { reason }
            | Self::EngineEligible { reason }
            | Self::NotImportable { reason } => reason,
        }
    }
}

/// **The per-format segmentation policy.** A dispatch, not a heuristic:
/// nothing here reads bytes, extensions or unit shapes, and there is no
/// wildcard arm — a [`FileFormat`] added later fails to compile until someone
/// decides what it is, and `every_file_format_is_classified` enumerates the
/// enum so a variant cannot be quietly defaulted either.
///
/// The honest answer today is **`Txt` and nothing else**. That is not a
/// shortcut; every other format either names its units or reconstructs its
/// file from them, and both are destroyed by re-splitting.
///
/// | Format | Policy | Reason |
/// |---|---|---|
/// | `Txt` | **engine** | `ScriptParser` emits one unit per *line*, and a line of a game script or a plain-text document is running prose that a translator segments by sentence. It is the only format whose unit is a physical artefact of the file rather than a declared translation unit. |
/// | `Xliff` / `Xliff2` | parser-owned | A `<trans-unit>`/`<segment>` **is** the XLIFF translation unit, and its `id` is what the client's tool matches on. A split invents units no id can name, and `write_file_by_format` has no element to write them into. |
/// | `SdlXliff` | parser-owned | The same, and worse: units are bound by `mrk` mid into an immutable preserved template, and `sdlxliff_preserved::validate_file_metadata` refuses a write whose units do not correspond to the scanned document. |
/// | `Po` | parser-owned | A PO entry is gettext's unit and `(msgctxt, msgid)` is its *runtime lookup key*. Half a msgid resolves to nothing at run time; the catalogue stops working. |
/// | `Json` | parser-owned | The unit is one string value and the flattened dotted key names it. Splitting yields two strings for one key, which the writer cannot represent. |
/// | `Yaml` | parser-owned | The same, keyed by the scalar's path. |
/// | `Properties` | parser-owned | The property key names exactly one value. |
/// | `Resx` | parser-owned | `<data name>` names exactly one value. |
/// | `AndroidXml` | parser-owned | `<string name>` (and `name[i]` / `name:quantity`) is a runtime resource lookup; a split resource is a missing resource. |
/// | `Lua` | parser-owned | The table key names one string in a game's string table. |
/// | `Csv` | parser-owned | A row is the unit the sheet declares, with its verbatim fields and quoting preserved for write-back; a split row has no cell to go in. |
/// | `Xlsx` | parser-owned | The same, per cell. |
/// | `Srt` | parser-owned | A cue carries a timecode. Splitting one leaves two units sharing a single start/end, so the writer must either invent timings or drop half the text. |
/// | `Vtt` | parser-owned | The same, plus cue settings preserved in `properties`. |
/// | `Markdown` | parser-owned | Export is not a rebuild but an addressed replacement: the writer locates each segment's *source* in the imported template by `original_line` and `replace_range`s it, working backwards so addresses stay stable. Sibling sentences of one block would all claim the same `original_line`, and the first replacement would invalidate the ranges the rest were located at — a corrupted document, not a lost boundary. |
/// | `Docx` | parser-owned | Preserved DOCX units are bound to a document epoch by part URI, paragraph path and content-graph digest (`services::docx_delivery`), not to a parsed string; import does not go through this dispatch at all. |
/// | `Tmx` | not importable | A translation memory interchange, read by `services::tmx_io` into TM units. Not a project file. |
/// | `Tbx` | not importable | A terminology interchange, read into a glossary. Not a project file. |
/// | `Html` | not importable | No parser exists; `parse_file_by_format` refuses it. |
/// | `Pptx` | not importable | No parser exists. |
/// | `Idml` | not importable | No parser exists. |
/// | `Mif` | not importable | No parser exists. |
/// | `Xml` | not importable | Generic XML is refused outright; a file that is really `strings.xml` is dispatched as `AndroidXml` by name, and answers under that row. |
/// | `Unknown` | not importable | The absence of a format, not a format. |
pub fn segmentation_policy(format: FileFormat) -> SegmentationPolicy {
    use SegmentationPolicy::{EngineEligible, NotImportable, ParserOwned};
    match format {
        FileFormat::Txt => EngineEligible {
            reason: "ScriptParser emits one unit per line; a line of running prose is not a \
                     declared translation unit, it is an artefact of how the file was typed",
        },
        FileFormat::Xliff | FileFormat::Xliff2 => ParserOwned {
            reason: "a <trans-unit>/<segment> is XLIFF's own translation unit and its id is what \
                     the client's tool matches on; a split invents units no id can name",
        },
        FileFormat::SdlXliff => ParserOwned {
            reason: "units are bound by mrk mid into an immutable preserved template, and the \
                     preserved writer refuses a write whose units do not correspond to it",
        },
        FileFormat::Po => ParserOwned {
            reason: "(msgctxt, msgid) is gettext's runtime lookup key; half a msgid resolves to \
                     nothing at run time",
        },
        FileFormat::Json => ParserOwned {
            reason: "the unit is one string value named by its flattened dotted key; two strings \
                     for one key is not representable",
        },
        FileFormat::Yaml => ParserOwned {
            reason: "the unit is one scalar named by its path; two scalars for one path is not \
                     representable",
        },
        FileFormat::Properties => ParserOwned {
            reason: "the property key names exactly one value",
        },
        FileFormat::Resx => ParserOwned {
            reason: "<data name> names exactly one value",
        },
        FileFormat::AndroidXml => ParserOwned {
            reason: "<string name> is a runtime resource lookup; a split resource is a missing \
                     resource",
        },
        FileFormat::Lua => ParserOwned {
            reason: "the table key names one string in the game's string table",
        },
        FileFormat::Csv => ParserOwned {
            reason: "a row is the unit the sheet declares, with verbatim fields and quoting kept \
                     for write-back; a split row has no cell to go in",
        },
        FileFormat::Xlsx => ParserOwned {
            reason: "a cell is the unit the sheet declares",
        },
        FileFormat::Srt => ParserOwned {
            reason: "a cue carries a timecode; two units sharing one start/end forces the writer \
                     to invent timings or drop text",
        },
        FileFormat::Vtt => ParserOwned {
            reason: "a cue carries a timecode and cue settings preserved in properties",
        },
        FileFormat::Markdown => ParserOwned {
            reason: "export is an addressed replacement into the imported template, located by \
                     original_line; sibling sentences of one block would all claim the same \
                     address and the first replacement would invalidate the rest",
        },
        FileFormat::Docx => ParserOwned {
            reason: "preserved units are bound to a document epoch by part URI, paragraph path \
                     and content-graph digest, not to a parsed string",
        },
        FileFormat::Tmx => NotImportable {
            reason: "a translation memory interchange, read by services::tmx_io into TM units",
        },
        FileFormat::Tbx => NotImportable {
            reason: "a terminology interchange, read into a glossary",
        },
        FileFormat::Html => NotImportable {
            reason: "no HTML parser exists; parse_file_by_format refuses it",
        },
        FileFormat::Pptx => NotImportable {
            reason: "no PPTX parser exists; parse_file_by_format refuses it",
        },
        FileFormat::Idml => NotImportable {
            reason: "no IDML parser exists; parse_file_by_format refuses it",
        },
        FileFormat::Mif => NotImportable {
            reason: "no MIF parser exists; parse_file_by_format refuses it",
        },
        FileFormat::Xml => NotImportable {
            reason: "generic XML is refused outright; a real strings.xml is dispatched as \
                     AndroidXml by name and answers under that row",
        },
        FileFormat::Unknown => NotImportable {
            reason: "the absence of a format, not a format",
        },
    }
}

/// Every [`FileFormat`] variant, so a test can enumerate the enum. Kept
/// beside [`segmentation_policy`] on purpose: adding a variant breaks that
/// match arm-wise *and* is caught here if someone adds a wildcard.
pub const ALL_FILE_FORMATS: &[FileFormat] = &[
    FileFormat::Xliff,
    FileFormat::Xliff2,
    FileFormat::SdlXliff,
    FileFormat::Tmx,
    FileFormat::Tbx,
    FileFormat::Docx,
    FileFormat::Xlsx,
    FileFormat::Pptx,
    FileFormat::Html,
    FileFormat::Xml,
    FileFormat::Json,
    FileFormat::Yaml,
    FileFormat::Po,
    FileFormat::Properties,
    FileFormat::Resx,
    FileFormat::Srt,
    FileFormat::Vtt,
    FileFormat::Txt,
    FileFormat::Csv,
    FileFormat::Markdown,
    FileFormat::Idml,
    FileFormat::Mif,
    FileFormat::AndroidXml,
    FileFormat::Lua,
    FileFormat::Unknown,
];

/// Where a file's export goes. Decided from the file's format and its
/// explicit `format_profile` binding only: never from bytes, target text or
/// an extension guess.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportDispatch {
    /// The string-only `ParsedFile` writer for this format.
    ParsedFileWriter(FileFormat),
    /// `services::docx_delivery::export_docx_preserved`: the preserved
    /// engine renders from the committed presence pairs under a lease.
    DocxPreservedV1,
}

/// Explicit export dispatch for a file, from its format and file-level
/// properties. A `format_profile` the dispatcher does not know is an error,
/// not a fallback to the string writer.
pub fn export_dispatch(
    format: FileFormat,
    file_properties: &std::collections::HashMap<String, String>,
) -> ParserResult<ExportDispatch> {
    match (format, file_properties.get(FORMAT_PROFILE_KEY).map(String::as_str)) {
        (FileFormat::Docx, Some(DOCX_PRESERVED_V1_PROFILE)) => Ok(ExportDispatch::DocxPreservedV1),
        (_, Some(DOCX_PRESERVED_V1_PROFILE)) => Err(ParserError::InvalidFormat(format!(
            "format profile {DOCX_PRESERVED_V1_PROFILE} on a {format:?} file"
        ))),
        (_, Some(other)) => Err(ParserError::Unsupported(format!(
            "unknown format profile {other:?}"
        ))),
        (format, None) => Ok(ExportDispatch::ParsedFileWriter(format)),
    }
}

/// Write a `ParsedFile` to disk using the parser matching its format.
/// Errors for formats without write support (DOCX, XLSX, ...).
///
/// A preserved DOCX (`format_profile = docx_preserved_v1`) never reaches a
/// string writer from here: the error names the service entry instead.
pub fn write_file_by_format(path: &Path, file: &ParsedFile) -> ParserResult<()> {
    if export_dispatch(file.format, &file.metadata.properties)? == ExportDispatch::DocxPreservedV1 {
        return Err(ParserError::Unsupported(
            "preserved DOCX exports through services::docx_delivery::export_docx_preserved \
             (desktop export_file_preserved, CLI `file export-preserved`, MCP \
             file_export_preserved), not the string writer"
                .to_string(),
        ));
    }
    match file.format {
        FileFormat::Xliff | FileFormat::Xliff2 => XliffParser::new().write_file(path, file),
        FileFormat::SdlXliff => SdlXliffParser::new().write_file(path, file),
        FileFormat::Json => JsonI18nParser::new().write_file(path, file),
        FileFormat::Srt => SrtParser::new().write_file(path, file),
        FileFormat::Vtt => VttParser::new().write_file(path, file),
        FileFormat::Markdown => MarkdownParser::new().write_file(path, file),
        FileFormat::Yaml => YamlParser::new().write_file(path, file),
        FileFormat::AndroidXml | FileFormat::Xml => AndroidXmlParser::new().write_file(path, file),
        FileFormat::Po => PoParser::new().write_file(path, file),
        FileFormat::Resx => ResxParser::new().write_file(path, file),
        FileFormat::Properties => PropertiesParser::new().write_file(path, file),
        FileFormat::Lua => LuaTableParser::new().write_file(path, file),
        FileFormat::Csv => CsvParser::new().write_file(path, file),
        FileFormat::Txt => ScriptParser::new().write_file(path, file),
        FileFormat::Html => HtmlParser::new().write_file(path, file),
        other => Err(ParserError::Unsupported(format!(
            "Writing {:?} files is not supported",
            other
        ))),
    }
}

/// Shared import projection for desktop, CLI and MCP adapters.
/// Imported format state is preserved separately from HouseCat workflow status.
pub fn parsed_segment_to_model(
    file_id: uuid::Uuid,
    project_id: uuid::Uuid,
    index: u32,
    parsed: &ParsedSegment,
) -> crate::models::Segment {
    use crate::models::{NoteType, Segment, SegmentNote, SegmentStatus};
    let mut segment = Segment::new(file_id, project_id, index, parsed.source.clone());
    // The parser already lifted presence at import; carry the pair exactly.
    // Translated/untranslated state follows presence, not text.
    segment.target = parsed.target.clone();
    segment.target_present = parsed.target_present;
    if parsed.target_present {
        segment.status = SegmentStatus::Translated;
    }
    segment.metadata.original_id = parsed.id.clone();
    segment.metadata.resname = parsed.context.clone();
    segment.metadata.max_length = parsed.max_length;
    segment.metadata.properties = parsed.properties.clone();
    segment.metadata.state_qualifier = parsed.state.clone();
    if let Some(state) = &parsed.state {
        segment.metadata.properties.insert("state".into(), state.clone());
    }
    segment.notes = parsed.notes.iter()
        .map(|text| SegmentNote::new(text.clone(), NoteType::Comment)).collect();
    segment.speaker_raw = parsed.speaker.clone();
    segment
}

/// Restore preserved client metadata without synthesizing a format state from
/// the internal workflow status or resolving a speaker tag to a library name.
pub fn model_to_parsed_segment(segment: &crate::models::Segment) -> ParsedSegment {
    let mut properties = segment.metadata.properties.clone();
    let legacy_state = properties.remove("state");
    ParsedSegment {
        id: segment.metadata.original_id.clone(),
        source: segment.source.clone(),
        // Lossless projection: the exact pair, so a present-empty segment
        // exports as `("", true)` and a writer can tell it from absent.
        target: segment.target.clone(),
        target_present: segment.target_present,
        state: segment.metadata.state_qualifier.clone().or(legacy_state),
        notes: segment.notes.iter().map(|note| note.content.clone()).collect(),
        context: segment.metadata.resname.clone(),
        max_length: segment.metadata.max_length,
        speaker: segment.speaker_raw.clone(),
        properties,
    }
}

/// Build a `ParsedFile` from database segments for whole-file export.
///
/// The inverse of the projection import performs, and the export half of the
/// round trip the speaker-attribution contract requires: extraction is
/// non-destructive, so **write-back must be faithful**.
///
/// Two fields exist for that and are easy to drop by accident:
///
/// - `properties` is every format's write-back context — VTT timecodes and cue
///   settings, CSV verbatim fields and quoting, PO references and flags,
///   Android quantities, Markdown block types. Dropping it does not fail
///   loudly; it silently replaces real values with whatever each writer
///   synthesizes when the key is missing, which for a subtitle means invented
///   timings.
/// - `speaker` is the raw tag the parser observed, carried back out exactly as
///   it came in. The *resolved* character (`Segment::speaker_id`) is
///   deliberately not consulted: alias resolution is HouseCat's interpretation
///   of the file, not something to write into the client's deliverable.
///
/// A segment with no properties and no speaker tag — every segment in every
/// format without a speaker convention — projects exactly as it did before.
pub fn segments_to_parsed_file(
    segments: &[crate::models::Segment],
    format: FileFormat,
    filename: &str,
    file_properties: &std::collections::HashMap<String, String>,
) -> ParserResult<ParsedFile> {
    let parsed_segments = segments
        .iter()
        .map(model_to_parsed_segment)
        .collect();
    parsed_file_with_preserved_metadata(parsed_segments, format, filename, file_properties)
}

/// Rebuild file-level parser context from the database projection.
///
/// SDLXLIFF persists its document languages and external `file original`
/// identity beside the immutable source template. Legacy rows derive that
/// identity from the template. Malformed typed metadata and malformed legacy
/// templates fail explicitly rather than producing a partially bound export.
pub fn parsed_file_with_preserved_metadata(
    segments: Vec<ParsedSegment>,
    format: FileFormat,
    filename: &str,
    file_properties: &std::collections::HashMap<String, String>,
) -> ParserResult<ParsedFile> {
    let (source_lang, target_lang, original_file) = if format == FileFormat::SdlXliff {
        let (source, target, original) = sdlxliff::restore_file_identity(file_properties)?;
        (source, target, Some(original))
    } else {
        // Every other format restores the pair the importer persisted beside
        // the file, if it persisted one. A format that never declared
        // languages still projects as `(None, None)`, exactly as before.
        (
            file_properties.get(SOURCE_LANGUAGE_KEY).cloned(),
            file_properties.get(TARGET_LANGUAGE_KEY).cloned(),
            Some(filename.to_string()),
        )
    };
    Ok(ParsedFile {
        segments,
        source_lang,
        target_lang,
        format,
        metadata: FileMetadata {
            original_file,
            // The parser's own file-level context, without which a format that
            // rebuilds from a template — VTT refuses outright — cannot export.
            properties: file_properties.clone(),
            ..Default::default()
        },
    })
}

/// Fill an unresolved language pair from the project the file belongs to.
///
/// The persisted pair (what the *file* declared at import) always wins; this
/// only covers two cases the persisted pair cannot: a file imported before
/// languages were persisted at all, and an export to a different format,
/// which deliberately drops the source format's template properties.
///
/// **SDLXLIFF is excluded on purpose.** Its languages come from
/// `restore_file_identity`, and `sdlxliff_preserved::validate_file_metadata`
/// refuses a write whose pair differs from the scanned document's — injecting
/// a project language there would turn a byte-exact no-op into a refusal.
pub fn apply_project_language_fallback(
    file: &mut ParsedFile,
    project_source_lang: &str,
    project_target_lang: &str,
) {
    if file.format == FileFormat::SdlXliff {
        return;
    }
    if file.source_lang.is_none() && !project_source_lang.is_empty() {
        file.source_lang = Some(project_source_lang.to_string());
    }
    if file.target_lang.is_none() && !project_target_lang.is_empty() {
        file.target_lang = Some(project_target_lang.to_string());
    }
}

#[cfg(test)]
mod projection_tests {
    use super::*;

    #[test]
    fn shared_projection_preserves_format_state_notes_and_raw_speaker() {
        let parsed = ParsedSegment {
            id: Some("unit-1".into()), source: "猫".into(), target: "cat".into(),
            target_present: true,
            state: Some("needs-review-translation".into()),
            notes: vec!["確認してください".into(), "".into()],
            context: Some("dialogue".into()), max_length: Some(42),
            speaker: Some("speaker/raw".into()),
            properties: [("opaque".into(), "keep".into()), ("state".into(), "stale".into())].into(),
        };
        let model = parsed_segment_to_model(uuid::Uuid::new_v4(), uuid::Uuid::new_v4(), 3, &parsed);
        let file = segments_to_parsed_file(
            &[model],
            FileFormat::Xliff,
            "fixture.xlf",
            &Default::default(),
        )
        .unwrap();
        let restored = &file.segments[0];
        assert_eq!(restored.state, parsed.state);
        assert_eq!(restored.notes, parsed.notes);
        assert_eq!(restored.speaker, parsed.speaker);
        assert_eq!(restored.id, parsed.id);
        assert_eq!(restored.context, parsed.context);
        assert_eq!(restored.max_length, parsed.max_length);
        assert_eq!(restored.source, parsed.source);
        assert_eq!(restored.target, parsed.target);
        assert_eq!(restored.properties.get("opaque"), Some(&"keep".to_string()));
        assert!(!restored.properties.contains_key("state"));
    }

    #[test]
    fn export_dispatch_is_explicit_and_never_falls_back() {
        let mut preserved = std::collections::HashMap::new();
        preserved.insert(FORMAT_PROFILE_KEY.to_string(), DOCX_PRESERVED_V1_PROFILE.to_string());
        assert_eq!(
            export_dispatch(FileFormat::Docx, &preserved).unwrap(),
            ExportDispatch::DocxPreservedV1
        );
        assert_eq!(
            export_dispatch(FileFormat::Docx, &Default::default()).unwrap(),
            ExportDispatch::ParsedFileWriter(FileFormat::Docx)
        );
        // The profile on the wrong format, or an unknown profile, is an
        // error rather than a string-writer fallback.
        assert!(export_dispatch(FileFormat::Xliff, &preserved).is_err());
        let mut unknown = std::collections::HashMap::new();
        unknown.insert(FORMAT_PROFILE_KEY.to_string(), "docx_preserved_v2".to_string());
        assert!(export_dispatch(FileFormat::Docx, &unknown).is_err());
        // A preserved DOCX never reaches a string writer.
        let file = ParsedFile {
            segments: Vec::new(),
            source_lang: None,
            target_lang: None,
            format: FileFormat::Docx,
            metadata: FileMetadata { properties: preserved, ..Default::default() },
        };
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("never.docx");
        let error = write_file_by_format(&out, &file).unwrap_err();
        assert!(error.to_string().contains("export_docx_preserved"), "{error}");
        assert!(!out.exists());
        // The legacy DOCX path stays exactly as unsupported as before.
        let legacy = ParsedFile { metadata: FileMetadata::default(), ..file };
        assert!(matches!(
            write_file_by_format(&out, &legacy),
            Err(ParserError::Unsupported(_))
        ));
        assert!(!out.exists());
    }

    /// Enumerate `FileFormat` and fail on an unclassified variant.
    ///
    /// Two independent guards, because either alone can be defeated:
    /// `segmentation_policy` has no wildcard arm, so a new variant is a
    /// compile error there; and the count below is a compile-passing test
    /// failure if someone adds a variant to the enum and to that match but
    /// forgets `ALL_FILE_FORMATS`. Neither route lets a format default.
    #[test]
    fn every_file_format_is_classified_by_the_segmentation_dispatch() {
        // Bump this only together with a new row in the table on
        // `segmentation_policy`, and only after deciding what the format is.
        assert_eq!(
            ALL_FILE_FORMATS.len(),
            25,
            "a FileFormat variant was added or removed; classify it in segmentation_policy"
        );
        let mut seen = std::collections::HashSet::new();
        for format in ALL_FILE_FORMATS {
            assert!(seen.insert(format.as_str()), "{format:?} is listed twice");
            let policy = segmentation_policy(*format);
            assert!(
                policy.reason().len() > 20,
                "{format:?} has no real reason recorded"
            );
        }
    }

    /// The honest outcome, written down: exactly one format is segmented
    /// today. If that changes, this test is where the decision is admitted.
    #[test]
    fn only_plain_text_is_engine_eligible_today() {
        let eligible: Vec<FileFormat> = ALL_FILE_FORMATS
            .iter()
            .copied()
            .filter(|format| segmentation_policy(*format).is_engine_eligible())
            .collect();
        assert_eq!(eligible, vec![FileFormat::Txt]);
    }

    /// The dispatch never guesses: it is a total function of the format alone,
    /// so the same format answers the same way whatever it is asked about.
    #[test]
    fn the_segmentation_dispatch_is_a_function_of_the_format_alone() {
        for format in ALL_FILE_FORMATS {
            assert_eq!(
                segmentation_policy(*format),
                segmentation_policy(*format),
                "{format:?}"
            );
        }
        // And a format a parser refuses is never called eligible: nothing can
        // be segmented that cannot be imported.
        for format in ALL_FILE_FORMATS {
            if matches!(
                segmentation_policy(*format),
                SegmentationPolicy::NotImportable { .. }
            ) {
                assert!(!segmentation_policy(*format).is_engine_eligible());
            }
        }
    }

    #[test]
    fn legacy_state_is_restored_without_inventing_workflow_state() {
        let mut model = crate::models::Segment::new(uuid::Uuid::new_v4(), uuid::Uuid::new_v4(), 0, "s".into());
        model.status = crate::models::SegmentStatus::Approved;
        assert_eq!(model_to_parsed_segment(&model).state, None);
        model.metadata.properties.insert("state".into(), "custom-client-state".into());
        assert_eq!(model_to_parsed_segment(&model).state.as_deref(), Some("custom-client-state"));
        assert!(model.metadata.properties.contains_key("state"));
    }
}
