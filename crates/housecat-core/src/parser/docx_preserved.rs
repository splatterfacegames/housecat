//! Immutable, package-preserving DOCX engine.
//!
//! This is deliberately DOCX-specific. It is not wired into `DocxParser` or
//! an adapter until durable artifact storage and the editor representation are
//! available. The writer only replaces addressed `w:t` text nodes in the
//! imported package; it never constructs a generic document from paragraphs.

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Write};
use std::ops::Range;
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::name::ResolveResult;
use quick_xml::reader::{NsReader, Reader};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use zip::{ZipArchive, ZipWriter};

use super::{ParserError, ParserResult};

#[path = "docx_target.rs"]
mod target;

pub use target::{
    author_docx_display_target_v1, author_docx_plain_target_v1, author_docx_target_v1, decode_docx_target_fragment_v1,
    prepare_docx_export_v1, publish_docx_export_v1, render_docx_export_v1,
    verify_docx_target_coverage_v1, CanonicalDocxTargetFragmentV1, DocxExportLease,
    DocxStagedOutputV1, TargetState, VerifiedDocxWritePlanV1,
    encode_docx_target_fragment_v1, project_docx_target_v1, CanonicalDocxTargetStateV1,
    DocxNamespaceDependencyV1, DocxNamespacePrefixV1, DocxNamespaceUseV1, DocxPlainTextPlacementV1,
    DocxSourceTargetNodeV1, DocxTargetAnchorRoleV1, DocxTargetAnchorV1,
    DocxTargetAuthoringContextV1, DocxTargetBoundaryIdV1, DocxTargetCapabilityV1,
    DocxTargetCodecLimitsV1, DocxTargetContainerKindV1, DocxTargetContainerMovementV1,
    DocxTargetContainerParentV1, DocxTargetContainerV1, TargetContentProjection,
    DocxTargetDraftNodeV1, DocxTargetError, DocxExportReceiptV1, DocxTargetFixedLocationV1,
    DocxTargetFixedOccurrenceV1, DocxTargetGraphDraftV1, DocxTargetIntentV1,
    DocxTargetMovementZoneParentV1, DocxTargetMovementZoneV1, DocxTargetNodeV1,
    DocxTargetOpaquePlacementV1, DocxTargetOpaqueV1, DocxTargetStateV1, DocxTargetTextIntervalV1,
    DocxTargetTextTemplateV1, DocxSegmentTargetSnapshotV1, DocxTargetUnitWitnessV1,
    VerifiedDocxTargetCoverageV1, VerifiedDocxTargetGraphV1, VerifiedDocxTargetSkeletonSetV1,
    VerifiedDocxTargetSkeletonV1,
};

const WORD_NS: &[u8] = b"http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const RELATIONSHIP_NS: &[u8] =
    b"http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const OPC_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const OPC_TYPES_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const OFFICE_DOCUMENT_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";

/// Bounded resource use for a DOCX package. These defaults are intentionally
/// finite; larger-document support needs separately measured acceptance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocxArchiveLimits {
    pub max_input_bytes: u64,
    pub max_total_expanded_bytes: u64,
    pub max_member_expanded_bytes: u64,
    pub max_members: usize,
    pub max_xml_nodes: u32,
    pub max_xml_nesting_depth: usize,
    pub max_source_graph_items: usize,
    pub max_source_graph_bytes: u64,
}

impl Default for DocxArchiveLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: 64 * 1024 * 1024,
            max_total_expanded_bytes: 256 * 1024 * 1024,
            max_member_expanded_bytes: 64 * 1024 * 1024,
            max_members: 10_000,
            max_xml_nodes: 1_000_000,
            max_xml_nesting_depth: 512,
            max_source_graph_items: 1_000_000,
            max_source_graph_bytes: 256 * 1024 * 1024,
        }
    }
}

/// Immutable inventory for an OPC member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxPackageMember {
    pub uri: String,
    pub uncompressed_sha256: String,
    pub uncompressed_bytes: u64,
}

/// A non-text structure retained in place and not presented as ordinary text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxStructureNotice {
    pub part_uri: String,
    pub node_path: String,
    pub kind: String,
}

/// An imported WordprocessingML paragraph and its ordered editable text spans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxParagraph {
    pub part_uri: String,
    pub node_path: String,
    pub span_ids: Vec<String>,
}

/// Version-1 ordered source graph for one WordprocessingML paragraph.
///
/// This describes imported source structure only. It intentionally does not
/// define which target-code movements a later translation codec may admit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxParagraphManifestV1 {
    pub part_uri: String,
    pub paragraph_path: String,
    pub items: Vec<DocxParagraphItemV1>,
}

/// One item in an imported paragraph's source graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxParagraphItemV1 {
    TextSlot {
        span_id: String,
        node_path: String,
        run_path: Option<String>,
        relationship_id: Option<String>,
        source: String,
    },
    OpaqueCode {
        code_id: String,
        node_path: String,
        kind: DocxOpaqueKindV1,
        payload_sha256: String,
    },
}

/// Closed set of opaque source structures supported by graph version 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocxOpaqueKindV1 {
    Field,
    RevisionInsertion,
    RevisionDeletion,
    RevisionMoveFrom,
    RevisionMoveTo,
    Drawing,
    EmbeddedObject,
    Tab,
    PositionalTab,
    LineBreak,
    PageBreak,
    ColumnBreak,
    CarriageReturn,
    NoBreakHyphen,
    SoftHyphen,
    Symbol,
    FootnoteReference,
    FootnoteMarker,
    EndnoteReference,
    EndnoteMarker,
    CommentReference,
    FootnoteSeparator,
    FootnoteContinuationSeparator,
    RenderedPageBreak,
}

impl DocxOpaqueKindV1 {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Field => "field",
            Self::RevisionInsertion => "revision_insertion",
            Self::RevisionDeletion => "revision_deletion",
            Self::RevisionMoveFrom => "revision_move_from",
            Self::RevisionMoveTo => "revision_move_to",
            Self::Drawing => "drawing",
            Self::EmbeddedObject => "embedded_object",
            Self::Tab => "tab",
            Self::PositionalTab => "positional_tab",
            Self::LineBreak => "line_break",
            Self::PageBreak => "page_break",
            Self::ColumnBreak => "column_break",
            Self::CarriageReturn => "carriage_return",
            Self::NoBreakHyphen => "no_break_hyphen",
            Self::SoftHyphen => "soft_hyphen",
            Self::Symbol => "symbol",
            Self::FootnoteReference => "footnote_reference",
            Self::FootnoteMarker => "footnote_marker",
            Self::EndnoteReference => "endnote_reference",
            Self::EndnoteMarker => "endnote_marker",
            Self::CommentReference => "comment_reference",
            Self::FootnoteSeparator => "footnote_separator",
            Self::FootnoteContinuationSeparator => "footnote_continuation_separator",
            Self::RenderedPageBreak => "rendered_page_break",
        }
    }
}

/// An editable `w:t` node. The source ranges and original bytes remain private
/// to the immutable engine; callers can inspect identity and context only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxTextSpan {
    pub span_id: String,
    pub part_uri: String,
    pub node_path: String,
    pub paragraph_path: String,
    pub run_path: Option<String>,
    pub relationship_id: Option<String>,
    pub source: String,
    content_range: Range<usize>,
    start_tag_range: Range<usize>,
    original_content: Vec<u8>,
    content_kind: TextContentKind,
    self_closing: bool,
    end_tag: String,
    has_xml_space: bool,
    xml_space_preserve: bool,
}

/// One targeted, optimistic text replacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxSpanEdit {
    pub span_id: String,
    pub expected_source: String,
    pub replacement: String,
}

impl DocxSpanEdit {
    pub fn new(
        span_id: impl Into<String>,
        expected_source: impl Into<String>,
        replacement: impl Into<String>,
    ) -> Self {
        Self {
            span_id: span_id.into(),
            expected_source: expected_source.into(),
            replacement: replacement.into(),
        }
    }
}

/// A parsed DOCX package whose original bytes are held privately and never
/// mutated. It is intentionally not the application-wide preserved-document
/// schema.
#[derive(Debug, Clone)]
pub struct DocxPreservedDocument {
    original_package: Vec<u8>,
    package_sha256: String,
    members: Vec<DocxPackageMember>,
    member_payloads: HashMap<String, Vec<u8>>,
    paragraphs: Vec<DocxParagraph>,
    paragraph_manifests_v1: Vec<DocxParagraphManifestV1>,
    spans: Vec<DocxTextSpan>,
    structures: Vec<DocxStructureNotice>,
    limits: DocxArchiveLimits,
}

impl DocxPreservedDocument {
    /// Strictly validates and inventories an immutable DOCX package.
    pub fn parse(bytes: &[u8], limits: DocxArchiveLimits) -> ParserResult<Self> {
        if bytes.len() as u64 > limits.max_input_bytes {
            return Err(limit_error(
                "input package",
                bytes.len() as u64,
                limits.max_input_bytes,
            ));
        }
        let package_sha256 = sha256(bytes);
        let package = read_package(bytes, limits)?;
        validate_opc(&package, limits)?;

        let mut paragraphs = Vec::new();
        let mut spans = Vec::new();
        let mut structures = Vec::new();
        let mut paragraph_manifests_v1 = Vec::new();
        let text_parts = package
            .entries
            .iter()
            .filter(|(uri, _)| is_text_part(uri))
            .collect::<Vec<_>>();
        let mut graph_budget = SourceGraphBudget::new(limits);
        for (uri, content) in text_parts {
            let scanned = scan_text_part(uri, content, &package_sha256, limits, &mut graph_budget)?;
            paragraphs.extend(scanned.paragraphs);
            paragraph_manifests_v1.extend(scanned.paragraph_manifests_v1);
            spans.extend(scanned.spans);
            structures.extend(scanned.structures);
        }
        paragraph_manifests_v1
            .sort_by(|left, right| text_part_order(&left.part_uri, &right.part_uri));

        let members = package
            .entries
            .iter()
            .map(|(uri, content)| DocxPackageMember {
                uri: uri.clone(),
                uncompressed_sha256: sha256(content),
                uncompressed_bytes: content.len() as u64,
            })
            .collect();

        Ok(Self {
            original_package: bytes.to_vec(),
            package_sha256,
            members,
            member_payloads: package.entries.into_iter().collect(),
            paragraphs,
            paragraph_manifests_v1,
            spans,
            structures,
            limits,
        })
    }

    pub fn package_sha256(&self) -> &str {
        &self.package_sha256
    }

    pub fn members(&self) -> &[DocxPackageMember] {
        &self.members
    }

    pub fn paragraphs(&self) -> &[DocxParagraph] {
        &self.paragraphs
    }

    pub fn paragraph_manifests_v1(&self) -> &[DocxParagraphManifestV1] {
        &self.paragraph_manifests_v1
    }

    /// Render the exact version-1 annotated source compatibility string.
    pub fn annotated_source_v1(manifest: &DocxParagraphManifestV1) -> String {
        annotated_source_v1(manifest)
    }

    /// Compute the frozen version-1 source graph digest for a manifest.
    pub fn source_graph_sha256_v1(
        &self,
        manifest: &DocxParagraphManifestV1,
    ) -> ParserResult<String> {
        source_graph_sha256_v1(&self.package_sha256, manifest)
    }

    pub fn spans(&self) -> &[DocxTextSpan] {
        &self.spans
    }

    pub fn structures(&self) -> &[DocxStructureNotice] {
        &self.structures
    }

    /// Validates all edits before staging an exact no-op or a minimal
    /// addressed-text package rewrite. An existing destination is only
    /// replaced after the staged package can be reopened and revalidated.
    ///
    /// An empty edit list is byte-identical. Edited packages retain untouched
    /// members through ZIP raw-copy, but their overall ZIP bytes and central
    /// directory metadata may differ from the imported package.
    pub fn write_edits(&self, destination: &Path, edits: &[DocxSpanEdit]) -> ParserResult<()> {
        let replacements = self.validate_edits(edits)?;
        let bytes = if replacements.is_empty() {
            self.original_package.clone()
        } else {
            self.render_edits(&replacements)?
        };
        self.validate_rendered(&bytes, &replacements)?;
        publish_atomically(destination, &bytes, |reopened| {
            self.validate_rendered(reopened, &replacements)
        })
    }

    fn validate_edits(&self, edits: &[DocxSpanEdit]) -> ParserResult<HashMap<String, String>> {
        let by_id: HashMap<&str, &DocxTextSpan> = self
            .spans
            .iter()
            .map(|span| (span.span_id.as_str(), span))
            .collect();
        let mut replacements = HashMap::with_capacity(edits.len());
        for edit in edits {
            if replacements.contains_key(&edit.span_id) {
                return Err(invalid(format!(
                    "duplicate DOCX span edit {}",
                    edit.span_id
                )));
            }
            let span = by_id
                .get(edit.span_id.as_str())
                .ok_or_else(|| invalid(format!("unknown or stale DOCX span {}", edit.span_id)))?;
            if span.source != edit.expected_source {
                return Err(invalid(format!(
                    "DOCX span {} source mismatch",
                    edit.span_id
                )));
            }
            if !is_valid_xml_text(&edit.replacement) {
                return Err(ParserError::Encoding(format!(
                    "DOCX span {} replacement contains an invalid XML character",
                    edit.span_id
                )));
            }
            replacements.insert(edit.span_id.clone(), edit.replacement.clone());
        }
        Ok(replacements)
    }

    fn render_edits(&self, replacements: &HashMap<String, String>) -> ParserResult<Vec<u8>> {
        let mut edits_by_part: HashMap<&str, Vec<(&DocxTextSpan, &str)>> = HashMap::new();
        for span in &self.spans {
            if let Some(replacement) = replacements.get(&span.span_id) {
                edits_by_part
                    .entry(span.part_uri.as_str())
                    .or_default()
                    .push((span, replacement));
            }
        }
        let mut modified_parts: HashMap<String, Vec<u8>> = HashMap::new();
        for (uri, mut part_edits) in edits_by_part {
            let mut part = self
                .member_payloads
                .get(uri)
                .ok_or_else(|| {
                    invalid(format!(
                        "DOCX span part {uri} is missing from the immutable package"
                    ))
                })?
                .clone();
            part_edits.sort_by_key(|(span, _)| std::cmp::Reverse(span.content_range.start));
            for (span, replacement) in part_edits {
                apply_span_replacement(&mut part, span, replacement)?;
            }
            modified_parts.insert(uri.to_string(), part);
        }

        let mut archive = ZipArchive::new(Cursor::new(self.original_package.as_slice()))?;
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for index in 0..archive.len() {
            let file = archive.by_index(index)?;
            let uri = file.name().to_string();
            if let Some(content) = modified_parts.get(&uri) {
                let options = file.options();
                writer.start_file(&uri, options)?;
                writer.write_all(content)?;
            } else {
                writer.raw_copy_file(file)?;
            }
        }
        Ok(writer.finish()?.into_inner())
    }

    fn validate_rendered(
        &self,
        bytes: &[u8],
        replacements: &HashMap<String, String>,
    ) -> ParserResult<()> {
        if replacements.is_empty() {
            if bytes != self.original_package {
                return Err(invalid("DOCX no-op changed original package bytes"));
            }
            return Ok(());
        }
        let reparsed = Self::parse(bytes, self.limits)?;
        if self.members.len() != reparsed.members.len() {
            return Err(invalid("DOCX edited package member count changed"));
        }
        let changed_parts: HashSet<&str> = self
            .spans
            .iter()
            .filter(|span| replacements.contains_key(&span.span_id))
            .map(|span| span.part_uri.as_str())
            .collect();
        for original in &self.members {
            let candidate = reparsed
                .members
                .iter()
                .find(|member| member.uri == original.uri)
                .ok_or_else(|| invalid(format!("DOCX output lost member {}", original.uri)))?;
            if !changed_parts.contains(original.uri.as_str())
                && candidate.uncompressed_sha256 != original.uncompressed_sha256
            {
                return Err(invalid(format!(
                    "DOCX output changed unaddressed member {}",
                    original.uri
                )));
            }
        }
        if self.spans.len() != reparsed.spans.len() {
            return Err(invalid("DOCX output changed discovered text-span count"));
        }
        for original in &self.spans {
            let candidate = reparsed
                .spans
                .iter()
                .find(|span| {
                    span.part_uri == original.part_uri && span.node_path == original.node_path
                })
                .ok_or_else(|| invalid(format!("DOCX output lost span {}", original.span_id)))?;
            let expected = replacements
                .get(&original.span_id)
                .unwrap_or(&original.source);
            if &candidate.source != expected {
                return Err(invalid(format!(
                    "DOCX output text mismatch at {}",
                    original.span_id
                )));
            }
        }
        Ok(())
    }
}

