//! DOCX (Microsoft Word) parser

use std::io::{Cursor, Read};
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use zip::ZipArchive;

use crate::models::FileFormat;

#[path = "docx_preserved.rs"]
mod preserved;

use super::{BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError, ParserResult};
pub use preserved::{
    author_docx_plain_target_v1, author_docx_target_v1, decode_docx_target_fragment_v1,
    prepare_docx_export_v1, publish_docx_export_v1, render_docx_export_v1,
    verify_docx_target_coverage_v1, CanonicalDocxTargetFragmentV1, DocxExportLease,
    DocxStagedOutputV1, TargetState, VerifiedDocxWritePlanV1,
    encode_docx_target_fragment_v1, project_docx_target_v1, DocxArchiveLimits,
    CanonicalDocxTargetStateV1, DocxNamespaceDependencyV1, DocxNamespacePrefixV1,
    DocxNamespaceUseV1, DocxPackageMember, DocxParagraph, DocxPlainTextPlacementV1,
    DocxPreservedDocument, DocxSourceTargetNodeV1, DocxSpanEdit, DocxStructureNotice,
    DocxTargetAnchorRoleV1, DocxTargetAnchorV1, DocxTargetAuthoringContextV1,
    DocxTargetBoundaryIdV1, DocxTargetCapabilityV1, DocxTargetCodecLimitsV1,
    DocxTargetContainerKindV1, DocxTargetContainerMovementV1, DocxTargetContainerParentV1,
    DocxTargetContainerV1, TargetContentProjection, DocxTargetDraftNodeV1, DocxTargetError,
    DocxExportReceiptV1, DocxTargetFixedLocationV1, DocxTargetFixedOccurrenceV1,
    DocxTargetGraphDraftV1, DocxTargetIntentV1, DocxTargetMovementZoneParentV1,
    DocxTargetMovementZoneV1, DocxTargetNodeV1, DocxTargetOpaquePlacementV1, DocxTargetOpaqueV1,
    DocxTargetStateV1, DocxTargetTextIntervalV1, DocxTargetTextTemplateV1,
    DocxSegmentTargetSnapshotV1, DocxTargetUnitWitnessV1, DocxTextSpan, VerifiedDocxTargetCoverageV1,
    VerifiedDocxTargetGraphV1, VerifiedDocxTargetSkeletonSetV1, VerifiedDocxTargetSkeletonV1,
};

/// DOCX parser
pub struct DocxParser {
    /// Extract text from tables
    pub include_tables: bool,
    /// Extract text from headers/footers
    pub include_headers_footers: bool,
}

impl Default for DocxParser {
    fn default() -> Self {
        Self {
            include_tables: true,
            include_headers_footers: true,
        }
    }
}

impl DocxParser {
    pub fn new() -> Self {
        Self::default()
    }

    fn extract_text_from_xml(&self, xml_content: &str) -> Vec<String> {
        let mut texts = Vec::new();
        let mut reader = Reader::from_str(xml_content);
        reader.config_mut().trim_text(false);

        let mut buf = Vec::new();
        let mut current_paragraph = String::new();
        let mut in_text = false;

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    match e.name().as_ref() {
                        b"w:t" => {
                            in_text = true;
                        }
                        b"w:p"
                            // New paragraph
                            if !current_paragraph.is_empty() => {
                                texts.push(current_paragraph.clone());
                                current_paragraph.clear();
                            }
                        _ => {}
                    }
                }
                Ok(Event::End(ref e)) => {
                    if e.name().as_ref() == b"w:t" {
                        in_text = false;
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if in_text {
                        current_paragraph.push_str(&e.unescape().unwrap_or_default());
                    }
                }
                Ok(Event::Eof) => break,
                Err(_) => break,
                _ => {}
            }
            buf.clear();
        }

        // Add last paragraph
        if !current_paragraph.is_empty() {
            texts.push(current_paragraph);
        }

        texts
    }
}

impl BilingualParser for DocxParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let cursor = Cursor::new(data);
        let mut archive = ZipArchive::new(cursor)?;

        let mut all_texts = Vec::new();
        let mut metadata = FileMetadata::default();

        // Extract document.xml (main content)
        if let Ok(mut file) = archive.by_name("word/document.xml") {
            let mut content = String::new();
            file.read_to_string(&mut content)?;
            all_texts.extend(self.extract_text_from_xml(&content));
        }

        // Extract headers
        if self.include_headers_footers {
            for i in 0..archive.len() {
                let name = archive.by_index(i)?.name().to_string();
                if name.starts_with("word/header") && name.ends_with(".xml") {
                    if let Ok(mut file) = archive.by_name(&name) {
                        let mut content = String::new();
                        file.read_to_string(&mut content)?;
                        all_texts.extend(self.extract_text_from_xml(&content));
                    }
                }
            }
        }

        // Extract footers
        if self.include_headers_footers {
            for i in 0..archive.len() {
                let name = archive.by_index(i)?.name().to_string();
                if name.starts_with("word/footer") && name.ends_with(".xml") {
                    if let Ok(mut file) = archive.by_name(&name) {
                        let mut content = String::new();
                        file.read_to_string(&mut content)?;
                        all_texts.extend(self.extract_text_from_xml(&content));
                    }
                }
            }
        }

        // Extract core.xml for metadata
        if let Ok(mut file) = archive.by_name("docProps/core.xml") {
            let mut content = String::new();
            file.read_to_string(&mut content)?;
            // Basic metadata extraction
            if content.contains("<dc:creator>") {
                if let Some(start) = content.find("<dc:creator>") {
                    if let Some(end) = content[start..].find("</dc:creator>") {
                        let creator = &content[start + 12..start + end];
                        metadata
                            .properties
                            .insert("creator".to_string(), creator.to_string());
                    }
                }
            }
        }

        // Convert texts to segments
        let segments: Vec<ParsedSegment> = all_texts
            .into_iter()
            .filter(|t| !t.trim().is_empty())
            .enumerate()
            .map(|(i, text)| ParsedSegment {
                id: Some(format!("{}", i + 1)),
                source: text,
                target: String::new(),
                target_present: false,
                state: None,
                notes: Vec::new(),
                context: None,
                max_length: None,
                speaker: None,
                properties: std::collections::HashMap::new(),
            })
            .collect();

        Ok(ParsedFile {
            segments,
            source_lang: None,
            target_lang: None,
            format: FileFormat::Docx,
            metadata,
        })
    }

    fn write_file(&self, _path: &Path, _file: &ParsedFile) -> ParserResult<()> {
        // DOCX writing requires preserving the original structure
        // This is complex and typically done by modifying the original file
        Err(ParserError::Unsupported(
            "DOCX writing requires original file. Use export to XLIFF instead.".to_string(),
        ))
    }

    fn extensions(&self) -> &[&str] {
        &["docx"]
    }
}

#[cfg(test)]
mod tests {
    // DOCX tests require actual DOCX files
    // Skipping for now
}
