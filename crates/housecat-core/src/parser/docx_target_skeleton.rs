//! Source-derived verified target skeletons.
//!
//! Everything in this module is derived from the immutable package bytes and
//! the accepted source manifest. Nothing here reads target text.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use roxmltree::{Document, Node, NodeId, ParsingOptions};

use super::super::{
    append_lp, sha256, text_part_order, DocxOpaqueKindV1, DocxParagraphItemV1,
    DocxParagraphManifestV1, DocxPreservedDocument, DocxTextSpan, WORD_NS,
};
use super::*;

pub(super) const REL_NS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(super) const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
pub(super) const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
pub(super) const XSI_NS: &str = "http://www.w3.org/2001/XMLSchema-instance";
const OPC_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

/// Frozen canonical diagnostic codes for locked units.
pub(super) mod diagnostic {
    pub const DUPLICATE_ANCHOR_ID: &str = "duplicate-anchor-id";
    pub const MISSING_ANCHOR_ID: &str = "missing-anchor-id";
    pub const DUPLICATE_ANCHOR_ENDPOINT: &str = "duplicate-anchor-endpoint";
    pub const CROSSED_OR_UNMATCHED_ANCHOR: &str = "crossed-or-unmatched-anchor";
    pub const UNCLOSED_ANCHOR: &str = "unclosed-anchor";
    pub const ANCHOR_PAIR_PARENT_MISMATCH: &str = "anchor-pair-parent-mismatch";
    pub const NESTED_HYPERLINK: &str = "nested-hyperlink";
    pub const NESTED_RUN: &str = "nested-run";
    pub const TEXT_OUTSIDE_RUN: &str = "text-outside-run";
    pub const UNCLASSIFIED_TEXT: &str = "unclassified-text";
    pub const UNMATCHED_HYPERLINK_RELATIONSHIP: &str = "unmatched-hyperlink-relationship";
    pub const HYPERLINK_WITHOUT_TARGET: &str = "hyperlink-without-target";
    pub const COMPLEX_FIELD_CROSSES_CONTAINER: &str = "complex-field-crosses-container";
    pub const COMPLEX_FIELD_SHARES_RUN: &str = "complex-field-shares-run";
    pub const SOURCE_SLOT_NOT_REPRESENTED: &str = "source-slot-not-represented";
    pub const UNWRITABLE_TEXT_SHELL: &str = "unwritable-text-shell";
    pub const HYPERLINK_WITHOUT_RELATIONSHIP: &str = "hyperlink-without-relationship";
}

/// Frozen payload-hash domains: `SHA-256(LP(domain) || U64(1) || LP(range)...)`.
pub(super) mod domain {
    pub const CONTAINER_OPEN: &[u8] = b"HOUSECAT-DOCX-CONTAINER-OPEN";
    pub const CONTAINER_FIXED_PREFIX: &[u8] = b"HOUSECAT-DOCX-CONTAINER-FIXED-PREFIX";
    pub const CONTAINER_CLOSE: &[u8] = b"HOUSECAT-DOCX-CONTAINER-CLOSE";
    pub const TEXT_SHELL: &[u8] = b"HOUSECAT-DOCX-TEXT-SHELL";
    pub const CARRIER_SHELL: &[u8] = b"HOUSECAT-DOCX-CARRIER-SHELL";
}

// ---------------------------------------------------------------------------
// Element index: byte ranges and raw spellings without roxmltree positions
// ---------------------------------------------------------------------------

/// Byte ranges and raw spellings for every element of a strictly parsed XML
/// part. `roxmltree` is compiled without its `positions` feature, so ranges
/// come from a second bounded `quick_xml` scan over the same bytes, matched
/// to `roxmltree` nodes by document order with a local-name check.
#[derive(Debug)]
pub(super) struct ElementIndex {
    by_node: HashMap<NodeId, usize>,
    elements: Vec<IndexedElement>,
}

#[derive(Debug, Clone)]
pub(super) struct IndexedElement {
    pub(super) range: Range<usize>,
    pub(super) open_end: usize,
    pub(super) self_closing: bool,
    pub(super) qname: String,
    pub(super) attributes: Vec<RawAttribute>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawAttribute {
    pub(super) qname: String,
    pub(super) value: String,
}

impl IndexedElement {
    pub(super) fn prefix(&self) -> Option<&str> {
        self.qname.split_once(':').map(|(prefix, _)| prefix)
    }

    /// Local namespace declarations spelled on this start tag.
    pub(super) fn local_declarations(&self) -> NamespaceScope {
        let mut map = NamespaceScope::new();
        for attribute in &self.attributes {
            if attribute.qname == "xmlns" {
                map.insert(None, attribute.value.clone());
            } else if let Some(prefix) = attribute.qname.strip_prefix("xmlns:") {
                map.insert(Some(prefix.to_owned()), attribute.value.clone());
            }
        }
        map
    }
}

impl ElementIndex {
    pub(super) fn build(document: &Document<'_>, text: &str) -> Result<Self, DocxTargetError> {
        let mut reader = Reader::from_str(text);
        reader.config_mut().trim_text(false);
        let mut elements: Vec<IndexedElement> = Vec::new();
        let mut open: Vec<usize> = Vec::new();
        loop {
            let start = reader.buffer_position() as usize;
            let event = reader.read_event().map_err(|error| {
                DocxTargetError::SourceCoverageMismatch(format!(
                    "element index scan failed at byte {start}: {error}"
                ))
            })?;
            let end = reader.buffer_position() as usize;
            match event {
                Event::Start(element) => {
                    elements.push(IndexedElement {
                        range: start..end,
                        open_end: end,
                        self_closing: false,
                        qname: String::from_utf8_lossy(element.name().as_ref()).into_owned(),
                        attributes: raw_attributes(&element)?,
                    });
                    open.push(elements.len() - 1);
                }
                Event::Empty(element) => {
                    elements.push(IndexedElement {
                        range: start..end,
                        open_end: end,
                        self_closing: true,
                        qname: String::from_utf8_lossy(element.name().as_ref()).into_owned(),
                        attributes: raw_attributes(&element)?,
                    });
                }
                Event::End(_) => {
                    let index = open.pop().ok_or_else(|| {
                        DocxTargetError::SourceCoverageMismatch(
                            "element index scan saw an unbalanced end tag".into(),
                        )
                    })?;
                    elements[index].range.end = end;
                }
                Event::Eof => break,
                _ => {}
            }
        }
        if !open.is_empty() {
            return Err(DocxTargetError::SourceCoverageMismatch(
                "element index scan ended with open elements".into(),
            ));
        }
        let mut by_node = HashMap::with_capacity(elements.len());
        let mut count = 0usize;
        for (index, node) in document.descendants().filter(Node::is_element).enumerate() {
            let indexed = elements.get(index).ok_or_else(|| {
                DocxTargetError::SourceCoverageMismatch(
                    "element index has fewer elements than the XML tree".into(),
                )
            })?;
            let local = indexed
                .qname
                .rsplit_once(':')
                .map_or(indexed.qname.as_str(), |(_, local)| local);
            if local != node.tag_name().name() {
                return Err(DocxTargetError::SourceCoverageMismatch(format!(
                    "element index misaligned at {}",
                    expanded_path(node)
                )));
            }
            by_node.insert(node.id(), index);
            count += 1;
        }
        if count != elements.len() {
            return Err(DocxTargetError::SourceCoverageMismatch(
                "element index has more elements than the XML tree".into(),
            ));
        }
        Ok(Self { by_node, elements })
    }

    pub(super) fn get(&self, node: Node<'_, '_>) -> Result<&IndexedElement, DocxTargetError> {
        self.by_node
            .get(&node.id())
            .and_then(|index| self.elements.get(*index))
            .ok_or_else(|| {
                DocxTargetError::SourceCoverageMismatch(format!(
                    "element {} is not indexed",
                    expanded_path(node)
                ))
            })
    }

    pub(super) fn range(&self, node: Node<'_, '_>) -> Result<Range<usize>, DocxTargetError> {
        Ok(self.get(node)?.range.clone())
    }

    /// In-scope bindings at `node`, folded from every ancestor-or-self
    /// declaration. `xml` is always bound.
    pub(super) fn scope_at(&self, node: Node<'_, '_>) -> Result<NamespaceScope, DocxTargetError> {
        let mut chain: Vec<Node<'_, '_>> = node.ancestors().filter(Node::is_element).collect();
        chain.reverse();
        let mut scope = NamespaceScope::new();
        scope.insert(Some("xml".into()), XML_NS.into());
        for element in chain {
            for (prefix, uri) in self.get(element)?.local_declarations() {
                scope.insert(prefix, uri);
            }
        }
        Ok(scope)
    }

    /// The URI bound to `prefix` at `node` and the element that declares it.
    fn declaration_for(
        &self,
        node: Node<'_, '_>,
        prefix: Option<&str>,
    ) -> Result<(String, Option<NodeId>), DocxTargetError> {
        if prefix == Some("xml") {
            return Ok((XML_NS.into(), None));
        }
        for element in node.ancestors().filter(Node::is_element) {
            let declarations = self.get(element)?.local_declarations();
            if let Some(uri) = declarations.get(&prefix.map(str::to_owned)) {
                return Ok((uri.clone(), Some(element.id())));
            }
        }
        Ok((String::new(), None))
    }
}

fn raw_attributes(
    element: &quick_xml::events::BytesStart<'_>,
) -> Result<Vec<RawAttribute>, DocxTargetError> {
    let mut attributes = Vec::new();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|error| {
            DocxTargetError::SourceCoverageMismatch(format!("attribute scan failed: {error}"))
        })?;
        let value = attribute.unescape_value().map_err(|error| {
            DocxTargetError::SourceCoverageMismatch(format!("attribute decode failed: {error}"))
        })?;
        attributes.push(RawAttribute {
            qname: String::from_utf8_lossy(attribute.key.as_ref()).into_owned(),
            value: value.into_owned(),
        });
    }
    Ok(attributes)
}

pub(super) fn parse_part<'a>(
    owner: &DocxPreservedDocument,
    text: &'a str,
) -> Result<Document<'a>, DocxTargetError> {
    Document::parse_with_options(
        text,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: owner.limits.max_xml_nodes,
            entity_resolver: None,
        },
    )
    .map_err(|error| DocxTargetError::SourceCoverageMismatch(error.to_string()))
}

// ---------------------------------------------------------------------------
// Node classification helpers
// ---------------------------------------------------------------------------

pub(super) fn expanded_path(node: Node<'_, '_>) -> String {
    let mut elements: Vec<Node<'_, '_>> = node.ancestors().filter(Node::is_element).collect();
    elements.reverse();
    let mut path = String::new();
    for element in elements {
        let name = expanded_name(element);
        // `prev_siblings()` starts at the node itself, so skip it.
        let ordinal = element
            .prev_siblings()
            .skip(1)
            .filter(Node::is_element)
            .filter(|candidate| expanded_name(*candidate) == name)
            .count();
        path.push('/');
        path.push_str(&name);
        path.push('[');
        path.push_str(&ordinal.to_string());
        path.push(']');
    }
    path
}

pub(super) fn expanded_name(node: Node<'_, '_>) -> String {
    match node.tag_name().namespace() {
        Some(namespace) => format!("{{{namespace}}}{}", node.tag_name().name()),
        None => node.tag_name().name().to_owned(),
    }
}

fn word_ns() -> &'static str {
    std::str::from_utf8(WORD_NS).expect("WordprocessingML namespace is ASCII")
}

pub(super) fn is_word(node: Node<'_, '_>, local: &str) -> bool {
    node.is_element()
        && node.tag_name().namespace() == Some(word_ns())
        && node.tag_name().name() == local
}

fn is_run(node: Node<'_, '_>) -> bool {
    is_word(node, "r")
}

fn is_empty_hyperlink(node: Node<'_, '_>) -> bool {
    is_word(node, "hyperlink") && !node.descendants().any(is_run)
}

