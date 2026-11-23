//! Canonical target codec, graph validation, projection and authoring.
//!
//! Everything here takes a verified skeleton value and typed input. There is
//! no database, filesystem, resolver or network access.

use std::collections::HashMap;

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use roxmltree::{Document, Node, ParsingOptions};

use super::super::{append_lp, is_valid_xml_text, sha256};
use super::skeleton::{
    annotate_text_intervals, interval_boundary, sibling_zone, zone_boundary, IdSeed, ZoneContext,
};
use super::*;

const SYNTHETIC_ROOT_NS: &str = "urn:housecat:docx-target:v1";

pub(super) fn seed(skeleton: &VerifiedDocxTargetSkeletonV1) -> IdSeed<'_> {
    IdSeed {
        package: &skeleton.package_sha256,
        part: &skeleton.part_uri,
        paragraph: &skeleton.paragraph_path,
    }
}

pub(super) fn require_editable(
    skeleton: &VerifiedDocxTargetSkeletonV1,
) -> Result<(), DocxTargetError> {
    match &skeleton.capability {
        DocxTargetCapabilityV1::Editable => Ok(()),
        DocxTargetCapabilityV1::LockedVisibleOpaque { codes } => {
            Err(DocxTargetError::UnsupportedVisibleOpaque(
                codes
                    .iter()
                    .map(|(id, _)| id.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
            ))
        }
        DocxTargetCapabilityV1::InvalidAnchorTopology { canonical_code } => Err(
            DocxTargetError::UnsupportedAnchorTopology(canonical_code.clone()),
        ),
        DocxTargetCapabilityV1::InvalidFixedOccurrenceTopology { canonical_code } => Err(
            DocxTargetError::UnsupportedFixedOccurrenceTopology(canonical_code.clone()),
        ),
    }
}

// ---------------------------------------------------------------------------
// Canonical encoding
// ---------------------------------------------------------------------------

fn canonical_escape(value: &str) -> Result<String, DocxTargetError> {
    if !is_valid_xml_text(value) {
        return Err(DocxTargetError::InvalidXmlCharacter);
    }
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            _ => out.push(ch),
        }
    }
    Ok(out)
}

fn index_of<T>(items: &[T], predicate: impl FnMut(&T) -> bool) -> Result<usize, DocxTargetError> {
    items
        .iter()
        .position(predicate)
        .map(|index| index + 1)
        .ok_or_else(|| {
            DocxTargetError::SourceCoverageMismatch("tree references an absent catalog item".into())
        })
}

pub(super) fn encode_nodes_from_catalogs(
    nodes: &[DocxTargetNodeV1],
    containers: &[DocxTargetContainerV1],
    opaque: &[DocxTargetOpaqueV1],
    anchors: &[DocxTargetAnchorV1],
    fixed: &[DocxTargetFixedOccurrenceV1],
) -> Result<String, DocxTargetError> {
    let mut out = String::new();
    for node in nodes {
        match node {
            DocxTargetNodeV1::Container {
                container_id,
                children,
                ..
            } => {
                let id = index_of(containers, |item| item.container_id == *container_id)?;
                out.push_str(&format!("<c id=\"{id}\">"));
                out.push_str(&encode_nodes_from_catalogs(
                    children, containers, opaque, anchors, fixed,
                )?);
                out.push_str("</c>");
            }
            DocxTargetNodeV1::Text { text, .. } => {
                out.push_str("<t>");
                out.push_str(&canonical_escape(text)?);
                out.push_str("</t>");
            }
            DocxTargetNodeV1::OpaqueCode { code_id, .. } => {
                let id = index_of(opaque, |item| item.code_id == *code_id)?;
                out.push_str(&format!("<x id=\"{id}\"/>"));
            }
            DocxTargetNodeV1::FixedAnchor { anchor_id, .. } => {
                let id = index_of(anchors, |item| item.anchor_id == *anchor_id)?;
                out.push_str(&format!("<a id=\"{id}\"/>"));
            }
            DocxTargetNodeV1::FixedOccurrence { occurrence_id } => {
                let id = index_of(fixed, |item| item.occurrence_id == *occurrence_id)?;
                out.push_str(&format!("<f id=\"{id}\"/>"));
            }
        }
    }
    Ok(out)
}

fn encode(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetNodeV1],
) -> Result<String, DocxTargetError> {
    encode_nodes_from_catalogs(
        nodes,
        &skeleton.containers,
        &skeleton.opaque_codes,
        &skeleton.fixed_anchors,
        &skeleton.fixed_occurrences,
    )
}

/// The canonical fragment of a verified graph.
pub fn encode_docx_target_fragment_v1(
    graph: &VerifiedDocxTargetGraphV1,
) -> CanonicalDocxTargetFragmentV1 {
    CanonicalDocxTargetFragmentV1(graph.canonical().to_owned())
}

