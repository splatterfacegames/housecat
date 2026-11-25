//! DOCX (Microsoft Word) parser

use std::io::{Cursor, Read};
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zip::ZipArchive;

use crate::models::FileFormat;

#[path = "docx_preserved.rs"]
mod preserved;

use super::{BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError, ParserResult};
pub use preserved::{
    author_docx_display_target_v1, author_docx_plain_target_v1, author_docx_target_v1, decode_docx_target_fragment_v1,
    prepare_docx_export_v1, publish_docx_export_v1, render_docx_export_v1,
    verify_docx_target_coverage_v1, CanonicalDocxTargetFragmentV1, DocxExportLease,
    DocxStagedOutputV1, TargetState, VerifiedDocxWritePlanV1,
    encode_docx_target_fragment_v1, project_docx_target_v1, DocxArchiveLimits,
    CanonicalDocxTargetStateV1, DocxNamespaceDependencyV1, DocxNamespacePrefixV1,
    DocxNamespaceUseV1, DocxOpaqueKindV1, DocxPackageMember, DocxParagraph, DocxParagraphItemV1,
    DocxParagraphManifestV1, DocxPlainTextPlacementV1,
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

// ---------------------------------------------------------------------------
// Preserved import: unit binding and projection
// ---------------------------------------------------------------------------

/// The one segment property that carries a preserved DOCX unit binding
/// (`preserved-backup-contract-proposal.md`, "Each persisted segment has
/// exactly one property named `housecat:docx-unit`").
pub const DOCX_UNIT_BINDING_KEY: &str = "housecat:docx-unit";
const DOCX_UNIT_BINDING_SCHEMA: &str = "housecat.docx.unit";
const DOCX_UNIT_BINDING_VERSION: u64 = 1;

/// Wire shape of the `housecat:docx-unit` property. Field order is
/// alphabetical so the encoding is canonical; the decoder is strict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DocxUnitBindingWireV1 {
    document_epoch: String,
    package_sha256: String,
    paragraph_path: String,
    part_uri: String,
    schema: String,
    source_graph_sha256: String,
    version: u64,
}

/// A strictly decoded unit binding: the segment's structural evidence
/// (`DecodedDocxUnitBindingV1` of the target-graph proposal).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedDocxUnitBindingV1 {
    pub document_epoch: Uuid,
    pub package_sha256: String,
    pub part_uri: String,
    pub paragraph_path: String,
    pub source_graph_sha256: String,
}

fn canonical_digest(value: &str, what: &str) -> ParserResult<()> {
    if value.len() != 64 || !value.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(ParserError::InvalidFormat(format!(
            "{what} is not a lowercase 64-digit SHA-256"
        )));
    }
    Ok(())
}

fn canonical_uuid(value: &str, what: &str) -> ParserResult<Uuid> {
    let parsed = Uuid::parse_str(value)
        .map_err(|_| ParserError::InvalidFormat(format!("{what} is not a UUID")))?;
    if parsed.to_string() != value {
        return Err(ParserError::InvalidFormat(format!(
            "{what} is not the canonical lowercase hyphenated spelling"
        )));
    }
    if parsed.is_nil() {
        return Err(ParserError::InvalidFormat(format!("{what} is nil")));
    }
    Ok(parsed)
}

fn safe_part_uri(value: &str) -> ParserResult<()> {
    let safe = !value.is_empty()
        && !value.starts_with('/')
        && !value.contains('\\')
        && !value.contains("//")
        && value.split('/').all(|segment| !segment.is_empty() && segment != "." && segment != "..");
    if !safe {
        return Err(ParserError::InvalidFormat(
            "part_uri is not a safe canonical package path".into(),
        ));
    }
    Ok(())
}

impl DecodedDocxUnitBindingV1 {
    /// Canonical JSON spelling. The same typed binding always encodes to
    /// the same bytes, but the bytes are not digest authority.
    pub fn encode(&self) -> String {
        serde_json::to_string(&DocxUnitBindingWireV1 {
            document_epoch: self.document_epoch.to_string(),
            package_sha256: self.package_sha256.clone(),
            paragraph_path: self.paragraph_path.clone(),
            part_uri: self.part_uri.clone(),
            schema: DOCX_UNIT_BINDING_SCHEMA.into(),
            source_graph_sha256: self.source_graph_sha256.clone(),
            version: DOCX_UNIT_BINDING_VERSION,
        })
        .expect("binding wire shape serializes")
    }

