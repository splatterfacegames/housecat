//! Complete-file target coverage, paragraph rendering, staged validation
//! and atomic publication.

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Write};
use std::ops::Range;
use std::path::Path;

use roxmltree::Node;
use zip::{ZipArchive, ZipWriter};

use super::super::{
    escape_xml_text, needs_xml_space_preserve, sha256, DocxParagraphItemV1, DocxPreservedDocument,
};
use super::codec::{
    carrier_closure, clear_graph, container_closure, decode_docx_target_fragment_v1,
    require_editable, target_graph_digest,
};
use super::skeleton::{anchor_description, expanded_path, is_word, parse_part, ElementIndex};
use super::*;

pub(super) fn verify_target_coverage(
    document: &DocxPreservedDocument,
    skeletons: &VerifiedDocxTargetSkeletonSetV1,
    document_epoch: Uuid,
    snapshots: &[DocxSegmentTargetSnapshotV1],
    limits: DocxTargetCodecLimitsV1,
) -> Result<VerifiedDocxTargetCoverageV1, DocxTargetError> {
    if skeletons.package_sha256 != document.package_sha256 {
        return Err(DocxTargetError::WrongFile);
    }
    if document_epoch.is_nil() {
        return Err(DocxTargetError::StaleDocumentEpoch);
    }
    if snapshots.len() != skeletons.units.len() {
        return Err(DocxTargetError::TargetCoverageMismatch(format!(
            "expected {} target units, got {}",
            skeletons.units.len(),
            snapshots.len()
        )));
    }
    let mut seen_units = HashSet::with_capacity(snapshots.len());
    let mut seen_segments = HashSet::with_capacity(snapshots.len());
    let mut verified = Vec::with_capacity(snapshots.len());
    for (index, skeleton) in skeletons.units.iter().enumerate() {
        let snapshot = snapshots
            .iter()
            .find(|candidate| {
                candidate.part_uri == skeleton.part_uri
                    && candidate.paragraph_path == skeleton.paragraph_path
            })
            .ok_or_else(|| {
                DocxTargetError::TargetCoverageMismatch(format!(
                    "missing target unit {} {}",
                    skeleton.part_uri, skeleton.paragraph_path
                ))
            })?;
        if !seen_units.insert((snapshot.part_uri.as_str(), snapshot.paragraph_path.as_str())) {
            return Err(DocxTargetError::TargetCoverageMismatch(
                "duplicate target unit".into(),
            ));
        }
        if !seen_segments.insert(snapshot.segment_id) {
            return Err(DocxTargetError::TargetCoverageMismatch(
                "duplicate segment identity".into(),
            ));
        }
        if snapshot.segment_index != index {
            return Err(DocxTargetError::TargetCoverageMismatch(format!(
                "segment index {} does not match unit ordinal {index}",
                snapshot.segment_index
            )));
        }
        if snapshot.source_graph_sha256 != skeleton.source_graph_sha256 {
            return Err(DocxTargetError::StaleSourceGraph);
        }
        if snapshot.target_skeleton_sha256 != skeleton.target_skeleton_sha256 {
            return Err(DocxTargetError::StaleTargetSkeleton);
        }
        let state = DocxTargetStateV1::from_pair(&snapshot.target, snapshot.target_present)?;
        let graph = match &state {
            DocxTargetStateV1::Absent => None,
            DocxTargetStateV1::PresentEmpty => {
                require_editable(skeleton)?;
                Some(clear_graph(skeleton)?)
            }
            DocxTargetStateV1::PresentGraph(fragment) => Some(decode_docx_target_fragment_v1(
                skeleton,
                fragment.as_bytes(),
                &limits,
            )?),
        };
        let canonical = match &state {
            DocxTargetStateV1::PresentGraph(fragment) => fragment.as_str(),
            _ => "",
        };
        let target_graph_sha256 = target_graph_digest(
            document_epoch,
            snapshot.segment_id,
            &skeleton.source_graph_sha256,
            &skeleton.target_skeleton_sha256,
            state.present(),
            canonical,
        )?;
        verified.push(VerifiedTargetUnit {
            skeleton_index: index,
            segment_id: snapshot.segment_id,
            segment_revision: snapshot.segment_revision,
            state,
            graph,
            target_graph_sha256,
        });
    }
    Ok(VerifiedDocxTargetCoverageV1 {
        package_sha256: document.package_sha256.clone(),
        document_epoch,
        units: verified,
    })
}