pub(super) fn collect_plain_text(nodes: &[DocxTargetNodeV1]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            DocxTargetNodeV1::Text { text, .. } => out.push_str(text),
            DocxTargetNodeV1::Container { children, .. } => {
                out.push_str(&collect_plain_text(children))
            }
            _ => {}
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Bounded decoding
// ---------------------------------------------------------------------------

fn wrap(fragment: &str) -> String {
    format!("<hc:target xmlns:hc=\"{SYNTHETIC_ROOT_NS}\">{fragment}</hc:target>")
}

/// Streams the fragment once to enforce byte, node, depth and decoded-text
/// budgets and to reject forbidden constructs before any tree allocation.
fn preflight_fragment(
    fragment: &[u8],
    limits: &DocxTargetCodecLimitsV1,
) -> Result<(), DocxTargetError> {
    if fragment.len() as u64 > limits.max_fragment_bytes {
        return Err(DocxTargetError::TargetLimitExceeded("fragment bytes"));
    }
    let text = std::str::from_utf8(fragment)
        .map_err(|error| DocxTargetError::MalformedTargetGraph(error.to_string()))?;
    let wrapped = wrap(text);
    let mut reader = Reader::from_str(&wrapped);
    reader.config_mut().trim_text(false);
    let mut depth = 0u32;
    let mut nodes = 0u64;
    let mut decoded = 0u64;
    loop {
        match reader
            .read_event()
            .map_err(|error| DocxTargetError::MalformedTargetGraph(error.to_string()))?
        {
            Event::Start(_) => {
                depth = depth
                    .checked_add(1)
                    .ok_or(DocxTargetError::TargetLimitExceeded("depth"))?;
                nodes = nodes
                    .checked_add(1)
                    .ok_or(DocxTargetError::TargetLimitExceeded("nodes"))?;
                // The synthetic root accounts for one level and one node.
                if depth > limits.max_depth.saturating_add(1) {
                    return Err(DocxTargetError::TargetLimitExceeded("depth"));
                }
                if nodes > limits.max_nodes.saturating_add(1) {
                    return Err(DocxTargetError::TargetLimitExceeded("nodes"));
                }
            }
            Event::Empty(_) => {
                nodes = nodes
                    .checked_add(1)
                    .ok_or(DocxTargetError::TargetLimitExceeded("nodes"))?;
                if depth.saturating_add(1) > limits.max_depth.saturating_add(1) {
                    return Err(DocxTargetError::TargetLimitExceeded("depth"));
                }
                if nodes > limits.max_nodes.saturating_add(1) {
                    return Err(DocxTargetError::TargetLimitExceeded("nodes"));
                }
            }
            Event::End(_) => {
                depth = depth.checked_sub(1).ok_or_else(|| {
                    DocxTargetError::MalformedTargetGraph("unbalanced fragment".into())
                })?;
            }
            Event::Text(value) => {
                // Text nodes are tree nodes too; the tree budget below is the
                // preserved-engine budget, so count them here.
                nodes = nodes
                    .checked_add(1)
                    .ok_or(DocxTargetError::TargetLimitExceeded("nodes"))?;
                if nodes > limits.max_nodes.saturating_add(1) {
                    return Err(DocxTargetError::TargetLimitExceeded("nodes"));
                }
                let unescaped = value
                    .unescape()
                    .map_err(|error| DocxTargetError::MalformedTargetGraph(error.to_string()))?;
                decoded = decoded
                    .checked_add(unescaped.len() as u64)
                    .ok_or(DocxTargetError::TargetLimitExceeded("decoded text"))?;
                if decoded > limits.max_decoded_text_bytes {
                    return Err(DocxTargetError::TargetLimitExceeded("decoded text"));
                }
            }
            Event::DocType(_)
            | Event::PI(_)
            | Event::Comment(_)
            | Event::CData(_)
            | Event::Decl(_) => {
                return Err(DocxTargetError::MalformedTargetGraph(
                    "forbidden XML construct".into(),
                ));
            }
            Event::Eof => break,
        }
    }
    Ok(())
}

/// Decode and fully validate a stored fragment against one unit's skeleton.
pub fn decode_docx_target_fragment_v1(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    fragment: &[u8],
    limits: &DocxTargetCodecLimitsV1,
) -> Result<VerifiedDocxTargetGraphV1, DocxTargetError> {
    let limits = limits.clamped();
    require_editable(skeleton)?;
    preflight_fragment(fragment, &limits)?;
    let text = std::str::from_utf8(fragment)
        .map_err(|error| DocxTargetError::MalformedTargetGraph(error.to_string()))?;
    let wrapped = wrap(text);
    let options = ParsingOptions {
        allow_dtd: false,
        // The preflight counted elements and text nodes against
        // `max_nodes`; roxmltree adds the document node and the synthetic
        // root, so this equals the preserved-engine tree budget.
        nodes_limit: u32::try_from(limits.max_nodes.saturating_add(2)).unwrap_or(u32::MAX),
        entity_resolver: None,
    };
    let document = Document::parse_with_options(&wrapped, options)
        .map_err(|error| DocxTargetError::MalformedTargetGraph(error.to_string()))?;
    let root = document.root_element();
    if root.tag_name().namespace() != Some(SYNTHETIC_ROOT_NS)
        || root.tag_name().name() != "target"
        || root.parent().is_some_and(|parent| !parent.is_root())
    {
        return Err(DocxTargetError::MalformedTargetGraph(
            "invalid synthetic root".into(),
        ));
    }
    let mut nodes = decode_children(skeleton, root, None)?;
    let run_paths = run_path_lookup(skeleton);
    annotate_text_intervals(seed(skeleton), &run_paths, &mut nodes)?;
    verify_graph(skeleton, &nodes)?;
    let canonical = encode(skeleton, &nodes)?;
    if canonical.as_bytes() != fragment {
        return Err(DocxTargetError::NonCanonicalTargetGraph);
    }
    let plain_text = collect_plain_text(&nodes);
    Ok(VerifiedDocxTargetGraphV1 {
        canonical,
        nodes,
        plain_text,
    })
}

fn run_path_lookup(
    skeleton: &VerifiedDocxTargetSkeletonV1,
) -> impl Fn(&str) -> Option<String> + '_ {
    move |id: &str| skeleton.container(id).map(|item| item.node_path.clone())
}

fn exact_id(node: Node<'_, '_>) -> Result<usize, DocxTargetError> {
    if node.attributes().len() != 1 {
        return Err(DocxTargetError::MalformedTargetGraph(
            "reference needs exactly one id attribute".into(),
        ));
    }
    let attribute = node.attributes().next().expect("one attribute");
    if attribute.namespace().is_some() || attribute.name() != "id" {
        return Err(DocxTargetError::MalformedTargetGraph(
            "reference has a foreign attribute".into(),
        ));
    }
    let value = attribute.value();
    if value.is_empty()
        || value.starts_with('0')
        || !value.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(DocxTargetError::MalformedTargetGraph(
            "reference id is not canonical decimal".into(),
        ));
    }
    value
        .parse::<usize>()
        .map_err(|_| DocxTargetError::MalformedTargetGraph("reference id overflow".into()))
}

fn reference<'a, T>(items: &'a [T], ordinal: usize, kind: &str) -> Result<&'a T, DocxTargetError> {
    items
        .get(ordinal.wrapping_sub(1))
        .filter(|_| ordinal > 0)
        .ok_or_else(|| DocxTargetError::UnknownReference(format!("{kind}:{ordinal}")))
}