    /// Strict decoder: exactly the seven fields, no duplicates or unknowns,
    /// canonical UUID and digests, a safe part URI, the known schema and
    /// version. Anything else is an error, never a lenient binding.
    pub fn decode(json: &str) -> ParserResult<Self> {
        let wire: DocxUnitBindingWireV1 = serde_json::from_str(json)
            .map_err(|error| ParserError::InvalidFormat(format!("unit binding: {error}")))?;
        if wire.schema != DOCX_UNIT_BINDING_SCHEMA {
            return Err(ParserError::InvalidFormat(format!(
                "unit binding schema {:?} is not {DOCX_UNIT_BINDING_SCHEMA}",
                wire.schema
            )));
        }
        if wire.version != DOCX_UNIT_BINDING_VERSION {
            return Err(ParserError::InvalidFormat(format!(
                "unit binding version {} is not {DOCX_UNIT_BINDING_VERSION}",
                wire.version
            )));
        }
        let document_epoch = canonical_uuid(&wire.document_epoch, "document_epoch")?;
        canonical_digest(&wire.package_sha256, "package_sha256")?;
        canonical_digest(&wire.source_graph_sha256, "source_graph_sha256")?;
        safe_part_uri(&wire.part_uri)?;
        if wire.paragraph_path.is_empty() {
            return Err(ParserError::InvalidFormat("paragraph_path is empty".into()));
        }
        Ok(Self {
            document_epoch,
            package_sha256: wire.package_sha256,
            part_uri: wire.part_uri,
            paragraph_path: wire.paragraph_path,
            source_graph_sha256: wire.source_graph_sha256,
        })
    }
}

/// A preserved-engine import: the immutable document plus its projection
/// onto `ParsedFile`, one absent segment per manifest unit, each carrying
/// its unit binding. Registration of the epoch is the delivery service's
/// job; the parser has no database.
#[derive(Debug, Clone)]
pub struct DocxPreservedImport {
    pub document: DocxPreservedDocument,
    pub document_epoch: Uuid,
    pub file: ParsedFile,
}

/// File-level metadata keys a preserved import records beside the profile.
pub const DOCX_DOCUMENT_EPOCH_KEY: &str = "housecat:docx-document-epoch";
pub const DOCX_PACKAGE_SHA256_KEY: &str = "housecat:docx-package-sha256";

impl DocxParser {
    /// Parse `bytes` with the preserved engine for a new document epoch.
    ///
    /// Segment order is the manifest's unit order; every target is absent
    /// `("", false)`; the source is the frozen annotated rendering.
    pub fn parse_preserved_bytes(
        &self,
        bytes: &[u8],
        document_epoch: Uuid,
    ) -> ParserResult<DocxPreservedImport> {
        if document_epoch.is_nil() {
            return Err(ParserError::InvalidFormat("document epoch is nil".into()));
        }
        let document = DocxPreservedDocument::parse(bytes, DocxArchiveLimits::default())?;
        let package_sha256 = document.package_sha256().to_owned();
        let mut segments = Vec::with_capacity(document.paragraph_manifests_v1().len());
        for manifest in document.paragraph_manifests_v1() {
            let binding = DecodedDocxUnitBindingV1 {
                document_epoch,
                package_sha256: package_sha256.clone(),
                part_uri: manifest.part_uri.clone(),
                paragraph_path: manifest.paragraph_path.clone(),
                source_graph_sha256: document.source_graph_sha256_v1(manifest)?,
            };
            let mut properties = std::collections::HashMap::new();
            properties.insert(DOCX_UNIT_BINDING_KEY.to_owned(), binding.encode());
            segments.push(ParsedSegment {
                id: None,
                source: DocxPreservedDocument::annotated_source_v1(manifest),
                target: String::new(),
                target_present: false,
                state: None,
                notes: Vec::new(),
                context: None,
                max_length: None,
                speaker: None,
                properties,
            });
        }
        let mut metadata = FileMetadata::default();
        metadata.properties.insert(
            super::FORMAT_PROFILE_KEY.to_owned(),
            super::DOCX_PRESERVED_V1_PROFILE.to_owned(),
        );
        metadata
            .properties
            .insert(DOCX_DOCUMENT_EPOCH_KEY.to_owned(), document_epoch.to_string());
        metadata
            .properties
            .insert(DOCX_PACKAGE_SHA256_KEY.to_owned(), package_sha256);
        Ok(DocxPreservedImport {
            document,
            document_epoch,
            file: ParsedFile {
                segments,
                source_lang: None,
                target_lang: None,
                format: FileFormat::Docx,
                metadata,
            },
        })
    }
}

