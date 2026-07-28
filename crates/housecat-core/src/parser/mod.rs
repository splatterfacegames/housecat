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
pub mod common;

#[cfg(test)]
mod roundtrip_tests;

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

use std::path::Path;
use crate::models::FileFormat;

/// Write a ParsedFile to disk using the parser matching its format.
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
        other => Err(ParserError::Unsupported(format!(
            "Writing {:?} files is not supported",
            other
        ))),
    }
}

/// Build a ParsedFile from database segments for whole-file export
pub fn segments_to_parsed_file(
    segments: &[crate::models::Segment],
    format: FileFormat,
    filename: &str,
) -> ParsedFile {
    ParsedFile {
        segments: segments
            .iter()
            .map(|s| ParsedSegment {
                speaker: None,
                id: s.metadata.original_id.clone(),
                source: s.source.clone(),
                target: s.target.clone(),
                state: None,
                notes: Vec::new(),
                context: s.metadata.resname.clone(),
                max_length: s.metadata.max_length,
                properties: std::collections::HashMap::new(),
            })
            .collect(),
        source_lang: None,
        target_lang: None,
        format,
        metadata: FileMetadata {
            original_file: Some(filename.to_string()),
            ..Default::default()
        },
    }
}