fn decode_children(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    parent: Node<'_, '_>,
    parent_container: Option<&DocxTargetContainerV1>,
) -> Result<Vec<DocxTargetNodeV1>, DocxTargetError> {
    let mut out = Vec::new();
    for child in parent.children() {
        if child.is_text() {
            if !child.text().unwrap_or("").is_empty() {
                return Err(DocxTargetError::MalformedTargetGraph(
                    "text outside <t>".into(),
                ));
            }
            continue;
        }
        if !child.is_element() || child.tag_name().namespace().is_some() {
            return Err(DocxTargetError::MalformedTargetGraph(
                "foreign target node".into(),
            ));
        }
        match child.tag_name().name() {
            "c" => {
                let item = reference(&skeleton.containers, exact_id(child)?, "c")?;
                let children = decode_children(skeleton, child, Some(item))?;
                out.push(DocxTargetNodeV1::Container {
                    container_id: item.container_id.clone(),
                    kind: item.kind,
                    children,
                });
            }
            "t" => {
                if child.attributes().len() != 0 || child.children().any(|node| !node.is_text()) {
                    return Err(DocxTargetError::MalformedTargetGraph(
                        "<t> has attributes or children".into(),
                    ));
                }
                let run = parent_container
                    .filter(|item| item.kind == DocxTargetContainerKindV1::Run)
                    .ok_or_else(|| {
                        DocxTargetError::InvalidContainerParent(
                            "<t> is not directly inside a Run".into(),
                        )
                    })?;
                let value = child.text().unwrap_or("").to_owned();
                if !is_valid_xml_text(&value) {
                    return Err(DocxTargetError::InvalidXmlCharacter);
                }
                out.push(DocxTargetNodeV1::Text {
                    destination_run_id: run.container_id.clone(),
                    destination_text_interval_id: String::new(),
                    text: value,
                });
            }
            "x" => {
                if child.has_children() {
                    return Err(DocxTargetError::MalformedTargetGraph(
                        "<x> is not empty".into(),
                    ));
                }
                let item = reference(&skeleton.opaque_codes, exact_id(child)?, "x")?;
                out.push(DocxTargetNodeV1::OpaqueCode {
                    code_id: item.code_id.clone(),
                    kind: item.kind,
                });
            }
            "a" => {
                if child.has_children() {
                    return Err(DocxTargetError::MalformedTargetGraph(
                        "<a> is not empty".into(),
                    ));
                }
                let item = reference(&skeleton.fixed_anchors, exact_id(child)?, "a")?;
                out.push(DocxTargetNodeV1::FixedAnchor {
                    anchor_id: item.anchor_id.clone(),
                    role: item.role.clone(),
                });
            }
            "f" => {
                if child.has_children() {
                    return Err(DocxTargetError::MalformedTargetGraph(
                        "<f> is not empty".into(),
                    ));
                }
                let item = reference(&skeleton.fixed_occurrences, exact_id(child)?, "f")?;
                out.push(DocxTargetNodeV1::FixedOccurrence {
                    occurrence_id: item.occurrence_id.clone(),
                });
            }
            name => {
                return Err(DocxTargetError::MalformedTargetGraph(format!(
                    "unknown target element {name}"
                )))
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Structural validation
// ---------------------------------------------------------------------------

#[derive(Default)]
struct GraphInventory {
    containers: HashMap<String, usize>,
    opaque: HashMap<String, usize>,
    anchors: HashMap<String, usize>,
    fixed: HashMap<String, usize>,
    /// Pre-order sequence of every boundary node.
    boundary_sequence: Vec<DocxTargetBoundaryIdV1>,
    /// Number of fixed semantic containers preceding each movable node in
    /// its effective sibling list; a movable node may not cross one.
    partitions: HashMap<String, usize>,
}

fn bump(map: &mut HashMap<String, usize>, id: &str) -> Result<(), DocxTargetError> {
    let entry = map.entry(id.to_owned()).or_default();
    *entry += 1;
    if *entry > 1 {
        return Err(DocxTargetError::DuplicateReference(id.into()));
    }
    Ok(())
}

fn is_fixed_code(skeleton: &VerifiedDocxTargetSkeletonV1) -> impl Fn(&str) -> bool + '_ {
    move |code_id: &str| {
        skeleton
            .opaque(code_id)
            .is_some_and(|item| item.placement == DocxTargetOpaquePlacementV1::FixedSourcePosition)
    }
}

fn paragraph_context(skeleton: &VerifiedDocxTargetSkeletonV1) -> ZoneContext {
    ZoneContext {
        parent_path: skeleton.paragraph_path.clone(),
        semantic_parent: DocxTargetMovementZoneParentV1::Paragraph,
        hyperlink_zone: None,
    }
}

/// Atomic validation of a complete tree against its unit skeleton.
pub(super) fn verify_graph(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetNodeV1],
) -> Result<(), DocxTargetError> {
    // Multiplicity first, so a missing or duplicated token is reported as
    // such rather than as the movement it induces on its neighbors.
    let mut counts = GraphInventory::default();
    count_references(skeleton, nodes, &mut counts)?;
    check_complete(skeleton, &counts)?;
    let mut inventory = GraphInventory::default();
    verify_nodes(
        skeleton,
        nodes,
        None,
        &paragraph_context(skeleton),
        &mut inventory,
    )?;
    check_complete(skeleton, &inventory)?;
    // Boundaries are totally ordered in the source and must stay so.
    let fixed_code = is_fixed_code(skeleton);
    let mut source = GraphInventory::default();
    flatten_boundaries(
        &skeleton.source_nodes,
        &fixed_code,
        &mut source.boundary_sequence,
    );
    partition_map(
        skeleton,
        &skeleton.source_nodes,
        0,
        false,
        &mut source.partitions,
    );
    for item in &skeleton.opaque_codes {
        if item.placement == DocxTargetOpaquePlacementV1::MovablePointCode {
            if let Some(run) = item
                .carrier_run_id
                .as_deref()
                .and_then(|run| source.partitions.get(run).copied())
            {
                source.partitions.insert(item.code_id.clone(), run);
            }
        }
    }
    if inventory.boundary_sequence != source.boundary_sequence {
        let first_difference = inventory
            .boundary_sequence
            .iter()
            .zip(&source.boundary_sequence)
            .find(|(actual, expected)| actual != expected)
            .map(|(actual, _)| actual.clone())
            .or_else(|| inventory.boundary_sequence.first().cloned());
        return Err(match first_difference {
            Some(DocxTargetBoundaryIdV1::FixedOccurrence(id)) => {
                DocxTargetError::UnsupportedFixedOccurrenceTopology(format!(
                    "fixed occurrence order changed at {id}"
                ))
            }
            Some(DocxTargetBoundaryIdV1::Anchor(id)) => {
                DocxTargetError::UnsupportedMovement(format!("fixed anchor order changed at {id}"))
            }
            Some(DocxTargetBoundaryIdV1::OpaqueCode(id)) => {
                DocxTargetError::UnsupportedMovement(format!("fixed code order changed at {id}"))
            }
            None => DocxTargetError::UnsupportedMovement("boundary order changed".into()),
        });
    }
    partition_map(skeleton, nodes, 0, false, &mut inventory.partitions);
    for (id, partition) in &inventory.partitions {
        if source.partitions.get(id) != Some(partition) {
            return Err(DocxTargetError::UnsupportedMovement(format!(
                "{id} crosses a fixed semantic container"
            )));
        }
    }
    namespace_closure_patches(skeleton, nodes)?;
    Ok(())
}

fn count_references(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetNodeV1],
    inventory: &mut GraphInventory,
) -> Result<(), DocxTargetError> {
    for node in nodes {
        match node {
            DocxTargetNodeV1::Container {
                container_id,
                children,
                ..
            } => {
                skeleton
                    .container(container_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(container_id.clone()))?;
                bump(&mut inventory.containers, container_id)?;
                count_references(skeleton, children, inventory)?;
            }
            DocxTargetNodeV1::OpaqueCode { code_id, .. } => {
                skeleton
                    .opaque(code_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(code_id.clone()))?;
                bump(&mut inventory.opaque, code_id)?;
            }
            DocxTargetNodeV1::FixedAnchor { anchor_id, .. } => {
                skeleton
                    .anchor(anchor_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(anchor_id.clone()))?;
                bump(&mut inventory.anchors, anchor_id)?;
            }
            DocxTargetNodeV1::FixedOccurrence { occurrence_id } => {
                skeleton
                    .fixed_occurrence(occurrence_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(occurrence_id.clone()))?;
                bump(&mut inventory.fixed, occurrence_id)?;
            }
            DocxTargetNodeV1::Text { .. } => {}
        }
    }
    Ok(())
}

fn check_complete(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    inventory: &GraphInventory,
) -> Result<(), DocxTargetError> {
    for item in &skeleton.containers {
        if inventory.containers.get(&item.container_id) != Some(&1) {
            return Err(DocxTargetError::MissingReference(item.container_id.clone()));
        }
    }
    for item in &skeleton.opaque_codes {
        if inventory.opaque.get(&item.code_id) != Some(&1) {
            return Err(DocxTargetError::MissingReference(item.code_id.clone()));
        }
    }
    for item in &skeleton.fixed_anchors {
        if inventory.anchors.get(&item.anchor_id) != Some(&1) {
            return Err(DocxTargetError::MissingReference(item.anchor_id.clone()));
        }
    }
    for item in &skeleton.fixed_occurrences {
        if inventory.fixed.get(&item.occurrence_id) != Some(&1) {
            return Err(DocxTargetError::MissingReference(
                item.occurrence_id.clone(),
            ));
        }
    }
    Ok(())
}

/// Fixed semantic containers keep their position: every movable sibling
/// records how many of them precede it. Children of a hyperlink inherit the
/// hyperlink's count (the hyperlink is transparent for movement); Runs and
/// fixed semantic containers start their own count. Codes inside a Run are
/// not sibling-level movables and are skipped.
fn partition_map(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetNodeV1],
    inherited: usize,
    in_run: bool,
    out: &mut HashMap<String, usize>,
) {
    let mut seen = inherited;
    for node in nodes {
        match node {
            DocxTargetNodeV1::Container {
                container_id,
                kind,
                children,
            } => {
                out.insert(container_id.clone(), seen);
                let fixed = skeleton.container(container_id).is_some_and(|item| {
                    item.movement == DocxTargetContainerMovementV1::FixedSemanticBoundary
                });
                match kind {
                    DocxTargetContainerKindV1::Hyperlink => {
                        partition_map(skeleton, children, seen, false, out)
                    }
                    DocxTargetContainerKindV1::Run => {
                        partition_map(skeleton, children, 0, true, out)
                    }
                    _ => partition_map(skeleton, children, 0, false, out),
                }
                if fixed {
                    seen += 1;
                }
            }
            DocxTargetNodeV1::OpaqueCode { code_id, .. } if !in_run => {
                out.insert(code_id.clone(), seen);
            }
            _ => {}
        }
    }
}