#[derive(Debug)]
struct Package {
    entries: Vec<(String, Vec<u8>)>,
}

impl Package {
    fn get(&self, uri: &str) -> Option<&[u8]> {
        self.entries
            .iter()
            .find(|(name, _)| name == uri)
            .map(|(_, bytes)| bytes.as_slice())
    }
}

#[derive(Debug)]
struct ScannedPart {
    paragraphs: Vec<DocxParagraph>,
    paragraph_manifests_v1: Vec<DocxParagraphManifestV1>,
    spans: Vec<DocxTextSpan>,
    structures: Vec<DocxStructureNotice>,
}

#[derive(Debug)]
struct ElementFrame {
    namespace: Option<Vec<u8>>,
    local: Vec<u8>,
    path: String,
    child_counts: HashMap<String, usize>,
    relationship_id: Option<String>,
    special: bool,
    opaque_field_scope: Option<FieldScope>,
    field_end: bool,
    opaque_capture: Option<OpaqueCapture>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FieldScope {
    depth: usize,
    active_id: Option<u64>,
}

impl FieldScope {
    fn current(field_stack: &[u64]) -> Self {
        Self {
            depth: field_stack.len(),
            active_id: field_stack.last().copied(),
        }
    }
}

#[derive(Debug)]
struct ParagraphBuild {
    path: String,
    span_ids: Vec<String>,
    items: Vec<DocxParagraphItemV1>,
}

#[derive(Debug)]
struct OpaqueCapture {
    start_offset: usize,
    node_path: String,
    kind: DocxOpaqueKindV1,
}

#[derive(Debug)]
struct ComplexFieldCapture {
    start_offset: usize,
    node_path: String,
    paragraph_path: String,
}

#[derive(Debug)]
struct SourceGraphBudget {
    items: usize,
    bytes: u64,
    scanner_bytes: u64,
    limits: DocxArchiveLimits,
}

impl SourceGraphBudget {
    fn new(limits: DocxArchiveLimits) -> Self {
        Self {
            items: 0,
            bytes: 0,
            scanner_bytes: 0,
            limits,
        }
    }

    fn retain_item(&mut self, bytes: usize) -> ParserResult<()> {
        let next_items = self
            .items
            .checked_add(1)
            .ok_or_else(|| invalid("DOCX source graph item count overflow"))?;
        if next_items > self.limits.max_source_graph_items {
            return Err(limit_error(
                "source graph items",
                next_items as u64,
                self.limits.max_source_graph_items as u64,
            ));
        }
        self.retain_bytes(bytes)?;
        self.items = next_items;
        Ok(())
    }

    fn retain_bytes(&mut self, bytes: usize) -> ParserResult<()> {
        let next_bytes = self
            .bytes
            .checked_add(bytes as u64)
            .ok_or_else(|| invalid("DOCX source graph byte count overflow"))?;
        let aggregate = next_bytes
            .checked_add(self.scanner_bytes)
            .ok_or_else(|| invalid("DOCX source graph aggregate byte count overflow"))?;
        if aggregate > self.limits.max_source_graph_bytes {
            return Err(limit_error(
                "source graph bytes",
                aggregate,
                self.limits.max_source_graph_bytes,
            ));
        }
        self.bytes = next_bytes;
        Ok(())
    }

    fn check_text_growth(&self, current: usize, additional: usize) -> ParserResult<()> {
        let candidate = current
            .checked_add(additional)
            .ok_or_else(|| invalid("DOCX source text byte count overflow"))?;
        let projected = self
            .bytes
            .checked_add(candidate as u64)
            .and_then(|value| value.checked_add(self.scanner_bytes))
            .ok_or_else(|| invalid("DOCX source graph byte count overflow"))?;
        if projected > self.limits.max_source_graph_bytes {
            return Err(limit_error(
                "source graph bytes",
                projected,
                self.limits.max_source_graph_bytes,
            ));
        }
        Ok(())
    }

    fn reserve_scanner_bytes(&mut self, bytes: usize) -> ParserResult<()> {
        let next = self
            .scanner_bytes
            .checked_add(bytes as u64)
            .ok_or_else(|| invalid("DOCX source graph scanner byte count overflow"))?;
        let aggregate = next
            .checked_add(self.bytes)
            .ok_or_else(|| invalid("DOCX source graph aggregate byte count overflow"))?;
        if aggregate > self.limits.max_source_graph_bytes {
            return Err(limit_error(
                "source graph scanner bytes",
                aggregate,
                self.limits.max_source_graph_bytes,
            ));
        }
        self.scanner_bytes = next;
        Ok(())
    }
}

#[derive(Debug)]
struct TextCapture {
    node_path: String,
    paragraph_path: String,
    run_path: Option<String>,
    relationship_id: Option<String>,
    content_start: usize,
    start_tag_range: Range<usize>,
    content_kind: Option<TextContentKind>,
    end_tag: String,
    has_xml_space: bool,
    xml_space_preserve: bool,
    decoded: String,
    captured: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextContentKind {
    Escaped,
    CData,
    Mixed,
    Empty,
}

fn read_package(bytes: &[u8], limits: DocxArchiveLimits) -> ParserResult<Package> {
    let physical_member_count = verify_physical_central_directory(bytes, limits)?;
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    if archive.len() != physical_member_count {
        return Err(invalid(format!(
            "DOCX ZIP decoder exposed {} members from {physical_member_count} physical central-directory records",
            archive.len()
        )));
    }
    if archive.len() > limits.max_members {
        return Err(limit_error(
            "package member count",
            archive.len() as u64,
            limits.max_members as u64,
        ));
    }
    let mut names = HashSet::with_capacity(archive.len());
    let mut total = 0u64;
    let mut entries = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        let mut member = archive.by_index(index)?;
        let uri = member.name().to_string();
        validate_member_uri(&uri)?;
        if !names.insert(uri.clone()) {
            return Err(invalid(format!("duplicate DOCX package member {uri}")));
        }
        if member.encrypted() {
            return Err(ParserError::Unsupported(format!(
                "encrypted DOCX member {uri}"
            )));
        }
        if member.is_symlink() {
            return Err(ParserError::Unsupported(format!(
                "symlink DOCX member {uri}"
            )));
        }
        let declared = member.size();
        if declared > limits.max_member_expanded_bytes {
            return Err(limit_error(
                &format!("member {uri}"),
                declared,
                limits.max_member_expanded_bytes,
            ));
        }
        total = total.checked_add(declared).ok_or_else(|| {
            limit_error(
                "expanded package bytes",
                u64::MAX,
                limits.max_total_expanded_bytes,
            )
        })?;
        if total > limits.max_total_expanded_bytes {
            return Err(limit_error(
                "expanded package bytes",
                total,
                limits.max_total_expanded_bytes,
            ));
        }
        let mut content = Vec::with_capacity(declared as usize);
        let actual = (&mut member)
            .take(limits.max_member_expanded_bytes.saturating_add(1))
            .read_to_end(&mut content)? as u64;
        if actual != declared || actual > limits.max_member_expanded_bytes {
            return Err(limit_error(
                &format!("member {uri}"),
                actual,
                limits.max_member_expanded_bytes,
            ));
        }
        entries.push((uri, content));
    }
    Ok(Package { entries })
}

/// `zip` 2.4 retains central-directory files in an `IndexMap`; an adversarial
/// duplicate name therefore disappears before `ZipArchive::len()` and
/// `by_index()` can see it. Inspect the bounded, classic central-directory
/// records before constructing that view. ZIP64 is explicitly unsupported by
/// this engine's finite DOCX profile rather than being partially interpreted.
fn verify_physical_central_directory(
    bytes: &[u8],
    limits: DocxArchiveLimits,
) -> ParserResult<usize> {
    const EOCD: &[u8; 4] = b"PK\x05\x06";
    const CENTRAL: &[u8; 4] = b"PK\x01\x02";
    let search_start = bytes.len().saturating_sub(65_557);
    let eocd = (search_start..bytes.len().saturating_sub(21))
        .rev()
        .find(|&position| {
            bytes.get(position..position + 4) == Some(EOCD)
                && read_u16(bytes, position + 20)
                    .is_some_and(|comment| position + 22 + comment as usize == bytes.len())
        })
        .ok_or_else(|| invalid("DOCX ZIP lacks a valid end-of-central-directory record"))?;
    let entries = read_u16(bytes, eocd + 10)
        .ok_or_else(|| invalid("truncated DOCX ZIP end-of-central-directory record"))?;
    let directory_size = read_u32(bytes, eocd + 12)
        .ok_or_else(|| invalid("truncated DOCX ZIP central-directory size"))?;
    let directory_start = read_u32(bytes, eocd + 16)
        .ok_or_else(|| invalid("truncated DOCX ZIP central-directory offset"))?;
    if entries == u16::MAX || directory_size == u32::MAX || directory_start == u32::MAX {
        return Err(ParserError::Unsupported(
            "ZIP64 DOCX packages are not supported by the bounded preservation engine".into(),
        ));
    }
    if entries as usize > limits.max_members {
        return Err(limit_error(
            "physical package member count",
            entries as u64,
            limits.max_members as u64,
        ));
    }
    let directory_start = directory_start as usize;
    let directory_end = directory_start
        .checked_add(directory_size as usize)
        .filter(|end| *end == eocd && *end <= bytes.len())
        .ok_or_else(|| invalid("DOCX ZIP central directory is out of bounds"))?;
    let mut offset = directory_start;
    let mut raw_names = HashSet::with_capacity(entries as usize);
    for _ in 0..entries {
        if bytes.get(offset..offset + 4) != Some(CENTRAL) {
            return Err(invalid("DOCX ZIP central directory entry is malformed"));
        }
        let name_length = read_u16(bytes, offset + 28)
            .ok_or_else(|| invalid("truncated DOCX ZIP member name length"))?
            as usize;
        let extra_length = read_u16(bytes, offset + 30)
            .ok_or_else(|| invalid("truncated DOCX ZIP member extra length"))?
            as usize;
        let comment_length = read_u16(bytes, offset + 32)
            .ok_or_else(|| invalid("truncated DOCX ZIP member comment length"))?
            as usize;
        let name_start = offset + 46;
        let name_end = name_start
            .checked_add(name_length)
            .filter(|end| *end <= directory_end)
            .ok_or_else(|| invalid("DOCX ZIP member name exceeds central directory"))?;
        let extra_end = name_end
            .checked_add(extra_length)
            .filter(|end| *end <= directory_end)
            .ok_or_else(|| invalid("DOCX ZIP member extra data exceeds central directory"))?;
        let raw_name = &bytes[name_start..name_end];
        validate_raw_member_uri(raw_name)?;
        if !raw_names.insert(raw_name.to_vec()) {
            return Err(invalid("duplicate raw DOCX package member name"));
        }
        validate_local_member_name(bytes, offset, raw_name)?;
        offset = extra_end
            .checked_add(comment_length)
            .filter(|end| *end <= directory_end)
            .ok_or_else(|| invalid("DOCX ZIP central directory entry exceeds bounds"))?;
    }
    if offset != directory_end {
        return Err(invalid(
            "DOCX ZIP central directory has trailing or missing records",
        ));
    }
    Ok(entries as usize)
}

fn validate_raw_member_uri(raw_name: &[u8]) -> ParserResult<()> {
    if raw_name.is_empty()
        || raw_name.starts_with(b"/")
        || raw_name.contains(&b'\\')
        || raw_name.get(1) == Some(&b':')
        || raw_name
            .split(|byte| *byte == b'/')
            .any(|part| part.is_empty() || part == b"." || part == b"..")
    {
        return Err(invalid("unsafe raw DOCX package member path"));
    }
    Ok(())
}

/// The maintained ZIP reader treats central metadata as authoritative. We
/// reject a differing local filename or UTF-8 flag first, because copying such
/// a member would preserve an archive other consumers may resolve differently.
fn validate_local_member_name(
    bytes: &[u8],
    central_offset: usize,
    central_name: &[u8],
) -> ParserResult<()> {
    const LOCAL: &[u8; 4] = b"PK\x03\x04";
    let central_flags = read_u16(bytes, central_offset + 8)
        .ok_or_else(|| invalid("truncated DOCX ZIP central-directory flags"))?;
    let local_offset = read_u32(bytes, central_offset + 42)
        .ok_or_else(|| invalid("truncated DOCX ZIP local-header offset"))?
        as usize;
    if bytes.get(local_offset..local_offset + 4) != Some(LOCAL) {
        return Err(invalid("DOCX ZIP member has no matching local-file header"));
    }
    let local_flags = read_u16(bytes, local_offset + 6)
        .ok_or_else(|| invalid("truncated DOCX ZIP local-file flags"))?;
    let local_name_length = read_u16(bytes, local_offset + 26)
        .ok_or_else(|| invalid("truncated DOCX ZIP local-file name length"))?
        as usize;
    let local_name_start = local_offset + 30;
    let local_name_end = local_name_start
        .checked_add(local_name_length)
        .filter(|end| *end <= bytes.len())
        .ok_or_else(|| invalid("DOCX ZIP local-file name exceeds package"))?;
    if (central_flags & 0x0800) != (local_flags & 0x0800)
        || &bytes[local_name_start..local_name_end] != central_name
    {
        return Err(invalid(
            "DOCX ZIP central and local member filename metadata differ",
        ));
    }
    Ok(())
}

#[cfg(test)]
fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 0 {
                crc >> 1
            } else {
                (crc >> 1) ^ 0xedb8_8320
            };
        }
    }
    !crc
}

fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn validate_member_uri(uri: &str) -> ParserResult<()> {
    if uri.is_empty()
        || uri.starts_with('/')
        || uri.contains('\\')
        || uri.as_bytes().get(1) == Some(&b':')
        || uri
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(invalid(format!("unsafe DOCX package member path {uri:?}")));
    }
    Ok(())
}

fn validate_opc(package: &Package, limits: DocxArchiveLimits) -> ParserResult<()> {
    let content_types = package
        .get("[Content_Types].xml")
        .ok_or_else(|| invalid("DOCX package lacks [Content_Types].xml"))?;
    let root_rels = package
        .get("_rels/.rels")
        .ok_or_else(|| invalid("DOCX package lacks _rels/.rels"))?;
    if package.get("word/document.xml").is_none() {
        return Err(invalid("DOCX package lacks word/document.xml"));
    }
    let types = parse_xml(
        "[Content_Types].xml",
        content_types,
        limits.max_xml_nodes,
        limits.max_xml_nesting_depth,
    )?;
    let has_document_type = types.descendants().any(|node| {
        node.is_element()
            && node.tag_name().namespace() == Some(OPC_TYPES_NS)
            && node.tag_name().name() == "Override"
            && node.attribute("PartName") == Some("/word/document.xml")
    });
    if !has_document_type {
        return Err(invalid(
            "DOCX content types lack word/document.xml override",
        ));
    }
    let root = parse_xml(
        "_rels/.rels",
        root_rels,
        limits.max_xml_nodes,
        limits.max_xml_nesting_depth,
    )?;
    let has_root_document = root.descendants().any(|node| {
        node.is_element()
            && node.tag_name().namespace() == Some(OPC_REL_NS)
            && node.tag_name().name() == "Relationship"
            && node.attribute("Type") == Some(OFFICE_DOCUMENT_REL)
            && node.attribute("Target") == Some("word/document.xml")
            && node.attribute("TargetMode") != Some("External")
    });
    if !has_root_document {
        return Err(invalid(
            "DOCX root relationships lack internal word/document.xml target",
        ));
    }

    let names: HashSet<&str> = package
        .entries
        .iter()
        .map(|(uri, _)| uri.as_str())
        .collect();
    for (uri, content) in &package.entries {
        if uri.ends_with(".xml") || uri.ends_with(".rels") {
            let document = parse_xml(
                uri,
                content,
                limits.max_xml_nodes,
                limits.max_xml_nesting_depth,
            )?;
            if uri.ends_with(".rels") {
                validate_relationship_targets(uri, &document, &names)?;
            }
        }
    }
    Ok(())
}