/// Units whose verified render tree differs from the source arrangement.
fn changed_units<'a>(
    skeletons: &'a VerifiedDocxTargetSkeletonSetV1,
    coverage: &'a VerifiedDocxTargetCoverageV1,
) -> Result<
    Vec<(
        &'a VerifiedDocxTargetSkeletonV1,
        &'a VerifiedDocxTargetGraphV1,
    )>,
    DocxTargetError,
> {
    let mut out = Vec::new();
    for unit in &coverage.units {
        let skeleton = skeletons.units.get(unit.skeleton_index).ok_or_else(|| {
            DocxTargetError::TargetCoverageMismatch("write plan skeleton index is invalid".into())
        })?;
        let Some(graph) = unit.graph.as_ref() else {
            continue;
        };
        if graph.canonical != skeleton.source_canonical {
            out.push((skeleton, graph));
        }
    }
    Ok(out)
}

pub(super) fn prepare_export(
    lease: &DocxExportLease,
    skeletons: &VerifiedDocxTargetSkeletonSetV1,
    coverage: VerifiedDocxTargetCoverageV1,
) -> Result<VerifiedDocxWritePlanV1, DocxTargetError> {
    if lease.package_sha256 != coverage.package_sha256
        || skeletons.package_sha256 != coverage.package_sha256
    {
        return Err(DocxTargetError::WrongFile);
    }
    if lease.document_epoch != coverage.document_epoch {
        return Err(DocxTargetError::StaleDocumentEpoch);
    }
    if coverage.units.len() != skeletons.units.len() {
        return Err(DocxTargetError::TargetCoverageMismatch(
            "DOCX target write witnesses do not match".into(),
        ));
    }
    let changed = changed_units(skeletons, &coverage)?
        .into_iter()
        .map(|(skeleton, graph)| {
            let index = skeletons
                .units
                .iter()
                .position(|unit| std::ptr::eq(unit, skeleton))
                .expect("changed unit comes from this skeleton set");
            (index, graph.clone())
        })
        .collect();
    Ok(VerifiedDocxWritePlanV1 {
        package_sha256: coverage.package_sha256.clone(),
        document_epoch: coverage.document_epoch,
        changed,
        witnesses: coverage
            .units
            .iter()
            .map(|unit| DocxTargetUnitWitnessV1 {
                segment_id: unit.segment_id,
                segment_revision: unit.segment_revision,
                target_graph_sha256: unit.target_graph_sha256.clone(),
            })
            .collect(),
    })
}

fn plan_units<'a>(
    skeletons: &'a VerifiedDocxTargetSkeletonSetV1,
    plan: &'a VerifiedDocxWritePlanV1,
) -> Result<
    Vec<(
        &'a VerifiedDocxTargetSkeletonV1,
        &'a VerifiedDocxTargetGraphV1,
    )>,
    DocxTargetError,
> {
    plan.changed
        .iter()
        .map(|(index, graph)| {
            skeletons
                .units
                .get(*index)
                .map(|skeleton| (skeleton, graph))
                .ok_or_else(|| {
                    DocxTargetError::TargetCoverageMismatch(
                        "write plan skeleton index is invalid".into(),
                    )
                })
        })
        .collect()
}