fn flatten_boundaries(
    nodes: &[DocxTargetNodeV1],
    fixed_code: &dyn Fn(&str) -> bool,
    out: &mut Vec<DocxTargetBoundaryIdV1>,
) {
    for node in nodes {
        if let Some(boundary) = zone_boundary(node, fixed_code) {
            out.push(boundary);
        }
        if let DocxTargetNodeV1::Container { children, .. } = node {
            flatten_boundaries(children, fixed_code, out);
        }
    }
}

fn verify_nodes(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetNodeV1],
    parent: Option<&DocxTargetContainerV1>,
    context: &ZoneContext,
    inventory: &mut GraphInventory,
) -> Result<(), DocxTargetError> {
    let fixed_code = is_fixed_code(skeleton);
    let boundaries: Vec<_> = nodes
        .iter()
        .map(|node| zone_boundary(node, &fixed_code))
        .collect();
    let parent_id = parent.map(|item| item.container_id.as_str());
    let mut previous_was_text = false;
    for (index, node) in nodes.iter().enumerate() {
        let zone = sibling_zone(seed(skeleton), context, &boundaries, index)?;
        match node {
            DocxTargetNodeV1::Container {
                container_id,
                kind,
                children,
            } => {
                previous_was_text = false;
                let item = skeleton
                    .container(container_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(container_id.clone()))?;
                if item.kind != *kind {
                    return Err(DocxTargetError::ReferenceKindMismatch(container_id.clone()));
                }
                bump(&mut inventory.containers, container_id)?;
                let zone =
                    zone.ok_or_else(|| DocxTargetError::UnsupportedMovement(container_id.clone()))?;
                match kind {
                    DocxTargetContainerKindV1::Run => {
                        if parent.is_some_and(|value| value.kind == DocxTargetContainerKindV1::Run)
                        {
                            return Err(DocxTargetError::InvalidContainerParent(
                                "Runs cannot nest".into(),
                            ));
                        }
                    }
                    DocxTargetContainerKindV1::Hyperlink => {
                        if parent.is_some_and(|value| {
                            matches!(
                                value.kind,
                                DocxTargetContainerKindV1::Hyperlink
                                    | DocxTargetContainerKindV1::Run
                            )
                        }) {
                            return Err(DocxTargetError::InvalidContainerParent(
                                "hyperlinks cannot nest or enter a Run".into(),
                            ));
                        }
                    }
                    _ => {
                        let expected = match &item.source_parent {
                            DocxTargetContainerParentV1::Paragraph => None,
                            DocxTargetContainerParentV1::Container(id) => Some(id.as_str()),
                        };
                        if parent_id != expected {
                            return Err(DocxTargetError::InvalidContainerParent(
                                container_id.clone(),
                            ));
                        }
                    }
                }
                if item.movement_zone_id != zone.zone_id {
                    return Err(DocxTargetError::UnsupportedMovement(container_id.clone()));
                }
                let child_context = match kind {
                    DocxTargetContainerKindV1::Hyperlink => ZoneContext {
                        parent_path: item.node_path.clone(),
                        semantic_parent: context.semantic_parent.clone(),
                        hyperlink_zone: Some(zone.zone_id.clone()),
                    },
                    DocxTargetContainerKindV1::Run => ZoneContext {
                        parent_path: item.node_path.clone(),
                        semantic_parent: DocxTargetMovementZoneParentV1::Run(container_id.clone()),
                        hyperlink_zone: None,
                    },
                    _ => ZoneContext {
                        parent_path: item.node_path.clone(),
                        semantic_parent: DocxTargetMovementZoneParentV1::FixedSemanticContainer(
                            container_id.clone(),
                        ),
                        hyperlink_zone: None,
                    },
                };
                verify_nodes(skeleton, children, Some(item), &child_context, inventory)?;
                if *kind == DocxTargetContainerKindV1::Hyperlink
                    && !contains_rendered_run(skeleton, children)
                {
                    return Err(DocxTargetError::InvalidContainerParent(
                        "edited hyperlink has no rendered Run".into(),
                    ));
                }
            }
            DocxTargetNodeV1::Text {
                destination_run_id,
                destination_text_interval_id,
                text,
            } => {
                if previous_was_text {
                    return Err(DocxTargetError::NonCanonicalTargetGraph);
                }
                previous_was_text = true;
                let run = parent
                    .filter(|item| item.kind == DocxTargetContainerKindV1::Run)
                    .ok_or_else(|| {
                        DocxTargetError::InvalidContainerParent(
                            "target text is outside a Run".into(),
                        )
                    })?;
                if destination_run_id != &run.container_id {
                    return Err(DocxTargetError::InvalidContainerParent(
                        destination_run_id.clone(),
                    ));
                }
                if destination_text_interval_id.is_empty() {
                    return Err(DocxTargetError::AmbiguousTextPlacement);
                }
                if !skeleton
                    .run_shells
                    .get(&run.container_id)
                    .is_some_and(|shell| shell.writable)
                {
                    return Err(DocxTargetError::InvalidContainerParent(format!(
                        "Run {} has no writable text shell",
                        run.container_id
                    )));
                }
                if !is_valid_xml_text(text) {
                    return Err(DocxTargetError::InvalidXmlCharacter);
                }
            }
            DocxTargetNodeV1::OpaqueCode { code_id, kind } => {
                previous_was_text = false;
                let item = skeleton
                    .opaque(code_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(code_id.clone()))?;
                if item.kind != *kind {
                    return Err(DocxTargetError::ReferenceKindMismatch(code_id.clone()));
                }
                bump(&mut inventory.opaque, code_id)?;
                let in_source_parent = parent_id == item.source_parent_id.as_deref();
                match item.placement {
                    DocxTargetOpaquePlacementV1::RunContent => {
                        if !in_source_parent {
                            return Err(
                                if item.carrier_run_id.is_none()
                                    && super::skeleton::is_movable_point_kind(item.kind)
                                {
                                    DocxTargetError::UnsupportedPointCodeCarrier(code_id.clone())
                                } else {
                                    DocxTargetError::InvalidContainerParent(code_id.clone())
                                },
                            );
                        }
                    }
                    DocxTargetOpaquePlacementV1::MovablePointCode => {
                        if !in_source_parent {
                            if parent
                                .is_some_and(|value| value.kind == DocxTargetContainerKindV1::Run)
                            {
                                return Err(DocxTargetError::InvalidContainerParent(
                                    code_id.clone(),
                                ));
                            }
                            let zone = zone.as_ref().ok_or_else(|| {
                                DocxTargetError::UnsupportedMovement(code_id.clone())
                            })?;
                            if item.movement_zone_id.as_deref() != Some(zone.zone_id.as_str()) {
                                return Err(DocxTargetError::UnsupportedMovement(code_id.clone()));
                            }
                        }
                    }
                    DocxTargetOpaquePlacementV1::ParagraphContent => {
                        if !in_source_parent {
                            return Err(DocxTargetError::InvalidContainerParent(code_id.clone()));
                        }
                        let zone = zone
                            .as_ref()
                            .ok_or_else(|| DocxTargetError::UnsupportedMovement(code_id.clone()))?;
                        if item.movement_zone_id.as_deref() != Some(zone.zone_id.as_str()) {
                            return Err(DocxTargetError::UnsupportedMovement(code_id.clone()));
                        }
                    }
                    DocxTargetOpaquePlacementV1::FixedSourcePosition => {
                        if !in_source_parent {
                            return Err(DocxTargetError::UnsupportedMovement(code_id.clone()));
                        }
                        inventory
                            .boundary_sequence
                            .push(DocxTargetBoundaryIdV1::OpaqueCode(code_id.clone()));
                    }
                }
            }
            DocxTargetNodeV1::FixedAnchor { anchor_id, role } => {
                previous_was_text = false;
                let item = skeleton
                    .anchor(anchor_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(anchor_id.clone()))?;
                if item.role != *role {
                    return Err(DocxTargetError::ReferenceKindMismatch(anchor_id.clone()));
                }
                if parent_id != item.source_parent_id.as_deref() {
                    return Err(DocxTargetError::UnsupportedMovement(anchor_id.clone()));
                }
                bump(&mut inventory.anchors, anchor_id)?;
                inventory
                    .boundary_sequence
                    .push(DocxTargetBoundaryIdV1::Anchor(anchor_id.clone()));
            }
            DocxTargetNodeV1::FixedOccurrence { occurrence_id } => {
                previous_was_text = false;
                let item = skeleton
                    .fixed_occurrence(occurrence_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(occurrence_id.clone()))?;
                if parent_id != item.source_parent_id.as_deref() {
                    return Err(DocxTargetError::UnsupportedFixedOccurrenceTopology(
                        occurrence_id.clone(),
                    ));
                }
                bump(&mut inventory.fixed, occurrence_id)?;
                inventory
                    .boundary_sequence
                    .push(DocxTargetBoundaryIdV1::FixedOccurrence(
                        occurrence_id.clone(),
                    ));
            }
        }
    }
    Ok(())
}

