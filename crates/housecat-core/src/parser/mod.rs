//! File format parsers for CAT file import/export

pub mod xliff;
pub mod sdlxliff;
pub mod tmx;
pub mod tbx;
pub mod docx;
pub mod json_i18n;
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
pub mod common;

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
pub use sillytavern::{
    embed_card_in_png, extract_card_from_png, is_png, parse_card_json, to_card_json, CardError,
    CardSpec,
};

use crate::models::FileFormat;
use std::path::Path;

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

/// Write a `ParsedFile` to disk using the parser matching its format.
/// Errors for formats without write support (DOCX, XLSX, ...).
pub fn write_file_by_format(path: &Path, file: &ParsedFile) -> ParserResult<()> {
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
        other => Err(ParserError::Unsupported(format!(
            "Writing {:?} files is not supported",
            other
        ))),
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
) -> ParsedFile {
    ParsedFile {
        segments: segments
            .iter()
            .map(|s| ParsedSegment {
                speaker: s.speaker_raw.clone(),
                id: s.metadata.original_id.clone(),
                source: s.source.clone(),
                target: s.target.clone(),
                state: None,
                notes: Vec::new(),
                context: s.metadata.resname.clone(),
                max_length: s.metadata.max_length,
                properties: s.metadata.properties.clone(),
            })
            .collect(),
        source_lang: None,
        target_lang: None,
        format,
        metadata: FileMetadata {
            original_file: Some(filename.to_string()),
            // The parser's own file-level context, without which a format that
            // rebuilds from a template — VTT refuses outright — cannot export.
            properties: file_properties.clone(),
            ..Default::default()
        },
    }
}