pub(super) fn render_export(
    document: &DocxPreservedDocument,
    skeletons: &VerifiedDocxTargetSkeletonSetV1,
    plan: &VerifiedDocxWritePlanV1,
    staged_destination: &Path,
) -> Result<DocxStagedOutputV1, DocxTargetError> {
    if plan.package_sha256 != document.package_sha256
        || skeletons.package_sha256 != document.package_sha256
    {
        return Err(DocxTargetError::WrongFile);
    }
    let changed = plan_units(skeletons, plan)?;
    let bytes = if changed.is_empty() {
        document.original_package.clone()
    } else {
        render_package(document, &changed)?
    };
    validate_target_output(document, &changed, &bytes)?;
    let mut staged = std::fs::File::create(staged_destination)?;
    staged.write_all(&bytes)?;
    staged.flush()?;
    staged.sync_all()?;
    drop(staged);
    let reopened = std::fs::read(staged_destination)?;
    if reopened != bytes {
        return Err(DocxTargetError::OutputValidationFailed(
            "staged bytes differ from rendered bytes".into(),
        ));
    }
    validate_target_output(document, &changed, &reopened)?;
    Ok(DocxStagedOutputV1 {
        package_sha256: plan.package_sha256.clone(),
        document_epoch: plan.document_epoch,
        staged_path: staged_destination.to_path_buf(),
        output_package_sha256: sha256(&bytes),
        byte_length: bytes.len() as u64,
        changed_paragraph_count: changed.len(),
        witnesses: plan.witnesses.clone(),
    })
}

pub(super) fn publish_export(
    lease: &DocxExportLease,
    document: &DocxPreservedDocument,
    skeletons: &VerifiedDocxTargetSkeletonSetV1,
    staged: DocxStagedOutputV1,
    destination: &Path,
) -> Result<DocxExportReceiptV1, DocxTargetError> {
    if lease.package_sha256 != staged.package_sha256
        || staged.package_sha256 != document.package_sha256
        || skeletons.package_sha256 != document.package_sha256
    {
        return Err(DocxTargetError::WrongFile);
    }
    if lease.document_epoch != staged.document_epoch {
        return Err(DocxTargetError::StaleDocumentEpoch);
    }
    let bytes = std::fs::read(&staged.staged_path)?;
    if sha256(&bytes) != staged.output_package_sha256 {
        return Err(DocxTargetError::OutputValidationFailed(
            "staged package changed after rendering".into(),
        ));
    }
    if staged.changed_paragraph_count == 0 {
        if bytes != document.original_package {
            return Err(DocxTargetError::OutputValidationFailed(
                "no-op export changed package bytes".into(),
            ));
        }
    } else if DocxPreservedDocument::parse(&bytes, document.limits).is_err() {
        return Err(DocxTargetError::OutputValidationFailed(
            "staged package does not reopen".into(),
        ));
    }
    std::fs::rename(&staged.staged_path, destination)?;
    Ok(DocxExportReceiptV1 {
        document_epoch: staged.document_epoch,
        source_package_sha256: document.package_sha256.clone(),
        output_package_sha256: staged.output_package_sha256,
        byte_length: staged.byte_length,
        changed_paragraph_count: staged.changed_paragraph_count,
        changed: staged.changed_paragraph_count > 0,
        witnesses: staged.witnesses,
    })
}

type ParagraphEdit = (Range<usize>, Vec<u8>);

fn render_package(
    document: &DocxPreservedDocument,
    changed: &[(&VerifiedDocxTargetSkeletonV1, &VerifiedDocxTargetGraphV1)],
) -> Result<Vec<u8>, DocxTargetError> {
    let mut changes: HashMap<&str, Vec<ParagraphEdit>> = HashMap::new();
    for (skeleton, graph) in changed {
        let mut rendered = skeleton.paragraph_open.clone();
        rendered.extend_from_slice(&skeleton.paragraph_fixed_prefix);
        render_nodes(
            skeleton,
            &graph.nodes,
            None,
            &skeleton.paragraph_scope,
            &mut rendered,
        )?;
        rendered.extend_from_slice(&skeleton.paragraph_close);
        changes
            .entry(skeleton.part_uri.as_str())
            .or_default()
            .push((skeleton.paragraph_range.clone(), rendered));
    }
    let mut parts: HashMap<String, Vec<u8>> = HashMap::new();
    for (uri, mut edits) in changes {
        let mut bytes = document
            .member_payloads
            .get(uri)
            .ok_or_else(|| {
                DocxTargetError::SourceCoverageMismatch(format!("missing immutable part {uri}"))
            })?
            .clone();
        edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
        let mut previous_start = usize::MAX;
        for (range, replacement) in edits {
            if range.end > previous_start {
                return Err(DocxTargetError::SourceCoverageMismatch(
                    "paragraph ranges overlap".into(),
                ));
            }
            previous_start = range.start;
            bytes.splice(range, replacement);
        }
        parts.insert(uri.into(), bytes);
    }
    let mut archive = ZipArchive::new(Cursor::new(document.original_package.as_slice()))
        .map_err(|error| DocxTargetError::Io(error.to_string()))?;
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        let file = archive
            .by_index(index)
            .map_err(|error| DocxTargetError::Io(error.to_string()))?;
        let name = file.name().to_owned();
        if let Some(content) = parts.get(&name) {
            let options = file.options();
            writer
                .start_file(&name, options)
                .map_err(|error| DocxTargetError::Io(error.to_string()))?;
            writer.write_all(content)?;
        } else {
            writer
                .raw_copy_file(file)
                .map_err(|error| DocxTargetError::Io(error.to_string()))?;
        }
    }
    writer
        .finish()
        .map(|cursor| cursor.into_inner())
        .map_err(|error| DocxTargetError::Io(error.to_string()))
}