/// Legacy DOCX parser: flattens paragraphs to strings. Its import stays for
/// legacy projects; `write_file` is `Unsupported` — preserved delivery is a
/// distinct service entry, never a rebinding of this writer.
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
    use super::*;

    const TARGET_GRAPH: &[u8] =
        include_bytes!("../../../../tests/fixtures/docx-target-graph/target-graph.docx");

    fn epoch() -> Uuid {
        Uuid::parse_str("12345678-1234-4234-8234-123456789abc").unwrap()
    }

    #[test]
    fn preserved_import_projects_one_absent_bound_segment_per_manifest_unit() {
        let import = DocxParser::new()
            .parse_preserved_bytes(TARGET_GRAPH, epoch())
            .unwrap();
        let manifests = import.document.paragraph_manifests_v1();
        assert_eq!(import.file.segments.len(), manifests.len());
        assert_eq!(import.file.segments.len(), 35);
        assert_eq!(import.file.format, FileFormat::Docx);
        assert_eq!(
            import.file.metadata.properties.get(super::super::FORMAT_PROFILE_KEY).map(String::as_str),
            Some("docx_preserved_v1")
        );
        assert_eq!(
            import.file.metadata.properties.get(DOCX_PACKAGE_SHA256_KEY).map(String::as_str),
            Some(import.document.package_sha256())
        );
        for (segment, manifest) in import.file.segments.iter().zip(manifests) {
            assert_eq!(segment.target, "");
            assert!(!segment.target_present);
            assert_eq!(segment.source, DocxPreservedDocument::annotated_source_v1(manifest));
            let binding =
                DecodedDocxUnitBindingV1::decode(&segment.properties[DOCX_UNIT_BINDING_KEY])
                    .unwrap();
            assert_eq!(binding.document_epoch, epoch());
            assert_eq!(binding.package_sha256, import.document.package_sha256());
            assert_eq!(binding.part_uri, manifest.part_uri);
            assert_eq!(binding.paragraph_path, manifest.paragraph_path);
            assert_eq!(
                binding.source_graph_sha256,
                import.document.source_graph_sha256_v1(manifest).unwrap()
            );
            assert_eq!(segment.properties.len(), 1, "exactly one binding property");
        }
        // Manifest order: main document, then header, footer, footnotes.
        let parts: Vec<&str> = manifests.iter().map(|m| m.part_uri.as_str()).collect();
        assert_eq!(parts[0], "word/document.xml");
        assert_eq!(parts[29], "word/header1.xml");
        assert_eq!(parts[30], "word/footer1.xml");
        assert_eq!(parts[31], "word/footnotes.xml");
        assert!(DocxParser::new().parse_preserved_bytes(TARGET_GRAPH, Uuid::nil()).is_err());
    }

    #[test]
    fn legacy_import_still_flattens_and_the_string_writer_stays_unsupported() {
        let legacy = DocxParser::new().parse_bytes(TARGET_GRAPH).unwrap();
        assert_eq!(legacy.segments[0].source, "bodyLinknote");
        assert!(legacy
            .segments
            .iter()
            .all(|segment| segment.properties.is_empty()));
        let error = DocxParser::new()
            .write_file(Path::new("never-written.docx"), &legacy)
            .unwrap_err();
        assert!(matches!(error, ParserError::Unsupported(_)));
        assert!(!Path::new("never-written.docx").exists());
    }
}