pub(super) fn container_kind(node: Node<'_, '_>) -> Option<DocxTargetContainerKindV1> {
    if node.tag_name().namespace() != Some(word_ns()) {
        return None;
    }
    match node.tag_name().name() {
        "hyperlink" => Some(DocxTargetContainerKindV1::Hyperlink),
        "r" => Some(DocxTargetContainerKindV1::Run),
        "sdt" => Some(DocxTargetContainerKindV1::InlineSdt),
        "smartTag" => Some(DocxTargetContainerKindV1::SmartTag),
        "customXml" => Some(DocxTargetContainerKindV1::CustomXml),
        "dir" => Some(DocxTargetContainerKindV1::Direction),
        "bdo" => Some(DocxTargetContainerKindV1::BidiOverride),
        _ => None,
    }
}

pub(super) fn is_fixed_prefix_node(parent: Node<'_, '_>, child: Node<'_, '_>) -> bool {
    if child.tag_name().namespace() != Some(word_ns()) {
        return false;
    }
    let local = child.tag_name().name();
    (is_run(parent) && local == "rPr")
        || (is_word(parent, "p") && local == "pPr")
        || (is_word(parent, "sdt") && matches!(local, "sdtPr" | "sdtEndPr"))
        || (is_word(parent, "customXml") && local == "customXmlPr")
        || (is_word(parent, "smartTag") && local == "smartTagPr")
}

/// Closed anchor list: paired range markers plus the singleton `proofErr`.
pub(super) fn anchor_description(
    node: Node<'_, '_>,
) -> Option<(&'static str, DocxTargetAnchorRoleV1, bool)> {
    if node.tag_name().namespace() != Some(word_ns()) {
        return None;
    }
    let id = node.attribute((word_ns(), "id"));
    let has_id = id.is_some();
    let pair = |family: &str| format!("{family}:{}", id.unwrap_or(""));
    use DocxTargetAnchorRoleV1::{End, Singleton, Start};
    let (kind, role) = match node.tag_name().name() {
        "bookmarkStart" => ("bookmark", Start(pair("bookmark"))),
        "bookmarkEnd" => ("bookmark", End(pair("bookmark"))),
        "commentRangeStart" => ("comment", Start(pair("comment"))),
        "commentRangeEnd" => ("comment", End(pair("comment"))),
        "permStart" => ("permission", Start(pair("permission"))),
        "permEnd" => ("permission", End(pair("permission"))),
        "moveFromRangeStart" => ("move_from", Start(pair("move_from"))),
        "moveFromRangeEnd" => ("move_from", End(pair("move_from"))),
        "moveToRangeStart" => ("move_to", Start(pair("move_to"))),
        "moveToRangeEnd" => ("move_to", End(pair("move_to"))),
        "customXmlInsRangeStart" => ("custom_xml_ins", Start(pair("custom_xml_ins"))),
        "customXmlInsRangeEnd" => ("custom_xml_ins", End(pair("custom_xml_ins"))),
        "customXmlDelRangeStart" => ("custom_xml_del", Start(pair("custom_xml_del"))),
        "customXmlDelRangeEnd" => ("custom_xml_del", End(pair("custom_xml_del"))),
        "customXmlMoveFromRangeStart" => {
            ("custom_xml_move_from", Start(pair("custom_xml_move_from")))
        }
        "customXmlMoveFromRangeEnd" => ("custom_xml_move_from", End(pair("custom_xml_move_from"))),
        "customXmlMoveToRangeStart" => ("custom_xml_move_to", Start(pair("custom_xml_move_to"))),
        "customXmlMoveToRangeEnd" => ("custom_xml_move_to", End(pair("custom_xml_move_to"))),
        "proofErr" => return Some(("proof_error", Singleton, true)),
        _ => return None,
    };
    Some((kind, role, has_id))
}

pub(super) fn is_movable_point_kind(kind: DocxOpaqueKindV1) -> bool {
    matches!(
        kind,
        DocxOpaqueKindV1::Tab
            | DocxOpaqueKindV1::PositionalTab
            | DocxOpaqueKindV1::LineBreak
            | DocxOpaqueKindV1::PageBreak
            | DocxOpaqueKindV1::ColumnBreak
            | DocxOpaqueKindV1::CarriageReturn
            | DocxOpaqueKindV1::NoBreakHyphen
            | DocxOpaqueKindV1::SoftHyphen
            | DocxOpaqueKindV1::Symbol
            | DocxOpaqueKindV1::FootnoteReference
            | DocxOpaqueKindV1::FootnoteMarker
            | DocxOpaqueKindV1::EndnoteReference
            | DocxOpaqueKindV1::EndnoteMarker
            | DocxOpaqueKindV1::CommentReference
            | DocxOpaqueKindV1::FootnoteSeparator
            | DocxOpaqueKindV1::FootnoteContinuationSeparator
            | DocxOpaqueKindV1::RenderedPageBreak
    )
}

/// Field keywords whose instruction carries no language text. Any other
/// keyword (`QUOTE`, `TC`, `XE`, `HYPERLINK`, `ASK`, `FILLIN`, `MACROBUTTON`,
/// ...) or an empty/unknown instruction locks the unit.
const TEXT_FREE_FIELD_KEYWORDS: &[&str] = &[
    "PAGE",
    "NUMPAGES",
    "NUMWORDS",
    "NUMCHARS",
    "SECTION",
    "SECTIONPAGES",
    "DATE",
    "TIME",
    "CREATEDATE",
    "SAVEDATE",
    "PRINTDATE",
    "EDITTIME",
    "REVNUM",
    "SEQ",
    "REF",
    "PAGEREF",
    "NOTEREF",
    "TOC",
];

/// Closed rule: the first instruction token must be an allow-listed keyword
/// or a formula (`=`); anything else is treated as visible language text.
pub(super) fn field_instruction_is_text_free(instruction: &str) -> bool {
    let Some(keyword) = instruction.split_whitespace().next() else {
        return false;
    };
    keyword.starts_with('=')
        || TEXT_FREE_FIELD_KEYWORDS
            .iter()
            .any(|allowed| keyword.eq_ignore_ascii_case(allowed))
}

/// Closed visible-text classifier over the elements of an admitted opaque
/// subtree (optionally restricted to a byte range). Non-whitespace character
/// data is visible unless it is a field instruction whose keyword is on the
/// closed text-free list; `w:instr` attributes follow the same rule; text-
/// bearing metadata attributes are visible; unknown cases lock.
fn opaque_has_visible_text(
    root: Node<'_, '_>,
    range: Option<Range<usize>>,
    index: &ElementIndex,
) -> Result<bool, DocxTargetError> {
    // Instruction text accumulated per complex-field nesting depth.
    let mut instructions: Vec<Option<String>> = Vec::new();
    for element in root.descendants().filter(Node::is_element) {
        if let Some(range) = &range {
            let element_range = index.range(element)?;
            if !(range.contains(&element_range.start) && element_range.end <= range.end) {
                continue;
            }
        }
        let local = element.tag_name().name();
        if let Some(instruction) = element.attribute((word_ns(), "instr")) {
            if !field_instruction_is_text_free(instruction) {
                return Ok(true);
            }
        }
        if is_word(element, "fldChar") {
            match element.attribute((word_ns(), "fldCharType")) {
                Some("begin") => instructions.push(Some(String::new())),
                Some("separate") | Some("end") => {
                    if let Some(Some(accumulated)) = instructions.last_mut().map(Option::take) {
                        if !field_instruction_is_text_free(&accumulated) {
                            return Ok(true);
                        }
                    }
                    if element.attribute((word_ns(), "fldCharType")) == Some("end") {
                        instructions.pop();
                    }
                }
                _ => return Ok(true),
            }
            continue;
        }
        let is_instruction = matches!(local, "instrText" | "delInstrText");
        for child in element.children().filter(|child| child.is_text()) {
            let text = child.text().unwrap_or("");
            if is_instruction {
                match instructions.last_mut() {
                    Some(Some(accumulated)) => accumulated.push_str(text),
                    // Instruction text outside an open field is unknown.
                    _ => return Ok(true),
                }
            } else if !text.chars().all(char::is_whitespace) {
                return Ok(true);
            }
        }
        if element.attributes().any(|attribute| {
            matches!(attribute.name(), "descr" | "title" | "alt")
                && !attribute.value().trim().is_empty()
        }) {
            return Ok(true);
        }
    }
    // Unterminated instructions are unknown cases.
    Ok(instructions.iter().any(|entry| {
        entry
            .as_ref()
            .is_some_and(|accumulated| !field_instruction_is_text_free(accumulated))
    }))
}

/// A Run whose shell can be cloned as a point-code carrier: only revision
/// save IDs as attributes and no identity-bearing property children.
fn clone_safe_run(run: Node<'_, '_>, index: &ElementIndex) -> Result<bool, DocxTargetError> {
    let scope = index.scope_at(run)?;
    for attribute in &index.get(run)?.attributes {
        if attribute.qname == "xmlns" || attribute.qname.starts_with("xmlns:") {
            continue;
        }
        let Some((prefix, local)) = attribute.qname.split_once(':') else {
            return Ok(false);
        };
        if scope.get(&Some(prefix.to_owned())).map(String::as_str) != Some(word_ns())
            || !matches!(local, "rsidR" | "rsidRPr" | "rsidDel")
        {
            return Ok(false);
        }
    }
    let identity_in_properties = run
        .children()
        .filter(|child| is_fixed_prefix_node(run, *child))
        .flat_map(|child| child.descendants())
        .filter(Node::is_element)
        .any(|element| {
            element
                .attributes()
                .any(|attribute| attribute.name() == "id")
        });
    Ok(!identity_in_properties)
}

// ---------------------------------------------------------------------------
// Stable identities and framed hashes
// ---------------------------------------------------------------------------

pub(super) fn package_digest_bytes(package: &str) -> Result<Vec<u8>, DocxTargetError> {
    let digest = hex::decode(package)
        .map_err(|_| DocxTargetError::SourceCoverageMismatch("invalid package digest".into()))?;
    if digest.len() != 32 {
        return Err(DocxTargetError::SourceCoverageMismatch(
            "package digest is not 32 bytes".into(),
        ));
    }
    Ok(digest)
}

fn framed_id(
    domain: &[u8],
    package: &str,
    part: &str,
    path: &str,
    prefix: &str,
) -> Result<String, DocxTargetError> {
    let digest = package_digest_bytes(package)?;
    let mut transcript = Vec::new();
    append_lp(&mut transcript, domain);
    transcript.extend_from_slice(&1u64.to_be_bytes());
    append_lp(&mut transcript, &digest);
    append_lp(&mut transcript, part.as_bytes());
    append_lp(&mut transcript, path.as_bytes());
    Ok(format!("{prefix}{}", sha256(&transcript)))
}

pub(super) fn container_id(
    package: &str,
    part: &str,
    path: &str,
) -> Result<String, DocxTargetError> {
    framed_id(
        b"HOUSECAT-DOCX-CONTAINER-ID",
        package,
        part,
        path,
        "docx-container:v1:",
    )
}

pub(super) fn anchor_id(package: &str, part: &str, path: &str) -> Result<String, DocxTargetError> {
    framed_id(
        b"HOUSECAT-DOCX-ANCHOR-ID",
        package,
        part,
        path,
        "docx-anchor:v1:",
    )
}

pub(super) fn fixed_occurrence_id(
    package: &str,
    part: &str,
    paragraph: &str,
    parent: &str,
    location: &DocxTargetFixedLocationV1,
) -> Result<String, DocxTargetError> {
    let digest = package_digest_bytes(package)?;
    let mut transcript = Vec::new();
    append_lp(&mut transcript, b"HOUSECAT-DOCX-FIXED-OCCURRENCE-ID");
    transcript.extend_from_slice(&1u64.to_be_bytes());
    append_lp(&mut transcript, &digest);
    append_lp(&mut transcript, part.as_bytes());
    append_lp(&mut transcript, paragraph.as_bytes());
    append_lp(&mut transcript, parent.as_bytes());
    match location {
        DocxTargetFixedLocationV1::Node { node_path } => {
            transcript.push(1);
            append_lp(&mut transcript, node_path.as_bytes());
        }
        DocxTargetFixedLocationV1::Range {
            start_boundary_path,
            end_boundary_path,
        } => {
            transcript.push(2);
            append_lp(&mut transcript, start_boundary_path.as_bytes());
            append_lp(&mut transcript, end_boundary_path.as_bytes());
        }
    }
    Ok(format!("docx-fixed:v1:{}", sha256(&transcript)))
}