/// Render a target text chunk through the Run's verified shell: the exact
/// source qualified name, `xml:space` derived from the text, escaped text.
fn render_text(shell: &RunShell, text: &str, out: &mut Vec<u8>) {
    out.push(b'<');
    out.extend_from_slice(shell.qname.as_bytes());
    if needs_xml_space_preserve(text) {
        out.extend_from_slice(b" xml:space=\"preserve\"");
    }
    out.push(b'>');
    out.extend_from_slice(escape_xml_text(text).as_bytes());
    out.extend_from_slice(b"</");
    out.extend_from_slice(shell.qname.as_bytes());
    out.push(b'>');
}

fn render_nodes(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetNodeV1],
    parent_id: Option<&str>,
    scope: &NamespaceScope,
    out: &mut Vec<u8>,
) -> Result<(), DocxTargetError> {
    for node in nodes {
        match node {
            DocxTargetNodeV1::Container {
                container_id,
                children,
                ..
            } => {
                let template = skeleton
                    .container_templates
                    .get(container_id)
                    .ok_or_else(|| {
                        DocxTargetError::SourceCoverageMismatch(format!(
                            "missing wrapper {container_id}"
                        ))
                    })?;
                let closure =
                    container_closure(skeleton, container_id, parent_id, children, scope)?;
                out.extend_from_slice(&closure.open);
                out.extend_from_slice(&template.fixed_prefix);
                out.extend_from_slice(&template.content_open);
                render_nodes(
                    skeleton,
                    children,
                    Some(container_id),
                    &closure.child_scope,
                    out,
                )?;
                out.extend_from_slice(&template.content_close);
                out.extend_from_slice(&template.close);
            }
            DocxTargetNodeV1::Text {
                destination_run_id,
                text,
                ..
            } => {
                if parent_id != Some(destination_run_id.as_str()) {
                    return Err(DocxTargetError::InvalidContainerParent(
                        destination_run_id.clone(),
                    ));
                }
                let shell = skeleton
                    .run_shells
                    .get(destination_run_id)
                    .filter(|shell| shell.writable)
                    .ok_or_else(|| {
                        DocxTargetError::InvalidContainerParent(format!(
                            "Run {destination_run_id} has no writable text shell"
                        ))
                    })?;
                render_text(shell, text, out);
            }
            DocxTargetNodeV1::OpaqueCode { code_id, .. } => {
                let item = skeleton
                    .opaque(code_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(code_id.clone()))?;
                let payload = skeleton.opaque_payloads.get(code_id).ok_or_else(|| {
                    DocxTargetError::SourceCoverageMismatch(format!(
                        "missing code payload {code_id}"
                    ))
                })?;
                if parent_id == item.source_parent_id.as_deref() {
                    out.extend_from_slice(&payload.bytes);
                } else {
                    if item.placement != DocxTargetOpaquePlacementV1::MovablePointCode {
                        return Err(DocxTargetError::UnsupportedPointCodeCarrier(
                            code_id.clone(),
                        ));
                    }
                    let run_id = item.carrier_run_id.as_deref().ok_or_else(|| {
                        DocxTargetError::UnsupportedPointCodeCarrier(code_id.clone())
                    })?;
                    let template = skeleton.container_templates.get(run_id).ok_or_else(|| {
                        DocxTargetError::UnsupportedPointCodeCarrier(code_id.clone())
                    })?;
                    let closure = carrier_closure(skeleton, code_id, parent_id, scope)?;
                    out.extend_from_slice(&closure.open);
                    out.extend_from_slice(&template.fixed_prefix);
                    out.extend_from_slice(&payload.bytes);
                    out.extend_from_slice(&template.close);
                }
            }
            DocxTargetNodeV1::FixedAnchor { anchor_id, .. } => {
                let payload = skeleton.anchor_payloads.get(anchor_id).ok_or_else(|| {
                    DocxTargetError::SourceCoverageMismatch(format!(
                        "missing anchor payload {anchor_id}"
                    ))
                })?;
                out.extend_from_slice(&payload.bytes);
            }
            DocxTargetNodeV1::FixedOccurrence { occurrence_id } => {
                let payload = skeleton.fixed_payloads.get(occurrence_id).ok_or_else(|| {
                    DocxTargetError::SourceCoverageMismatch(format!(
                        "missing fixed payload {occurrence_id}"
                    ))
                })?;
                out.extend_from_slice(&payload.bytes);
            }
        }
    }
    Ok(())
}