fn contains_rendered_run(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetNodeV1],
) -> bool {
    nodes.iter().any(|node| match node {
        DocxTargetNodeV1::Container {
            kind: DocxTargetContainerKindV1::Run,
            ..
        } => true,
        DocxTargetNodeV1::OpaqueCode { code_id, .. } => skeleton
            .opaque(code_id)
            .is_some_and(|item| item.placement == DocxTargetOpaquePlacementV1::MovablePointCode),
        _ => false,
    })
}

// ---------------------------------------------------------------------------
// Namespace closure
// ---------------------------------------------------------------------------

/// A verified declaration patch for one moved or cloned wrapper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DocxNamespaceClosurePatchV1 {
    pub(super) wrapper_source_id: String,
    pub(super) destination_parent: DocxTargetContainerParentV1,
    pub(super) ordered_declarations: Vec<(Option<String>, String)>,
    pub(super) rendered_open_sha256: String,
}

pub(super) struct Closure {
    pub(super) open: Vec<u8>,
    pub(super) child_scope: NamespaceScope,
    pub(super) patch: Option<DocxNamespaceClosurePatchV1>,
}

fn binding<'a>(scope: &'a NamespaceScope, prefix: &Option<String>) -> &'a str {
    scope.get(prefix).map(String::as_str).unwrap_or("")
}

fn payload_dependencies_satisfied(
    payload: &RawPayload,
    scope: &NamespaceScope,
) -> Result<(), DocxTargetError> {
    if payload.scope_locked && payload.source_scope != *scope {
        return Err(DocxTargetError::NamespaceClosureConflict(
            "unclassified namespace-sensitive value outside its source scope".into(),
        ));
    }
    for dependency in &payload.dependencies {
        let prefix = prefix_key(&dependency.prefix);
        if binding(scope, &prefix) != dependency.namespace_uri {
            return Err(DocxTargetError::NamespaceClosureConflict(format!(
                "raw payload needs {:?} bound to {}",
                prefix, dependency.namespace_uri
            )));
        }
    }
    Ok(())
}

fn prefix_key(prefix: &DocxNamespacePrefixV1) -> Option<String> {
    match prefix {
        DocxNamespacePrefixV1::Default => None,
        DocxNamespacePrefixV1::Named(prefix) => Some(prefix.clone()),
    }
}