fn parse_xml<'a>(
    uri: &str,
    bytes: &'a [u8],
    max_xml_nodes: u32,
    max_xml_nesting_depth: usize,
) -> ParserResult<roxmltree::Document<'a>> {
    let content = std::str::from_utf8(bytes).map_err(|error| {
        ParserError::Encoding(format!("DOCX XML member {uri} is not UTF-8: {error}"))
    })?;
    preflight_xml_nesting(uri, content, max_xml_nesting_depth)?;
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: max_xml_nodes,
        entity_resolver: None,
    };
    let document = roxmltree::Document::parse_with_options(content, options).map_err(|error| {
        ParserError::Xml(format!(
            "DOCX XML member {uri} failed strict validation: {error}"
        ))
    })?;
    reject_reserved_processing_instructions(uri, content)?;
    Ok(document)
}

fn preflight_xml_nesting(uri: &str, content: &str, limit: usize) -> ParserResult<()> {
    let mut reader = Reader::from_str(content);
    let mut depth = 0usize;
    loop {
        let position = reader.buffer_position();
        match reader.read_event().map_err(|error| {
            ParserError::Xml(format!(
                "DOCX XML error in {uri} at byte {position}: {error}"
            ))
        })? {
            Event::Start(_) => {
                let next = depth
                    .checked_add(1)
                    .ok_or_else(|| invalid("DOCX XML nesting depth overflow"))?;
                if next > limit {
                    return Err(limit_error("XML nesting depth", next as u64, limit as u64));
                }
                depth = next;
            }
            Event::Empty(_) => {
                let node_depth = depth
                    .checked_add(1)
                    .ok_or_else(|| invalid("DOCX XML nesting depth overflow"))?;
                if node_depth > limit {
                    return Err(limit_error(
                        "XML nesting depth",
                        node_depth as u64,
                        limit as u64,
                    ));
                }
            }
            Event::End(_) => {
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| invalid(format!("unbalanced DOCX XML in {uri}")))?;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if depth != 0 {
        return Err(invalid(format!("unclosed DOCX XML in {uri}")));
    }
    Ok(())
}

fn reject_reserved_processing_instructions(uri: &str, content: &str) -> ParserResult<()> {
    let mut reader = Reader::from_str(content);
    loop {
        match reader
            .read_event()
            .map_err(|error| ParserError::Xml(format!("DOCX XML error in {uri}: {error}")))?
        {
            Event::PI(instruction) if instruction.target().eq_ignore_ascii_case(b"xml") => {
                return Err(invalid(format!(
                    "DOCX XML member {uri} uses reserved processing-instruction target"
                )));
            }
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

fn validate_relationship_targets(
    rel_uri: &str,
    document: &roxmltree::Document<'_>,
    names: &HashSet<&str>,
) -> ParserResult<()> {
    let mut relationship_ids = HashSet::new();
    for node in document.descendants().filter(|node| {
        node.is_element()
            && node.tag_name().namespace() == Some(OPC_REL_NS)
            && node.tag_name().name() == "Relationship"
    }) {
        let id = node
            .attribute("Id")
            .ok_or_else(|| invalid(format!("DOCX relationship in {rel_uri} has no Id")))?;
        if !relationship_ids.insert(id) {
            return Err(invalid(format!(
                "duplicate DOCX relationship Id {id:?} in {rel_uri}"
            )));
        }
        let target = node
            .attribute("Target")
            .ok_or_else(|| invalid(format!("DOCX relationship in {rel_uri} has no Target")))?;
        if node.attribute("TargetMode") == Some("External") {
            continue;
        }
        let resolved = resolve_internal_target(rel_uri, target)?;
        if !names.contains(resolved.as_str()) {
            return Err(invalid(format!(
                "DOCX internal relationship {rel_uri} -> {target:?} resolves to missing {resolved:?}"
            )));
        }
    }
    Ok(())
}

fn resolve_internal_target(rel_uri: &str, target: &str) -> ParserResult<String> {
    if target.is_empty()
        || target.starts_with('/')
        || target.contains('\\')
        || target.as_bytes().get(1) == Some(&b':')
    {
        return Err(invalid(format!(
            "unsafe DOCX relationship target {target:?}"
        )));
    }
    let source = if rel_uri == "_rels/.rels" {
        String::new()
    } else {
        let (prefix, filename) = rel_uri
            .rsplit_once("/_rels/")
            .ok_or_else(|| invalid(format!("invalid DOCX relationship member {rel_uri}")))?;
        let filename = filename
            .strip_suffix(".rels")
            .ok_or_else(|| invalid(format!("invalid DOCX relationship member {rel_uri}")))?;
        format!("{prefix}/{filename}")
    };
    let mut parts: Vec<&str> = source
        .rsplit_once('/')
        .map(|(parent, _)| parent.split('/').collect())
        .unwrap_or_default();
    for component in target.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(invalid(format!(
                        "DOCX relationship target escapes package: {target:?}"
                    )));
                }
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return Err(invalid(format!(
            "DOCX relationship target is empty: {target:?}"
        )));
    }
    Ok(parts.join("/"))
}

fn is_text_part(uri: &str) -> bool {
    uri == "word/document.xml"
        || (uri.starts_with("word/header") && uri.ends_with(".xml"))
        || (uri.starts_with("word/footer") && uri.ends_with(".xml"))
        || uri == "word/footnotes.xml"
}

fn text_part_order(left: &str, right: &str) -> std::cmp::Ordering {
    fn rank(uri: &str) -> u8 {
        if uri == "word/document.xml" {
            0
        } else if uri.starts_with("word/header") {
            1
        } else if uri.starts_with("word/footer") {
            2
        } else {
            3
        }
    }
    rank(left).cmp(&rank(right)).then_with(|| left.cmp(right))
}

fn opaque_kind_v1(
    local: &[u8],
    element: &quick_xml::events::BytesStart<'_>,
    reader: &NsReader<&[u8]>,
    uri: &str,
) -> ParserResult<Option<DocxOpaqueKindV1>> {
    let kind = match local {
        b"fldSimple" => DocxOpaqueKindV1::Field,
        b"ins" => DocxOpaqueKindV1::RevisionInsertion,
        b"del" => DocxOpaqueKindV1::RevisionDeletion,
        b"moveFrom" => DocxOpaqueKindV1::RevisionMoveFrom,
        b"moveTo" => DocxOpaqueKindV1::RevisionMoveTo,
        b"drawing" => DocxOpaqueKindV1::Drawing,
        b"object" => DocxOpaqueKindV1::EmbeddedObject,
        b"tab" => DocxOpaqueKindV1::Tab,
        b"ptab" => DocxOpaqueKindV1::PositionalTab,
        b"br" => match word_attribute_value(element, reader, b"type", uri)?.as_deref() {
            None | Some("textWrapping") => DocxOpaqueKindV1::LineBreak,
            Some("page") => DocxOpaqueKindV1::PageBreak,
            Some("column") => DocxOpaqueKindV1::ColumnBreak,
            Some(other) => {
                return Err(ParserError::Unsupported(format!(
                    "unsupported DOCX break type {other:?} in {uri}"
                )))
            }
        },
        b"cr" => DocxOpaqueKindV1::CarriageReturn,
        b"noBreakHyphen" => DocxOpaqueKindV1::NoBreakHyphen,
        b"softHyphen" => DocxOpaqueKindV1::SoftHyphen,
        b"sym" => DocxOpaqueKindV1::Symbol,
        b"footnoteReference" => DocxOpaqueKindV1::FootnoteReference,
        b"footnoteRef" => DocxOpaqueKindV1::FootnoteMarker,
        b"endnoteReference" => DocxOpaqueKindV1::EndnoteReference,
        b"endnoteRef" => DocxOpaqueKindV1::EndnoteMarker,
        b"commentReference" => DocxOpaqueKindV1::CommentReference,
        b"separator" => DocxOpaqueKindV1::FootnoteSeparator,
        b"continuationSeparator" => DocxOpaqueKindV1::FootnoteContinuationSeparator,
        b"lastRenderedPageBreak" => DocxOpaqueKindV1::RenderedPageBreak,
        _ => return Ok(None),
    };
    Ok(Some(kind))
}

fn is_word_property_context(stack: &[ElementFrame]) -> bool {
    stack.iter().any(|frame| {
        frame.namespace.as_deref() == Some(WORD_NS)
            && matches!(
                frame.local.as_slice(),
                b"pPr"
                    | b"rPr"
                    | b"sdtPr"
                    | b"sdtEndPr"
                    | b"customXmlPr"
                    | b"tblPr"
                    | b"tblPrEx"
                    | b"trPr"
                    | b"tcPr"
                    | b"sectPr"
            )
    })
}

fn is_admitted_word_story_element(local: &[u8], stack: &[ElementFrame]) -> bool {
    is_word_property_context(stack)
        || matches!(
            local,
            b"document"
                | b"body"
                | b"hdr"
                | b"ftr"
                | b"footnotes"
                | b"footnote"
                | b"endnotes"
                | b"endnote"
                | b"background"
                | b"tbl"
                | b"tblPr"
                | b"tblPrEx"
                | b"tblGrid"
                | b"gridCol"
                | b"tr"
                | b"trPr"
                | b"tc"
                | b"tcPr"
                | b"p"
                | b"sdt"
                | b"sdtPr"
                | b"sdtEndPr"
                | b"sdtContent"
                | b"customXml"
                | b"customXmlPr"
                | b"sectPr"
                | b"proofErr"
                | b"bookmarkStart"
                | b"bookmarkEnd"
                | b"commentRangeStart"
                | b"commentRangeEnd"
                | b"moveFromRangeStart"
                | b"moveFromRangeEnd"
                | b"moveToRangeStart"
                | b"moveToRangeEnd"
                | b"customXmlInsRangeStart"
                | b"customXmlInsRangeEnd"
                | b"customXmlDelRangeStart"
                | b"customXmlDelRangeEnd"
                | b"customXmlMoveFromRangeStart"
                | b"customXmlMoveFromRangeEnd"
                | b"customXmlMoveToRangeStart"
                | b"customXmlMoveToRangeEnd"
                | b"permStart"
                | b"permEnd"
        )
}

fn validate_story_element_v1(
    namespace: Option<&[u8]>,
    local: &[u8],
    stack: &[ElementFrame],
    inside_paragraph: bool,
    opaque_kind: Option<DocxOpaqueKindV1>,
    uri: &str,
) -> ParserResult<()> {
    if inside_paragraph {
        return validate_paragraph_element_v1(namespace, local, stack, opaque_kind, uri);
    }
    if namespace == Some(WORD_NS) && is_admitted_word_story_element(local, stack) {
        return Ok(());
    }
    Err(ParserError::Unsupported(format!(
        "unsupported DOCX story element {{{}}}{} in {uri}",
        namespace
            .map(String::from_utf8_lossy)
            .unwrap_or_else(|| std::borrow::Cow::Borrowed("")),
        String::from_utf8_lossy(local)
    )))
}

fn is_admitted_word_paragraph_element(local: &[u8], stack: &[ElementFrame]) -> bool {
    is_word_property_context(stack)
        || matches!(
            local,
            b"p" | b"pPr"
                | b"r"
                | b"rPr"
                | b"t"
                | b"hyperlink"
                | b"smartTag"
                | b"customXml"
                | b"customXmlPr"
                | b"sdt"
                | b"sdtPr"
                | b"sdtEndPr"
                | b"sdtContent"
                | b"dir"
                | b"bdo"
                | b"proofErr"
                | b"bookmarkStart"
                | b"bookmarkEnd"
                | b"commentRangeStart"
                | b"commentRangeEnd"
                | b"moveFromRangeStart"
                | b"moveFromRangeEnd"
                | b"moveToRangeStart"
                | b"moveToRangeEnd"
                | b"customXmlInsRangeStart"
                | b"customXmlInsRangeEnd"
                | b"customXmlDelRangeStart"
                | b"customXmlDelRangeEnd"
                | b"customXmlMoveFromRangeStart"
                | b"customXmlMoveFromRangeEnd"
                | b"customXmlMoveToRangeStart"
                | b"customXmlMoveToRangeEnd"
                | b"permStart"
                | b"permEnd"
        )
}

fn validate_paragraph_element_v1(
    namespace: Option<&[u8]>,
    local: &[u8],
    stack: &[ElementFrame],
    opaque_kind: Option<DocxOpaqueKindV1>,
    uri: &str,
) -> ParserResult<()> {
    if namespace == Some(WORD_NS)
        && (opaque_kind.is_some()
            || local == b"fldChar"
            || is_admitted_word_paragraph_element(local, stack))
    {
        return Ok(());
    }
    Err(ParserError::Unsupported(format!(
        "unsupported DOCX paragraph element {{{}}}{} in {uri}",
        namespace
            .map(String::from_utf8_lossy)
            .unwrap_or_else(|| std::borrow::Cow::Borrowed("")),
        String::from_utf8_lossy(local)
    )))
}

fn retain_opaque_item(
    paragraph: &mut ParagraphBuild,
    uri: &str,
    package_sha256: &str,
    node_path: String,
    kind: DocxOpaqueKindV1,
    raw_payload: &[u8],
    graph_budget: &mut SourceGraphBudget,
) -> ParserResult<()> {
    let retained_bytes = "docx-code:v1:".len()
        + package_sha256.len()
        + 1
        + uri.len()
        + 1
        + node_path.len()
        + node_path.len()
        + 64;
    graph_budget.retain_item(retained_bytes)?;
    paragraph.items.push(DocxParagraphItemV1::OpaqueCode {
        code_id: code_id(package_sha256, uri, &node_path),
        node_path,
        kind,
        payload_sha256: sha256(raw_payload),
    });
    Ok(())
}

fn retain_structure_notice(
    structures: &mut Vec<DocxStructureNotice>,
    uri: &str,
    node_path: &str,
    local: &[u8],
    graph_budget: &mut SourceGraphBudget,
) -> ParserResult<()> {
    let retained_bytes = uri
        .len()
        .checked_add(node_path.len())
        .and_then(|value| value.checked_add(local.len()))
        .ok_or_else(|| invalid("DOCX structure notice byte count overflow"))?;
    graph_budget.retain_bytes(retained_bytes)?;
    structures.push(DocxStructureNotice {
        part_uri: uri.to_string(),
        node_path: node_path.to_string(),
        kind: String::from_utf8_lossy(local).into_owned(),
    });
    Ok(())
}

fn retain_text_slot(
    paragraph: &mut ParagraphBuild,
    spans: &mut Vec<DocxTextSpan>,
    span: DocxTextSpan,
) {
    let item = DocxParagraphItemV1::TextSlot {
        span_id: span.span_id.clone(),
        node_path: span.node_path.clone(),
        run_path: span.run_path.clone(),
        relationship_id: span.relationship_id.clone(),
        source: span.source.clone(),
    };
    paragraph.items.push(item);
    paragraph.span_ids.push(span.span_id.clone());
    spans.push(span);
}

fn reserve_text_slot(
    graph_budget: &mut SourceGraphBudget,
    uri: &str,
    package_sha256: &str,
    node_path: &str,
    paragraph_path: &str,
    run_path: Option<&str>,
    relationship_id: Option<&str>,
    source_len: usize,
    original_content_len: usize,
    end_tag_len: usize,
) -> ParserResult<()> {
    let span_id_len = "docx:v1:"
        .len()
        .checked_add(package_sha256.len())
        .and_then(|value| value.checked_add(1 + uri.len()))
        .and_then(|value| value.checked_add(1 + node_path.len()))
        .ok_or_else(|| invalid("DOCX span identity byte count overflow"))?;
    let retained_bytes = span_id_len
        .checked_mul(3)
        .and_then(|value| value.checked_add(node_path.len().checked_mul(2)?))
        .and_then(|value| value.checked_add(run_path.map_or(0, str::len).checked_mul(2)?))
        .and_then(|value| value.checked_add(relationship_id.map_or(0, str::len).checked_mul(2)?))
        .and_then(|value| value.checked_add(source_len.checked_mul(2)?))
        .and_then(|value| value.checked_add(uri.len()))
        .and_then(|value| value.checked_add(paragraph_path.len()))
        .and_then(|value| value.checked_add(original_content_len))
        .and_then(|value| value.checked_add(end_tag_len))
        .ok_or_else(|| invalid("DOCX retained text slot byte count overflow"))?;
    graph_budget.retain_item(retained_bytes)
}

fn scan_text_part(
    uri: &str,
    bytes: &[u8],
    package_sha256: &str,
    limits: DocxArchiveLimits,
    graph_budget: &mut SourceGraphBudget,
) -> ParserResult<ScannedPart> {
    parse_xml(
        uri,
        bytes,
        limits.max_xml_nodes,
        limits.max_xml_nesting_depth,
    )?;
    let text = std::str::from_utf8(bytes).map_err(|error| {
        ParserError::Encoding(format!("DOCX text member {uri} is not UTF-8: {error}"))
    })?;
    let mut reader = NsReader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut stack: Vec<ElementFrame> = Vec::new();
    let mut current_paragraph: Option<ParagraphBuild> = None;
    let mut paragraphs = Vec::new();
    let mut paragraph_manifests_v1 = Vec::new();
    let mut spans = Vec::new();
    let mut structures = Vec::new();
    let mut capture: Option<TextCapture> = None;
    let mut special_depth = 0usize;
    let mut field_depth = 0usize;
    let mut field_stack = Vec::new();
    let mut next_field_id = 0u64;
    let mut field_capture: Option<ComplexFieldCapture> = None;

    loop {
        let event_start = reader.buffer_position() as usize;
        let (resolved, event) = reader.read_resolved_event().map_err(|error| {
            ParserError::Xml(format!(
                "DOCX XML error in {uri} at byte {event_start}: {error}"
            ))
        })?;
        let namespace = resolved_namespace(resolved, uri, graph_budget)?;
        let event_end = reader.buffer_position() as usize;
        match event {
            Event::Start(element) => {
                let local_name = element.local_name();
                let local = local_name.as_ref();
                let next_depth = stack
                    .len()
                    .checked_add(1)
                    .ok_or_else(|| invalid("DOCX XML nesting depth overflow"))?;
                if next_depth > limits.max_xml_nesting_depth {
                    return Err(limit_error(
                        "XML nesting depth",
                        next_depth as u64,
                        limits.max_xml_nesting_depth as u64,
                    ));
                }
                let path = push_frame(
                    &mut stack,
                    namespace.as_deref(),
                    local,
                    &element,
                    &reader,
                    uri,
                    graph_budget,
                )?;
                let word = namespace.as_deref() == Some(WORD_NS);
                if word && local == b"p" && special_depth == 0 && field_depth == 0 {
                    if current_paragraph.is_some() {
                        return Err(invalid(format!("nested DOCX paragraph in {uri}")));
                    }
                    graph_budget.reserve_scanner_bytes(path.len())?;
                    current_paragraph = Some(ParagraphBuild {
                        path: path.clone(),
                        span_ids: Vec::new(),
                        items: Vec::new(),
                    });
                }

                let opaque_kind = if word {
                    opaque_kind_v1(local, &element, &reader, uri)?
                } else {
                    None
                };
                if special_depth == 0 && field_depth == 0 {
                    validate_story_element_v1(
                        namespace.as_deref(),
                        local,
                        &stack,
                        current_paragraph.is_some(),
                        opaque_kind,
                        uri,
                    )?;
                }
                if word && (opaque_kind.is_some() || local == b"fldChar") {
                    retain_structure_notice(&mut structures, uri, &path, local, graph_budget)?;
                }

                if word && local == b"fldChar" {
                    match field_character_type(&element, &reader, uri)? {
                        FieldCharacter::Begin => {
                            if field_depth == 0 && special_depth == 0 {
                                let paragraph = current_paragraph.as_ref().ok_or_else(|| {
                                    ParserError::Unsupported(format!(
                                        "DOCX complex field outside a paragraph in {uri}"
                                    ))
                                })?;
                                graph_budget.reserve_scanner_bytes(
                                    path.len().checked_add(paragraph.path.len()).ok_or_else(
                                        || invalid("DOCX field capture byte count overflow"),
                                    )?,
                                )?;
                                field_capture = Some(ComplexFieldCapture {
                                    start_offset: event_start,
                                    node_path: path.clone(),
                                    paragraph_path: paragraph.path.clone(),
                                });
                            }
                            let next_field_depth = field_depth
                                .checked_add(1)
                                .ok_or_else(|| invalid("DOCX field nesting depth overflow"))?;
                            if next_field_depth > limits.max_xml_nesting_depth {
                                return Err(limit_error(
                                    "field nesting depth",
                                    next_field_depth as u64,
                                    limits.max_xml_nesting_depth as u64,
                                ));
                            }
                            next_field_id = next_field_id
                                .checked_add(1)
                                .ok_or_else(|| invalid("DOCX field identity overflow"))?;
                            field_stack.push(next_field_id);
                            field_depth = next_field_depth;
                        }
                        FieldCharacter::Separate if field_depth == 0 => {
                            return Err(invalid(format!(
                                "DOCX field separator without begin in {uri}"
                            )))
                        }
                        FieldCharacter::Separate => {}
                        FieldCharacter::End if field_depth == 0 => {
                            return Err(invalid(format!("DOCX field end without begin in {uri}")))
                        }
                        FieldCharacter::End => stack.last_mut().unwrap().field_end = true,
                    }
                }

                if let Some(kind) = opaque_kind {
                    let outermost = special_depth == 0 && field_depth == 0;
                    stack.last_mut().unwrap().opaque_field_scope =
                        Some(FieldScope::current(&field_stack));
                    if outermost {
                        if current_paragraph.is_some() {
                            graph_budget.reserve_scanner_bytes(path.len())?;
                            stack.last_mut().unwrap().opaque_capture = Some(OpaqueCapture {
                                start_offset: event_start,
                                node_path: path.clone(),
                                kind,
                            });
                        }
                    }
                    special_depth = special_depth
                        .checked_add(1)
                        .ok_or_else(|| invalid("DOCX opaque nesting depth overflow"))?;
                    let frame = stack.last_mut().unwrap();
                    frame.special = true;
                }

                if word && local == b"t" {
                    let paragraph = current_paragraph.as_ref();
                    let has_xml_space = attribute_value(&element, b"xml:space")?.is_some();
                    let xml_space_preserve =
                        attribute_value(&element, b"xml:space")?.as_deref() == Some("preserve");
                    let run_path = stack
                        .iter()
                        .rev()
                        .find(|frame| {
                            frame.namespace.as_deref() == Some(WORD_NS)
                                && frame.local.as_slice() == b"r"
                        })
                        .map(|frame| frame.path.as_str());
                    let relationship_id = stack
                        .iter()
                        .rev()
                        .find_map(|frame| frame.relationship_id.as_deref());
                    let capture_clone_bytes = paragraph
                        .map_or(0, |value| value.path.len())
                        .checked_add(run_path.map_or(0, str::len))
                        .and_then(|value| value.checked_add(relationship_id.map_or(0, str::len)))
                        .and_then(|value| value.checked_add(element.name().as_ref().len() + 3))
                        .ok_or_else(|| invalid("DOCX text capture byte count overflow"))?;
                    graph_budget.reserve_scanner_bytes(capture_clone_bytes)?;
                    capture = Some(TextCapture {
                        node_path: path,
                        paragraph_path: paragraph
                            .map(|value| value.path.clone())
                            .unwrap_or_default(),
                        run_path: run_path.map(str::to_string),
                        relationship_id: relationship_id.map(str::to_string),
                        content_start: event_end,
                        start_tag_range: event_start..event_end,
                        content_kind: None,
                        end_tag: format!("</{}>", String::from_utf8_lossy(element.name().as_ref())),
                        has_xml_space,
                        xml_space_preserve,
                        decoded: String::new(),
                        captured: paragraph.is_some() && special_depth == 0 && field_depth == 0,
                    });
                }
            }
            Event::Empty(element) => {
                let local_name = element.local_name();
                let local = local_name.as_ref();
                graph_budget.reserve_scanner_bytes(element.len())?;
                let path = empty_path(&mut stack, namespace.as_deref(), local, graph_budget)?;
                let word = namespace.as_deref() == Some(WORD_NS);
                let opaque_kind = if word {
                    opaque_kind_v1(local, &element, &reader, uri)?
                } else {
                    None
                };
                if special_depth == 0 && field_depth == 0 {
                    validate_story_element_v1(
                        namespace.as_deref(),
                        local,
                        &stack,
                        current_paragraph.is_some(),
                        opaque_kind,
                        uri,
                    )?;
                }
                if word && (opaque_kind.is_some() || local == b"fldChar") {
                    retain_structure_notice(&mut structures, uri, &path, local, graph_budget)?;
                }
                if word && local == b"fldChar" {
                    match field_character_type(&element, &reader, uri)? {
                        FieldCharacter::Begin => {
                            if field_depth == 0 && special_depth == 0 {
                                let paragraph = current_paragraph.as_ref().ok_or_else(|| {
                                    ParserError::Unsupported(format!(
                                        "DOCX complex field outside a paragraph in {uri}"
                                    ))
                                })?;
                                graph_budget.reserve_scanner_bytes(
                                    path.len().checked_add(paragraph.path.len()).ok_or_else(
                                        || invalid("DOCX field capture byte count overflow"),
                                    )?,
                                )?;
                                field_capture = Some(ComplexFieldCapture {
                                    start_offset: event_start,
                                    node_path: path.clone(),
                                    paragraph_path: paragraph.path.clone(),
                                });
                            }
                            let next_field_depth = field_depth
                                .checked_add(1)
                                .ok_or_else(|| invalid("DOCX field nesting depth overflow"))?;
                            if next_field_depth > limits.max_xml_nesting_depth {
                                return Err(limit_error(
                                    "field nesting depth",
                                    next_field_depth as u64,
                                    limits.max_xml_nesting_depth as u64,
                                ));
                            }
                            next_field_id = next_field_id
                                .checked_add(1)
                                .ok_or_else(|| invalid("DOCX field identity overflow"))?;
                            field_stack.push(next_field_id);
                            field_depth = next_field_depth;
                        }
                        FieldCharacter::Separate if field_depth == 0 => {
                            return Err(invalid(format!(
                                "DOCX field separator without begin in {uri}"
                            )))
                        }
                        FieldCharacter::Separate => {}
                        FieldCharacter::End if field_depth == 0 => {
                            return Err(invalid(format!("DOCX field end without begin in {uri}")))
                        }
                        FieldCharacter::End => {
                            field_depth -= 1;
                            field_stack.pop().ok_or_else(|| {
                                invalid(format!("DOCX field stack end without begin in {uri}"))
                            })?;
                            if field_depth == 0 {
                                if let Some(field) = field_capture.take() {
                                    let paragraph =
                                        current_paragraph.as_mut().ok_or_else(|| {
                                            invalid(format!(
                                                "DOCX field lost its paragraph in {uri}"
                                            ))
                                        })?;
                                    if paragraph.path != field.paragraph_path {
                                        return Err(ParserError::Unsupported(format!(
                                            "DOCX complex field crosses a paragraph boundary in {uri}"
                                        )));
                                    }
                                    retain_opaque_item(
                                        paragraph,
                                        uri,
                                        package_sha256,
                                        field.node_path,
                                        DocxOpaqueKindV1::Field,
                                        &bytes[field.start_offset..event_end],
                                        graph_budget,
                                    )?;
                                }
                            }
                        }
                    }
                } else if let Some(kind) = opaque_kind {
                    if special_depth == 0 && field_depth == 0 {
                        if let Some(paragraph) = current_paragraph.as_mut() {
                            retain_opaque_item(
                                paragraph,
                                uri,
                                package_sha256,
                                path,
                                kind,
                                &bytes[event_start..event_end],
                                graph_budget,
                            )?;
                        }
                    }
                } else if word && local == b"t" {
                    let paragraph_path = current_paragraph
                        .as_ref()
                        .map(|paragraph| paragraph.path.as_str());
                    if let Some(paragraph_path) =
                        paragraph_path.filter(|_| special_depth == 0 && field_depth == 0)
                    {
                        let has_xml_space = attribute_value(&element, b"xml:space")?.is_some();
                        let xml_space_preserve =
                            attribute_value(&element, b"xml:space")?.as_deref() == Some("preserve");
                        let run_path = stack
                            .iter()
                            .rev()
                            .find(|frame| {
                                frame.namespace.as_deref() == Some(WORD_NS)
                                    && frame.local.as_slice() == b"r"
                            })
                            .map(|frame| frame.path.as_str());
                        let relationship_id = stack
                            .iter()
                            .rev()
                            .find_map(|frame| frame.relationship_id.as_deref());
                        let clone_bytes = paragraph_path
                            .len()
                            .checked_add(run_path.map_or(0, str::len))
                            .and_then(|value| {
                                value.checked_add(relationship_id.map_or(0, str::len))
                            })
                            .and_then(|value| value.checked_add(element.name().as_ref().len() + 3))
                            .ok_or_else(|| invalid("DOCX empty text capture byte overflow"))?;
                        graph_budget.reserve_scanner_bytes(clone_bytes)?;
                        reserve_text_slot(
                            graph_budget,
                            uri,
                            package_sha256,
                            &path,
                            paragraph_path,
                            run_path,
                            relationship_id,
                            0,
                            0,
                            element.name().as_ref().len() + 3,
                        )?;
                        let span_id = span_id(package_sha256, uri, &path);
                        let span = DocxTextSpan {
                            span_id,
                            part_uri: uri.to_string(),
                            node_path: path,
                            paragraph_path: paragraph_path.to_string(),
                            run_path: run_path.map(str::to_string),
                            relationship_id: relationship_id.map(str::to_string),
                            source: String::new(),
                            content_range: event_end..event_end,
                            start_tag_range: event_start..event_end,
                            original_content: Vec::new(),
                            content_kind: TextContentKind::Empty,
                            self_closing: true,
                            end_tag: format!(
                                "</{}>",
                                String::from_utf8_lossy(element.name().as_ref())
                            ),
                            has_xml_space,
                            xml_space_preserve,
                        };
                        retain_text_slot(current_paragraph.as_mut().unwrap(), &mut spans, span);
                    }
                }
            }
            Event::Text(value) => {
                if let Some(active) = capture.as_mut() {
                    if active.captured {
                        graph_budget.reserve_scanner_bytes(value.as_ref().len())?;
                        graph_budget
                            .check_text_growth(active.decoded.len(), value.as_ref().len())?;
                        let raw = std::str::from_utf8(value.as_ref()).map_err(|error| {
                            ParserError::Encoding(format!(
                                "DOCX text is not UTF-8 in {uri}: {error}"
                            ))
                        })?;
                        let normalized = normalize_xml_line_endings(raw);
                        let decoded =
                            quick_xml::escape::unescape(&normalized).map_err(|error| {
                                ParserError::Xml(format!(
                                    "DOCX text decode error in {uri}: {error}"
                                ))
                            })?;
                        active.decoded.push_str(&decoded);
                        active.content_kind = Some(match active.content_kind {
                            None | Some(TextContentKind::Escaped) => TextContentKind::Escaped,
                            Some(_) => TextContentKind::Mixed,
                        });
                    }
                } else if special_depth == 0
                    && field_depth == 0
                    && value
                        .as_ref()
                        .iter()
                        .any(|byte| !byte.is_ascii_whitespace())
                {
                    return Err(ParserError::Unsupported(format!(
                        "unsupported direct text in DOCX story in {uri}"
                    )));
                }
            }
            Event::CData(value) => {
                if let Some(active) = capture.as_mut() {
                    if active.captured {
                        graph_budget.reserve_scanner_bytes(value.as_ref().len())?;
                        graph_budget
                            .check_text_growth(active.decoded.len(), value.as_ref().len())?;
                        let decoded = std::str::from_utf8(value.as_ref()).map_err(|error| {
                            ParserError::Encoding(format!(
                                "DOCX CDATA is not UTF-8 in {uri}: {error}"
                            ))
                        })?;
                        active
                            .decoded
                            .push_str(&normalize_xml_line_endings(decoded));
                        active.content_kind = Some(match active.content_kind {
                            None => TextContentKind::CData,
                            Some(_) => TextContentKind::Mixed,
                        });
                    }
                } else if special_depth == 0
                    && field_depth == 0
                    && value
                        .as_ref()
                        .iter()
                        .any(|byte| !byte.is_ascii_whitespace())
                {
                    return Err(ParserError::Unsupported(format!(
                        "unsupported direct CDATA in DOCX story in {uri}"
                    )));
                }
            }
            Event::Comment(_) => {
                if let Some(active) = capture.as_mut() {
                    active.content_kind = Some(TextContentKind::Mixed);
                }
            }
            Event::End(element) => {
                let local = element.local_name();
                let word = namespace.as_deref() == Some(WORD_NS);
                if word && local.as_ref() == b"t" {
                    let active = capture
                        .take()
                        .ok_or_else(|| invalid(format!("DOCX text end without start in {uri}")))?;
                    if active.captured {
                        let original_content_length = event_start
                            .checked_sub(active.content_start)
                            .ok_or_else(|| invalid("DOCX text content range underflow"))?;
                        reserve_text_slot(
                            graph_budget,
                            uri,
                            package_sha256,
                            &active.node_path,
                            &active.paragraph_path,
                            active.run_path.as_deref(),
                            active.relationship_id.as_deref(),
                            active.decoded.len(),
                            original_content_length,
                            active.end_tag.len(),
                        )?;
                        let span_id = span_id(package_sha256, uri, &active.node_path);
                        let span = DocxTextSpan {
                            span_id,
                            part_uri: uri.to_string(),
                            node_path: active.node_path,
                            paragraph_path: active.paragraph_path,
                            run_path: active.run_path,
                            relationship_id: active.relationship_id,
                            source: active.decoded,
                            content_range: active.content_start..event_start,
                            start_tag_range: active.start_tag_range,
                            original_content: text.as_bytes()[active.content_start..event_start]
                                .to_vec(),
                            content_kind: active.content_kind.unwrap_or(TextContentKind::Empty),
                            self_closing: false,
                            end_tag: active.end_tag,
                            has_xml_space: active.has_xml_space,
                            xml_space_preserve: active.xml_space_preserve,
                        };
                        retain_text_slot(
                            current_paragraph.as_mut().ok_or_else(|| {
                                invalid(format!("DOCX text lost its paragraph in {uri}"))
                            })?,
                            &mut spans,
                            span,
                        );
                    }
                }
                let frame = stack
                    .pop()
                    .ok_or_else(|| invalid(format!("unbalanced DOCX XML in {uri}")))?;
                if frame.namespace.as_deref() != namespace.as_deref()
                    || frame.local != local.as_ref()
                {
                    return Err(invalid(format!("DOCX XML frame mismatch in {uri}")));
                }
                if let Some(scope_at_start) = frame.opaque_field_scope {
                    if FieldScope::current(&field_stack) != scope_at_start {
                        return Err(ParserError::Unsupported(format!(
                            "DOCX field and opaque ranges overlap without nesting in {uri}"
                        )));
                    }
                }
                if frame.special {
                    special_depth = special_depth.checked_sub(1).ok_or_else(|| {
                        invalid(format!("DOCX opaque end without start in {uri}"))
                    })?;
                }
                if let Some(opaque) = frame.opaque_capture {
                    let paragraph = current_paragraph.as_mut().ok_or_else(|| {
                        invalid(format!("DOCX opaque item lost its paragraph in {uri}"))
                    })?;
                    retain_opaque_item(
                        paragraph,
                        uri,
                        package_sha256,
                        opaque.node_path,
                        opaque.kind,
                        &bytes[opaque.start_offset..event_end],
                        graph_budget,
                    )?;
                }
                if frame.field_end {
                    field_depth = field_depth
                        .checked_sub(1)
                        .ok_or_else(|| invalid(format!("DOCX field end without begin in {uri}")))?;
                    field_stack.pop().ok_or_else(|| {
                        invalid(format!("DOCX field stack end without begin in {uri}"))
                    })?;
                    if field_depth == 0 {
                        if let Some(field) = field_capture.take() {
                            let paragraph = current_paragraph.as_mut().ok_or_else(|| {
                                invalid(format!("DOCX field lost its paragraph in {uri}"))
                            })?;
                            if paragraph.path != field.paragraph_path {
                                return Err(ParserError::Unsupported(format!(
                                    "DOCX complex field crosses a paragraph boundary in {uri}"
                                )));
                            }
                            retain_opaque_item(
                                paragraph,
                                uri,
                                package_sha256,
                                field.node_path,
                                DocxOpaqueKindV1::Field,
                                &bytes[field.start_offset..event_end],
                                graph_budget,
                            )?;
                        }
                    }
                }
                if word && local.as_ref() == b"p" {
                    let closes_current = current_paragraph
                        .as_ref()
                        .is_some_and(|paragraph| paragraph.path == frame.path);
                    if closes_current {
                        if field_depth != 0 || field_capture.is_some() {
                            return Err(ParserError::Unsupported(format!(
                                "DOCX complex field crosses a paragraph boundary in {uri}"
                            )));
                        }
                        let paragraph = current_paragraph.take().unwrap();
                        if !paragraph.items.is_empty() {
                            graph_budget.retain_bytes(uri.len() + paragraph.path.len())?;
                            if !paragraph.span_ids.is_empty() {
                                paragraphs.push(DocxParagraph {
                                    part_uri: uri.to_string(),
                                    node_path: paragraph.path.clone(),
                                    span_ids: paragraph.span_ids,
                                });
                            }
                            paragraph_manifests_v1.push(DocxParagraphManifestV1 {
                                part_uri: uri.to_string(),
                                paragraph_path: paragraph.path,
                                items: paragraph.items,
                            });
                        }
                    }
                }
            }
            Event::PI(instruction) => {
                if instruction.target().eq_ignore_ascii_case(b"xml") {
                    return Err(invalid(format!(
                        "DOCX XML member {uri} uses reserved processing-instruction target"
                    )));
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if capture.is_some()
        || current_paragraph.is_some()
        || !stack.is_empty()
        || field_depth != 0
        || !field_stack.is_empty()
        || field_capture.is_some()
    {
        return Err(invalid(format!("unclosed DOCX text structure in {uri}")));
    }
    Ok(ScannedPart {
        paragraphs,
        paragraph_manifests_v1,
        spans,
        structures,
    })
}

fn push_frame(
    stack: &mut Vec<ElementFrame>,
    namespace: Option<&[u8]>,
    local: &[u8],
    element: &quick_xml::events::BytesStart<'_>,
    reader: &NsReader<&[u8]>,
    uri: &str,
    graph_budget: &mut SourceGraphBudget,
) -> ParserResult<String> {
    let key_len = qualified_name_len(namespace, local)?;
    let parent_len = stack.last().map_or(0, |frame| frame.path.len());
    let path_len = parent_len
        .checked_add(1)
        .and_then(|value| value.checked_add(key_len))
        .and_then(|value| value.checked_add(2))
        .and_then(|value| value.checked_add(decimal_digits(usize::MAX)))
        .ok_or_else(|| invalid("DOCX namespace path length overflow"))?;
    let key_copies = key_len
        .checked_mul(2)
        .ok_or_else(|| invalid("DOCX namespace key reservation overflow"))?;
    let path_copies = path_len
        .checked_mul(2)
        .ok_or_else(|| invalid("DOCX namespace path reservation overflow"))?;
    let reservation = namespace
        .map_or(0, <[u8]>::len)
        .checked_add(local.len())
        .and_then(|value| value.checked_add(element.len()))
        .and_then(|value| value.checked_add(key_copies))
        .and_then(|value| value.checked_add(path_copies))
        .and_then(|value| value.checked_add(128))
        .ok_or_else(|| invalid("DOCX namespace path reservation overflow"))?;
    graph_budget.reserve_scanner_bytes(reservation)?;
    let key = qualified_name(namespace, local);
    let ordinal = if let Some(parent) = stack.last_mut() {
        let next = parent.child_counts.entry(key.clone()).or_insert(0);
        let ordinal = *next;
        *next += 1;
        ordinal
    } else {
        0
    };
    let parent_path = stack
        .last()
        .map(|frame| frame.path.clone())
        .unwrap_or_default();
    let path = format!("{parent_path}/{key}[{ordinal}]");
    let relationship_id = if namespace == Some(WORD_NS) && local == b"hyperlink" {
        relationship_attribute(element, reader, uri)?
    } else {
        None
    };
    stack.push(ElementFrame {
        namespace: namespace.map(<[u8]>::to_vec),
        local: local.to_vec(),
        path: path.clone(),
        child_counts: HashMap::new(),
        relationship_id,
        special: false,
        opaque_field_scope: None,
        field_end: false,
        opaque_capture: None,
    });
    Ok(path)
}

fn empty_path(
    stack: &mut [ElementFrame],
    namespace: Option<&[u8]>,
    local: &[u8],
    graph_budget: &mut SourceGraphBudget,
) -> ParserResult<String> {
    let key_len = qualified_name_len(namespace, local)?;
    let parent_len = stack.last().map_or(0, |frame| frame.path.len());
    let path_len = parent_len
        .checked_add(1)
        .and_then(|value| value.checked_add(key_len))
        .and_then(|value| value.checked_add(2))
        .and_then(|value| value.checked_add(decimal_digits(usize::MAX)))
        .ok_or_else(|| invalid("DOCX namespace path length overflow"))?;
    let reservation = key_len
        .checked_mul(2)
        .and_then(|value| value.checked_add(path_len))
        .and_then(|value| value.checked_add(64))
        .ok_or_else(|| invalid("DOCX namespace path reservation overflow"))?;
    graph_budget.reserve_scanner_bytes(reservation)?;
    let key = qualified_name(namespace, local);
    let (parent, ordinal) = if let Some(parent) = stack.last_mut() {
        let parent_path = parent.path.clone();
        let next = parent.child_counts.entry(key.clone()).or_insert(0);
        let ordinal = *next;
        *next += 1;
        (parent_path, ordinal)
    } else {
        (String::new(), 0)
    };
    Ok(format!("{parent}/{key}[{ordinal}]"))
}

fn qualified_name_len(namespace: Option<&[u8]>, local: &[u8]) -> ParserResult<usize> {
    namespace.map_or(Ok(local.len()), |namespace| {
        namespace
            .len()
            .checked_add(local.len())
            .and_then(|value| value.checked_add(2))
            .ok_or_else(|| invalid("DOCX qualified name length overflow"))
    })
}

fn decimal_digits(mut value: usize) -> usize {
    let mut digits = 1;
    while value >= 10 {
        value /= 10;
        digits += 1;
    }
    digits
}

fn qualified_name(namespace: Option<&[u8]>, local: &[u8]) -> String {
    match namespace {
        Some(uri) => format!(
            "{{{}}}{}",
            String::from_utf8_lossy(uri),
            String::from_utf8_lossy(local)
        ),
        None => String::from_utf8_lossy(local).into_owned(),
    }
}

fn resolved_namespace(
    result: ResolveResult<'_>,
    uri: &str,
    graph_budget: &mut SourceGraphBudget,
) -> ParserResult<Option<Vec<u8>>> {
    match result {
        ResolveResult::Unbound => Ok(None),
        ResolveResult::Bound(namespace) => {
            let namespace = namespace.into_inner();
            graph_budget.reserve_scanner_bytes(namespace.len())?;
            Ok(Some(namespace.to_vec()))
        }
        ResolveResult::Unknown(prefix) => Err(ParserError::Xml(format!(
            "DOCX member {uri} uses undeclared namespace prefix {}",
            String::from_utf8_lossy(&prefix)
        ))),
    }
}

fn relationship_attribute(
    element: &quick_xml::events::BytesStart<'_>,
    reader: &NsReader<&[u8]>,
    uri: &str,
) -> ParserResult<Option<String>> {
    namespaced_attribute_value(element, reader, RELATIONSHIP_NS, b"id", uri)
}

fn word_attribute_value(
    element: &quick_xml::events::BytesStart<'_>,
    reader: &NsReader<&[u8]>,
    local_name: &[u8],
    uri: &str,
) -> ParserResult<Option<String>> {
    namespaced_attribute_value(element, reader, WORD_NS, local_name, uri)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FieldCharacter {
    Begin,
    Separate,
    End,
}

fn field_character_type(
    element: &quick_xml::events::BytesStart<'_>,
    reader: &NsReader<&[u8]>,
    uri: &str,
) -> ParserResult<FieldCharacter> {
    match word_attribute_value(element, reader, b"fldCharType", uri)?.as_deref() {
        Some("begin") => Ok(FieldCharacter::Begin),
        Some("separate") => Ok(FieldCharacter::Separate),
        Some("end") => Ok(FieldCharacter::End),
        Some(other) => Err(invalid(format!(
            "unsupported DOCX field character type {other:?} in {uri}"
        ))),
        None => Err(invalid(format!("DOCX fldChar lacks fldCharType in {uri}"))),
    }
}

fn namespaced_attribute_value(
    element: &quick_xml::events::BytesStart<'_>,
    reader: &NsReader<&[u8]>,
    namespace_uri: &[u8],
    local_name: &[u8],
    uri: &str,
) -> ParserResult<Option<String>> {
    for attribute in element.attributes() {
        let attribute = attribute
            .map_err(|error| ParserError::Xml(format!("DOCX attribute error in {uri}: {error}")))?;
        let (resolved, local) = reader.resolve_attribute(attribute.key);
        if matches!(resolved, ResolveResult::Bound(namespace) if namespace.as_ref() == namespace_uri)
            && local.as_ref() == local_name
        {
            return attribute
                .unescape_value()
                .map(|value| Some(value.into_owned()))
                .map_err(|error| {
                    ParserError::Xml(format!(
                        "DOCX relationship attribute decode error in {uri}: {error}"
                    ))
                });
        }
    }
    Ok(None)
}

fn attribute_value(
    element: &quick_xml::events::BytesStart<'_>,
    name: &[u8],
) -> ParserResult<Option<String>> {
    for attribute in element.attributes() {
        let attribute = attribute
            .map_err(|error| ParserError::Xml(format!("DOCX attribute error: {error}")))?;
        if attribute.key.as_ref() == name {
            return attribute
                .unescape_value()
                .map(|value| Some(value.into_owned()))
                .map_err(|error| {
                    ParserError::Xml(format!("DOCX attribute decode error: {error}"))
                });
        }
    }
    Ok(None)
}

fn span_id(package_sha256: &str, uri: &str, node_path: &str) -> String {
    format!("docx:v1:{package_sha256}:{uri}:{node_path}")
}

fn code_id(package_sha256: &str, uri: &str, node_path: &str) -> String {
    format!("docx-code:v1:{package_sha256}:{uri}:{node_path}")
}

fn annotated_source_v1(manifest: &DocxParagraphManifestV1) -> String {
    let mut annotated = String::new();
    for (index, item) in manifest.items.iter().enumerate() {
        let display_id = index + 1;
        match item {
            DocxParagraphItemV1::TextSlot { source, .. } => {
                annotated.push_str("<g id=\"");
                annotated.push_str(&display_id.to_string());
                annotated.push_str("\">");
                for character in source.chars() {
                    match character {
                        '&' => annotated.push_str("&amp;"),
                        '<' => annotated.push_str("&lt;"),
                        '>' => annotated.push_str("&gt;"),
                        '\r' => annotated.push_str("&#xD;"),
                        _ => annotated.push(character),
                    }
                }
                annotated.push_str("</g>");
            }
            DocxParagraphItemV1::OpaqueCode { .. } => {
                annotated.push_str("<x id=\"");
                annotated.push_str(&display_id.to_string());
                annotated.push_str("\"/>");
            }
        }
    }
    annotated
}

fn source_graph_sha256_v1(
    package_sha256: &str,
    manifest: &DocxParagraphManifestV1,
) -> ParserResult<String> {
    let package_digest = hex::decode(package_sha256)
        .map_err(|_| invalid("DOCX package SHA-256 is not canonical hexadecimal"))?;
    if package_digest.len() != 32 || package_sha256.len() != 64 {
        return Err(invalid("DOCX package SHA-256 has an invalid length"));
    }
    let mut transcript = Vec::new();
    append_lp(&mut transcript, b"HOUSECAT-DOCX-SOURCE-GRAPH");
    transcript.extend_from_slice(&1u64.to_be_bytes());
    append_lp(&mut transcript, &package_digest);
    append_lp(&mut transcript, manifest.part_uri.as_bytes());
    append_lp(&mut transcript, manifest.paragraph_path.as_bytes());
    transcript.extend_from_slice(&(manifest.items.len() as u64).to_be_bytes());
    for item in &manifest.items {
        match item {
            DocxParagraphItemV1::TextSlot {
                span_id,
                node_path,
                run_path,
                relationship_id,
                source,
            } => {
                transcript.push(1);
                append_lp(&mut transcript, span_id.as_bytes());
                append_lp(&mut transcript, node_path.as_bytes());
                append_optional_lp(&mut transcript, run_path.as_deref());
                append_optional_lp(&mut transcript, relationship_id.as_deref());
                append_lp(&mut transcript, source.as_bytes());
            }
            DocxParagraphItemV1::OpaqueCode {
                code_id,
                node_path,
                kind,
                payload_sha256,
            } => {
                let payload_digest = hex::decode(payload_sha256).map_err(|_| {
                    invalid("DOCX opaque payload SHA-256 is not canonical hexadecimal")
                })?;
                if payload_digest.len() != 32 || payload_sha256.len() != 64 {
                    return Err(invalid("DOCX opaque payload SHA-256 has an invalid length"));
                }
                transcript.push(2);
                append_lp(&mut transcript, code_id.as_bytes());
                append_lp(&mut transcript, node_path.as_bytes());
                append_lp(&mut transcript, kind.as_str().as_bytes());
                append_lp(&mut transcript, &payload_digest);
            }
        }
    }
    Ok(sha256(&transcript))
}

fn append_lp(transcript: &mut Vec<u8>, value: &[u8]) {
    transcript.extend_from_slice(&(value.len() as u64).to_be_bytes());
    transcript.extend_from_slice(value);
}

fn append_optional_lp(transcript: &mut Vec<u8>, value: Option<&str>) {
    match value {
        Some(value) => {
            transcript.push(1);
            append_lp(transcript, value.as_bytes());
        }
        None => transcript.push(0),
    }
}

fn apply_span_replacement(
    part: &mut Vec<u8>,
    span: &DocxTextSpan,
    replacement: &str,
) -> ParserResult<()> {
    if &part[span.content_range.clone()] != span.original_content.as_slice() {
        return Err(invalid(format!(
            "DOCX span {} source bytes changed before write",
            span.span_id
        )));
    }
    let replacement_xml = replacement_xml(span, replacement)?;
    let needs_space = needs_xml_space_preserve(replacement) && !span.xml_space_preserve;
    if span.self_closing {
        let tag = std::str::from_utf8(&part[span.start_tag_range.clone()]).map_err(|error| {
            ParserError::Encoding(format!(
                "DOCX span {} start tag is not UTF-8: {error}",
                span.span_id
            ))
        })?;
        let opened = if needs_space {
            set_xml_space_preserve(tag, span.has_xml_space, true)?
        } else {
            open_self_closing_tag(tag)?
        };
        part.splice(
            span.start_tag_range.clone(),
            format!("{opened}{replacement_xml}{}", span.end_tag).bytes(),
        );
    } else {
        part.splice(span.content_range.clone(), replacement_xml.bytes());
        if needs_space {
            let tag =
                std::str::from_utf8(&part[span.start_tag_range.clone()]).map_err(|error| {
                    ParserError::Encoding(format!(
                        "DOCX span {} start tag is not UTF-8: {error}",
                        span.span_id
                    ))
                })?;
            let changed = set_xml_space_preserve(tag, span.has_xml_space, false)?;
            part.splice(span.start_tag_range.clone(), changed.bytes());
        }
    }
    Ok(())
}

fn replacement_xml(span: &DocxTextSpan, replacement: &str) -> ParserResult<String> {
    if span.content_kind == TextContentKind::CData
        && !replacement.contains("]]>")
        && !replacement.contains('\r')
    {
        Ok(format!("<![CDATA[{replacement}]]>"))
    } else {
        Ok(escape_xml_text(replacement))
    }
}

fn set_xml_space_preserve(
    tag: &str,
    has_existing: bool,
    self_closing: bool,
) -> ParserResult<String> {
    if !has_existing {
        let tag = if self_closing {
            open_self_closing_tag(tag)?
        } else {
            tag.to_owned()
        };
        let closing = tag
            .rfind('>')
            .ok_or_else(|| invalid("DOCX text start tag has no closing bracket"))?;
        return Ok(format!(
            "{} xml:space=\"preserve\"{}",
            &tag[..closing],
            &tag[closing..]
        ));
    }
    let bytes = tag.as_bytes();
    let mut cursor = 1usize;
    while cursor < bytes.len()
        && !bytes[cursor].is_ascii_whitespace()
        && bytes[cursor] != b'>'
        && bytes[cursor] != b'/'
    {
        cursor += 1;
    }
    while cursor < bytes.len() {
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() || bytes[cursor] == b'>' || bytes[cursor] == b'/' {
            break;
        }
        let name_start = cursor;
        while cursor < bytes.len() && !bytes[cursor].is_ascii_whitespace() && bytes[cursor] != b'='
        {
            cursor += 1;
        }
        let name_end = cursor;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if bytes.get(cursor) != Some(&b'=') {
            return Err(invalid("DOCX text start tag has malformed attribute"));
        }
        cursor += 1;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        let quote = *bytes
            .get(cursor)
            .filter(|byte| **byte == b'\'' || **byte == b'\"')
            .ok_or_else(|| invalid("DOCX text start tag has unquoted attribute"))?;
        cursor += 1;
        let value_start = cursor;
        while cursor < bytes.len() && bytes[cursor] != quote {
            cursor += 1;
        }
        if cursor >= bytes.len() {
            return Err(invalid("DOCX text start tag has unterminated attribute"));
        }
        if &tag[name_start..name_end] == "xml:space" {
            let mut result = tag.to_string();
            result.replace_range(value_start..cursor, "preserve");
            return if self_closing {
                open_self_closing_tag(&result)
            } else {
                Ok(result)
            };
        }
        cursor += 1;
    }
    Err(invalid(
        "DOCX text start tag has unrewritable xml:space attribute",
    ))
}

fn open_self_closing_tag(tag: &str) -> ParserResult<String> {
    let closing = tag
        .rfind("/>")
        .ok_or_else(|| invalid("DOCX empty text node lacks a self-closing tag"))?;
    if !tag[closing + 2..].trim().is_empty() {
        return Err(invalid("DOCX empty text node has trailing start-tag data"));
    }
    Ok(format!("{}>", &tag[..closing]))
}

fn needs_xml_space_preserve(value: &str) -> bool {
    value.chars().next().is_some_and(char::is_whitespace)
        || value.chars().next_back().is_some_and(char::is_whitespace)
}

fn normalize_xml_line_endings(value: &str) -> String {
    value.replace("\r\n", "\n").replace('\r', "\n")
}

fn is_valid_xml_text(value: &str) -> bool {
    value.chars().all(|character| {
        matches!(character, '\u{9}' | '\u{a}' | '\u{d}')
            || ('\u{20}'..='\u{d7ff}').contains(&character)
            || ('\u{e000}'..='\u{fffd}').contains(&character)
            || ('\u{10000}'..='\u{10ffff}').contains(&character)
    })
}

fn escape_xml_text(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            // XML normalizes a literal carriage return to a line feed. Keep
            // the caller's valid Unicode text through an explicit reference.
            '\r' => escaped.push_str("&#13;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

fn publish_atomically(
    destination: &Path,
    bytes: &[u8],
    validate_reopened: impl FnOnce(&[u8]) -> ParserResult<()>,
) -> ParserResult<()> {
    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut staged = NamedTempFile::new_in(parent)?;
    staged.write_all(bytes)?;
    staged.flush()?;
    staged.as_file().sync_all()?;
    let reopened = std::fs::read(staged.path())?;
    validate_reopened(&reopened)?;
    staged
        .persist(destination)
        .map_err(|error| ParserError::Io(error.error))?;
    Ok(())
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn invalid(message: impl Into<String>) -> ParserError {
    ParserError::InvalidFormat(message.into())
}

fn limit_error(subject: &str, actual: u64, limit: u64) -> ParserError {
    ParserError::InvalidFormat(format!(
        "DOCX archive limit exceeded for {subject}: {actual} > {limit}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use std::fs;
    use std::path::PathBuf;

    const FIXTURE: &[u8] = include_bytes!(
        "../../../../tests/acceptance/competitive/office/synthetic-rich-preservation.docx"
    );
    const SOURCE_GRAPH_FIXTURE: &[u8] =
        include_bytes!("../../../../tests/fixtures/docx-source-graph/source-graph.docx");
    const UNSUPPORTED_SOURCE_GRAPH_FIXTURE: &[u8] =
        include_bytes!("../../../../tests/fixtures/docx-source-graph/unsupported-visible.docx");
    const SOURCE_GRAPH_EXPECTED: &str =
        include_str!("../../../../tests/fixtures/docx-source-graph/expected-source-graph.json");

    #[derive(Debug, Deserialize)]
    struct ExpectedSourceGraph {
        package_sha256: String,
        units: Vec<ExpectedUnit>,
    }

    #[derive(Debug, Deserialize)]
    struct ExpectedUnit {
        part_uri: String,
        paragraph_path: String,
        items: Vec<ExpectedItem>,
        annotated_source: String,
        source_graph_sha256: String,
    }

    #[derive(Debug, Deserialize)]
    #[serde(tag = "kind", rename_all = "lowercase")]
    enum ExpectedItem {
        Text {
            span_id: String,
            node_path: String,
            run_path: Option<String>,
            relationship_id: Option<String>,
            source: String,
        },
        Opaque {
            code_id: String,
            node_path: String,
            opaque_kind: String,
            payload_sha256: String,
        },
    }

    fn parsed() -> DocxPreservedDocument {
        DocxPreservedDocument::parse(FIXTURE, DocxArchiveLimits::default()).unwrap()
    }

    fn output(directory: &tempfile::TempDir, name: &str) -> PathBuf {
        directory.path().join(name)
    }

    fn span(document: &DocxPreservedDocument, source: &str) -> DocxTextSpan {
        document
            .spans()
            .iter()
            .find(|span| span.source == source)
            .unwrap_or_else(|| panic!("missing fixture span {source:?}"))
            .clone()
    }

    fn zip_with_member_replaced(source: &[u8], member: &str, replacement: &[u8]) -> Vec<u8> {
        let mut input = ZipArchive::new(Cursor::new(source)).unwrap();
        let mut output = ZipWriter::new(Cursor::new(Vec::new()));
        for index in 0..input.len() {
            let mut file = input.by_index(index).unwrap();
            let name = file.name().to_string();
            let options = file.options();
            output.start_file(&name, options).unwrap();
            if name == member {
                output.write_all(replacement).unwrap();
            } else {
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes).unwrap();
                output.write_all(&bytes).unwrap();
            }
        }
        output.finish().unwrap().into_inner()
    }

    fn zip_with_duplicate_member(source: &[u8]) -> Vec<u8> {
        // zip 2.x refuses duplicate names at write time. Duplicate an actual
        // central-directory record instead: ZipArchive's internal IndexMap
        // presents nine entries from these ten physical records.
        let mut archive = source.to_vec();
        let eocd = archive
            .windows(4)
            .rposition(|window| window == b"PK\x05\x06")
            .expect("fixture EOCD");
        let directory = read_u32(&archive, eocd + 16).unwrap() as usize;
        assert_eq!(&archive[directory..directory + 4], b"PK\x01\x02");
        let name = read_u16(&archive, directory + 28).unwrap() as usize;
        let extra = read_u16(&archive, directory + 30).unwrap() as usize;
        let comment = read_u16(&archive, directory + 32).unwrap() as usize;
        let entry_end = directory + 46 + name + extra + comment;
        let duplicate = archive[directory..entry_end].to_vec();
        archive.splice(eocd..eocd, duplicate);
        let new_eocd = eocd + entry_end - directory;
        let count = read_u16(&archive, new_eocd + 10).unwrap() + 1;
        archive[new_eocd + 8..new_eocd + 10].copy_from_slice(&count.to_le_bytes());
        archive[new_eocd + 10..new_eocd + 12].copy_from_slice(&count.to_le_bytes());
        let size = read_u32(&archive, new_eocd + 12).unwrap() + (entry_end - directory) as u32;
        archive[new_eocd + 12..new_eocd + 16].copy_from_slice(&size.to_le_bytes());
        archive
    }

    fn zip_with_unicode_alias_duplicate(source: &[u8]) -> Vec<u8> {
        let mut archive = source.to_vec();
        let eocd = archive
            .windows(4)
            .rposition(|window| window == b"PK\x05\x06")
            .expect("fixture EOCD");
        let directory = read_u32(&archive, eocd + 16).unwrap() as usize;
        let directory_end = directory + read_u32(&archive, eocd + 12).unwrap() as usize;
        let mut entry = directory;
        while &archive[entry + 46..entry + 46 + read_u16(&archive, entry + 28).unwrap() as usize]
            != b"docProps/core.xml"
        {
            entry += 46
                + read_u16(&archive, entry + 28).unwrap() as usize
                + read_u16(&archive, entry + 30).unwrap() as usize
                + read_u16(&archive, entry + 32).unwrap() as usize;
            assert!(entry < directory_end, "fixture docProps central record");
        }
        let old_name_length = read_u16(&archive, entry + 28).unwrap() as usize;
        let old_extra_length = read_u16(&archive, entry + 30).unwrap() as usize;
        let old_comment_length = read_u16(&archive, entry + 32).unwrap() as usize;
        let old_end = entry + 46 + old_name_length + old_extra_length + old_comment_length;
        let raw_alias = b"docProps/alias.xml";
        let effective_name = b"docProps/core.xml";
        let mut unicode_extra = Vec::new();
        unicode_extra.extend_from_slice(&0x7075u16.to_le_bytes());
        unicode_extra.extend_from_slice(&(5u16 + effective_name.len() as u16).to_le_bytes());
        unicode_extra.push(1);
        unicode_extra.extend_from_slice(&crc32_ieee(raw_alias).to_le_bytes());
        unicode_extra.extend_from_slice(effective_name);
        let mut duplicate = archive[entry..entry + 46].to_vec();
        duplicate[28..30].copy_from_slice(&(raw_alias.len() as u16).to_le_bytes());
        duplicate[30..32]
            .copy_from_slice(&(old_extra_length as u16 + unicode_extra.len() as u16).to_le_bytes());
        duplicate.extend_from_slice(raw_alias);
        duplicate.extend_from_slice(
            &archive[entry + 46 + old_name_length..entry + 46 + old_name_length + old_extra_length],
        );
        duplicate.extend_from_slice(&unicode_extra);
        duplicate.extend_from_slice(&archive[old_end - old_comment_length..old_end]);
        archive.splice(eocd..eocd, duplicate);
        let new_eocd = eocd + (archive.len() - source.len());
        let count = read_u16(&archive, new_eocd + 10).unwrap() + 1;
        archive[new_eocd + 8..new_eocd + 10].copy_from_slice(&count.to_le_bytes());
        archive[new_eocd + 10..new_eocd + 12].copy_from_slice(&count.to_le_bytes());
        let size =
            read_u32(&archive, new_eocd + 12).unwrap() + (archive.len() - source.len()) as u32;
        archive[new_eocd + 12..new_eocd + 16].copy_from_slice(&size.to_le_bytes());
        archive
    }

    fn zip_with_mismatched_local_member_name(source: &[u8]) -> Vec<u8> {
        let mut archive = source.to_vec();
        let local_name = b"docProps/core.xml";
        let replacement = b"docProps/fake.xml";
        assert_eq!(local_name.len(), replacement.len());
        let position = archive
            .windows(local_name.len())
            .position(|window| window == local_name)
            .expect("fixture local docProps member name");
        archive[position..position + local_name.len()].copy_from_slice(replacement);
        archive
    }

    fn zip_with_decoder_alias_duplicate(source: &[u8]) -> Vec<u8> {
        let mut input = ZipArchive::new(Cursor::new(source)).unwrap();
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for index in 0..input.len() {
            writer
                .raw_copy_file(input.by_index(index).unwrap())
                .unwrap();
        }
        writer
            .start_file("custom/├⌐.bin", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"first").unwrap();
        writer
            .start_file("custom/é.bin", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"second").unwrap();
        let mut archive = writer.finish().unwrap().into_inner();
        let eocd = archive
            .windows(4)
            .rposition(|window| window == b"PK\x05\x06")
            .unwrap();
        let mut entry = read_u32(&archive, eocd + 16).unwrap() as usize;
        let entries = read_u16(&archive, eocd + 10).unwrap();
        let target = "custom/é.bin".as_bytes();
        for _ in 0..entries {
            let name_length = read_u16(&archive, entry + 28).unwrap() as usize;
            let extra_length = read_u16(&archive, entry + 30).unwrap() as usize;
            let comment_length = read_u16(&archive, entry + 32).unwrap() as usize;
            if &archive[entry + 46..entry + 46 + name_length] == target {
                let flags = read_u16(&archive, entry + 8).unwrap() & !0x0800;
                archive[entry + 8..entry + 10].copy_from_slice(&flags.to_le_bytes());
                let local = read_u32(&archive, entry + 42).unwrap() as usize;
                let local_flags = read_u16(&archive, local + 6).unwrap() & !0x0800;
                archive[local + 6..local + 8].copy_from_slice(&local_flags.to_le_bytes());
                return archive;
            }
            entry += 46 + name_length + extra_length + comment_length;
        }
        panic!("UTF-8 decoder-alias central record");
    }

    fn package_with_document_body(body: &str) -> Vec<u8> {
        let document = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
        );
        zip_with_member_replaced(FIXTURE, "word/document.xml", document.as_bytes())
    }

    #[test]
    fn fixture_discovers_all_declared_text_parts_and_preserves_context() {
        let document = parsed();
        assert_eq!(document.members().len(), 9);
        assert_eq!(document.spans().len(), 10);
        assert_eq!(document.paragraphs().len(), 6);
        assert_eq!(
            document
                .spans()
                .iter()
                .map(|span| span.source.as_str())
                .collect::<Vec<_>>(),
            vec![
                "Translate ",
                "bold source",
                " and ",
                "italic source",
                "linked source",
                "Body plain source",
                "Table source",
                "Footer source",
                "Footnote source",
                "Header source",
            ]
        );
        let first = &document.paragraphs()[0];
        assert_eq!(first.span_ids.len(), 5);
        assert_eq!(
            document
                .paragraphs()
                .iter()
                .flat_map(|paragraph| paragraph.span_ids.iter())
                .count(),
            10
        );
        let italic = span(&document, "italic source");
        assert!(italic.node_path.contains("wordprocessingml"));
        assert!(italic
            .run_path
            .as_deref()
            .is_some_and(|path| path.contains("}r[3]")));
        let link = span(&document, "linked source");
        assert_eq!(link.relationship_id.as_deref(), Some("rId1"));
        // The fixture relationship is external. Successful parse proves it is
        // retained rather than resolved; this engine has no network path.
        assert!(document
            .members()
            .iter()
            .any(|member| member.uri == "word/_rels/document.xml.rels"));
        assert!(document
            .structures()
            .iter()
            .any(|notice| notice.kind == "drawing"));
    }

    #[test]
    fn no_op_writes_the_exact_original_package_bytes() {
        let document = parsed();
        let directory = tempfile::tempdir().unwrap();
        let destination = output(&directory, "no-op.docx");
        document.write_edits(&destination, &[]).unwrap();
        assert_eq!(fs::read(destination).unwrap(), FIXTURE);
    }

    #[test]
    fn writes_product_outputs_for_the_independent_oracle_when_requested() {
        let Some(directory) = std::env::var_os("HOUSECAT_DOCX_ORACLE_OUTPUT_DIR") else {
            return;
        };
        let directory = PathBuf::from(directory);
        fs::create_dir_all(&directory).unwrap();
        let document = parsed();
        document
            .write_edits(&directory.join("no-op.docx"), &[])
            .unwrap();
        let italic = span(&document, "italic source");
        document
            .write_edits(
                &directory.join("italic.docx"),
                &[DocxSpanEdit::new(
                    &italic.span_id,
                    &italic.source,
                    "italic target",
                )],
            )
            .unwrap();
    }

    #[test]
    fn addressed_italic_edit_preserves_unedited_members_and_run_context() {
        let document = parsed();
        let italic = span(&document, "italic source");
        let directory = tempfile::tempdir().unwrap();
        let destination = output(&directory, "italic.docx");
        document
            .write_edits(
                &destination,
                &[DocxSpanEdit::new(
                    &italic.span_id,
                    "italic source",
                    "italic target",
                )],
            )
            .unwrap();
        let after = DocxPreservedDocument::parse(
            &fs::read(&destination).unwrap(),
            DocxArchiveLimits::default(),
        )
        .unwrap();
        assert_eq!(
            span(&after, "italic target").relationship_id,
            italic.relationship_id
        );
        for member in document.members() {
            let rewritten = after
                .members()
                .iter()
                .find(|candidate| candidate.uri == member.uri)
                .unwrap();
            if member.uri != "word/document.xml" {
                assert_eq!(
                    rewritten.uncompressed_sha256, member.uncompressed_sha256,
                    "{}",
                    member.uri
                );
            }
        }
    }

    #[test]
    fn supports_multiple_addressed_edits_in_separate_parts() {
        let document = parsed();
        let body = span(&document, "Body plain source");
        let header = span(&document, "Header source");
        let directory = tempfile::tempdir().unwrap();
        let destination = output(&directory, "multi.docx");
        document
            .write_edits(
                &destination,
                &[
                    DocxSpanEdit::new(&body.span_id, &body.source, "Body target"),
                    DocxSpanEdit::new(&header.span_id, &header.source, "Header target"),
                ],
            )
            .unwrap();
        let after = DocxPreservedDocument::parse(
            &fs::read(&destination).unwrap(),
            DocxArchiveLimits::default(),
        )
        .unwrap();
        assert!(after
            .spans()
            .iter()
            .any(|span| span.source == "Body target"));
        assert!(after
            .spans()
            .iter()
            .any(|span| span.source == "Header target"));
        let image_before = document
            .members()
            .iter()
            .find(|member| member.uri.ends_with(".png"))
            .unwrap();
        let image_after = after
            .members()
            .iter()
            .find(|member| member.uri.ends_with(".png"))
            .unwrap();
        assert_eq!(
            image_before.uncompressed_sha256,
            image_after.uncompressed_sha256
        );
    }

    #[test]
    fn alternate_word_prefix_is_namespace_discovered() {
        let document_xml = {
            let mut archive = ZipArchive::new(Cursor::new(FIXTURE)).unwrap();
            let mut member = archive.by_name("word/document.xml").unwrap();
            let mut bytes = String::new();
            member.read_to_string(&mut bytes).unwrap();
            bytes.replace("xmlns:w=", "xmlns:q=").replace("w:", "q:")
        };
        let altered =
            zip_with_member_replaced(FIXTURE, "word/document.xml", document_xml.as_bytes());
        let document =
            DocxPreservedDocument::parse(&altered, DocxArchiveLimits::default()).unwrap();
        assert_eq!(
            document
                .spans()
                .iter()
                .filter(|span| span.part_uri == "word/document.xml")
                .count(),
            7
        );
    }

    #[test]
    fn escaping_and_xml_space_are_applied_without_reconstructing_the_part() {
        let document = parsed();
        let body = span(&document, "Body plain source");
        let directory = tempfile::tempdir().unwrap();
        let destination = output(&directory, "escaped.docx");
        document
            .write_edits(
                &destination,
                &[DocxSpanEdit::new(
                    &body.span_id,
                    &body.source,
                    "  A < B & C  ",
                )],
            )
            .unwrap();
        let mut archive = ZipArchive::new(Cursor::new(fs::read(&destination).unwrap())).unwrap();
        let mut xml = String::new();
        archive
            .by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        assert!(xml.contains("xml:space=\"preserve\""));
        assert!(xml.contains("  A &lt; B &amp; C  "));
        let after = DocxPreservedDocument::parse(
            &fs::read(&destination).unwrap(),
            DocxArchiveLimits::default(),
        )
        .unwrap();
        assert!(after
            .spans()
            .iter()
            .any(|span| span.source == "  A < B & C  "));
    }

    #[test]
    fn fields_are_reported_and_never_exposed_as_editable_text() {
        for body in [
            r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/><w:instrText>PAGE</w:instrText><w:fldChar w:fldCharType="separate"/><w:t>FIELD_RESULT</w:t><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
            r#"<w:p><w:r><w:fldChar w:fldCharType="begin"></w:fldChar><w:instrText>PAGE</w:instrText><w:fldChar w:fldCharType="separate"></w:fldChar><w:t>FIELD_RESULT</w:t><w:fldChar w:fldCharType="end"></w:fldChar></w:r></w:p>"#,
        ] {
            let input = package_with_document_body(body);
            let document =
                DocxPreservedDocument::parse(&input, DocxArchiveLimits::default()).unwrap();
            assert!(!document
                .spans()
                .iter()
                .any(|span| span.source == "FIELD_RESULT"));
            assert!(document
                .structures()
                .iter()
                .any(|notice| notice.kind == "fldChar"));
        }
    }

    #[test]
    fn cdata_empty_nodes_and_spaced_xml_space_attributes_are_editable() {
        for (source, expected, body) in [
            (
                "Hello",
                "  padded  ",
                r#"<w:p><w:r><w:t xml:space = "default">Hello</w:t></w:r></w:p>"#,
            ),
            (
                "CDATA",
                "A < B & C",
                r#"<w:p><w:r><w:t><![CDATA[CDATA]]></w:t></w:r></w:p>"#,
            ),
            (
                "Hello",
                "Changed",
                r#"<w:p><w:r><w:t><![CDATA[Hel]]><![CDATA[lo]]></w:t></w:r></w:p>"#,
            ),
            (
                "Hello",
                "Changed",
                r#"<w:p><w:r><w:t>Hel<!--preserved only on no-op-->lo</w:t></w:r></w:p>"#,
            ),
            ("", " padded ", r#"<w:p><w:r><w:t/></w:r></w:p>"#),
        ] {
            let input = package_with_document_body(body);
            let document =
                DocxPreservedDocument::parse(&input, DocxArchiveLimits::default()).unwrap();
            let target = span(&document, source);
            let directory = tempfile::tempdir().unwrap();
            let destination = output(&directory, "edge-text.docx");
            document
                .write_edits(
                    &destination,
                    &[DocxSpanEdit::new(&target.span_id, source, expected)],
                )
                .unwrap();
            let after = DocxPreservedDocument::parse(
                &fs::read(destination).unwrap(),
                DocxArchiveLimits::default(),
            )
            .unwrap();
            assert!(after.spans().iter().any(|span| span.source == expected));
        }
    }

    #[test]
    fn imported_xml_line_endings_follow_xml_processing_rules() {
        for body in [
            "<w:p><w:r><w:t>A\rB</w:t></w:r></w:p>",
            "<w:p><w:r><w:t>A\r\nB</w:t></w:r></w:p>",
            "<w:p><w:r><w:t><![CDATA[A\rB]]></w:t></w:r></w:p>",
        ] {
            let document = DocxPreservedDocument::parse(
                &package_with_document_body(body),
                DocxArchiveLimits::default(),
            )
            .unwrap();
            assert!(document.spans().iter().any(|span| span.source == "A\nB"));
        }
    }

    #[test]
    fn carriage_returns_are_written_as_character_references() {
        let document = parsed();
        let italic = span(&document, "italic source");
        let directory = tempfile::tempdir().unwrap();
        let destination = output(&directory, "carriage-return.docx");
        document
            .write_edits(
                &destination,
                &[DocxSpanEdit::new(&italic.span_id, &italic.source, "A\rB")],
            )
            .unwrap();
        let mut archive = ZipArchive::new(Cursor::new(fs::read(&destination).unwrap())).unwrap();
        let mut xml = String::new();
        archive
            .by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        assert!(xml.contains("A&#13;B"));

        let cdata = DocxPreservedDocument::parse(
            &package_with_document_body(r#"<w:p><w:r><w:t><![CDATA[Hello]]></w:t></w:r></w:p>"#),
            DocxArchiveLimits::default(),
        )
        .unwrap();
        let cdata_span = span(&cdata, "Hello");
        let cdata_destination = output(&directory, "cdata-carriage-return.docx");
        cdata
            .write_edits(
                &cdata_destination,
                &[DocxSpanEdit::new(
                    &cdata_span.span_id,
                    &cdata_span.source,
                    "A\rB",
                )],
            )
            .unwrap();
        let cdata_after = DocxPreservedDocument::parse(
            &fs::read(cdata_destination).unwrap(),
            DocxArchiveLimits::default(),
        )
        .unwrap();
        assert!(cdata_after.spans().iter().any(|span| span.source == "A\rB"));
    }

    #[test]
    fn rejected_edits_leave_destination_sentinel_unchanged() {
        let document = parsed();
        let body = span(&document, "Body plain source");
        let cases = vec![
            vec![DocxSpanEdit::new("missing", "x", "y")],
            vec![
                DocxSpanEdit::new(&body.span_id, &body.source, "first"),
                DocxSpanEdit::new(&body.span_id, &body.source, "second"),
            ],
            vec![DocxSpanEdit::new(&body.span_id, "wrong source", "target")],
            vec![
                DocxSpanEdit::new(&body.span_id, "wrong source", "target"),
                DocxSpanEdit::new(&body.span_id, &body.source, "target"),
            ],
            vec![DocxSpanEdit::new(
                &body.span_id,
                &body.source,
                "bad\u{1}xml",
            )],
        ];
        for edits in cases {
            let directory = tempfile::tempdir().unwrap();
            let destination = output(&directory, "sentinel.docx");
            fs::write(&destination, b"sentinel").unwrap();
            assert!(document.write_edits(&destination, &edits).is_err());
            assert_eq!(fs::read(destination).unwrap(), b"sentinel");
        }
    }

    #[test]
    fn malformed_dtd_unsafe_and_missing_relationship_packages_are_rejected() {
        let malformed = zip_with_member_replaced(
            FIXTURE,
            "word/document.xml",
            b"<!DOCTYPE document [<!ENTITY xxe SYSTEM 'file:///never-read'>]><w:document xmlns:w='http://schemas.openxmlformats.org/wordprocessingml/2006/main'><w:body><w:p><w:r><w:t>&xxe;</w:t></w:r></w:p></w:body></w:document>",
        );
        assert!(DocxPreservedDocument::parse(&malformed, DocxArchiveLimits::default()).is_err());
        let missing_relation = {
            let mut archive = ZipArchive::new(Cursor::new(FIXTURE)).unwrap();
            let mut member = archive.by_name("word/_rels/document.xml.rels").unwrap();
            let mut xml = String::new();
            member.read_to_string(&mut xml).unwrap();
            zip_with_member_replaced(
                FIXTURE,
                "word/_rels/document.xml.rels",
                xml.replace("header1.xml", "missing.xml").as_bytes(),
            )
        };
        assert!(
            DocxPreservedDocument::parse(&missing_relation, DocxArchiveLimits::default()).is_err()
        );
        let unsafe_path = {
            let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
            writer
                .start_file(
                    "../word/document.xml",
                    zip::write::SimpleFileOptions::default(),
                )
                .unwrap();
            writer.write_all(b"x").unwrap();
            writer.finish().unwrap().into_inner()
        };
        assert!(DocxPreservedDocument::parse(&unsafe_path, DocxArchiveLimits::default()).is_err());
        let duplicate = zip_with_duplicate_member(FIXTURE);
        assert!(DocxPreservedDocument::parse(&duplicate, DocxArchiveLimits::default()).is_err());
        let unicode_alias = zip_with_unicode_alias_duplicate(FIXTURE);
        assert!(
            DocxPreservedDocument::parse(&unicode_alias, DocxArchiveLimits::default()).is_err()
        );
        let decoder_alias = zip_with_decoder_alias_duplicate(FIXTURE);
        assert_eq!(
            verify_physical_central_directory(&decoder_alias, DocxArchiveLimits::default())
                .unwrap(),
            11
        );
        assert_eq!(
            ZipArchive::new(Cursor::new(&decoder_alias)).unwrap().len(),
            10
        );
        assert!(
            DocxPreservedDocument::parse(&decoder_alias, DocxArchiveLimits::default()).is_err()
        );
        let local_name_mismatch = zip_with_mismatched_local_member_name(FIXTURE);
        assert!(
            DocxPreservedDocument::parse(&local_name_mismatch, DocxArchiveLimits::default())
                .is_err()
        );
        let reserved_pi =
            package_with_document_body(r#"<?XML invalid?><w:p><w:r><w:t>Hello</w:t></w:r></w:p>"#);
        assert!(DocxPreservedDocument::parse(&reserved_pi, DocxArchiveLimits::default()).is_err());
        let opaque_reserved_pi = {
            let mut archive = ZipArchive::new(Cursor::new(FIXTURE)).unwrap();
            let mut core = String::new();
            archive
                .by_name("docProps/core.xml")
                .unwrap()
                .read_to_string(&mut core)
                .unwrap();
            let core = core.replacen("?>", "?><?XML invalid?>", 1);
            zip_with_member_replaced(FIXTURE, "docProps/core.xml", core.as_bytes())
        };
        assert!(
            DocxPreservedDocument::parse(&opaque_reserved_pi, DocxArchiveLimits::default())
                .is_err()
        );
        let duplicate_relationship = zip_with_member_replaced(
            FIXTURE,
            "word/_rels/document.xml.rels",
            br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.test/l07" TargetMode="External"/><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/></Relationships>"#,
        );
        assert!(DocxPreservedDocument::parse(
            &duplicate_relationship,
            DocxArchiveLimits::default()
        )
        .is_err());
    }

    #[test]
    fn source_graph_matches_independent_literal_oracle() {
        let expected: ExpectedSourceGraph = serde_json::from_str(SOURCE_GRAPH_EXPECTED).unwrap();
        let document =
            DocxPreservedDocument::parse(SOURCE_GRAPH_FIXTURE, DocxArchiveLimits::default())
                .unwrap();
        assert_eq!(document.package_sha256(), expected.package_sha256);
        assert_eq!(document.paragraph_manifests_v1().len(), 9);
        assert_eq!(
            document.paragraph_manifests_v1().len(),
            expected.units.len()
        );

        for (actual, expected) in document
            .paragraph_manifests_v1()
            .iter()
            .zip(&expected.units)
        {
            assert_eq!(actual.part_uri, expected.part_uri);
            assert_eq!(actual.paragraph_path, expected.paragraph_path);
            assert_eq!(actual.items.len(), expected.items.len());
            for (actual, expected) in actual.items.iter().zip(&expected.items) {
                match (actual, expected) {
                    (
                        DocxParagraphItemV1::TextSlot {
                            span_id,
                            node_path,
                            run_path,
                            relationship_id,
                            source,
                        },
                        ExpectedItem::Text {
                            span_id: expected_span_id,
                            node_path: expected_node_path,
                            run_path: expected_run_path,
                            relationship_id: expected_relationship_id,
                            source: expected_source,
                        },
                    ) => {
                        assert_eq!(span_id, expected_span_id);
                        assert_eq!(node_path, expected_node_path);
                        assert_eq!(run_path, expected_run_path);
                        assert_eq!(relationship_id, expected_relationship_id);
                        assert_eq!(source, expected_source);
                    }
                    (
                        DocxParagraphItemV1::OpaqueCode {
                            code_id,
                            node_path,
                            kind,
                            payload_sha256,
                        },
                        ExpectedItem::Opaque {
                            code_id: expected_code_id,
                            node_path: expected_node_path,
                            opaque_kind,
                            payload_sha256: expected_payload_sha256,
                        },
                    ) => {
                        assert_eq!(code_id, expected_code_id);
                        assert_eq!(node_path, expected_node_path);
                        assert_eq!(kind.as_str(), opaque_kind);
                        assert_eq!(payload_sha256, expected_payload_sha256);
                    }
                    _ => panic!("source graph item kind differs from literal oracle"),
                }
            }
            assert_eq!(
                DocxPreservedDocument::annotated_source_v1(actual),
                expected.annotated_source
            );
            assert_eq!(
                document.source_graph_sha256_v1(actual).unwrap(),
                expected.source_graph_sha256
            );
        }

        let text_manifests = document
            .paragraph_manifests_v1()
            .iter()
            .filter(|manifest| {
                manifest
                    .items
                    .iter()
                    .any(|item| matches!(item, DocxParagraphItemV1::TextSlot { .. }))
            })
            .collect::<Vec<_>>();
        assert_eq!(document.paragraphs().len(), text_manifests.len());
        for paragraph in document.paragraphs() {
            let manifest = text_manifests
                .iter()
                .find(|manifest| {
                    manifest.part_uri == paragraph.part_uri
                        && manifest.paragraph_path == paragraph.node_path
                })
                .unwrap();
            assert_eq!(paragraph.part_uri, manifest.part_uri);
            assert_eq!(paragraph.node_path, manifest.paragraph_path);
            let graph_span_ids = manifest
                .items
                .iter()
                .filter_map(|item| match item {
                    DocxParagraphItemV1::TextSlot { span_id, .. } => Some(span_id),
                    DocxParagraphItemV1::OpaqueCode { .. } => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(
                paragraph.span_ids.iter().collect::<Vec<_>>(),
                graph_span_ids
            );
        }
    }

    #[test]
    fn source_graph_rejects_unsupported_visible_constructs() {
        let error = DocxPreservedDocument::parse(
            UNSUPPORTED_SOURCE_GRAPH_FIXTURE,
            DocxArchiveLimits::default(),
        )
        .unwrap_err();
        assert!(matches!(error, ParserError::Unsupported(_)), "{error}");
        assert!(error.to_string().contains("pict"), "{error}");
    }

    #[test]
    fn source_graph_rejects_math_and_markup_compatibility_branches() {
        let cases = [
            (
                "oMath",
                r#"<w:p><w:r><w:t>A</w:t></w:r><m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:r><m:t>x</m:t></m:r></m:oMath></w:p>"#,
            ),
            (
                "AlternateContent",
                r#"<w:p><mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice Requires="w"><w:r><w:t>choice</w:t></w:r></mc:Choice><mc:Fallback><w:r><w:t>fallback</w:t></w:r></mc:Fallback></mc:AlternateContent></w:p>"#,
            ),
        ];
        for (expected_name, body) in cases {
            let error = DocxPreservedDocument::parse(
                &package_with_document_body(body),
                DocxArchiveLimits::default(),
            )
            .unwrap_err();
            assert!(matches!(error, ParserError::Unsupported(_)), "{error}");
            assert!(error.to_string().contains(expected_name), "{error}");
        }

        for (expected_name, body) in [
            (
                "AlternateContent",
                r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice Requires="w"><w:p><w:r><w:t>choice</w:t></w:r></w:p></mc:Choice><mc:Fallback><w:p><w:r><w:t>fallback</w:t></w:r></w:p></mc:Fallback></mc:AlternateContent>"#,
            ),
            ("altChunk", r#"<w:altChunk w:id="rIdChunk"/>"#),
        ] {
            let error = DocxPreservedDocument::parse(
                &package_with_document_body(body),
                DocxArchiveLimits::default(),
            )
            .unwrap_err();
            assert!(matches!(error, ParserError::Unsupported(_)), "{error}");
            assert!(error.to_string().contains(expected_name), "{error}");
        }

        let nested_extension = package_with_document_body(
            r#"<w:p><w:r><w:drawing><a:unknown xmlns:a="urn:opaque"><a:text>retained only inside drawing</a:text></a:unknown></w:drawing></w:r><w:r><w:t>tail</w:t></w:r></w:p>"#,
        );
        let document =
            DocxPreservedDocument::parse(&nested_extension, DocxArchiveLimits::default()).unwrap();
        let items = &document.paragraph_manifests_v1()[0].items;
        assert!(matches!(
            items.as_slice(),
            [
                DocxParagraphItemV1::OpaqueCode {
                    kind: DocxOpaqueKindV1::Drawing,
                    ..
                },
                DocxParagraphItemV1::TextSlot { source, .. }
            ] if source == "tail"
        ));
    }

    #[test]
    fn source_graph_admits_sdt_table_cell_and_property_ancestry() {
        let input = package_with_document_body(
            r#"<w:sdt><w:sdtPr><w:alias w:val="catalog entry"/></w:sdtPr><w:sdtEndPr><w:rPr><w:b/></w:rPr></w:sdtEndPr><w:sdtContent><w:tbl><w:tblPr><w:tblW w:w="5000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="5000"/></w:tblGrid><w:tr><w:trPr><w:cantSplit/></w:trPr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="dxa"/></w:tcPr><w:p><w:pPr><w:keepNext/></w:pPr><w:r><w:rPr><w:i/></w:rPr><w:t>structured source</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:sdtContent></w:sdt>"#,
        );
        let document = DocxPreservedDocument::parse(&input, DocxArchiveLimits::default()).unwrap();
        let main_manifests = document
            .paragraph_manifests_v1()
            .iter()
            .filter(|manifest| manifest.part_uri == "word/document.xml")
            .collect::<Vec<_>>();
        assert_eq!(main_manifests.len(), 1);
        let manifest = main_manifests[0];
        assert!(matches!(
            manifest.items.as_slice(),
            [DocxParagraphItemV1::TextSlot { source, .. }] if source == "structured source"
        ));
        assert!(manifest.paragraph_path
            .contains("}tbl[0]/{http://schemas.openxmlformats.org/wordprocessingml/2006/main}tr[0]/{http://schemas.openxmlformats.org/wordprocessingml/2006/main}tc[0]/{http://schemas.openxmlformats.org/wordprocessingml/2006/main}p[0]"));
    }

    #[test]
    fn source_graph_limits_items_bytes_and_xml_depth_before_retention() {
        let item_error = DocxPreservedDocument::parse(
            SOURCE_GRAPH_FIXTURE,
            DocxArchiveLimits {
                max_source_graph_items: 1,
                ..DocxArchiveLimits::default()
            },
        )
        .unwrap_err();
        assert!(item_error.to_string().contains("source graph items"));

        let byte_error = DocxPreservedDocument::parse(
            SOURCE_GRAPH_FIXTURE,
            DocxArchiveLimits {
                max_source_graph_bytes: 1,
                ..DocxArchiveLimits::default()
            },
        )
        .unwrap_err();
        assert!(byte_error.to_string().contains("source graph"));

        let depth_error = DocxPreservedDocument::parse(
            &package_with_document_body("<w:p><w:r><w:t>x</w:t></w:r></w:p>"),
            DocxArchiveLimits {
                max_xml_nesting_depth: 3,
                ..DocxArchiveLimits::default()
            },
        )
        .unwrap_err();
        assert!(depth_error.to_string().contains("XML nesting depth"));
    }

    #[test]
    fn source_graph_rejects_complex_fields_crossing_paragraphs() {
        let input = package_with_document_body(
            r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r></w:p><w:p><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
        );
        let error = DocxPreservedDocument::parse(&input, DocxArchiveLimits::default()).unwrap_err();
        assert!(matches!(error, ParserError::Unsupported(_)), "{error}");
        assert!(error.to_string().contains("crosses a paragraph"), "{error}");
    }

    #[test]
    fn source_graph_rejects_overlapping_fields_and_revisions_but_accepts_nesting() {
        let crossing = [
            r#"<w:p><w:ins><w:r><w:fldChar w:fldCharType="begin"/></w:r></w:ins><w:r><w:instrText>DATE</w:instrText></w:r><w:r><w:t>field result</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:t>tail</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:ins><w:r><w:fldChar w:fldCharType="end"/><w:t>inside tail</w:t></w:r></w:ins><w:r><w:t>tail</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:ins><w:r><w:fldChar w:fldCharType="end"/><w:fldChar w:fldCharType="begin"/></w:r></w:ins><w:r><w:t>lost second field result</w:t><w:fldChar w:fldCharType="end"/><w:t>tail</w:t></w:r></w:p>"#,
        ];
        for body in crossing {
            let error = DocxPreservedDocument::parse(
                &package_with_document_body(body),
                DocxArchiveLimits::default(),
            )
            .unwrap_err();
            assert!(matches!(error, ParserError::Unsupported(_)), "{error}");
            assert!(
                error.to_string().contains("overlap without nesting"),
                "{error}"
            );
        }

        let nested = [
            (
                r#"<w:p><w:ins><w:r><w:fldChar w:fldCharType="begin"/><w:instrText>DATE</w:instrText><w:fldChar w:fldCharType="end"/></w:r></w:ins><w:r><w:t>tail</w:t></w:r></w:p>"#,
                DocxOpaqueKindV1::RevisionInsertion,
            ),
            (
                r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:ins><w:r><w:t>field result</w:t></w:r></w:ins><w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:t>tail</w:t></w:r></w:p>"#,
                DocxOpaqueKindV1::Field,
            ),
        ];
        for (body, expected_kind) in nested {
            let document = DocxPreservedDocument::parse(
                &package_with_document_body(body),
                DocxArchiveLimits::default(),
            )
            .unwrap();
            assert!(matches!(
                document.paragraph_manifests_v1()[0].items.as_slice(),
                [
                    DocxParagraphItemV1::OpaqueCode { kind, .. },
                    DocxParagraphItemV1::TextSlot { source, .. }
                ] if *kind == expected_kind && source == "tail"
            ));
        }
    }

    #[test]
    fn source_graph_preallocation_and_empty_element_depth_limits_are_symmetric() {
        for marker in ["<w:tab/>", "<w:tab></w:tab>"] {
            let input = package_with_document_body(&format!("<w:p>{marker}</w:p>"));
            let error = DocxPreservedDocument::parse(
                &input,
                DocxArchiveLimits {
                    max_xml_nesting_depth: 3,
                    ..DocxArchiveLimits::default()
                },
            )
            .unwrap_err();
            assert!(error.to_string().contains("XML nesting depth"), "{error}");
        }

        let huge_namespace = "x".repeat(4096);
        let input = package_with_document_body(&format!(
            "<w:p><z:unknown xmlns:z=\"{huge_namespace}\"/></w:p>"
        ));
        let error = DocxPreservedDocument::parse(
            &input,
            DocxArchiveLimits {
                max_source_graph_bytes: 1024,
                ..DocxArchiveLimits::default()
            },
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("source graph scanner bytes"),
            "{error}"
        );

        let nested = format!(
            "<w:p>{}<w:r><w:t>x</w:t></w:r>{}</w:p>",
            "<w:smartTag>".repeat(40),
            "</w:smartTag>".repeat(40)
        );
        let error = DocxPreservedDocument::parse(
            &package_with_document_body(&nested),
            DocxArchiveLimits {
                max_source_graph_bytes: 20_000,
                ..DocxArchiveLimits::default()
            },
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("source graph scanner bytes"),
            "{error}"
        );
    }

    #[test]
    fn namespace_prefix_changes_keep_paths_but_change_raw_package_digests() {
        let original =
            DocxPreservedDocument::parse(SOURCE_GRAPH_FIXTURE, DocxArchiveLimits::default())
                .unwrap();
        let document_xml = {
            let mut archive = ZipArchive::new(Cursor::new(SOURCE_GRAPH_FIXTURE)).unwrap();
            let mut member = archive.by_name("word/document.xml").unwrap();
            let mut xml = String::new();
            member.read_to_string(&mut xml).unwrap();
            xml.replace("xmlns:w=", "xmlns:q=").replace("w:", "q:")
        };
        let altered_bytes = zip_with_member_replaced(
            SOURCE_GRAPH_FIXTURE,
            "word/document.xml",
            document_xml.as_bytes(),
        );
        let altered =
            DocxPreservedDocument::parse(&altered_bytes, DocxArchiveLimits::default()).unwrap();

        assert_ne!(original.package_sha256(), altered.package_sha256());
        let original_main = original
            .paragraph_manifests_v1()
            .iter()
            .filter(|unit| unit.part_uri == "word/document.xml")
            .collect::<Vec<_>>();
        let altered_main = altered
            .paragraph_manifests_v1()
            .iter()
            .filter(|unit| unit.part_uri == "word/document.xml")
            .collect::<Vec<_>>();
        assert_eq!(original_main.len(), altered_main.len());
        for (original_unit, altered_unit) in original_main.into_iter().zip(altered_main) {
            assert_eq!(original_unit.paragraph_path, altered_unit.paragraph_path);
            assert_eq!(
                DocxPreservedDocument::annotated_source_v1(original_unit),
                DocxPreservedDocument::annotated_source_v1(altered_unit)
            );
            assert_ne!(
                original.source_graph_sha256_v1(original_unit).unwrap(),
                altered.source_graph_sha256_v1(altered_unit).unwrap()
            );
        }
    }

    #[test]
    fn limits_are_enforced_before_large_member_allocation() {
        let limits = DocxArchiveLimits {
            max_input_bytes: FIXTURE.len() as u64,
            max_total_expanded_bytes: 1,
            max_member_expanded_bytes: 1,
            max_members: 1,
            ..DocxArchiveLimits::default()
        };
        let error = DocxPreservedDocument::parse(FIXTURE, limits).unwrap_err();
        assert!(error.to_string().contains("limit exceeded"), "{error}");
    }
}