/// Expected observation sequence of one rendered paragraph, flattened in
/// target order: text with its hyperlink relationship, and codes.
#[derive(Debug, PartialEq, Eq)]
enum Observation {
    Text {
        text: String,
        relationship_id: Option<String>,
    },
    Code {
        kind: &'static str,
        payload_sha256: String,
    },
}

fn expected_observations(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetNodeV1],
    relationship: Option<&str>,
    out: &mut Vec<Observation>,
) -> Result<(), DocxTargetError> {
    for node in nodes {
        match node {
            DocxTargetNodeV1::Container {
                container_id,
                kind,
                children,
            } => {
                let inherited = if *kind == DocxTargetContainerKindV1::Hyperlink {
                    skeleton
                        .container(container_id)
                        .and_then(|item| item.relationship_id.as_deref())
                } else {
                    relationship
                };
                expected_observations(skeleton, children, inherited, out)?;
            }
            DocxTargetNodeV1::Text { text, .. } => out.push(Observation::Text {
                text: text.clone(),
                relationship_id: relationship.map(str::to_owned),
            }),
            DocxTargetNodeV1::OpaqueCode { code_id, kind } => {
                let item = skeleton
                    .opaque(code_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(code_id.clone()))?;
                out.push(Observation::Code {
                    kind: kind.as_str(),
                    payload_sha256: item.payload_sha256.clone(),
                });
            }
            _ => {}
        }
    }
    Ok(())
}