/// Compute the destination scope closure for one wrapper: satisfied
/// dependencies need nothing; the rest are declared on the copied start tag
/// when the closed rules prove shadowing safe.
pub(super) fn close_namespaces(
    wrapper_source_id: &str,
    destination_parent: DocxTargetContainerParentV1,
    template: &ContainerTemplate,
    dependencies: &[DocxNamespaceDependencyV1],
    raw_children: &[&RawPayload],
    destination: &NamespaceScope,
) -> Result<Closure, DocxTargetError> {
    if template.scope_locked && template.source_scope != *destination {
        return Err(DocxTargetError::NamespaceClosureConflict(format!(
            "{wrapper_source_id} carries an unclassified namespace-sensitive value"
        )));
    }
    let mut required: NamespaceScope = NamespaceScope::new();
    let mut all: Vec<&DocxNamespaceDependencyV1> = dependencies.iter().collect();
    for payload in raw_children {
        if payload.scope_locked && payload.source_scope != *destination {
            return Err(DocxTargetError::NamespaceClosureConflict(
                "raw child carries an unclassified namespace-sensitive value".into(),
            ));
        }
        all.extend(payload.dependencies.iter());
    }
    for dependency in all {
        let prefix = prefix_key(&dependency.prefix);
        if let Some(existing) = required.get(&prefix) {
            if existing != &dependency.namespace_uri {
                return Err(DocxTargetError::NamespaceClosureConflict(format!(
                    "prefix {prefix:?} is required with two namespaces"
                )));
            }
        }
        required.insert(prefix, dependency.namespace_uri.clone());
    }
    let mut declarations: Vec<(Option<String>, String)> = Vec::new();
    for (prefix, uri) in &required {
        if let Some(local) = template.local_namespaces.get(prefix) {
            if local != uri {
                return Err(DocxTargetError::NamespaceClosureConflict(format!(
                    "{wrapper_source_id} declares {prefix:?} locally with another namespace"
                )));
            }
            continue;
        }
        if binding(destination, prefix) == uri {
            continue;
        }
        if matches!(prefix.as_deref(), Some("xml" | "xmlns")) {
            return Err(DocxTargetError::NamespaceClosureConflict(
                "reserved prefix cannot be rebound".into(),
            ));
        }
        declarations.push((prefix.clone(), uri.clone()));
    }
    // BTreeMap iteration already sorts the default declaration first.
    let mut open = template.open.clone();
    let patch = if declarations.is_empty() {
        None
    } else {
        let close = open.iter().rposition(|byte| *byte == b'>').ok_or_else(|| {
            DocxTargetError::NamespaceClosureConflict("wrapper has no close delimiter".into())
        })?;
        let insert = if close > 0 && open[close - 1] == b'/' {
            close - 1
        } else {
            close
        };
        let mut rendered = Vec::new();
        for (prefix, uri) in &declarations {
            match prefix {
                None => rendered.extend_from_slice(b" xmlns=\""),
                Some(prefix) => {
                    rendered.extend_from_slice(b" xmlns:");
                    rendered.extend_from_slice(prefix.as_bytes());
                    rendered.extend_from_slice(b"=\"");
                }
            }
            rendered.extend_from_slice(escape_xml_attribute(uri).as_bytes());
            rendered.push(b'"');
        }
        open.splice(insert..insert, rendered);
        Some(DocxNamespaceClosurePatchV1 {
            wrapper_source_id: wrapper_source_id.to_owned(),
            destination_parent,
            ordered_declarations: declarations.clone(),
            rendered_open_sha256: sha256(&open),
        })
    };
    let mut child_scope = destination.clone();
    for (prefix, uri) in &template.local_namespaces {
        child_scope.insert(prefix.clone(), uri.clone());
    }
    for (prefix, uri) in declarations {
        child_scope.insert(prefix, uri);
    }
    Ok(Closure {
        open,
        child_scope,
        patch,
    })
}

fn escape_xml_attribute(value: &str) -> String {
    value.chars().fold(String::new(), |mut out, ch| {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
        out
    })
}

/// Raw payloads that a container (or the paragraph) copies as direct
/// children in the target tree.
pub(super) fn raw_children<'a>(
    skeleton: &'a VerifiedDocxTargetSkeletonV1,
    parent_id: Option<&str>,
    nodes: &[DocxTargetNodeV1],
) -> Result<Vec<&'a RawPayload>, DocxTargetError> {
    let mut out = Vec::new();
    for node in nodes {
        match node {
            DocxTargetNodeV1::OpaqueCode { code_id, .. } => {
                let item = skeleton
                    .opaque(code_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(code_id.clone()))?;
                // A detached carrier closes its own scope.
                if parent_id == item.source_parent_id.as_deref() {
                    out.push(skeleton.opaque_payloads.get(code_id).ok_or_else(|| {
                        DocxTargetError::SourceCoverageMismatch(format!(
                            "missing code payload {code_id}"
                        ))
                    })?);
                }
            }
            DocxTargetNodeV1::FixedAnchor { anchor_id, .. } => {
                out.push(skeleton.anchor_payloads.get(anchor_id).ok_or_else(|| {
                    DocxTargetError::SourceCoverageMismatch(format!(
                        "missing anchor payload {anchor_id}"
                    ))
                })?);
            }
            DocxTargetNodeV1::FixedOccurrence { occurrence_id } => {
                out.push(skeleton.fixed_payloads.get(occurrence_id).ok_or_else(|| {
                    DocxTargetError::SourceCoverageMismatch(format!(
                        "missing fixed payload {occurrence_id}"
                    ))
                })?);
            }
            _ => {}
        }
    }
    Ok(out)
}

/// Closure for a container placed at `destination`.
pub(super) fn container_closure(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    container_id: &str,
    parent_id: Option<&str>,
    children: &[DocxTargetNodeV1],
    destination: &NamespaceScope,
) -> Result<Closure, DocxTargetError> {
    let catalog = skeleton
        .container(container_id)
        .ok_or_else(|| DocxTargetError::UnknownReference(container_id.into()))?;
    let template = skeleton
        .container_templates
        .get(container_id)
        .ok_or_else(|| {
            DocxTargetError::SourceCoverageMismatch(format!("missing wrapper {container_id}"))
        })?;
    let raw = raw_children(skeleton, Some(container_id), children)?;
    close_namespaces(
        container_id,
        parent_id.map_or(DocxTargetContainerParentV1::Paragraph, |id| {
            DocxTargetContainerParentV1::Container(id.into())
        }),
        template,
        &catalog.namespace_dependencies,
        &raw,
        destination,
    )
}

/// Closure for a detached point-code carrier placed at `destination`.
pub(super) fn carrier_closure(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    code_id: &str,
    parent_id: Option<&str>,
    destination: &NamespaceScope,
) -> Result<Closure, DocxTargetError> {
    let item = skeleton
        .opaque(code_id)
        .ok_or_else(|| DocxTargetError::UnknownReference(code_id.into()))?;
    let run_id = item
        .carrier_run_id
        .as_deref()
        .ok_or_else(|| DocxTargetError::UnsupportedPointCodeCarrier(code_id.into()))?;
    let run = skeleton
        .container(run_id)
        .ok_or_else(|| DocxTargetError::UnsupportedPointCodeCarrier(code_id.into()))?;
    let template = skeleton
        .container_templates
        .get(run_id)
        .ok_or_else(|| DocxTargetError::UnsupportedPointCodeCarrier(code_id.into()))?;
    let payload = skeleton
        .opaque_payloads
        .get(code_id)
        .ok_or_else(|| DocxTargetError::UnsupportedPointCodeCarrier(code_id.into()))?;
    close_namespaces(
        run_id,
        parent_id.map_or(DocxTargetContainerParentV1::Paragraph, |id| {
            DocxTargetContainerParentV1::Container(id.into())
        }),
        template,
        &run.namespace_dependencies,
        &[payload],
        destination,
    )
}

/// Walk a validated tree computing every closure. Returns the patches a
/// writer would apply; any failure is `NamespaceClosureConflict` before a
/// write plan exists.
pub(super) fn namespace_closure_patches(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetNodeV1],
) -> Result<Vec<DocxNamespaceClosurePatchV1>, DocxTargetError> {
    let mut patches = Vec::new();
    closure_walk(
        skeleton,
        nodes,
        None,
        &skeleton.paragraph_scope,
        &mut patches,
    )?;
    Ok(patches)
}