pub(super) fn append_boundary(transcript: &mut Vec<u8>, boundary: Option<&DocxTargetBoundaryIdV1>) {
    match boundary {
        None => transcript.push(0),
        Some(boundary) => {
            transcript.push(1);
            let (kind, id) = match boundary {
                DocxTargetBoundaryIdV1::Anchor(id) => (1, id),
                DocxTargetBoundaryIdV1::OpaqueCode(id) => (2, id),
                DocxTargetBoundaryIdV1::FixedOccurrence(id) => (3, id),
            };
            transcript.push(kind);
            append_lp(transcript, id.as_bytes());
        }
    }
}

pub(super) fn movement_zone_id(
    package: &str,
    part: &str,
    paragraph: &str,
    parent: &str,
    left: Option<&DocxTargetBoundaryIdV1>,
    right: Option<&DocxTargetBoundaryIdV1>,
) -> Result<String, DocxTargetError> {
    let digest = package_digest_bytes(package)?;
    let mut transcript = Vec::new();
    append_lp(&mut transcript, b"HOUSECAT-DOCX-MOVEMENT-ZONE");
    transcript.extend_from_slice(&1u64.to_be_bytes());
    append_lp(&mut transcript, &digest);
    append_lp(&mut transcript, part.as_bytes());
    append_lp(&mut transcript, paragraph.as_bytes());
    append_lp(&mut transcript, parent.as_bytes());
    append_boundary(&mut transcript, left);
    append_boundary(&mut transcript, right);
    Ok(format!("docx-zone:v1:{}", sha256(&transcript)))
}

pub(super) fn text_interval_id(
    package: &str,
    part: &str,
    run_path: &str,
    left: Option<&DocxTargetBoundaryIdV1>,
    right: Option<&DocxTargetBoundaryIdV1>,
) -> Result<String, DocxTargetError> {
    let digest = package_digest_bytes(package)?;
    let mut transcript = Vec::new();
    append_lp(&mut transcript, b"HOUSECAT-DOCX-TEXT-INTERVAL-ID");
    transcript.extend_from_slice(&1u64.to_be_bytes());
    append_lp(&mut transcript, &digest);
    append_lp(&mut transcript, part.as_bytes());
    append_lp(&mut transcript, run_path.as_bytes());
    append_boundary(&mut transcript, left);
    append_boundary(&mut transcript, right);
    Ok(format!("docx-text-interval:v1:{}", sha256(&transcript)))
}

/// `SHA-256(LP(domain) || U64(1) || LP(range_1) || ... || LP(range_n))`.
pub(super) fn framed_payload_hash(domain: &[u8], ranges: &[&[u8]]) -> String {
    let mut transcript = Vec::new();
    append_lp(&mut transcript, domain);
    transcript.extend_from_slice(&1u64.to_be_bytes());
    for range in ranges {
        append_lp(&mut transcript, range);
    }
    sha256(&transcript)
}

pub(super) fn append_digest(transcript: &mut Vec<u8>, value: &str) -> Result<(), DocxTargetError> {
    let raw = hex::decode(value).map_err(|_| {
        DocxTargetError::SourceCoverageMismatch("invalid SHA-256 in DOCX target catalog".into())
    })?;
    if raw.len() != 32 {
        return Err(DocxTargetError::SourceCoverageMismatch(
            "wrong-length SHA-256 in DOCX target catalog".into(),
        ));
    }
    append_lp(transcript, &raw);
    Ok(())
}

pub(super) fn append_optional(transcript: &mut Vec<u8>, value: Option<&str>) {
    match value {
        None => transcript.push(0),
        Some(value) => {
            transcript.push(1);
            append_lp(transcript, value.as_bytes());
        }
    }
}

// ---------------------------------------------------------------------------
// Boundaries, zones and text intervals (shared with the codec)
// ---------------------------------------------------------------------------

/// Identity seed shared by every stable ID of one unit.
#[derive(Debug, Clone, Copy)]
pub(super) struct IdSeed<'a> {
    pub(super) package: &'a str,
    pub(super) part: &'a str,
    pub(super) paragraph: &'a str,
}

/// Movement-zone boundary of a sibling. Anchors, fixed occurrences and
/// fixed-position opaque codes delimit zones; everything else may move.
pub(super) fn zone_boundary(
    node: &DocxTargetNodeV1,
    is_fixed_code: &dyn Fn(&str) -> bool,
) -> Option<DocxTargetBoundaryIdV1> {
    match node {
        DocxTargetNodeV1::FixedAnchor { anchor_id, .. } => {
            Some(DocxTargetBoundaryIdV1::Anchor(anchor_id.clone()))
        }
        DocxTargetNodeV1::FixedOccurrence { occurrence_id } => Some(
            DocxTargetBoundaryIdV1::FixedOccurrence(occurrence_id.clone()),
        ),
        DocxTargetNodeV1::OpaqueCode { code_id, .. } if is_fixed_code(code_id) => {
            Some(DocxTargetBoundaryIdV1::OpaqueCode(code_id.clone()))
        }
        _ => None,
    }
}

/// Text-interval boundary inside a Run: every non-text sibling counts.
pub(super) fn interval_boundary(node: &DocxTargetNodeV1) -> Option<DocxTargetBoundaryIdV1> {
    match node {
        DocxTargetNodeV1::OpaqueCode { code_id, .. } => {
            Some(DocxTargetBoundaryIdV1::OpaqueCode(code_id.clone()))
        }
        DocxTargetNodeV1::FixedAnchor { anchor_id, .. } => {
            Some(DocxTargetBoundaryIdV1::Anchor(anchor_id.clone()))
        }
        DocxTargetNodeV1::FixedOccurrence { occurrence_id } => Some(
            DocxTargetBoundaryIdV1::FixedOccurrence(occurrence_id.clone()),
        ),
        _ => None,
    }
}

fn nearest_boundaries(
    boundaries: &[Option<DocxTargetBoundaryIdV1>],
    index: usize,
) -> (
    Option<DocxTargetBoundaryIdV1>,
    Option<DocxTargetBoundaryIdV1>,
) {
    let left = boundaries[..index].iter().rev().find_map(Clone::clone);
    let right = boundaries[index + 1..].iter().find_map(Clone::clone);
    (left, right)
}

/// Where a list of siblings lives, for zone identity.
#[derive(Debug, Clone)]
pub(super) struct ZoneContext {
    pub(super) parent_path: String,
    pub(super) semantic_parent: DocxTargetMovementZoneParentV1,
    /// When the XML parent is a Hyperlink, its own zone: a boundary-free
    /// hyperlink is transparent, so its children share that zone.
    pub(super) hyperlink_zone: Option<String>,
}

/// Zone of sibling `index`, or `None` for a boundary node itself.
pub(super) fn sibling_zone(
    seed: IdSeed<'_>,
    context: &ZoneContext,
    boundaries: &[Option<DocxTargetBoundaryIdV1>],
    index: usize,
) -> Result<Option<ZoneAssignment>, DocxTargetError> {
    if boundaries[index].is_some() {
        return Ok(None);
    }
    let (left, right) = nearest_boundaries(boundaries, index);
    if let (Some(zone), None, None) = (&context.hyperlink_zone, &left, &right) {
        return Ok(Some(ZoneAssignment {
            zone_id: zone.clone(),
            inherited: true,
            left: None,
            right: None,
        }));
    }
    let zone_id = movement_zone_id(
        seed.package,
        seed.part,
        seed.paragraph,
        &context.parent_path,
        left.as_ref(),
        right.as_ref(),
    )?;
    Ok(Some(ZoneAssignment {
        zone_id,
        inherited: false,
        left,
        right,
    }))
}

#[derive(Debug, Clone)]
pub(super) struct ZoneAssignment {
    pub(super) zone_id: String,
    pub(super) inherited: bool,
    pub(super) left: Option<DocxTargetBoundaryIdV1>,
    pub(super) right: Option<DocxTargetBoundaryIdV1>,
}