/// Reopen the staged bytes with the strict package parser and prove the
/// changed paragraphs, untouched members, code multiplicity and anchor bytes.
pub(super) fn validate_target_output(
    source: &DocxPreservedDocument,
    changed: &[(&VerifiedDocxTargetSkeletonV1, &VerifiedDocxTargetGraphV1)],
    bytes: &[u8],
) -> Result<(), DocxTargetError> {
    if changed.is_empty() {
        if bytes != source.original_package {
            return Err(DocxTargetError::OutputValidationFailed(
                "no-op export changed package bytes".into(),
            ));
        }
        return Ok(());
    }
    let reparsed = DocxPreservedDocument::parse(bytes, source.limits)
        .map_err(|error| DocxTargetError::OutputValidationFailed(error.to_string()))?;
    if source.members.len() != reparsed.members.len() {
        return Err(DocxTargetError::OutputValidationFailed(
            "package member count changed".into(),
        ));
    }
    let changed_parts: HashSet<&str> = changed
        .iter()
        .map(|(skeleton, _)| skeleton.part_uri.as_str())
        .collect();
    for member in &source.members {
        let output = reparsed
            .members
            .iter()
            .find(|item| item.uri == member.uri)
            .ok_or_else(|| {
                DocxTargetError::OutputValidationFailed(format!("lost member {}", member.uri))
            })?;
        if !changed_parts.contains(member.uri.as_str())
            && output.uncompressed_sha256 != member.uncompressed_sha256
        {
            return Err(DocxTargetError::OutputValidationFailed(format!(
                "changed untouched member {}",
                member.uri
            )));
        }
    }
    // A cleared paragraph is still a unit with empty text: its element and
    // run shells are rendered, but with every text node removed it holds no
    // text slot and no code, and the parser's manifest rule (a paragraph
    // with no items is not a unit) omits it on reopen. Account for exactly
    // those units — a changed unit whose verified graph yields no
    // observation — and demand every other paragraph back. The element
    // itself is proven below by locating it in the reopened part.
    let mut emptied_paragraphs = 0usize;
    for (skeleton, graph) in changed {
        let mut expected = Vec::new();
        expected_observations(skeleton, &graph.nodes, None, &mut expected)?;
        let reopened = reparsed.paragraph_manifests_v1.iter().any(|paragraph| {
            paragraph.part_uri == skeleton.part_uri
                && paragraph.paragraph_path == skeleton.paragraph_path
        });
        if expected.is_empty() && !reopened {
            emptied_paragraphs += 1;
        }
    }
    if source.paragraph_manifests_v1.len() != reparsed.paragraph_manifests_v1.len() + emptied_paragraphs {
        return Err(DocxTargetError::OutputValidationFailed(
            "paragraph count changed".into(),
        ));
    }
    // Untouched paragraphs in changed parts keep their exact bytes, and
    // every changed paragraph's anchors and fixed occurrences are exact.
    for uri in &changed_parts {
        let original = &source.member_payloads[*uri];
        let output = &reparsed.member_payloads[*uri];
        let text = std::str::from_utf8(output)
            .map_err(|error| DocxTargetError::OutputValidationFailed(error.to_string()))?;
        let document = parse_part(source, text)
            .map_err(|error| DocxTargetError::OutputValidationFailed(error.to_string()))?;
        let index = ElementIndex::build(&document, text)
            .map_err(|error| DocxTargetError::OutputValidationFailed(error.to_string()))?;
        let mut source_ranges: Vec<Range<usize>> = Vec::new();
        let mut output_ranges: Vec<Range<usize>> = Vec::new();
        for (skeleton, _) in changed
            .iter()
            .filter(|(skeleton, _)| skeleton.part_uri == *uri)
        {
            let paragraph = document
                .descendants()
                .filter(Node::is_element)
                .find(|node| expanded_path(*node) == skeleton.paragraph_path)
                .ok_or_else(|| {
                    DocxTargetError::OutputValidationFailed(format!(
                        "changed paragraph {} is missing",
                        skeleton.paragraph_path
                    ))
                })?;
            validate_output_anchors(skeleton, paragraph, &index, output)?;
            source_ranges.push(skeleton.paragraph_range.clone());
            output_ranges.push(index.range(paragraph)?);
        }
        if without_ranges(original, source_ranges) != without_ranges(output, output_ranges) {
            return Err(DocxTargetError::OutputValidationFailed(format!(
                "untouched paragraph bytes changed in {uri}"
            )));
        }
    }
    for (skeleton, graph) in changed {
        let mut expected = Vec::new();
        expected_observations(skeleton, &graph.nodes, None, &mut expected)?;
        let output_manifest = reparsed
            .paragraph_manifests_v1
            .iter()
            .find(|paragraph| {
                paragraph.part_uri == skeleton.part_uri
                    && paragraph.paragraph_path == skeleton.paragraph_path
            });
        let output_manifest = match output_manifest {
            Some(manifest) => manifest,
            // A cleared paragraph: no items to reopen as a unit. Its element
            // was located above; its text is proven empty below.
            None if expected.is_empty() => {
                let output_text: String = reparsed
                    .spans
                    .iter()
                    .filter(|span| {
                        span.part_uri == skeleton.part_uri
                            && span.paragraph_path == skeleton.paragraph_path
                    })
                    .map(|span| span.source.as_str())
                    .collect();
                if !output_text.is_empty() || !graph.plain_text.is_empty() {
                    return Err(DocxTargetError::OutputValidationFailed(format!(
                        "paragraph text mismatch {}",
                        skeleton.paragraph_path
                    )));
                }
                continue;
            }
            None => {
                return Err(DocxTargetError::OutputValidationFailed(format!(
                    "lost paragraph {}",
                    skeleton.paragraph_path
                )))
            }
        };
        let actual: Vec<Observation> = output_manifest
            .items
            .iter()
            .map(|item| match item {
                DocxParagraphItemV1::TextSlot {
                    source,
                    relationship_id,
                    ..
                } => Observation::Text {
                    text: source.clone(),
                    relationship_id: relationship_id.clone(),
                },
                DocxParagraphItemV1::OpaqueCode {
                    kind,
                    payload_sha256,
                    ..
                } => Observation::Code {
                    kind: kind.as_str(),
                    payload_sha256: payload_sha256.clone(),
                },
            })
            .collect();
        if actual != expected {
            return Err(DocxTargetError::OutputValidationFailed(format!(
                "paragraph tree mismatch {}",
                skeleton.paragraph_path
            )));
        }
        let output_text: String = reparsed
            .spans
            .iter()
            .filter(|span| {
                span.part_uri == skeleton.part_uri && span.paragraph_path == skeleton.paragraph_path
            })
            .map(|span| span.source.as_str())
            .collect();
        if output_text != graph.plain_text {
            return Err(DocxTargetError::OutputValidationFailed(format!(
                "paragraph text mismatch {}",
                skeleton.paragraph_path
            )));
        }
    }
    Ok(())
}