fn closure_walk(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetNodeV1],
    parent_id: Option<&str>,
    scope: &NamespaceScope,
    patches: &mut Vec<DocxNamespaceClosurePatchV1>,
) -> Result<(), DocxTargetError> {
    for payload in raw_children(skeleton, parent_id, nodes)? {
        if parent_id.is_none() {
            // Paragraph scope is the source scope; prove it anyway.
            payload_dependencies_satisfied(payload, scope)?;
        }
    }
    for node in nodes {
        match node {
            DocxTargetNodeV1::Container {
                container_id,
                children,
                ..
            } => {
                let closure =
                    container_closure(skeleton, container_id, parent_id, children, scope)?;
                patches.extend(closure.patch);
                closure_walk(
                    skeleton,
                    children,
                    Some(container_id),
                    &closure.child_scope,
                    patches,
                )?;
            }
            DocxTargetNodeV1::OpaqueCode { code_id, .. } => {
                let item = skeleton
                    .opaque(code_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(code_id.clone()))?;
                if parent_id != item.source_parent_id.as_deref() {
                    let closure = carrier_closure(skeleton, code_id, parent_id, scope)?;
                    patches.extend(closure.patch);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Clear graph, digests, projection and authoring
// ---------------------------------------------------------------------------

pub(super) fn clear_graph(
    skeleton: &VerifiedDocxTargetSkeletonV1,
) -> Result<VerifiedDocxTargetGraphV1, DocxTargetError> {
    let mut nodes = skeleton.source_nodes.clone();
    remove_text(&mut nodes);
    verify_graph(skeleton, &nodes)?;
    let canonical = encode(skeleton, &nodes)?;
    Ok(VerifiedDocxTargetGraphV1 {
        canonical,
        nodes,
        plain_text: String::new(),
    })
}

fn remove_text(nodes: &mut Vec<DocxTargetNodeV1>) {
    nodes.retain(|node| !matches!(node, DocxTargetNodeV1::Text { .. }));
    for node in nodes {
        if let DocxTargetNodeV1::Container { children, .. } = node {
            remove_text(children);
        }
    }
}

pub(super) fn target_graph_digest(
    document_epoch: Uuid,
    segment_id: Uuid,
    source_graph_sha256: &str,
    target_skeleton_sha256: &str,
    target_present: bool,
    canonical: &str,
) -> Result<String, DocxTargetError> {
    let source = hex::decode(source_graph_sha256).map_err(|_| DocxTargetError::StaleSourceGraph)?;
    let skeleton =
        hex::decode(target_skeleton_sha256).map_err(|_| DocxTargetError::StaleTargetSkeleton)?;
    if source.len() != 32 {
        return Err(DocxTargetError::StaleSourceGraph);
    }
    if skeleton.len() != 32 {
        return Err(DocxTargetError::StaleTargetSkeleton);
    }
    let mut transcript = Vec::new();
    append_lp(&mut transcript, b"HOUSECAT-DOCX-TARGET-GRAPH");
    transcript.extend_from_slice(&1u64.to_be_bytes());
    append_lp(&mut transcript, document_epoch.as_bytes());
    append_lp(&mut transcript, segment_id.as_bytes());
    append_lp(&mut transcript, &source);
    append_lp(&mut transcript, &skeleton);
    transcript.push(u8::from(target_present));
    append_lp(&mut transcript, canonical.as_bytes());
    Ok(sha256(&transcript))
}

fn context_digest(
    context: &DocxTargetAuthoringContextV1,
    target_present: bool,
    canonical: &str,
) -> Result<String, DocxTargetError> {
    target_graph_digest(
        context.document_epoch,
        context.segment_id,
        &context.source_graph_sha256,
        &context.target_skeleton_sha256,
        target_present,
        canonical,
    )
}

fn validate_authoring_context(
    context: &DocxTargetAuthoringContextV1,
    skeleton: &VerifiedDocxTargetSkeletonV1,
) -> Result<(), DocxTargetError> {
    if context.document_epoch.is_nil() {
        return Err(DocxTargetError::StaleDocumentEpoch);
    }
    if context.source_graph_sha256 != skeleton.source_graph_sha256 {
        return Err(DocxTargetError::StaleSourceGraph);
    }
    if context.target_skeleton_sha256 != skeleton.target_skeleton_sha256 {
        return Err(DocxTargetError::StaleTargetSkeleton);
    }
    Ok(())
}

/// Read-only typed projection of the authoritative target pair for a
/// DOCX-bound unit. Dispatch is by the typed pair rule, never by sniffing.
pub fn project_docx_target_v1(
    context: &DocxTargetAuthoringContextV1,
    skeleton: &VerifiedDocxTargetSkeletonV1,
    state: &TargetState,
    limits: &DocxTargetCodecLimitsV1,
) -> Result<TargetContentProjection, DocxTargetError> {
    validate_authoring_context(context, skeleton)?;
    let state = DocxTargetStateV1::from_pair(&state.target, state.target_present)?;
    let (present, canonical, nodes, plain_text) = match state {
        DocxTargetStateV1::Absent => (false, String::new(), Vec::new(), String::new()),
        DocxTargetStateV1::PresentEmpty => {
            require_editable(skeleton)?;
            let graph = clear_graph(skeleton)?;
            (true, String::new(), graph.nodes, graph.plain_text)
        }
        DocxTargetStateV1::PresentGraph(fragment) => {
            let graph = decode_docx_target_fragment_v1(skeleton, fragment.as_bytes(), limits)?;
            (true, graph.canonical, graph.nodes, graph.plain_text)
        }
    };
    Ok(TargetContentProjection::DocxInline {
        present,
        plain_text,
        nodes,
        target_graph_sha256: context_digest(context, present, &canonical)?,
    })
}

/// Typed authoring: returns the canonical state for the checked edit service.
pub fn author_docx_target_v1(
    context: &DocxTargetAuthoringContextV1,
    skeleton: &VerifiedDocxTargetSkeletonV1,
    intent: DocxTargetIntentV1,
) -> Result<CanonicalDocxTargetStateV1, DocxTargetError> {
    validate_authoring_context(context, skeleton)?;
    let (target, target_present, plain_text) = match intent {
        DocxTargetIntentV1::Unset => (String::new(), false, String::new()),
        DocxTargetIntentV1::Clear => {
            require_editable(skeleton)?;
            clear_graph(skeleton)?;
            (String::new(), true, String::new())
        }
        DocxTargetIntentV1::Graph(draft) => {
            require_editable(skeleton)?;
            let mut nodes = resolve_draft(skeleton, &draft.roots)?;
            merge_adjacent_text(&mut nodes)?;
            let supplied = collect_intervals(&nodes);
            let run_paths = run_path_lookup(skeleton);
            annotate_text_intervals(seed(skeleton), &run_paths, &mut nodes)?;
            if supplied != collect_intervals(&nodes) {
                return Err(DocxTargetError::AmbiguousTextPlacement);
            }
            verify_graph(skeleton, &nodes)?;
            let canonical = encode(skeleton, &nodes)?;
            let plain = collect_plain_text(&nodes);
            (canonical, true, plain)
        }
    };
    let target_graph_sha256 = context_digest(context, target_present, &target)?;
    Ok(CanonicalDocxTargetStateV1 {
        target,
        target_present,
        plain_text,
        target_graph_sha256,
    })
}

fn collect_intervals(nodes: &[DocxTargetNodeV1]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for node in nodes {
        match node {
            DocxTargetNodeV1::Container { children, .. } => out.extend(collect_intervals(children)),
            DocxTargetNodeV1::Text {
                destination_run_id,
                destination_text_interval_id,
                ..
            } => out.push((
                destination_run_id.clone(),
                destination_text_interval_id.clone(),
            )),
            _ => {}
        }
    }
    out
}

/// Adjacent draft Text nodes in one Run are one canonical chunk. Their
/// supplied placement must agree, otherwise the draft is ambiguous.
fn merge_adjacent_text(nodes: &mut Vec<DocxTargetNodeV1>) -> Result<(), DocxTargetError> {
    let mut merged: Vec<DocxTargetNodeV1> = Vec::with_capacity(nodes.len());
    for node in nodes.drain(..) {
        match (merged.last_mut(), node) {
            (
                Some(DocxTargetNodeV1::Text {
                    destination_run_id: previous_run,
                    destination_text_interval_id: previous_interval,
                    text: previous,
                }),
                DocxTargetNodeV1::Text {
                    destination_run_id,
                    destination_text_interval_id,
                    text,
                },
            ) => {
                if *previous_run != destination_run_id
                    || *previous_interval != destination_text_interval_id
                {
                    return Err(DocxTargetError::AmbiguousTextPlacement);
                }
                previous.push_str(&text);
            }
            (_, mut node) => {
                if let DocxTargetNodeV1::Container { children, .. } = &mut node {
                    merge_adjacent_text(children)?;
                }
                merged.push(node);
            }
        }
    }
    *nodes = merged;
    Ok(())
}

fn resolve_draft(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetDraftNodeV1],
) -> Result<Vec<DocxTargetNodeV1>, DocxTargetError> {
    nodes
        .iter()
        .map(|node| match node {
            DocxTargetDraftNodeV1::Container {
                container_id,
                children,
            } => {
                let item = skeleton
                    .container(container_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(container_id.clone()))?;
                Ok(DocxTargetNodeV1::Container {
                    container_id: container_id.clone(),
                    kind: item.kind,
                    children: resolve_draft(skeleton, children)?,
                })
            }
            DocxTargetDraftNodeV1::Text {
                destination_run_id,
                destination_text_interval_id,
                text,
            } => {
                if !is_valid_xml_text(text) {
                    return Err(DocxTargetError::InvalidXmlCharacter);
                }
                Ok(DocxTargetNodeV1::Text {
                    destination_run_id: destination_run_id.clone(),
                    destination_text_interval_id: destination_text_interval_id.clone(),
                    text: text.clone(),
                })
            }
            DocxTargetDraftNodeV1::OpaqueCode { code_id } => {
                let item = skeleton
                    .opaque(code_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(code_id.clone()))?;
                Ok(DocxTargetNodeV1::OpaqueCode {
                    code_id: code_id.clone(),
                    kind: item.kind,
                })
            }
            DocxTargetDraftNodeV1::FixedAnchor { anchor_id } => {
                let item = skeleton
                    .anchor(anchor_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(anchor_id.clone()))?;
                Ok(DocxTargetNodeV1::FixedAnchor {
                    anchor_id: anchor_id.clone(),
                    role: item.role.clone(),
                })
            }
            DocxTargetDraftNodeV1::FixedOccurrence { occurrence_id } => {
                skeleton
                    .fixed_occurrence(occurrence_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(occurrence_id.clone()))?;
                Ok(DocxTargetNodeV1::FixedOccurrence {
                    occurrence_id: occurrence_id.clone(),
                })
            }
        })
        .collect()
}

/// Convert a typed tree into a draft (used by plain authoring and tests).
pub(super) fn nodes_to_draft(nodes: &[DocxTargetNodeV1]) -> Vec<DocxTargetDraftNodeV1> {
    nodes
        .iter()
        .map(|node| match node {
            DocxTargetNodeV1::Container {
                container_id,
                children,
                ..
            } => DocxTargetDraftNodeV1::Container {
                container_id: container_id.clone(),
                children: nodes_to_draft(children),
            },
            DocxTargetNodeV1::Text {
                destination_run_id,
                destination_text_interval_id,
                text,
            } => DocxTargetDraftNodeV1::Text {
                destination_run_id: destination_run_id.clone(),
                destination_text_interval_id: destination_text_interval_id.clone(),
                text: text.clone(),
            },
            DocxTargetNodeV1::OpaqueCode { code_id, .. } => DocxTargetDraftNodeV1::OpaqueCode {
                code_id: code_id.clone(),
            },
            DocxTargetNodeV1::FixedAnchor { anchor_id, .. } => DocxTargetDraftNodeV1::FixedAnchor {
                anchor_id: anchor_id.clone(),
            },
            DocxTargetNodeV1::FixedOccurrence { occurrence_id } => {
                DocxTargetDraftNodeV1::FixedOccurrence {
                    occurrence_id: occurrence_id.clone(),
                }
            }
        })
        .collect()
}

/// Plain-string authoring with explicit placement. There is no first-Run,
/// first-gap or before/after-code heuristic.
pub fn author_docx_plain_target_v1(
    context: &DocxTargetAuthoringContextV1,
    skeleton: &VerifiedDocxTargetSkeletonV1,
    text: &str,
    placement: DocxPlainTextPlacementV1,
) -> Result<CanonicalDocxTargetStateV1, DocxTargetError> {
    validate_authoring_context(context, skeleton)?;
    require_editable(skeleton)?;
    if !is_valid_xml_text(text) {
        return Err(DocxTargetError::InvalidXmlCharacter);
    }
    let writable = skeleton.writable_text_intervals();
    let interval = match placement {
        DocxPlainTextPlacementV1::OnlyWritableTextInterval => match writable.as_slice() {
            [only] => (*only).clone(),
            _ => return Err(DocxTargetError::AmbiguousTextPlacement),
        },
        DocxPlainTextPlacementV1::ExactTextInterval { interval_id } => writable
            .iter()
            .find(|item| item.interval_id == interval_id)
            .map(|item| (*item).clone())
            .ok_or(DocxTargetError::AmbiguousTextPlacement)?,
    };
    let mut nodes = skeleton.source_nodes.clone();
    remove_text(&mut nodes);
    if !insert_interval_text(&mut nodes, &interval, text) {
        return Err(DocxTargetError::AmbiguousTextPlacement);
    }
    let draft = nodes_to_draft(&nodes);
    author_docx_target_v1(
        context,
        skeleton,
        DocxTargetIntentV1::Graph(DocxTargetGraphDraftV1 { roots: draft }),
    )
}

fn insert_interval_text(
    nodes: &mut [DocxTargetNodeV1],
    interval: &DocxTargetTextIntervalV1,
    value: &str,
) -> bool {
    for node in nodes.iter_mut() {
        let DocxTargetNodeV1::Container {
            container_id,
            kind,
            children,
        } = node
        else {
            continue;
        };
        if *kind == DocxTargetContainerKindV1::Run && *container_id == interval.source_run_id {
            let position = match &interval.left_boundary {
                None => 0,
                Some(left) => match children
                    .iter()
                    .position(|child| interval_boundary(child).as_ref() == Some(left))
                {
                    Some(index) => index + 1,
                    None => return false,
                },
            };
            let right_ok = match &interval.right_boundary {
                None => children[position..]
                    .iter()
                    .all(|child| interval_boundary(child).is_none()),
                Some(right) => children
                    .get(position)
                    .is_some_and(|child| interval_boundary(child).as_ref() == Some(right)),
            };
            if !right_ok {
                return false;
            }
            children.insert(
                position,
                DocxTargetNodeV1::Text {
                    destination_run_id: interval.source_run_id.clone(),
                    destination_text_interval_id: interval.interval_id.clone(),
                    text: value.into(),
                },
            );
            return true;
        }
        if insert_interval_text(children, interval, value) {
            return true;
        }
    }
    false
}