/// Fill every Text node's destination Run and interval from its actual
/// neighbors. Used identically for the source arrangement and any target.
pub(super) fn annotate_text_intervals(
    seed: IdSeed<'_>,
    run_paths: &dyn Fn(&str) -> Option<String>,
    nodes: &mut [DocxTargetNodeV1],
) -> Result<(), DocxTargetError> {
    for node in nodes.iter_mut() {
        if let DocxTargetNodeV1::Container {
            container_id,
            kind,
            children,
        } = node
        {
            if *kind == DocxTargetContainerKindV1::Run {
                let run_path = run_paths(container_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(container_id.clone()))?;
                let boundaries: Vec<_> = children.iter().map(interval_boundary).collect();
                for (index, child) in children.iter_mut().enumerate() {
                    let (left, right) = nearest_boundaries(&boundaries, index);
                    if let DocxTargetNodeV1::Text {
                        destination_run_id,
                        destination_text_interval_id,
                        ..
                    } = child
                    {
                        *destination_run_id = container_id.clone();
                        *destination_text_interval_id = text_interval_id(
                            seed.package,
                            seed.part,
                            &run_path,
                            left.as_ref(),
                            right.as_ref(),
                        )?;
                    }
                }
                // Text never nests further, but codes inside a Run do not
                // contain Runs either; nothing to recurse into.
            } else {
                annotate_text_intervals(seed, run_paths, children)?;
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Namespace dependency inventory
// ---------------------------------------------------------------------------

struct DependencyCollector<'a> {
    index: &'a ElementIndex,
    /// Byte range copied verbatim: declarations inside it are internal.
    copied: Range<usize>,
    /// For a container wrapper, its own tag: declarations there are local,
    /// not internal.
    wrapper_self: Option<NodeId>,
    dependencies: Vec<DocxNamespaceDependencyV1>,
    locked: bool,
}

impl DependencyCollector<'_> {
    fn note(
        &mut self,
        node: Node<'_, '_>,
        prefix: Option<&str>,
        use_site: DocxNamespaceUseV1,
    ) -> Result<(), DocxTargetError> {
        if prefix == Some("xml") || prefix == Some("xmlns") {
            return Ok(());
        }
        let (uri, declarer) = self.index.declaration_for(node, prefix)?;
        if let Some(declarer) = declarer {
            if Some(declarer) != self.wrapper_self {
                let declared_at = self.index.elements[self.index.by_node[&declarer]]
                    .range
                    .start;
                if self.copied.contains(&declared_at) {
                    return Ok(());
                }
            }
        }
        self.dependencies.push(DocxNamespaceDependencyV1 {
            prefix: prefix.map_or(DocxNamespacePrefixV1::Default, |value| {
                DocxNamespacePrefixV1::Named(value.to_owned())
            }),
            namespace_uri: uri,
            use_site,
        });
        Ok(())
    }

    fn element(&mut self, node: Node<'_, '_>) -> Result<(), DocxTargetError> {
        let indexed = self.index.get(node)?.clone();
        self.note(node, indexed.prefix(), DocxNamespaceUseV1::ElementName)?;
        let scope = self.index.scope_at(node)?;
        for attribute in &indexed.attributes {
            if attribute.qname == "xmlns" || attribute.qname.starts_with("xmlns:") {
                continue;
            }
            let Some((prefix, local)) = attribute.qname.split_once(':') else {
                // Unprefixed attributes never inherit the default namespace.
                continue;
            };
            if prefix == "xml" {
                continue;
            }
            self.note(node, Some(prefix), DocxNamespaceUseV1::AttributeName)?;
            let attribute_ns = scope
                .get(&Some(prefix.to_owned()))
                .map(String::as_str)
                .unwrap_or("");
            if attribute_ns == MC_NS {
                if local == "Ignorable" {
                    for token in attribute.value.split_ascii_whitespace() {
                        self.note(node, Some(token), DocxNamespaceUseV1::McIgnorable)?;
                    }
                } else {
                    self.locked = true;
                }
            } else if attribute_ns == XSI_NS && local == "type" {
                let value_prefix = attribute.value.split_once(':').map(|(prefix, _)| prefix);
                self.note(
                    node,
                    value_prefix,
                    DocxNamespaceUseV1::QNameAttribute {
                        expanded_name: format!("{{{XSI_NS}}}type"),
                    },
                )?;
            }
        }
        Ok(())
    }

    fn finish(mut self) -> (Vec<DocxNamespaceDependencyV1>, bool) {
        self.dependencies.sort();
        self.dependencies.dedup();
        (self.dependencies, self.locked)
    }
}

/// Dependencies of a wrapper: its start tag, fixed-prefix subtrees and the
/// content wrapper tag. Rendered children are validated in their own
/// destination scope.
fn container_dependencies(
    node: Node<'_, '_>,
    content: Node<'_, '_>,
    index: &ElementIndex,
) -> Result<(Vec<DocxNamespaceDependencyV1>, bool), DocxTargetError> {
    let mut collector = DependencyCollector {
        index,
        copied: index.range(node)?,
        wrapper_self: Some(node.id()),
        dependencies: Vec::new(),
        locked: false,
    };
    collector.element(node)?;
    for child in node.children().filter(Node::is_element) {
        if is_fixed_prefix_node(node, child) {
            for element in child.descendants().filter(Node::is_element) {
                collector.element(element)?;
            }
        }
    }
    if content != node {
        collector.element(content)?;
    }
    Ok(collector.finish())
}

/// Dependencies of raw bytes copied verbatim: every element starting inside
/// the byte range, plus `extra` elements whose end tag lies in the range.
fn range_dependencies(
    root: Node<'_, '_>,
    copied: Range<usize>,
    extra: &[Node<'_, '_>],
    index: &ElementIndex,
) -> Result<(Vec<DocxNamespaceDependencyV1>, bool), DocxTargetError> {
    let mut collector = DependencyCollector {
        index,
        copied: copied.clone(),
        wrapper_self: None,
        dependencies: Vec::new(),
        locked: false,
    };
    for element in root.descendants().filter(Node::is_element) {
        if copied.contains(&index.range(element)?.start) {
            collector.element(element)?;
        }
    }
    for element in extra {
        let indexed = index.get(*element)?.clone();
        collector.note(*element, indexed.prefix(), DocxNamespaceUseV1::ElementName)?;
    }
    Ok(collector.finish())
}

// ---------------------------------------------------------------------------
// Skeleton builder
// ---------------------------------------------------------------------------

pub(super) fn build_skeleton_set(
    owner: &DocxPreservedDocument,
) -> Result<VerifiedDocxTargetSkeletonSetV1, DocxTargetError> {
    let mut units = Vec::with_capacity(owner.paragraph_manifests_v1.len());
    let mut parsed_parts: HashMap<&str, (Document<'_>, ElementIndex, HashSet<String>)> =
        HashMap::new();
    for manifest in &owner.paragraph_manifests_v1 {
        let bytes = owner
            .member_payloads
            .get(&manifest.part_uri)
            .ok_or_else(|| {
                DocxTargetError::SourceCoverageMismatch(format!(
                    "missing immutable DOCX part {}",
                    manifest.part_uri
                ))
            })?;
        let text = std::str::from_utf8(bytes)
            .map_err(|error| DocxTargetError::SourceCoverageMismatch(error.to_string()))?;
        if !parsed_parts.contains_key(manifest.part_uri.as_str()) {
            let document = parse_part(owner, text)?;
            let index = ElementIndex::build(&document, text)?;
            let rels = relationship_ids(owner, &manifest.part_uri)?;
            parsed_parts.insert(manifest.part_uri.as_str(), (document, index, rels));
        }
        let (document, index, rels) = &parsed_parts[manifest.part_uri.as_str()];
        units.push(build_skeleton(
            owner, manifest, bytes, document, index, rels,
        )?);
    }
    units.sort_by(|left, right| text_part_order(&left.part_uri, &right.part_uri));
    Ok(VerifiedDocxTargetSkeletonSetV1 {
        package_sha256: owner.package_sha256.clone(),
        units,
    })
}

fn relationship_ids(
    owner: &DocxPreservedDocument,
    part_uri: &str,
) -> Result<HashSet<String>, DocxTargetError> {
    let (directory, file) = part_uri.rsplit_once('/').unwrap_or(("", part_uri));
    let rels_uri = if directory.is_empty() {
        format!("_rels/{file}.rels")
    } else {
        format!("{directory}/_rels/{file}.rels")
    };
    let mut ids = HashSet::new();
    if let Some(bytes) = owner.member_payloads.get(&rels_uri) {
        let text = std::str::from_utf8(bytes)
            .map_err(|error| DocxTargetError::SourceCoverageMismatch(error.to_string()))?;
        let document = parse_part(owner, text)?;
        for node in document.descendants().filter(|node| {
            node.is_element()
                && node.tag_name().namespace() == Some(OPC_REL_NS)
                && node.tag_name().name() == "Relationship"
        }) {
            if let Some(id) = node.attribute("Id") {
                ids.insert(id.to_owned());
            }
        }
    }
    Ok(ids)
}

struct FieldRange<'d, 'input> {
    begin: Node<'d, 'input>,
    end: Node<'d, 'input>,
    code_id: String,
    kind: DocxOpaqueKindV1,
    payload_sha256: String,
}

struct SkeletonBuilder<'a, 'd, 'input> {
    seed: IdSeed<'a>,
    bytes: &'a [u8],
    index: &'a ElementIndex,
    paragraph: Node<'d, 'input>,
    spans_by_path: HashMap<&'a str, &'a DocxTextSpan>,
    opaque_by_path: HashMap<&'a str, (&'a str, DocxOpaqueKindV1, &'a str)>,
    field_begins: HashMap<NodeId, (&'a str, DocxOpaqueKindV1, &'a str)>,
    rels: &'a HashSet<String>,
    containers: Vec<DocxTargetContainerV1>,
    text_templates: Vec<DocxTargetTextTemplateV1>,
    text_intervals: Vec<DocxTargetTextIntervalV1>,
    opaque_codes: Vec<DocxTargetOpaqueV1>,
    anchors: Vec<DocxTargetAnchorV1>,
    fixed: Vec<DocxTargetFixedOccurrenceV1>,
    zones: Vec<DocxTargetMovementZoneV1>,
    zone_ids: HashSet<String>,
    container_templates: HashMap<String, ContainerTemplate>,
    run_shells: HashMap<String, RunShell>,
    opaque_payloads: HashMap<String, RawPayload>,
    anchor_payloads: HashMap<String, RawPayload>,
    fixed_payloads: HashMap<String, RawPayload>,
    locked_visible: Vec<(String, DocxOpaqueKindV1)>,
    fixed_lock: Option<&'static str>,
    hyperlink_depth: usize,
    run_depth: usize,
}

fn build_skeleton(
    owner: &DocxPreservedDocument,
    manifest: &DocxParagraphManifestV1,
    bytes: &[u8],
    document: &Document<'_>,
    index: &ElementIndex,
    rels: &HashSet<String>,
) -> Result<VerifiedDocxTargetSkeletonV1, DocxTargetError> {
    let paragraph = document
        .descendants()
        .filter(Node::is_element)
        .find(|node| expanded_path(*node) == manifest.paragraph_path)
        .ok_or_else(|| {
            DocxTargetError::SourceCoverageMismatch(format!(
                "paragraph {} was not found in {}",
                manifest.paragraph_path, manifest.part_uri
            ))
        })?;
    let source_graph_sha256 = owner
        .source_graph_sha256_v1(manifest)
        .map_err(|error| DocxTargetError::SourceCoverageMismatch(error.to_string()))?;
    let seed = IdSeed {
        package: owner.package_sha256(),
        part: &manifest.part_uri,
        paragraph: &manifest.paragraph_path,
    };
    let opaque_by_path: HashMap<&str, (&str, DocxOpaqueKindV1, &str)> = manifest
        .items
        .iter()
        .filter_map(|item| match item {
            DocxParagraphItemV1::OpaqueCode {
                code_id,
                node_path,
                kind,
                payload_sha256,
            } => Some((
                node_path.as_str(),
                (code_id.as_str(), *kind, payload_sha256.as_str()),
            )),
            _ => None,
        })
        .collect();
    let mut field_begins = HashMap::new();
    for node in paragraph.descendants().filter(Node::is_element) {
        if is_word(node, "fldChar") {
            if let Some(entry) = opaque_by_path.get(expanded_path(node).as_str()) {
                field_begins.insert(node.id(), *entry);
            }
        }
    }
    let mut builder = SkeletonBuilder {
        seed,
        bytes,
        index,
        paragraph,
        spans_by_path: owner
            .spans
            .iter()
            .filter(|span| {
                span.part_uri == manifest.part_uri && span.paragraph_path == manifest.paragraph_path
            })
            .map(|span| (span.node_path.as_str(), span))
            .collect(),
        opaque_by_path,
        field_begins,
        rels,
        containers: Vec::new(),
        text_templates: Vec::new(),
        text_intervals: Vec::new(),
        opaque_codes: Vec::new(),
        anchors: Vec::new(),
        fixed: Vec::new(),
        zones: Vec::new(),
        zone_ids: HashSet::new(),
        container_templates: HashMap::new(),
        run_shells: HashMap::new(),
        opaque_payloads: HashMap::new(),
        anchor_payloads: HashMap::new(),
        fixed_payloads: HashMap::new(),
        locked_visible: Vec::new(),
        fixed_lock: None,
        hyperlink_depth: 0,
        run_depth: 0,
    };
    let context = ZoneContext {
        parent_path: manifest.paragraph_path.clone(),
        semantic_parent: DocxTargetMovementZoneParentV1::Paragraph,
        hyperlink_zone: None,
    };
    let mut roots = builder.build_children(paragraph, None, None, &context)?;
    let run_paths: HashMap<String, String> = builder
        .containers
        .iter()
        .map(|item| (item.container_id.clone(), item.node_path.clone()))
        .collect();
    annotate_text_intervals(seed, &|id| run_paths.get(id).cloned(), &mut roots)?;
    builder.finalize_zones();
    builder.catalog_text_intervals(&roots)?;

    // Every manifest text slot must be represented unless the unit is locked.
    let manifest_spans: HashSet<&str> = builder
        .spans_by_path
        .values()
        .map(|span| span.span_id.as_str())
        .collect();
    let template_spans: HashSet<&str> = builder
        .text_templates
        .iter()
        .map(|item| item.span_id.as_str())
        .collect();
    if manifest_spans != template_spans && builder.fixed_lock.is_none() {
        builder.fixed_lock = Some(diagnostic::SOURCE_SLOT_NOT_REPRESENTED);
    }
    // A Run whose `w:t` shell is not writable can never spell its own text
    // again, so no present state could retain it: lock the unit instead of
    // letting present-empty or an edit delete source text.
    if builder.run_shells.values().any(|shell| !shell.writable) {
        builder.lock(diagnostic::UNWRITABLE_TEXT_SHELL);
    }

    // The comparison oracle merges adjacent text templates that no code,
    // anchor or fixed occurrence separates; the source tree keeps them all.
    let mut source_nodes = roots.clone();
    merge_adjacent_source_text(&mut source_nodes);
    let source_canonical = super::codec::encode_nodes_from_catalogs(
        &source_nodes,
        &builder.containers,
        &builder.opaque_codes,
        &builder.anchors,
        &builder.fixed,
    )?;
    let source_tree = source_tree_from_nodes(&roots, &builder.text_templates)?;
    fill_fixed_neighbors(&source_tree, &mut builder.fixed);
    let capability = if let Some(canonical_code) = anchor_catalog_error(&builder.anchors) {
        DocxTargetCapabilityV1::InvalidAnchorTopology { canonical_code }
    } else if let Some(code) = builder.fixed_lock {
        DocxTargetCapabilityV1::InvalidFixedOccurrenceTopology {
            canonical_code: code.into(),
        }
    } else if !builder.locked_visible.is_empty() {
        DocxTargetCapabilityV1::LockedVisibleOpaque {
            codes: builder.locked_visible.clone(),
        }
    } else {
        DocxTargetCapabilityV1::Editable
    };
    let (paragraph_open, paragraph_close) = wrapper_bytes(bytes, index, paragraph)?;
    let paragraph_fixed_prefix = fixed_prefix_bytes(bytes, index, paragraph)?;
    let mut skeleton = VerifiedDocxTargetSkeletonV1 {
        part_uri: manifest.part_uri.clone(),
        paragraph_path: manifest.paragraph_path.clone(),
        source_graph_sha256,
        target_skeleton_sha256: String::new(),
        containers: builder.containers,
        text_templates: builder.text_templates,
        text_intervals: builder.text_intervals,
        opaque_codes: builder.opaque_codes,
        fixed_anchors: builder.anchors,
        fixed_occurrences: builder.fixed,
        movement_zones: builder.zones,
        source_tree,
        capability,
        source_nodes,
        source_canonical,
        source_relationship_ids: paragraph
            .descendants()
            .filter(|node| is_word(*node, "hyperlink"))
            .filter_map(|node| node.attribute((REL_NS, "id")).map(str::to_owned))
            .collect(),
        paragraph_range: index.range(paragraph)?,
        paragraph_open,
        paragraph_close,
        paragraph_fixed_prefix,
        paragraph_scope: index.scope_at(paragraph)?,
        container_templates: builder.container_templates,
        run_shells: builder.run_shells,
        opaque_payloads: builder.opaque_payloads,
        anchor_payloads: builder.anchor_payloads,
        fixed_payloads: builder.fixed_payloads,
        package_sha256: owner.package_sha256.clone(),
    };
    skeleton.target_skeleton_sha256 = target_skeleton_digest(&skeleton)?;
    Ok(skeleton)
}

enum Slot<'d, 'input> {
    Single(Node<'d, 'input>),
    Field {
        first: Node<'d, 'input>,
        last: Node<'d, 'input>,
        field: FieldRange<'d, 'input>,
        crosses: bool,
    },
}

impl<'a, 'd, 'input> SkeletonBuilder<'a, 'd, 'input> {
    fn lock(&mut self, code: &'static str) {
        self.fixed_lock.get_or_insert(code);
    }

    fn record_zone(&mut self, assignment: &ZoneAssignment, context: &ZoneContext) {
        if assignment.inherited || !self.zone_ids.insert(assignment.zone_id.clone()) {
            return;
        }
        self.zones.push(DocxTargetMovementZoneV1 {
            movement_zone_id: assignment.zone_id.clone(),
            source_parent: context.semantic_parent.clone(),
            left_boundary: assignment.left.clone(),
            right_boundary: assignment.right.clone(),
        });
    }

    /// The complex field whose begin marker lies inside `child`, when the
    /// field is owned at this sibling level (the child is a Run or the
    /// marker itself, never a container that could own it deeper).
    fn field_starting_in(
        &self,
        child: Node<'d, 'input>,
    ) -> Result<Option<FieldRange<'d, 'input>>, DocxTargetError> {
        if !(is_run(child) || is_word(child, "fldChar")) {
            return Ok(None);
        }
        let Some(begin) = child
            .descendants()
            .filter(Node::is_element)
            .find(|node| self.field_begins.contains_key(&node.id()))
        else {
            return Ok(None);
        };
        let (code_id, kind, payload_sha256) = self.field_begins[&begin.id()];
        let mut depth = 0i64;
        let mut end = None;
        let mut reached = false;
        for node in self.paragraph.descendants().filter(Node::is_element) {
            if node == begin {
                reached = true;
            }
            if !reached || !is_word(node, "fldChar") {
                continue;
            }
            match node.attribute((word_ns(), "fldCharType")) {
                Some("begin") => depth += 1,
                Some("end") => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(node);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end.ok_or_else(|| {
            DocxTargetError::SourceCoverageMismatch("complex field has no end marker".into())
        })?;
        let payload = &self.bytes[self.index.range(begin)?.start..self.index.range(end)?.end];
        if sha256(payload) != payload_sha256 {
            return Err(DocxTargetError::SourceCoverageMismatch(
                "complex field payload does not match the source manifest".into(),
            ));
        }
        Ok(Some(FieldRange {
            begin,
            end,
            code_id: code_id.to_owned(),
            kind,
            payload_sha256: payload_sha256.to_owned(),
        }))
    }

    fn build_children(
        &mut self,
        parent: Node<'d, 'input>,
        parent_id: Option<&str>,
        parent_kind: Option<DocxTargetContainerKindV1>,
        context: &ZoneContext,
    ) -> Result<Vec<DocxTargetNodeV1>, DocxTargetError> {
        let children: Vec<Node<'d, 'input>> = parent
            .children()
            .filter(Node::is_element)
            .filter(|child| !is_fixed_prefix_node(parent, *child))
            .collect();
        // Pass 1: group complex-field sibling ranges.
        let mut slots: Vec<Slot<'d, 'input>> = Vec::new();
        let mut cursor = 0usize;
        while cursor < children.len() {
            let child = children[cursor];
            if let Some(field) = self.field_starting_in(child)? {
                let last = children[cursor..]
                    .iter()
                    .position(|candidate| {
                        field.end.ancestors().any(|ancestor| ancestor == *candidate)
                    })
                    .map(|offset| cursor + offset);
                let (last_index, crosses) = match last {
                    Some(index) => (index, false),
                    None => (children.len() - 1, true),
                };
                slots.push(Slot::Field {
                    first: child,
                    last: children[last_index],
                    field,
                    crosses,
                });
                cursor = last_index + 1;
            } else {
                slots.push(Slot::Single(child));
                cursor += 1;
            }
        }
        // Pass 2: build nodes in order, then assign zones from the built
        // boundary structure (boundary status depends on classification).
        let mut nodes: Vec<DocxTargetNodeV1> = Vec::new();
        let mut pending: Vec<(usize, DeferredZone)> = Vec::new();
        for slot in slots {
            match slot {
                Slot::Single(child) => {
                    if let Some((node, deferred)) =
                        self.build_element(child, parent_id, parent_kind, context)?
                    {
                        if let Some(deferred) = deferred {
                            pending.push((nodes.len(), deferred));
                        }
                        nodes.push(node);
                    }
                }
                Slot::Field {
                    first,
                    last,
                    field,
                    crosses,
                } => {
                    nodes.extend(
                        self.build_field_range(parent, parent_id, first, last, field, crosses)?,
                    );
                }
            }
        }
        let is_fixed_code = |code_id: &str| {
            self.opaque_codes.iter().any(|item| {
                item.code_id == code_id
                    && item.placement == DocxTargetOpaquePlacementV1::FixedSourcePosition
            })
        };
        let boundaries: Vec<_> = nodes
            .iter()
            .map(|node| zone_boundary(node, &is_fixed_code))
            .collect();
        for (position, deferred) in pending {
            let Some(assignment) = sibling_zone(self.seed, context, &boundaries, position)? else {
                continue;
            };
            self.record_zone(&assignment, context);
            deferred.apply(self, &assignment.zone_id);
        }
        Ok(nodes)
    }

    fn build_field_range(
        &mut self,
        parent: Node<'d, 'input>,
        parent_id: Option<&str>,
        first: Node<'d, 'input>,
        last: Node<'d, 'input>,
        field: FieldRange<'d, 'input>,
        crosses: bool,
    ) -> Result<Vec<DocxTargetNodeV1>, DocxTargetError> {
        if crosses {
            self.lock(diagnostic::COMPLEX_FIELD_CROSSES_CONTAINER);
        }
        let first_range = self.index.range(first)?;
        let last_range = self.index.range(last)?;
        let begin_range = self.index.range(field.begin)?;
        let end_range = self.index.range(field.end)?;
        let lead_end = begin_range.start.max(first_range.start);
        let trail_start = if crosses {
            last_range.end
        } else {
            end_range.end.min(last_range.end)
        };
        // Any rendered content sharing the boundary Runs is not exposed.
        let shares = |run: Node<'d, 'input>, marker: Node<'d, 'input>, before: bool| {
            if run == marker {
                return false;
            }
            let marker_start = self.index.range(marker).map(|r| r.start).unwrap_or(0);
            run.children()
                .filter(Node::is_element)
                .filter(|child| !is_fixed_prefix_node(run, *child))
                .any(|child| {
                    let start = self.index.range(child).map(|r| r.start).unwrap_or(0);
                    if before {
                        start < marker_start
                    } else {
                        start > marker_start
                    }
                })
        };
        if shares(first, field.begin, true) || (!crosses && shares(last, field.end, false)) {
            self.lock(diagnostic::COMPLEX_FIELD_SHARES_RUN);
        }
        let parent_path = expanded_path(parent);
        let parent_scope = self.index.scope_at(parent)?;
        let mut out = Vec::new();

        // Lead: from the first sibling's start to the begin marker.
        let lead_bytes = self.bytes[first_range.start..lead_end].to_vec();
        let (lead_deps, lead_locked) =
            range_dependencies(first, first_range.start..lead_end, &[], self.index)?;
        let lead_location = DocxTargetFixedLocationV1::Range {
            start_boundary_path: expanded_path(first),
            end_boundary_path: expanded_path(field.begin),
        };
        out.push(self.push_fixed(
            parent_id,
            &parent_path,
            lead_location,
            lead_bytes,
            lead_deps,
            lead_locked,
            &parent_scope,
        )?);

        // The field code itself, exactly as the source manifest hashed it.
        let code_bytes = self.bytes[begin_range.start..end_range.end].to_vec();
        let (code_deps, code_locked) = range_dependencies(
            self.paragraph,
            begin_range.start..end_range.end,
            &[],
            self.index,
        )?;
        self.opaque_codes.push(DocxTargetOpaqueV1 {
            code_id: field.code_id.clone(),
            kind: field.kind,
            payload_sha256: field.payload_sha256.clone(),
            placement: DocxTargetOpaquePlacementV1::FixedSourcePosition,
            source_parent_id: parent_id.map(str::to_owned),
            movement_zone_id: None,
            carrier_run_id: None,
            carrier_shell_payload_sha256: None,
        });
        self.opaque_payloads.insert(
            field.code_id.clone(),
            RawPayload {
                bytes: code_bytes,
                dependencies: code_deps,
                scope_locked: code_locked,
                source_scope: parent_scope.clone(),
            },
        );
        if opaque_has_visible_text(
            self.paragraph,
            Some(begin_range.start..end_range.end),
            self.index,
        )? {
            self.locked_visible
                .push((field.code_id.clone(), field.kind));
        }
        out.push(DocxTargetNodeV1::OpaqueCode {
            code_id: field.code_id.clone(),
            kind: field.kind,
        });

        // Trail: from the end marker to the last sibling's end.
        let trail_bytes = self.bytes[trail_start..last_range.end].to_vec();
        let (trail_deps, trail_locked) =
            range_dependencies(last, trail_start..last_range.end, &[last], self.index)?;
        let trail_location = DocxTargetFixedLocationV1::Range {
            start_boundary_path: expanded_path(field.end),
            end_boundary_path: expanded_path(last),
        };
        out.push(self.push_fixed(
            parent_id,
            &parent_path,
            trail_location,
            trail_bytes,
            trail_deps,
            trail_locked,
            &parent_scope,
        )?);
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    fn push_fixed(
        &mut self,
        parent_id: Option<&str>,
        parent_path: &str,
        location: DocxTargetFixedLocationV1,
        bytes: Vec<u8>,
        dependencies: Vec<DocxNamespaceDependencyV1>,
        scope_locked: bool,
        source_scope: &NamespaceScope,
    ) -> Result<DocxTargetNodeV1, DocxTargetError> {
        let id = fixed_occurrence_id(
            self.seed.package,
            self.seed.part,
            self.seed.paragraph,
            parent_path,
            &location,
        )?;
        if self.fixed.iter().any(|item| item.occurrence_id == id) {
            return Err(DocxTargetError::SourceCoverageMismatch(
                "duplicate fixed occurrence identity".into(),
            ));
        }
        self.fixed.push(DocxTargetFixedOccurrenceV1 {
            occurrence_id: id.clone(),
            source_parent_id: parent_id.map(str::to_owned),
            location,
            payload_sha256: sha256(&bytes),
            source_left_neighbor_id: None,
            source_right_neighbor_id: None,
        });
        self.fixed_payloads.insert(
            id.clone(),
            RawPayload {
                bytes,
                dependencies,
                scope_locked,
                source_scope: source_scope.clone(),
            },
        );
        Ok(DocxTargetNodeV1::FixedOccurrence { occurrence_id: id })
    }

    fn build_element(
        &mut self,
        node: Node<'d, 'input>,
        parent_id: Option<&str>,
        parent_kind: Option<DocxTargetContainerKindV1>,
        context: &ZoneContext,
    ) -> Result<Option<(DocxTargetNodeV1, Option<DeferredZone>)>, DocxTargetError> {
        let path = expanded_path(node);
        let parent = node.parent().unwrap_or(node);
        let parent_path = expanded_path(parent);
        let parent_scope = self.index.scope_at(parent)?;
        let raw_range = self.index.range(node)?;

        // Text slot exposed by the source graph.
        if let Some(span) = self.spans_by_path.get(path.as_str()).copied() {
            if parent_kind != Some(DocxTargetContainerKindV1::Run) {
                self.lock(diagnostic::TEXT_OUTSIDE_RUN);
                return self.build_generic_fixed(node, parent_id, &parent_path, &parent_scope);
            }
            let run_id = parent_id.expect("Run parent has an identity").to_owned();
            let indexed = self.index.get(node)?.clone();
            let start_tag = self.bytes[span.start_tag_range.clone()].to_vec();
            let shell_hash =
                framed_payload_hash(domain::TEXT_SHELL, &[&start_tag, span.end_tag.as_bytes()]);
            let only_space = indexed
                .attributes
                .iter()
                .all(|attribute| attribute.qname == "xml:space");
            self.text_templates.push(DocxTargetTextTemplateV1 {
                span_id: span.span_id.clone(),
                source_run_id: run_id.clone(),
                shell_payload_sha256: shell_hash,
                source: span.source.clone(),
            });
            // The writer re-spells the shell from its raw qualified name, so
            // the shell's prefix is a dependency of the Run that renders it.
            let (shell_uri, _) = self.index.declaration_for(node, indexed.prefix())?;
            if let Some(run) = self
                .containers
                .iter_mut()
                .find(|item| item.container_id == run_id)
            {
                run.namespace_dependencies.push(DocxNamespaceDependencyV1 {
                    prefix: indexed
                        .prefix()
                        .map_or(DocxNamespacePrefixV1::Default, |value| {
                            DocxNamespacePrefixV1::Named(value.to_owned())
                        }),
                    namespace_uri: shell_uri,
                    use_site: DocxNamespaceUseV1::ElementName,
                });
                run.namespace_dependencies.sort();
                run.namespace_dependencies.dedup();
            }
            match self.run_shells.get_mut(&run_id) {
                None => {
                    self.run_shells.insert(
                        run_id.clone(),
                        RunShell {
                            qname: indexed.qname.clone(),
                            writable: only_space,
                        },
                    );
                }
                Some(shell) => {
                    if !only_space || shell.qname != indexed.qname {
                        shell.writable = false;
                    }
                }
            }
            return Ok(Some((
                DocxTargetNodeV1::Text {
                    destination_run_id: run_id,
                    destination_text_interval_id: String::new(),
                    text: span.source.clone(),
                },
                None,
            )));
        }

        // Single-element opaque code.
        if let Some((code_id, kind, expected)) = self.opaque_by_path.get(path.as_str()).copied() {
            let raw = self.bytes[raw_range.clone()].to_vec();
            if sha256(&raw) != expected {
                return Err(DocxTargetError::SourceCoverageMismatch(format!(
                    "opaque payload {code_id} does not match the source manifest"
                )));
            }
            let visible = opaque_has_visible_text(node, None, self.index)?;
            if visible {
                self.locked_visible.push((code_id.to_owned(), kind));
            }
            let (dependencies, scope_locked) =
                range_dependencies(node, raw_range.clone(), &[], self.index)?;
            let in_run = parent_kind == Some(DocxTargetContainerKindV1::Run);
            let run_id = if in_run {
                parent_id.map(str::to_owned)
            } else {
                None
            };
            let carrier_ok = in_run
                && is_movable_point_kind(kind)
                && !visible
                && !scope_locked
                && clone_safe_run(parent, self.index)?
                && run_id
                    .as_deref()
                    .and_then(|id| self.container_templates.get(id))
                    .is_some_and(|template| !template.scope_locked);
            let placement = if carrier_ok {
                DocxTargetOpaquePlacementV1::MovablePointCode
            } else if in_run {
                DocxTargetOpaquePlacementV1::RunContent
            } else {
                DocxTargetOpaquePlacementV1::ParagraphContent
            };
            let carrier_digest = if carrier_ok {
                run_id.as_deref().and_then(|id| {
                    self.container_templates.get(id).map(|template| {
                        framed_payload_hash(
                            domain::CARRIER_SHELL,
                            &[&template.open, &template.fixed_prefix, &template.close],
                        )
                    })
                })
            } else {
                None
            };
            self.opaque_codes.push(DocxTargetOpaqueV1 {
                code_id: code_id.to_owned(),
                kind,
                payload_sha256: expected.to_owned(),
                placement,
                source_parent_id: parent_id.map(str::to_owned),
                movement_zone_id: None,
                carrier_run_id: if carrier_ok { run_id } else { None },
                carrier_shell_payload_sha256: carrier_digest,
            });
            self.opaque_payloads.insert(
                code_id.to_owned(),
                RawPayload {
                    bytes: raw,
                    dependencies,
                    scope_locked,
                    source_scope: parent_scope,
                },
            );
            let deferred = DeferredZone::Opaque(code_id.to_owned(), placement);
            return Ok(Some((
                DocxTargetNodeV1::OpaqueCode {
                    code_id: code_id.to_owned(),
                    kind,
                },
                Some(deferred),
            )));
        }

        // Fixed anchor.
        if let Some((kind, role, has_id)) = anchor_description(node) {
            if !has_id {
                self.lock(diagnostic::MISSING_ANCHOR_ID);
            }
            let id = anchor_id(self.seed.package, self.seed.part, &path)?;
            let raw = self.bytes[raw_range.clone()].to_vec();
            let (dependencies, scope_locked) =
                range_dependencies(node, raw_range, &[], self.index)?;
            self.anchors.push(DocxTargetAnchorV1 {
                anchor_id: id.clone(),
                node_path: path,
                kind: kind.into(),
                role: role.clone(),
                source_parent_id: parent_id.map(str::to_owned),
                payload_sha256: sha256(&raw),
            });
            self.anchor_payloads.insert(
                id.clone(),
                RawPayload {
                    bytes: raw,
                    dependencies,
                    scope_locked,
                    source_scope: parent_scope,
                },
            );
            return Ok(Some((
                DocxTargetNodeV1::FixedAnchor {
                    anchor_id: id,
                    role,
                },
                None,
            )));
        }

        // Empty hyperlink: a stable fixed occurrence, not a container.
        if is_empty_hyperlink(node) {
            return self.build_generic_fixed(node, parent_id, &parent_path, &parent_scope);
        }

        // Typed container.
        if let Some(kind) = container_kind(node) {
            return self
                .build_container(node, kind, parent_id, context)
                .map(Some);
        }

        // A `w:t` the source graph did not expose (never expected here).
        if is_word(node, "t") {
            self.lock(diagnostic::UNCLASSIFIED_TEXT);
        }
        self.build_generic_fixed(node, parent_id, &parent_path, &parent_scope)
    }

    fn build_generic_fixed(
        &mut self,
        node: Node<'d, 'input>,
        parent_id: Option<&str>,
        parent_path: &str,
        parent_scope: &NamespaceScope,
    ) -> Result<Option<(DocxTargetNodeV1, Option<DeferredZone>)>, DocxTargetError> {
        let range = self.index.range(node)?;
        let raw = self.bytes[range.clone()].to_vec();
        let (dependencies, scope_locked) = range_dependencies(node, range, &[], self.index)?;
        let node = self.push_fixed(
            parent_id,
            parent_path,
            DocxTargetFixedLocationV1::Node {
                node_path: expanded_path(node),
            },
            raw,
            dependencies,
            scope_locked,
            parent_scope,
        )?;
        Ok(Some((node, None)))
    }

    fn build_container(
        &mut self,
        node: Node<'d, 'input>,
        kind: DocxTargetContainerKindV1,
        parent_id: Option<&str>,
        context: &ZoneContext,
    ) -> Result<(DocxTargetNodeV1, Option<DeferredZone>), DocxTargetError> {
        let path = expanded_path(node);
        let id = container_id(self.seed.package, self.seed.part, &path)?;
        let parent = node.parent().unwrap_or(node);
        let content = if kind == DocxTargetContainerKindV1::InlineSdt {
            node.children()
                .find(|child| child.is_element() && is_word(*child, "sdtContent"))
                .ok_or_else(|| {
                    DocxTargetError::SourceCoverageMismatch("inline SDT has no sdtContent".into())
                })?
        } else {
            node
        };
        let (open, close) = wrapper_bytes(self.bytes, self.index, node)?;
        let fixed_prefix = fixed_prefix_bytes(self.bytes, self.index, node)?;
        let (content_open, content_close) = if content != node {
            wrapper_bytes(self.bytes, self.index, content)?
        } else {
            (Vec::new(), Vec::new())
        };
        let movement = if matches!(
            kind,
            DocxTargetContainerKindV1::Run | DocxTargetContainerKindV1::Hyperlink
        ) {
            DocxTargetContainerMovementV1::Reorderable
        } else {
            DocxTargetContainerMovementV1::FixedSemanticBoundary
        };
        let relationship_id = if kind == DocxTargetContainerKindV1::Hyperlink {
            let id = node.attribute((REL_NS, "id")).map(str::to_owned);
            match &id {
                Some(value) if !self.rels.contains(value) => {
                    self.lock(diagnostic::UNMATCHED_HYPERLINK_RELATIONSHIP)
                }
                Some(_) => {}
                None if node.attribute((word_ns(), "anchor")).is_none() => {
                    self.lock(diagnostic::HYPERLINK_WITHOUT_TARGET)
                }
                // Proposal: the relationship ID is required for a Hyperlink.
                None => self.lock(diagnostic::HYPERLINK_WITHOUT_RELATIONSHIP),
            }
            id
        } else {
            None
        };
        match kind {
            DocxTargetContainerKindV1::Hyperlink if self.hyperlink_depth > 0 => {
                self.lock(diagnostic::NESTED_HYPERLINK)
            }
            DocxTargetContainerKindV1::Run if self.run_depth > 0 => {
                self.lock(diagnostic::NESTED_RUN)
            }
            _ => {}
        }
        let (dependencies, scope_locked) = container_dependencies(node, content, self.index)?;
        self.container_templates.insert(
            id.clone(),
            ContainerTemplate {
                open: open.clone(),
                close: close.clone(),
                fixed_prefix: fixed_prefix.clone(),
                content_open: content_open.clone(),
                content_close: content_close.clone(),
                local_namespaces: self.index.get(node)?.local_declarations(),
                source_scope: self.index.scope_at(parent)?,
                scope_locked,
            },
        );
        self.containers.push(DocxTargetContainerV1 {
            container_id: id.clone(),
            node_path: path.clone(),
            kind,
            movement,
            relationship_id,
            source_parent: parent_id.map_or(DocxTargetContainerParentV1::Paragraph, |value| {
                DocxTargetContainerParentV1::Container(value.into())
            }),
            movement_zone_id: String::new(),
            open_payload_sha256: framed_payload_hash(domain::CONTAINER_OPEN, &[&open]),
            close_payload_sha256: framed_payload_hash(
                domain::CONTAINER_CLOSE,
                &[&content_close, &close],
            ),
            fixed_prefix_payload_sha256: framed_payload_hash(
                domain::CONTAINER_FIXED_PREFIX,
                &[&fixed_prefix, &content_open],
            ),
            namespace_dependencies: dependencies,
        });
        // Children need this container's zone for hyperlink inheritance; it
        // is only known after siblings are classified, so children of a
        // hyperlink receive a placeholder that `DeferredZone` rewrites.
        let child_context = match kind {
            DocxTargetContainerKindV1::Hyperlink => ZoneContext {
                parent_path: path.clone(),
                semantic_parent: context.semantic_parent.clone(),
                hyperlink_zone: Some(hyperlink_placeholder(&id)),
            },
            DocxTargetContainerKindV1::Run => ZoneContext {
                parent_path: path.clone(),
                semantic_parent: DocxTargetMovementZoneParentV1::Run(id.clone()),
                hyperlink_zone: None,
            },
            _ => ZoneContext {
                parent_path: path.clone(),
                semantic_parent: DocxTargetMovementZoneParentV1::FixedSemanticContainer(id.clone()),
                hyperlink_zone: None,
            },
        };
        match kind {
            DocxTargetContainerKindV1::Hyperlink => self.hyperlink_depth += 1,
            DocxTargetContainerKindV1::Run => self.run_depth += 1,
            _ => {}
        }
        let children = self.build_children(content, Some(&id), Some(kind), &child_context)?;
        match kind {
            DocxTargetContainerKindV1::Hyperlink => self.hyperlink_depth -= 1,
            DocxTargetContainerKindV1::Run => self.run_depth -= 1,
            _ => {}
        }
        Ok((
            DocxTargetNodeV1::Container {
                container_id: id.clone(),
                kind,
                children,
            },
            Some(DeferredZone::Container(id)),
        ))
    }

    /// Resolve zones that depend on later siblings: hyperlink-inherited
    /// placeholders and carrier zones (a carrier moves in its source Run's
    /// sibling zone).
    fn finalize_zones(&mut self) {
        let mut resolved: HashMap<String, String> = HashMap::new();
        for _ in 0..(self.containers.len() + 1) {
            for item in &self.containers {
                if !item.movement_zone_id.starts_with("pending-hyperlink-zone:")
                    && item.kind == DocxTargetContainerKindV1::Hyperlink
                {
                    resolved.insert(
                        hyperlink_placeholder(&item.container_id),
                        item.movement_zone_id.clone(),
                    );
                }
            }
            let mut changed = false;
            for item in &mut self.containers {
                if let Some(zone) = resolved.get(&item.movement_zone_id).cloned() {
                    item.movement_zone_id = zone;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        for item in &mut self.opaque_codes {
            match item.placement {
                DocxTargetOpaquePlacementV1::MovablePointCode => {
                    item.movement_zone_id = item
                        .carrier_run_id
                        .as_deref()
                        .and_then(|run| self.containers.iter().find(|c| c.container_id == run))
                        .map(|run| run.movement_zone_id.clone());
                }
                DocxTargetOpaquePlacementV1::FixedSourcePosition => item.movement_zone_id = None,
                _ => {
                    if let Some(zone) = item
                        .movement_zone_id
                        .as_deref()
                        .and_then(|zone| resolved.get(zone))
                    {
                        item.movement_zone_id = Some(zone.clone());
                    }
                }
            }
        }
    }

    /// One interval per gap between consecutive boundaries of every Run
    /// that has a verified text template, including empty gaps.
    fn catalog_text_intervals(
        &mut self,
        nodes: &[DocxTargetNodeV1],
    ) -> Result<(), DocxTargetError> {
        for node in nodes {
            let DocxTargetNodeV1::Container {
                container_id,
                kind,
                children,
            } = node
            else {
                continue;
            };
            if *kind != DocxTargetContainerKindV1::Run {
                self.catalog_text_intervals(children)?;
                continue;
            }
            if !self
                .text_templates
                .iter()
                .any(|item| item.source_run_id == *container_id)
            {
                continue;
            }
            let run = self
                .containers
                .iter()
                .find(|item| item.container_id == *container_id)
                .ok_or_else(|| DocxTargetError::UnknownReference(container_id.clone()))?
                .clone();
            let boundaries: Vec<DocxTargetBoundaryIdV1> =
                children.iter().filter_map(interval_boundary).collect();
            let mut gaps: Vec<(
                Option<DocxTargetBoundaryIdV1>,
                Option<DocxTargetBoundaryIdV1>,
            )> = Vec::with_capacity(boundaries.len() + 1);
            for gap in 0..=boundaries.len() {
                let left = gap.checked_sub(1).map(|at| boundaries[at].clone());
                let right = boundaries.get(gap).cloned();
                gaps.push((left, right));
            }
            let mut spans_by_gap: Vec<Vec<String>> = vec![Vec::new(); gaps.len()];
            let mut gap = 0usize;
            let mut template_cursor = self
                .text_templates
                .iter()
                .filter(|item| item.source_run_id == *container_id)
                .map(|item| item.span_id.clone())
                .collect::<VecDeque<_>>();
            for child in children {
                match child {
                    DocxTargetNodeV1::Text { .. } => {
                        let span = template_cursor.pop_front().ok_or_else(|| {
                            DocxTargetError::SourceCoverageMismatch(
                                "run text without a template".into(),
                            )
                        })?;
                        spans_by_gap[gap].push(span);
                    }
                    other if interval_boundary(other).is_some() => gap += 1,
                    _ => {}
                }
            }
            for ((left, right), spans) in gaps.into_iter().zip(spans_by_gap) {
                self.text_intervals.push(DocxTargetTextIntervalV1 {
                    interval_id: text_interval_id(
                        self.seed.package,
                        self.seed.part,
                        &run.node_path,
                        left.as_ref(),
                        right.as_ref(),
                    )?,
                    source_run_id: container_id.clone(),
                    movement_zone_id: run.movement_zone_id.clone(),
                    left_boundary: left,
                    right_boundary: right,
                    source_span_ids: spans,
                });
            }
        }
        Ok(())
    }
}

fn merge_adjacent_source_text(nodes: &mut Vec<DocxTargetNodeV1>) {
    let mut merged: Vec<DocxTargetNodeV1> = Vec::with_capacity(nodes.len());
    for node in nodes.drain(..) {
        match (merged.last_mut(), node) {
            (
                Some(DocxTargetNodeV1::Text { text: previous, .. }),
                DocxTargetNodeV1::Text { text, .. },
            ) => previous.push_str(&text),
            (_, mut node) => {
                if let DocxTargetNodeV1::Container { children, .. } = &mut node {
                    merge_adjacent_source_text(children);
                }
                merged.push(node);
            }
        }
    }
    *nodes = merged;
}

fn hyperlink_placeholder(id: &str) -> String {
    format!("pending-hyperlink-zone:{id}")
}

/// Zone assignments that can only be resolved after every sibling is
/// classified.
enum DeferredZone {
    Container(String),
    Opaque(String, DocxTargetOpaquePlacementV1),
}

impl DeferredZone {
    fn apply(self, builder: &mut SkeletonBuilder<'_, '_, '_>, zone_id: &str) {
        match self {
            DeferredZone::Container(id) => {
                if let Some(item) = builder
                    .containers
                    .iter_mut()
                    .find(|item| item.container_id == id)
                {
                    item.movement_zone_id = zone_id.to_owned();
                }
            }
            DeferredZone::Opaque(id, placement) => {
                if let Some(item) = builder
                    .opaque_codes
                    .iter_mut()
                    .find(|item| item.code_id == id)
                {
                    item.movement_zone_id = match placement {
                        DocxTargetOpaquePlacementV1::FixedSourcePosition
                        | DocxTargetOpaquePlacementV1::MovablePointCode => None,
                        _ => Some(zone_id.to_owned()),
                    };
                }
            }
        }
    }
}

/// Start tag and end tag of an element. For a self-closing wrapper, the
/// imported tag is the open payload and the close tag is synthesized from
/// the same raw qualified name.
pub(super) fn wrapper_bytes(
    bytes: &[u8],
    index: &ElementIndex,
    node: Node<'_, '_>,
) -> Result<(Vec<u8>, Vec<u8>), DocxTargetError> {
    let indexed = index.get(node)?;
    let range = indexed.range.clone();
    if indexed.self_closing {
        return Ok((
            bytes[range].to_vec(),
            format!("</{}>", indexed.qname).into_bytes(),
        ));
    }
    let open_end = indexed.open_end;
    let close_start = bytes[open_end..range.end]
        .windows(2)
        .rposition(|window| window == b"</")
        .map(|offset| open_end + offset)
        .ok_or_else(|| {
            DocxTargetError::SourceCoverageMismatch("container has no close tag".into())
        })?;
    Ok((
        bytes[range.start..open_end].to_vec(),
        bytes[close_start..range.end].to_vec(),
    ))
}

pub(super) fn fixed_prefix_bytes(
    bytes: &[u8],
    index: &ElementIndex,
    node: Node<'_, '_>,
) -> Result<Vec<u8>, DocxTargetError> {
    let mut out = Vec::new();
    for child in node
        .children()
        .filter(Node::is_element)
        .filter(|child| is_fixed_prefix_node(node, *child))
    {
        out.extend_from_slice(&bytes[index.range(child)?]);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Source tree, neighbors, anchor topology, transcript
// ---------------------------------------------------------------------------

fn source_tree_from_nodes(
    nodes: &[DocxTargetNodeV1],
    templates: &[DocxTargetTextTemplateV1],
) -> Result<Vec<DocxSourceTargetNodeV1>, DocxTargetError> {
    fn convert(
        nodes: &[DocxTargetNodeV1],
        spans: &mut VecDeque<String>,
    ) -> Result<Vec<DocxSourceTargetNodeV1>, DocxTargetError> {
        nodes
            .iter()
            .map(|node| {
                Ok(match node {
                    DocxTargetNodeV1::Container {
                        container_id,
                        children,
                        ..
                    } => DocxSourceTargetNodeV1::Container {
                        container_id: container_id.clone(),
                        children: convert(children, spans)?,
                    },
                    DocxTargetNodeV1::Text { .. } => DocxSourceTargetNodeV1::TextTemplate {
                        span_id: spans.pop_front().ok_or_else(|| {
                            DocxTargetError::SourceCoverageMismatch(
                                "source tree has extra text".into(),
                            )
                        })?,
                    },
                    DocxTargetNodeV1::OpaqueCode { code_id, .. } => {
                        DocxSourceTargetNodeV1::Opaque {
                            code_id: code_id.clone(),
                        }
                    }
                    DocxTargetNodeV1::FixedAnchor { anchor_id, .. } => {
                        DocxSourceTargetNodeV1::Anchor {
                            anchor_id: anchor_id.clone(),
                        }
                    }
                    DocxTargetNodeV1::FixedOccurrence { occurrence_id } => {
                        DocxSourceTargetNodeV1::FixedOccurrence {
                            occurrence_id: occurrence_id.clone(),
                        }
                    }
                })
            })
            .collect()
    }
    let mut spans: VecDeque<String> = templates.iter().map(|item| item.span_id.clone()).collect();
    let result = convert(nodes, &mut spans)?;
    if !spans.is_empty() {
        return Err(DocxTargetError::SourceCoverageMismatch(
            "source tree omits text templates".into(),
        ));
    }
    Ok(result)
}

fn source_tree_identity(node: &DocxSourceTargetNodeV1) -> &str {
    match node {
        DocxSourceTargetNodeV1::Container { container_id, .. } => container_id,
        DocxSourceTargetNodeV1::TextTemplate { span_id } => span_id,
        DocxSourceTargetNodeV1::Opaque { code_id } => code_id,
        DocxSourceTargetNodeV1::Anchor { anchor_id } => anchor_id,
        DocxSourceTargetNodeV1::FixedOccurrence { occurrence_id } => occurrence_id,
    }
}

fn fill_fixed_neighbors(
    nodes: &[DocxSourceTargetNodeV1],
    fixed: &mut [DocxTargetFixedOccurrenceV1],
) {
    for (index, node) in nodes.iter().enumerate() {
        if let DocxSourceTargetNodeV1::FixedOccurrence { occurrence_id } = node {
            if let Some(item) = fixed
                .iter_mut()
                .find(|item| item.occurrence_id == *occurrence_id)
            {
                item.source_left_neighbor_id = index
                    .checked_sub(1)
                    .map(|at| source_tree_identity(&nodes[at]).to_owned());
                item.source_right_neighbor_id = nodes
                    .get(index + 1)
                    .map(|node| source_tree_identity(node).to_owned());
            }
        }
        if let DocxSourceTargetNodeV1::Container { children, .. } = node {
            fill_fixed_neighbors(children, fixed);
        }
    }
}

/// Exact pairing rules: unique endpoints, one Start and one End per pair
/// ID, proper nesting in source order, and the same source parent.
pub(super) fn anchor_catalog_error(anchors: &[DocxTargetAnchorV1]) -> Option<String> {
    let mut stack: Vec<(&str, Option<&str>)> = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut starts: HashMap<&str, Option<&str>> = HashMap::new();
    let mut ends = HashSet::new();
    for anchor in anchors {
        if !seen_ids.insert(anchor.anchor_id.as_str()) {
            return Some(diagnostic::DUPLICATE_ANCHOR_ID.into());
        }
        match &anchor.role {
            DocxTargetAnchorRoleV1::Singleton => {}
            DocxTargetAnchorRoleV1::Start(pair) => {
                if pair.ends_with(':') {
                    return Some(diagnostic::MISSING_ANCHOR_ID.into());
                }
                if starts
                    .insert(pair.as_str(), anchor.source_parent_id.as_deref())
                    .is_some()
                {
                    return Some(diagnostic::DUPLICATE_ANCHOR_ENDPOINT.into());
                }
                stack.push((pair, anchor.source_parent_id.as_deref()));
            }
            DocxTargetAnchorRoleV1::End(pair) => {
                if pair.ends_with(':') {
                    return Some(diagnostic::MISSING_ANCHOR_ID.into());
                }
                if !ends.insert(pair.as_str()) {
                    return Some(diagnostic::DUPLICATE_ANCHOR_ENDPOINT.into());
                }
                match stack.pop() {
                    Some((open, parent)) if open == pair => {
                        if parent != anchor.source_parent_id.as_deref() {
                            return Some(diagnostic::ANCHOR_PAIR_PARENT_MISMATCH.into());
                        }
                    }
                    _ => return Some(diagnostic::CROSSED_OR_UNMATCHED_ANCHOR.into()),
                }
            }
        }
    }
    if stack.is_empty() {
        None
    } else {
        Some(diagnostic::UNCLOSED_ANCHOR.into())
    }
}

pub(super) fn target_skeleton_digest(
    skeleton: &VerifiedDocxTargetSkeletonV1,
) -> Result<String, DocxTargetError> {
    let mut out = Vec::new();
    append_lp(&mut out, b"HOUSECAT-DOCX-TARGET-SKELETON");
    out.extend_from_slice(&1u64.to_be_bytes());
    append_digest(&mut out, &skeleton.package_sha256)?;
    append_digest(&mut out, &skeleton.source_graph_sha256)?;
    append_lp(&mut out, skeleton.part_uri.as_bytes());
    append_lp(&mut out, skeleton.paragraph_path.as_bytes());
    out.extend_from_slice(&(skeleton.containers.len() as u64).to_be_bytes());
    for item in &skeleton.containers {
        append_lp(&mut out, item.container_id.as_bytes());
        append_lp(&mut out, item.node_path.as_bytes());
        out.push(item.kind.digest_tag());
        out.push(match item.movement {
            DocxTargetContainerMovementV1::Reorderable => 1,
            DocxTargetContainerMovementV1::FixedSemanticBoundary => 2,
        });
        append_optional(&mut out, item.relationship_id.as_deref());
        match &item.source_parent {
            DocxTargetContainerParentV1::Paragraph => {
                out.push(1);
                append_optional(&mut out, None);
            }
            DocxTargetContainerParentV1::Container(id) => {
                out.push(2);
                append_optional(&mut out, Some(id));
            }
        }
        append_lp(&mut out, item.movement_zone_id.as_bytes());
        append_digest(&mut out, &item.open_payload_sha256)?;
        append_digest(&mut out, &item.close_payload_sha256)?;
        append_digest(&mut out, &item.fixed_prefix_payload_sha256)?;
        out.extend_from_slice(&(item.namespace_dependencies.len() as u64).to_be_bytes());
        for dependency in &item.namespace_dependencies {
            match &dependency.prefix {
                DocxNamespacePrefixV1::Default => {
                    out.push(1);
                    append_optional(&mut out, None);
                }
                DocxNamespacePrefixV1::Named(prefix) => {
                    out.push(2);
                    append_optional(&mut out, Some(prefix));
                }
            }
            append_lp(&mut out, dependency.namespace_uri.as_bytes());
            match &dependency.use_site {
                DocxNamespaceUseV1::ElementName => {
                    out.push(1);
                    append_optional(&mut out, None);
                }
                DocxNamespaceUseV1::AttributeName => {
                    out.push(2);
                    append_optional(&mut out, None);
                }
                DocxNamespaceUseV1::McIgnorable => {
                    out.push(3);
                    append_optional(&mut out, None);
                }
                DocxNamespaceUseV1::QNameAttribute { expanded_name } => {
                    out.push(4);
                    append_optional(&mut out, Some(expanded_name));
                }
            }
        }
    }
    out.extend_from_slice(&(skeleton.text_templates.len() as u64).to_be_bytes());
    for item in &skeleton.text_templates {
        append_lp(&mut out, item.span_id.as_bytes());
        append_lp(&mut out, item.source_run_id.as_bytes());
        append_digest(&mut out, &item.shell_payload_sha256)?;
        append_lp(&mut out, item.source.as_bytes());
    }
    out.extend_from_slice(&(skeleton.text_intervals.len() as u64).to_be_bytes());
    for item in &skeleton.text_intervals {
        append_lp(&mut out, item.interval_id.as_bytes());
        append_lp(&mut out, item.source_run_id.as_bytes());
        append_lp(&mut out, item.movement_zone_id.as_bytes());
        append_boundary(&mut out, item.left_boundary.as_ref());
        append_boundary(&mut out, item.right_boundary.as_ref());
        out.extend_from_slice(&(item.source_span_ids.len() as u64).to_be_bytes());
        for id in &item.source_span_ids {
            append_lp(&mut out, id.as_bytes());
        }
    }
    out.extend_from_slice(&(skeleton.opaque_codes.len() as u64).to_be_bytes());
    for item in &skeleton.opaque_codes {
        append_lp(&mut out, item.code_id.as_bytes());
        append_lp(&mut out, item.kind.as_str().as_bytes());
        append_digest(&mut out, &item.payload_sha256)?;
        out.push(match item.placement {
            DocxTargetOpaquePlacementV1::RunContent => 1,
            DocxTargetOpaquePlacementV1::MovablePointCode => 2,
            DocxTargetOpaquePlacementV1::ParagraphContent => 3,
            DocxTargetOpaquePlacementV1::FixedSourcePosition => 4,
        });
        append_optional(&mut out, item.source_parent_id.as_deref());
        append_optional(&mut out, item.movement_zone_id.as_deref());
        append_optional(&mut out, item.carrier_run_id.as_deref());
        match item.carrier_shell_payload_sha256.as_deref() {
            None => out.push(0),
            Some(value) => {
                out.push(1);
                append_digest(&mut out, value)?;
            }
        }
    }
    out.extend_from_slice(&(skeleton.fixed_anchors.len() as u64).to_be_bytes());
    for item in &skeleton.fixed_anchors {
        append_lp(&mut out, item.anchor_id.as_bytes());
        append_lp(&mut out, item.node_path.as_bytes());
        append_lp(&mut out, item.kind.as_bytes());
        match &item.role {
            DocxTargetAnchorRoleV1::Singleton => {
                out.push(1);
                append_optional(&mut out, None);
            }
            DocxTargetAnchorRoleV1::Start(pair) => {
                out.push(2);
                append_optional(&mut out, Some(pair));
            }
            DocxTargetAnchorRoleV1::End(pair) => {
                out.push(3);
                append_optional(&mut out, Some(pair));
            }
        }
        append_optional(&mut out, item.source_parent_id.as_deref());
        append_digest(&mut out, &item.payload_sha256)?;
        out.push(1);
    }
    out.extend_from_slice(&(skeleton.fixed_occurrences.len() as u64).to_be_bytes());
    for item in &skeleton.fixed_occurrences {
        append_lp(&mut out, item.occurrence_id.as_bytes());
        append_optional(&mut out, item.source_parent_id.as_deref());
        match &item.location {
            DocxTargetFixedLocationV1::Node { node_path } => {
                out.push(1);
                append_lp(&mut out, node_path.as_bytes());
                append_optional(&mut out, None);
            }
            DocxTargetFixedLocationV1::Range {
                start_boundary_path,
                end_boundary_path,
            } => {
                out.push(2);
                append_lp(&mut out, start_boundary_path.as_bytes());
                append_optional(&mut out, Some(end_boundary_path));
            }
        }
        append_digest(&mut out, &item.payload_sha256)?;
        append_optional(&mut out, item.source_left_neighbor_id.as_deref());
        append_optional(&mut out, item.source_right_neighbor_id.as_deref());
    }
    out.extend_from_slice(&(skeleton.movement_zones.len() as u64).to_be_bytes());
    for zone in &skeleton.movement_zones {
        append_lp(&mut out, zone.movement_zone_id.as_bytes());
        match &zone.source_parent {
            DocxTargetMovementZoneParentV1::Paragraph => {
                out.push(1);
                append_optional(&mut out, None);
            }
            DocxTargetMovementZoneParentV1::FixedSemanticContainer(id) => {
                out.push(2);
                append_optional(&mut out, Some(id));
            }
            DocxTargetMovementZoneParentV1::Run(id) => {
                out.push(3);
                append_optional(&mut out, Some(id));
            }
        }
        append_boundary(&mut out, zone.left_boundary.as_ref());
        append_boundary(&mut out, zone.right_boundary.as_ref());
    }
    append_source_tree_digest(&mut out, &skeleton.source_tree);
    match &skeleton.capability {
        DocxTargetCapabilityV1::Editable => out.push(1),
        DocxTargetCapabilityV1::LockedVisibleOpaque { codes } => {
            out.push(2);
            out.extend_from_slice(&(codes.len() as u64).to_be_bytes());
            for (id, kind) in codes {
                append_lp(&mut out, id.as_bytes());
                append_lp(&mut out, kind.as_str().as_bytes());
            }
        }
        DocxTargetCapabilityV1::InvalidAnchorTopology { canonical_code } => {
            out.push(3);
            append_lp(&mut out, canonical_code.as_bytes());
        }
        DocxTargetCapabilityV1::InvalidFixedOccurrenceTopology { canonical_code } => {
            out.push(4);
            append_lp(&mut out, canonical_code.as_bytes());
        }
    }
    Ok(sha256(&out))
}

fn append_source_tree_digest(out: &mut Vec<u8>, nodes: &[DocxSourceTargetNodeV1]) {
    out.extend_from_slice(&(nodes.len() as u64).to_be_bytes());
    for node in nodes {
        match node {
            DocxSourceTargetNodeV1::Container {
                container_id,
                children,
            } => {
                out.push(1);
                append_lp(out, container_id.as_bytes());
                append_source_tree_digest(out, children);
            }
            DocxSourceTargetNodeV1::TextTemplate { span_id } => {
                out.push(2);
                append_lp(out, span_id.as_bytes());
            }
            DocxSourceTargetNodeV1::Opaque { code_id } => {
                out.push(3);
                append_lp(out, code_id.as_bytes());
            }
            DocxSourceTargetNodeV1::Anchor { anchor_id } => {
                out.push(4);
                append_lp(out, anchor_id.as_bytes());
            }
            DocxSourceTargetNodeV1::FixedOccurrence { occurrence_id } => {
                out.push(5);
                append_lp(out, occurrence_id.as_bytes());
            }
        }
    }
}