/// The bytes of `data` with the given ranges removed, in order.
fn without_ranges(data: &[u8], mut ranges: Vec<Range<usize>>) -> Vec<u8> {
    ranges.sort_by_key(|range| range.start);
    let mut out = Vec::with_capacity(data.len());
    let mut cursor = 0usize;
    for range in ranges {
        let start = range.start.max(cursor).min(data.len());
        out.extend_from_slice(&data[cursor..start]);
        cursor = range.end.max(start).min(data.len());
    }
    out.extend_from_slice(&data[cursor..]);
    out
}

/// Every anchor and node-located fixed occurrence of a changed paragraph
/// must occur once, in source order, with its exact source bytes.
fn validate_output_anchors(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    paragraph: Node<'_, '_>,
    index: &ElementIndex,
    bytes: &[u8],
) -> Result<(), DocxTargetError> {
    let mut anchors: Vec<Vec<u8>> = Vec::new();
    for node in paragraph.descendants().filter(Node::is_element) {
        if anchor_description(node).is_some() {
            anchors.push(bytes[index.range(node)?].to_vec());
        }
    }
    let expected: Vec<&[u8]> = skeleton
        .fixed_anchors
        .iter()
        .map(|anchor| skeleton.anchor_payloads[&anchor.anchor_id].bytes.as_slice())
        .collect();
    if anchors.iter().map(Vec::as_slice).collect::<Vec<_>>() != expected {
        return Err(DocxTargetError::OutputValidationFailed(format!(
            "anchor bytes or order changed in {}",
            skeleton.paragraph_path
        )));
    }
    for occurrence in &skeleton.fixed_occurrences {
        if let DocxTargetFixedLocationV1::Node { .. } = occurrence.location {
            let payload = &skeleton.fixed_payloads[&occurrence.occurrence_id].bytes;
            let count = paragraph
                .descendants()
                .filter(Node::is_element)
                .filter(|node| {
                    index
                        .range(*node)
                        .is_ok_and(|range| &bytes[range] == payload.as_slice())
                })
                .count();
            if count != 1 {
                return Err(DocxTargetError::OutputValidationFailed(format!(
                    "fixed occurrence multiplicity {count} in {}",
                    skeleton.paragraph_path
                )));
            }
        }
    }
    // Hyperlink relationship IDs in the output must all exist in the source
    // catalog: the writer never fabricates one.
    let known: HashSet<&str> = skeleton
        .source_relationship_ids
        .iter()
        .map(String::as_str)
        .collect();
    for node in paragraph
        .descendants()
        .filter(|node| is_word(*node, "hyperlink"))
    {
        if let Some(id) = node.attribute((super::skeleton::REL_NS, "id")) {
            if !known.contains(id) {
                return Err(DocxTargetError::OutputValidationFailed(format!(
                    "unknown hyperlink relationship {id} in output"
                )));
            }
        }
    }
    Ok(())
}
