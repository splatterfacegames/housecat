//! Focused engine tests for the preserved DOCX target engine. Every fixture
//! paragraph is hand-authored in `tests/fixtures/docx-target-graph/`.

use std::fs;
use std::io::Read;
use std::path::PathBuf;

use super::codec::{namespace_closure_patches, nodes_to_draft};
use super::skeleton::diagnostic;
use super::*;
use crate::parser::docx::preserved::DocxArchiveLimits;

const FIXTURE: &[u8] =
    include_bytes!("../../../../tests/fixtures/docx-target-graph/target-graph.docx");
const SOURCE_GRAPH_FIXTURE: &[u8] =
    include_bytes!("../../../../tests/fixtures/docx-source-graph/source-graph.docx");
const REORDERED_XML: &str =
    include_str!("../../../../tests/fixtures/docx-target-graph/reordered-document.xml");
const CARRIER_XML: &str =
    include_str!("../../../../tests/fixtures/docx-target-graph/carrier-document.xml");
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

type Draft = DocxTargetDraftNodeV1;

fn parsed() -> DocxPreservedDocument {
    DocxPreservedDocument::parse(FIXTURE, DocxArchiveLimits::default()).unwrap()
}

fn paragraph_path(index: usize) -> String {
    format!("/{{{W}}}document[0]/{{{W}}}body[0]/{{{W}}}p[{index}]")
}

fn unit(set: &VerifiedDocxTargetSkeletonSetV1, index: usize) -> &VerifiedDocxTargetSkeletonV1 {
    set.unit("word/document.xml", &paragraph_path(index))
        .unwrap()
}

fn context(skeleton: &VerifiedDocxTargetSkeletonV1) -> DocxTargetAuthoringContextV1 {
    DocxTargetAuthoringContextV1 {
        segment_id: Uuid::parse_str("aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee").unwrap(),
        expected_segment_revision: 7,
        document_epoch: epoch(),
        source_graph_sha256: skeleton.source_graph_sha256.clone(),
        target_skeleton_sha256: skeleton.target_skeleton_sha256.clone(),
    }
}

fn epoch() -> Uuid {
    Uuid::parse_str("12345678-1234-4234-8234-123456789abc").unwrap()
}

fn limits() -> DocxTargetCodecLimitsV1 {
    DocxTargetCodecLimitsV1::default()
}

/// One snapshot per unit; `states` overrides by paragraph index.
fn snapshots(
    set: &VerifiedDocxTargetSkeletonSetV1,
    states: &[(usize, DocxTargetStateV1)],
) -> Vec<DocxSegmentTargetSnapshotV1> {
    set.units()
        .iter()
        .enumerate()
        .map(|(ordinal, unit)| {
            let state = states
                .iter()
                .find(|(index, _)| {
                    unit.part_uri == "word/document.xml"
                        && unit.paragraph_path == paragraph_path(*index)
                })
                .map(|(_, state)| state.clone())
                .unwrap_or(DocxTargetStateV1::Absent);
            let (target, target_present) = pair(&state);
            DocxSegmentTargetSnapshotV1 {
                segment_id: Uuid::from_u128(1000 + ordinal as u128),
                segment_index: ordinal,
                segment_revision: 3,
                target,
                target_present,
                part_uri: unit.part_uri.clone(),
                paragraph_path: unit.paragraph_path.clone(),
                source_graph_sha256: unit.source_graph_sha256.clone(),
                target_skeleton_sha256: unit.target_skeleton_sha256.clone(),
            }
        })
        .collect()
}

fn pair(state: &DocxTargetStateV1) -> (String, bool) {
    match state {
        DocxTargetStateV1::Absent => (String::new(), false),
        DocxTargetStateV1::PresentEmpty => (String::new(), true),
        DocxTargetStateV1::PresentGraph(fragment) => (fragment.clone(), true),
    }
}

fn target_state(state: &DocxTargetStateV1) -> TargetState {
    let (target, target_present) = pair(state);
    TargetState {
        target,
        target_present,
    }
}

fn coverage(
    document: &DocxPreservedDocument,
    set: &VerifiedDocxTargetSkeletonSetV1,
    snapshots: &[DocxSegmentTargetSnapshotV1],
) -> Result<VerifiedDocxTargetCoverageV1, DocxTargetError> {
    verify_docx_target_coverage_v1(document, set, epoch(), snapshots, limits())
}

/// prepare -> render (staged beside the destination) -> publish.
fn write(
    document: &DocxPreservedDocument,
    set: &VerifiedDocxTargetSkeletonSetV1,
    coverage: VerifiedDocxTargetCoverageV1,
    destination: &std::path::Path,
) -> Result<DocxExportReceiptV1, DocxTargetError> {
    let lease = DocxExportLease::unguarded(document.package_sha256(), coverage.document_epoch());
    let plan = prepare_docx_export_v1(&lease, set, coverage)?;
    let staged_path = destination.with_extension("docx.staged");
    let staged = render_docx_export_v1(document, set, &plan, &staged_path)?;
    publish_docx_export_v1(&lease, document, set, staged, destination)
}

fn runs(skeleton: &VerifiedDocxTargetSkeletonV1) -> Vec<String> {
    skeleton
        .containers
        .iter()
        .filter(|item| item.kind == DocxTargetContainerKindV1::Run)
        .map(|item| item.container_id.clone())
        .collect()
}

fn hyperlinks(skeleton: &VerifiedDocxTargetSkeletonV1) -> Vec<String> {
    skeleton
        .containers
        .iter()
        .filter(|item| item.kind == DocxTargetContainerKindV1::Hyperlink)
        .map(|item| item.container_id.clone())
        .collect()
}

fn codes(skeleton: &VerifiedDocxTargetSkeletonV1) -> Vec<String> {
    skeleton
        .opaque_codes
        .iter()
        .map(|item| item.code_id.clone())
        .collect()
}

fn anchors(skeleton: &VerifiedDocxTargetSkeletonV1) -> Vec<String> {
    skeleton
        .fixed_anchors
        .iter()
        .map(|item| item.anchor_id.clone())
        .collect()
}

fn fixed(skeleton: &VerifiedDocxTargetSkeletonV1) -> Vec<String> {
    skeleton
        .fixed_occurrences
        .iter()
        .map(|item| item.occurrence_id.clone())
        .collect()
}

fn interval_id(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    run: &str,
    left: Option<&DocxTargetBoundaryIdV1>,
    right: Option<&DocxTargetBoundaryIdV1>,
) -> String {
    skeleton
        .text_intervals
        .iter()
        .find(|item| {
            item.source_run_id == run
                && item.left_boundary.as_ref() == left
                && item.right_boundary.as_ref() == right
        })
        .unwrap_or_else(|| panic!("interval for run {run} with the given boundaries"))
        .interval_id
        .clone()
}

fn c(id: &str, children: Vec<Draft>) -> Draft {
    Draft::Container {
        container_id: id.into(),
        children,
    }
}

/// Text in the boundary-free interval of `run`, computed with the frozen
/// interval function (it may be a derived target interval).
fn t(skeleton: &VerifiedDocxTargetSkeletonV1, run: &str, text: &str) -> Draft {
    let run_path = &skeleton.container(run).unwrap().node_path;
    Draft::Text {
        destination_run_id: run.into(),
        destination_text_interval_id: super::skeleton::text_interval_id(
            skeleton.package_sha256(),
            &skeleton.part_uri,
            run_path,
            None,
            None,
        )
        .unwrap(),
        text: text.into(),
    }
}

/// Text in an explicit interval of `run`.
fn t_at(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    run: &str,
    left: Option<&DocxTargetBoundaryIdV1>,
    right: Option<&DocxTargetBoundaryIdV1>,
    text: &str,
) -> Draft {
    let run_path = &skeleton.container(run).unwrap().node_path;
    Draft::Text {
        destination_run_id: run.into(),
        destination_text_interval_id: super::skeleton::text_interval_id(
            skeleton.package_sha256(),
            &skeleton.part_uri,
            run_path,
            left,
            right,
        )
        .unwrap(),
        text: text.into(),
    }
}

fn x(id: &str) -> Draft {
    Draft::OpaqueCode { code_id: id.into() }
}

fn a(id: &str) -> Draft {
    Draft::FixedAnchor {
        anchor_id: id.into(),
    }
}

fn f(id: &str) -> Draft {
    Draft::FixedOccurrence {
        occurrence_id: id.into(),
    }
}

fn author(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    roots: Vec<Draft>,
) -> Result<CanonicalDocxTargetStateV1, DocxTargetError> {
    author_docx_target_v1(
        &context(skeleton),
        skeleton,
        DocxTargetIntentV1::Graph(DocxTargetGraphDraftV1 { roots }),
    )
}

fn decode(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    fragment: &str,
) -> Result<VerifiedDocxTargetGraphV1, DocxTargetError> {
    decode_docx_target_fragment_v1(skeleton, fragment.as_bytes(), &limits())
}

/// Write the coverage to a temp file and return the output package bytes.
fn export(
    document: &DocxPreservedDocument,
    set: &VerifiedDocxTargetSkeletonSetV1,
    states: &[(usize, DocxTargetStateV1)],
) -> (Vec<u8>, DocxExportReceiptV1) {
    let verified = coverage(document, set, &snapshots(set, states)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("out.docx");
    let receipt = write(document, set, verified, &output).unwrap();
    (fs::read(output).unwrap(), receipt)
}

fn member(package: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut content = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut content)
        .unwrap();
    content
}

/// Independent pre-order observation of one body paragraph: exact expanded
/// element names, expanded attributes and text.
type Observation = Vec<(String, Vec<(String, String)>, Option<String>)>;

fn observe(xml: &str, paragraph_index: usize) -> Observation {
    let document = roxmltree::Document::parse(xml).unwrap();
    let body = document
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == "body")
        .unwrap();
    let paragraph = body
        .children()
        .filter(|node| node.is_element() && node.tag_name().name() == "p")
        .nth(paragraph_index)
        .unwrap();
    paragraph
        .descendants()
        .filter(|node| node.is_element() && *node != paragraph)
        .map(|node| {
            let name = format!(
                "{{{}}}{}",
                node.tag_name().namespace().unwrap_or(""),
                node.tag_name().name()
            );
            let mut attributes: Vec<(String, String)> = node
                .attributes()
                .map(|attribute| {
                    (
                        format!(
                            "{{{}}}{}",
                            attribute.namespace().unwrap_or(""),
                            attribute.name()
                        ),
                        attribute.value().to_owned(),
                    )
                })
                .collect();
            attributes.sort();
            let text = node
                .children()
                .filter(|child| child.is_text())
                .map(|child| child.text().unwrap_or("").to_owned())
                .reduce(|left, right| left + &right);
            (name, attributes, text)
        })
        .collect()
}

fn write_oracle_artifact(name: &str, bytes: &[u8]) {
    if let Some(directory) = std::env::var_os("HOUSECAT_DOCX_ORACLE_OUTPUT_DIR") {
        let directory = PathBuf::from(directory);
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join(name), bytes).unwrap();
    }
}

// ---------------------------------------------------------------------------

#[test]
fn skeleton_is_deterministic_complete_and_source_only() {
    let document = parsed();
    let first = document.target_skeletons_v1().unwrap();
    let second = document.target_skeletons_v1().unwrap();
    assert_eq!(first.units().len(), document.paragraph_manifests_v1().len());
    assert_eq!(
        first.units().len(),
        35,
        "29 body + header + footer + 4 footnote paragraphs"
    );
    for (left, right) in first.units().iter().zip(second.units()) {
        assert_eq!(left.target_skeleton_sha256, right.target_skeleton_sha256);
        assert_eq!(left.source_canonical(), right.source_canonical());
    }
    for unit in first.units() {
        // Every rendered child is represented and every editable source
        // arrangement decodes to itself.
        assert!(!unit.source_tree.is_empty() || unit.source_canonical().is_empty());
        if unit.capability == DocxTargetCapabilityV1::Editable {
            let decoded = decode(unit, unit.source_canonical()).unwrap();
            assert_eq!(decoded.canonical(), unit.source_canonical());
            assert_eq!(
                encode_docx_target_fragment_v1(&decoded).as_str(),
                unit.source_canonical()
            );
        }
        for template in &unit.text_templates {
            assert!(unit.container(&template.source_run_id).is_some());
        }
        for interval in &unit.text_intervals {
            assert!(interval.interval_id.starts_with("docx-text-interval:v1:"));
        }
        for zone in &unit.movement_zones {
            assert!(zone.movement_zone_id.starts_with("docx-zone:v1:"));
        }
    }
    // Header, footer and footnote paragraphs are separate units.
    assert!(first
        .units()
        .iter()
        .any(|unit| unit.part_uri == "word/header1.xml"));
    assert!(first
        .units()
        .iter()
        .any(|unit| unit.part_uri == "word/footer1.xml"));
    assert!(first
        .units()
        .iter()
        .any(|unit| unit.part_uri == "word/footnotes.xml"));
    assert_eq!(
        first.unit("word/document.xml", "/nope").unwrap_err(),
        DocxTargetError::WrongUnit
    );
    // The accepted source-graph fixture builds too, with its revisions and
    // visible field result locked and its no-result paragraphs editable.
    let legacy = DocxPreservedDocument::parse(SOURCE_GRAPH_FIXTURE, DocxArchiveLimits::default())
        .unwrap()
        .target_skeletons_v1()
        .unwrap();
    assert!(matches!(
        unit(&legacy, 2).capability,
        DocxTargetCapabilityV1::LockedVisibleOpaque { .. }
    ));
    assert!(matches!(
        unit(&legacy, 3).capability,
        DocxTargetCapabilityV1::LockedVisibleOpaque { .. }
    ));
}

#[test]
fn reordered_styled_text_and_hyperlink_match_the_independent_oracle() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 0);
    assert_eq!(skeleton.capability, DocxTargetCapabilityV1::Editable);
    let hyperlink = &hyperlinks(skeleton)[0];
    let [plain, bold, italic] = <[String; 3]>::try_from(runs(skeleton)).unwrap();
    let footnote = &codes(skeleton)[0];
    // The bold Run enters the hyperlink, the plain Run leaves it, and the
    // italic Run keeps its footnote reference without text.
    let authored = author(
        skeleton,
        vec![
            c(
                hyperlink,
                vec![c(&bold, vec![t(skeleton, &bold, "リンク")])],
            ),
            c(&plain, vec![t(skeleton, &plain, "本文")]),
            c(&italic, vec![x(footnote)]),
        ],
    )
    .unwrap();
    assert_eq!(authored.plain_text, "リンク本文");
    assert!(authored.target_present);
    assert_eq!(
        decode(skeleton, &authored.target).unwrap().canonical(),
        authored.target
    );
    // The hyperlink keeps its exact relationship; nothing is fabricated.
    assert_eq!(
        skeleton
            .container(hyperlink)
            .unwrap()
            .relationship_id
            .as_deref(),
        Some("rIdLink")
    );
    let (package, receipt) = export(
        &document,
        &set,
        &[(0, DocxTargetStateV1::PresentGraph(authored.target.clone()))],
    );
    assert!(receipt.changed);
    assert_eq!(receipt.changed_paragraph_count, 1);
    assert_eq!(receipt.witnesses.len(), set.units().len());
    let part = member(&package, "word/document.xml");
    write_oracle_artifact("reordered.docx", &package);
    write_oracle_artifact("reordered-document.xml", part.as_bytes());
    assert_eq!(observe(&part, 0), observe(REORDERED_XML, 0));
    // Other paragraphs and members are untouched.
    for index in 1..22 {
        assert_eq!(
            observe(&part, index),
            observe(&member(FIXTURE, "word/document.xml"), index)
        );
    }
    assert_eq!(
        member(&package, "word/footnotes.xml"),
        member(FIXTURE, "word/footnotes.xml")
    );
    // Reopened output is a valid preserved package with the same identity
    // count and the translated text in place.
    let reopened = DocxPreservedDocument::parse(&package, DocxArchiveLimits::default()).unwrap();
    assert_eq!(reopened.members().len(), document.members().len());
}

#[test]
fn point_code_detaches_as_source_styled_carrier_and_identity_runs_refuse() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 1);
    let [bold, regular] = <[String; 2]>::try_from(runs(skeleton)).unwrap();
    let footnote = skeleton.opaque(&codes(skeleton)[0]).unwrap();
    assert_eq!(
        footnote.placement,
        DocxTargetOpaquePlacementV1::MovablePointCode
    );
    assert_eq!(footnote.carrier_run_id.as_deref(), Some(regular.as_str()));
    assert!(footnote.carrier_shell_payload_sha256.is_some());
    let authored = author(
        skeleton,
        vec![
            c(&regular, vec![t(skeleton, &regular, "ここ")]),
            c(&bold, vec![t(skeleton, &bold, "クリック ")]),
            x(&footnote.code_id),
        ],
    )
    .unwrap();
    assert_ne!(authored.target, skeleton.source_canonical());
    let (package, _) = export(
        &document,
        &set,
        &[(1, DocxTargetStateV1::PresentGraph(authored.target.clone()))],
    );
    let part = member(&package, "word/document.xml");
    write_oracle_artifact("carrier.docx", &package);
    write_oracle_artifact("carrier-document.xml", part.as_bytes());
    assert_eq!(observe(&part, 1), observe(CARRIER_XML, 0));
    // A carrier inside another Run is not a sibling atom.
    let boundary = DocxTargetBoundaryIdV1::OpaqueCode(footnote.code_id.clone());
    let inside_other_run = author(
        skeleton,
        vec![
            c(&regular, vec![t(skeleton, &regular, "ここ")]),
            c(
                &bold,
                vec![
                    t_at(skeleton, &bold, None, Some(&boundary), "クリック "),
                    x(&footnote.code_id),
                ],
            ),
        ],
    );
    assert!(
        matches!(
            inside_other_run,
            Err(DocxTargetError::InvalidContainerParent(_))
        ),
        "{inside_other_run:?}"
    );
    // The identity-bearing Run of paragraph 16 keeps its tab as RunContent.
    let locked = unit(&set, 16);
    let tab = locked.opaque(&codes(locked)[0]).unwrap();
    assert_eq!(tab.placement, DocxTargetOpaquePlacementV1::RunContent);
    assert!(tab.carrier_run_id.is_none());
    let [first, second] = <[String; 2]>::try_from(runs(locked)).unwrap();
    assert_eq!(
        author(
            locked,
            vec![
                c(&first, vec![t(locked, &first, "x")]),
                c(&second, vec![t(locked, &second, "y")]),
                x(&tab.code_id),
            ],
        )
        .unwrap_err(),
        DocxTargetError::UnsupportedPointCodeCarrier(tab.code_id.clone())
    );
}

#[test]
fn text_can_be_split_merged_and_redistributed_between_runs() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 3);
    let [one, two, three, four] = <[String; 4]>::try_from(runs(skeleton)).unwrap();
    let [start, end] = <[String; 2]>::try_from(anchors(skeleton)).unwrap();
    // Merge the whole phrase into the italic Run, leave others text-empty,
    // and split the italic text into two adjacent chunks that canonicalize
    // to one.
    let authored = author(
        skeleton,
        vec![
            c(&one, vec![]),
            a(&start),
            c(
                &three,
                vec![t(skeleton, &three, "全部"), t(skeleton, &three, "ここ")],
            ),
            c(&two, vec![]),
            a(&end),
            c(&four, vec![]),
        ],
    )
    .unwrap();
    assert_eq!(authored.plain_text, "全部ここ");
    assert_eq!(authored.target.matches("<t>").count(), 1);
    let decoded = decode(skeleton, &authored.target).unwrap();
    assert_eq!(decoded.nodes().len(), 6);
    let (package, _) = export(
        &document,
        &set,
        &[(3, DocxTargetStateV1::PresentGraph(authored.target))],
    );
    let part = member(&package, "word/document.xml");
    let observed = observe(&part, 3);
    let texts: Vec<_> = observed
        .iter()
        .filter(|(name, _, _)| name.ends_with("}t"))
        .collect();
    assert_eq!(texts.len(), 1);
    assert_eq!(texts[0].2.as_deref(), Some("全部ここ"));
    // Adjacent text with inconsistent placement is ambiguous.
    let mut bad = t(skeleton, &three, "b");
    if let Draft::Text {
        destination_text_interval_id,
        ..
    } = &mut bad
    {
        *destination_text_interval_id = "other".into();
    }
    assert_eq!(
        author(
            skeleton,
            vec![
                c(&one, vec![]),
                a(&start),
                c(&three, vec![t(skeleton, &three, "a"), bad]),
                c(&two, vec![]),
                a(&end),
                c(&four, vec![]),
            ],
        )
        .unwrap_err(),
        DocxTargetError::AmbiguousTextPlacement
    );
}

#[test]
fn text_on_both_sides_of_a_point_code_has_distinct_explicit_intervals() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 2);
    let run = &runs(skeleton)[0];
    let tab = DocxTargetBoundaryIdV1::OpaqueCode(codes(skeleton)[0].clone());
    let left = interval_id(skeleton, run, None, Some(&tab));
    let right = interval_id(skeleton, run, Some(&tab), None);
    assert_ne!(left, right);
    assert_eq!(skeleton.writable_text_intervals().len(), 2);
    assert_eq!(
        author_docx_plain_target_v1(
            &context(skeleton),
            skeleton,
            "x",
            DocxPlainTextPlacementV1::OnlyWritableTextInterval
        )
        .unwrap_err(),
        DocxTargetError::AmbiguousTextPlacement
    );
    let on_left = author_docx_plain_target_v1(
        &context(skeleton),
        skeleton,
        "左",
        DocxPlainTextPlacementV1::ExactTextInterval {
            interval_id: left.clone(),
        },
    )
    .unwrap();
    let on_right = author_docx_plain_target_v1(
        &context(skeleton),
        skeleton,
        "右",
        DocxPlainTextPlacementV1::ExactTextInterval {
            interval_id: right.clone(),
        },
    )
    .unwrap();
    assert_eq!(on_left.target, "<c id=\"1\"><t>左</t><x id=\"1\"/></c>");
    assert_eq!(on_right.target, "<c id=\"1\"><x id=\"1\"/><t>右</t></c>");
    assert_ne!(on_left.target_graph_sha256, on_right.target_graph_sha256);
    // Decoded nodes carry the recomputed interval evidence.
    let decoded = decode(skeleton, &on_right.target).unwrap();
    let DocxTargetNodeV1::Container { children, .. } = &decoded.nodes()[0] else {
        panic!()
    };
    assert!(matches!(
        &children[1],
        DocxTargetNodeV1::Text { destination_text_interval_id, .. } if *destination_text_interval_id == right
    ));
    // An interval from another unit is never accepted.
    let other = unit(&set, 18).text_intervals[0].interval_id.clone();
    assert_eq!(
        author_docx_plain_target_v1(
            &context(skeleton),
            skeleton,
            "x",
            DocxPlainTextPlacementV1::ExactTextInterval { interval_id: other },
        )
        .unwrap_err(),
        DocxTargetError::AmbiguousTextPlacement
    );
}

#[test]
fn fixed_occurrences_keep_their_gaps_and_multiplicity() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 4);
    assert_eq!(skeleton.capability, DocxTargetCapabilityV1::Editable);
    let [ra, rb, rc] = <[String; 3]>::try_from(runs(skeleton)).unwrap();
    let [fa, fb, fc] = <[String; 3]>::try_from(fixed(skeleton)).unwrap();
    let middle = skeleton.fixed_occurrence(&fb).unwrap();
    assert_eq!(middle.source_left_neighbor_id.as_deref(), Some(ra.as_str()));
    assert_eq!(
        middle.source_right_neighbor_id.as_deref(),
        Some(rb.as_str())
    );
    assert!(matches!(
        middle.location,
        DocxTargetFixedLocationV1::Node { .. }
    ));
    // Zones on either side of the middle occurrence are distinct.
    assert_ne!(
        skeleton.container(&ra).unwrap().movement_zone_id,
        skeleton.container(&rb).unwrap().movement_zone_id
    );
    assert_eq!(
        skeleton.container(&rb).unwrap().movement_zone_id,
        skeleton.container(&rc).unwrap().movement_zone_id
    );
    // Reorder within the right zone.
    let authored = author(
        skeleton,
        vec![
            f(&fa),
            c(&ra, vec![t(skeleton, &ra, "A")]),
            f(&fb),
            c(&rc, vec![t(skeleton, &rc, "C")]),
            c(&rb, vec![t(skeleton, &rb, "B")]),
            f(&fc),
        ],
    )
    .unwrap();
    let (package, _) = export(
        &document,
        &set,
        &[(4, DocxTargetStateV1::PresentGraph(authored.target))],
    );
    let observed = observe(&member(&package, "word/document.xml"), 4);
    let hyperlink_ids: Vec<_> = observed
        .iter()
        .filter(|(name, _, _)| name.ends_with("}hyperlink"))
        .map(|(_, attributes, _)| attributes[0].1.clone())
        .collect();
    assert_eq!(hyperlink_ids, ["rIdA", "rIdB", "rIdC"]);
    // Crossing the interstitial occurrence fails before rendering.
    let crossing = author(
        skeleton,
        vec![
            f(&fa),
            f(&fb),
            c(&ra, vec![t(skeleton, &ra, "A")]),
            c(&rb, vec![t(skeleton, &rb, "B")]),
            c(&rc, vec![t(skeleton, &rc, "C")]),
            f(&fc),
        ],
    );
    assert!(
        matches!(crossing, Err(DocxTargetError::UnsupportedMovement(_))),
        "{crossing:?}"
    );
    // Reordering the occurrences themselves changes the boundary order and
    // the zone of every neighbor.
    assert!(matches!(
        author(
            skeleton,
            vec![
                f(&fb),
                c(&ra, vec![]),
                f(&fa),
                c(&rb, vec![]),
                c(&rc, vec![]),
                f(&fc),
            ],
        ),
        Err(DocxTargetError::UnsupportedFixedOccurrenceTopology(_)
            | DocxTargetError::UnsupportedMovement(_))
    ));
    assert!(matches!(
        decode(
            skeleton,
            "<f id=\"2\"/><c id=\"1\"></c><f id=\"1\"/><c id=\"2\"></c><c id=\"3\"></c><f id=\"3\"/>"
        ),
        Err(DocxTargetError::UnsupportedFixedOccurrenceTopology(_)
            | DocxTargetError::UnsupportedMovement(_))
    ));
    // Missing and duplicate occurrence tokens.
    assert!(matches!(
        author(
            skeleton,
            vec![
                f(&fa),
                c(&ra, vec![]),
                c(&rb, vec![]),
                c(&rc, vec![]),
                f(&fc)
            ],
        ),
        Err(DocxTargetError::MissingReference(_))
    ));
    assert!(matches!(
        author(
            skeleton,
            vec![
                f(&fa),
                c(&ra, vec![]),
                f(&fb),
                f(&fb),
                c(&rb, vec![]),
                c(&rc, vec![]),
                f(&fc)
            ],
        ),
        Err(DocxTargetError::DuplicateReference(_))
    ));
}

#[test]
fn every_anchor_family_permits_inside_reorder_and_rejects_crossing() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    for (index, kind) in [
        (3, "bookmark"),
        (8, "comment"),
        (9, "permission"),
        (10, "move_from"),
        (11, "move_to"),
    ] {
        let skeleton = unit(&set, index);
        assert_eq!(
            skeleton.capability,
            DocxTargetCapabilityV1::Editable,
            "paragraph {index}"
        );
        let all_runs = runs(skeleton);
        let (out, in1, in2) = (&all_runs[0], &all_runs[1], &all_runs[2]);
        let [start, end] = <[String; 2]>::try_from(anchors(skeleton)).unwrap();
        assert_eq!(skeleton.anchor(&start).unwrap().kind, kind);
        assert!(matches!(
            skeleton.anchor(&start).unwrap().role,
            DocxTargetAnchorRoleV1::Start(_)
        ));
        let mut tail: Vec<Draft> = all_runs[3..].iter().map(|run| c(run, vec![])).collect();
        let trailing_code = codes(skeleton).first().cloned();
        if let Some(code) = &trailing_code {
            // Paragraph 8 keeps its comment reference inside the last Run.
            tail = vec![c(&all_runs[3], vec![x(code)])];
        }
        let mut roots = vec![
            c(out, vec![t(skeleton, out, "外")]),
            a(&start),
            c(in2, vec![t(skeleton, in2, "二")]),
            c(in1, vec![t(skeleton, in1, "一")]),
            a(&end),
        ];
        roots.extend(tail.clone());
        let authored = author(skeleton, roots).unwrap();
        let (package, _) = export(
            &document,
            &set,
            &[(index, DocxTargetStateV1::PresentGraph(authored.target))],
        );
        let observed = observe(&member(&package, "word/document.xml"), index);
        let original = observe(&member(FIXTURE, "word/document.xml"), index);
        let markers = |observation: &Observation| -> Vec<_> {
            observation
                .iter()
                .filter(|(name, _, _)| {
                    name.contains("RangeStart")
                        || name.contains("RangeEnd")
                        || name.contains("bookmark")
                        || name.contains("perm")
                        || name.contains("Reference")
                })
                .cloned()
                .collect()
        };
        assert_eq!(
            markers(&observed),
            markers(&original),
            "paragraph {index} markers"
        );
        let texts: Vec<_> = observed
            .iter()
            .filter(|(name, _, _)| name.ends_with("}t"))
            .map(|(_, _, text)| text.clone().unwrap())
            .collect();
        assert_eq!(texts, ["外", "二", "一"]);
        // Moving the outside Run across the start marker fails.
        let mut crossing = vec![
            a(&start),
            c(out, vec![t(skeleton, out, "外")]),
            c(in1, vec![]),
            c(in2, vec![]),
            a(&end),
        ];
        crossing.extend(tail.clone());
        assert!(matches!(
            author(skeleton, crossing),
            Err(DocxTargetError::UnsupportedMovement(_))
        ));
        // Moving an inside Run across the end marker fails.
        let mut crossing = vec![
            c(out, vec![]),
            a(&start),
            c(in1, vec![]),
            a(&end),
            c(in2, vec![t(skeleton, in2, "二")]),
        ];
        crossing.extend(tail.clone());
        assert!(matches!(
            author(skeleton, crossing),
            Err(DocxTargetError::UnsupportedMovement(_))
        ));
        // Reversing the pair is an anchor-order change.
        let mut reversed = vec![
            c(out, vec![]),
            a(&end),
            c(in1, vec![]),
            c(in2, vec![]),
            a(&start),
        ];
        reversed.extend(tail);
        assert!(matches!(
            author(skeleton, reversed),
            Err(DocxTargetError::UnsupportedMovement(_))
        ));
    }
}

#[test]
fn invalid_anchor_topologies_lock_editing_but_keep_byte_exact_absence() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    for (index, code) in [
        (12, diagnostic::CROSSED_OR_UNMATCHED_ANCHOR),
        (13, diagnostic::UNCLOSED_ANCHOR),
        (14, diagnostic::DUPLICATE_ANCHOR_ENDPOINT),
        (15, diagnostic::ANCHOR_PAIR_PARENT_MISMATCH),
    ] {
        let skeleton = unit(&set, index);
        assert_eq!(
            skeleton.capability,
            DocxTargetCapabilityV1::InvalidAnchorTopology {
                canonical_code: code.into()
            },
            "paragraph {index}"
        );
        assert_eq!(
            author_docx_target_v1(&context(skeleton), skeleton, DocxTargetIntentV1::Clear)
                .unwrap_err(),
            DocxTargetError::UnsupportedAnchorTopology(code.into())
        );
        assert!(
            author_docx_target_v1(&context(skeleton), skeleton, DocxTargetIntentV1::Unset).is_ok()
        );
        assert!(skeleton.writable_text_intervals().is_empty());
    }
    let (package, receipt) = export(&document, &set, &[]);
    assert_eq!(package, FIXTURE);
    assert!(!receipt.changed);
}

#[test]
fn complex_field_is_a_fixed_source_position_range() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 5);
    assert_eq!(skeleton.capability, DocxTargetCapabilityV1::Editable);
    let field = skeleton.opaque(&codes(skeleton)[0]).unwrap();
    assert_eq!(field.kind, DocxOpaqueKindV1::Field);
    assert_eq!(
        field.placement,
        DocxTargetOpaquePlacementV1::FixedSourcePosition
    );
    assert!(field.movement_zone_id.is_none());
    let [lead, trail] = <[String; 2]>::try_from(fixed(skeleton)).unwrap();
    assert!(matches!(
        skeleton.fixed_occurrence(&lead).unwrap().location,
        DocxTargetFixedLocationV1::Range { .. }
    ));
    let [before, after] = <[String; 2]>::try_from(runs(skeleton)).unwrap();
    assert_ne!(
        skeleton.container(&before).unwrap().movement_zone_id,
        skeleton.container(&after).unwrap().movement_zone_id
    );
    let authored = author(
        skeleton,
        vec![
            c(&before, vec![t(skeleton, &before, "ページ ")]),
            f(&lead),
            x(&field.code_id),
            f(&trail),
            c(&after, vec![t(skeleton, &after, " 終")]),
        ],
    )
    .unwrap();
    let (package, _) = export(
        &document,
        &set,
        &[(5, DocxTargetStateV1::PresentGraph(authored.target))],
    );
    let reopened = DocxPreservedDocument::parse(&package, DocxArchiveLimits::default()).unwrap();
    let manifest = reopened
        .paragraph_manifests_v1()
        .iter()
        .find(|item| item.paragraph_path == paragraph_path(5))
        .unwrap();
    let payloads: Vec<_> = manifest
        .items
        .iter()
        .filter_map(|item| match item {
            crate::parser::docx::preserved::DocxParagraphItemV1::OpaqueCode {
                payload_sha256,
                ..
            } => Some(payload_sha256.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(payloads, std::slice::from_ref(&field.payload_sha256));
    // No Run may cross the field.
    assert!(matches!(
        author(
            skeleton,
            vec![
                f(&lead),
                x(&field.code_id),
                f(&trail),
                c(&before, vec![]),
                c(&after, vec![]),
            ],
        ),
        Err(DocxTargetError::UnsupportedMovement(_))
    ));
    assert!(matches!(
        author(
            skeleton,
            vec![
                c(&before, vec![]),
                x(&field.code_id),
                f(&lead),
                f(&trail),
                c(&after, vec![]),
            ],
        ),
        Err(DocxTargetError::UnsupportedFixedOccurrenceTopology(_))
            | Err(DocxTargetError::UnsupportedMovement(_))
    ));
    // A fldSimple with no result is movable paragraph content.
    let simple = unit(&set, 21);
    let field = simple.opaque(&codes(simple)[0]).unwrap();
    assert_eq!(
        field.placement,
        DocxTargetOpaquePlacementV1::ParagraphContent
    );
    let [left, right] = <[String; 2]>::try_from(runs(simple)).unwrap();
    let moved = author(
        simple,
        vec![
            x(&field.code_id),
            c(&right, vec![t(simple, &right, "。")]),
            c(&left, vec![t(simple, &left, "日付")]),
        ],
    )
    .unwrap();
    assert_eq!(moved.plain_text, "。日付");
    assert!(matches!(
        author(
            simple,
            vec![c(&left, vec![x(&field.code_id)]), c(&right, vec![])]
        ),
        Err(DocxTargetError::InvalidContainerParent(_))
    ));
}

#[test]
fn namespace_closure_patches_rebinds_shadowed_prefixes_and_rejects_unclassified() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 6);
    assert_eq!(skeleton.capability, DocxTargetCapabilityV1::Editable);
    let [alpha, beta, gamma, delta] = <[String; 4]>::try_from(runs(skeleton)).unwrap();
    let hyperlink = &hyperlinks(skeleton)[0];
    let alpha_deps = &skeleton.container(&alpha).unwrap().namespace_dependencies;
    assert!(alpha_deps.contains(&DocxNamespaceDependencyV1 {
        prefix: DocxNamespacePrefixV1::Named("w2".into()),
        namespace_uri: W.into(),
        use_site: DocxNamespaceUseV1::ElementName,
    }));
    let delta_deps = &skeleton.container(&delta).unwrap().namespace_dependencies;
    assert!(delta_deps.contains(&DocxNamespaceDependencyV1 {
        prefix: DocxNamespacePrefixV1::Named("w14".into()),
        namespace_uri: "http://schemas.microsoft.com/office/word/2010/wordml".into(),
        use_site: DocxNamespaceUseV1::McIgnorable,
    }));
    assert!(delta_deps.contains(&DocxNamespaceDependencyV1 {
        prefix: DocxNamespacePrefixV1::Named("mc".into()),
        namespace_uri: "http://schemas.openxmlformats.org/markup-compatibility/2006".into(),
        use_site: DocxNamespaceUseV1::AttributeName,
    }));
    // alpha (w2, declared on the paragraph) enters the shadowing hyperlink:
    // a local redeclaration is proven safe and applied.
    let authored = author(
        skeleton,
        vec![
            c(
                hyperlink,
                vec![
                    c(&beta, vec![t(skeleton, &beta, "ベータ")]),
                    c(&alpha, vec![t(skeleton, &alpha, "アルファ")]),
                ],
            ),
            c(&gamma, vec![t(skeleton, &gamma, "ガンマ")]),
            c(&delta, vec![t(skeleton, &delta, "デルタ")]),
        ],
    )
    .unwrap();
    let decoded = decode(skeleton, &authored.target).unwrap();
    let patches = namespace_closure_patches(skeleton, decoded.nodes()).unwrap();
    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].wrapper_source_id, alpha);
    assert_eq!(
        patches[0].ordered_declarations,
        [(Some("w2".to_string()), W.to_string())]
    );
    assert_eq!(
        patches[0].destination_parent,
        DocxTargetContainerParentV1::Container(hyperlink.clone())
    );
    let (package, _) = export(
        &document,
        &set,
        &[(6, DocxTargetStateV1::PresentGraph(authored.target))],
    );
    let part = member(&package, "word/document.xml");
    let observed = observe(&part, 6);
    let run_names: Vec<_> = observed
        .iter()
        .filter(|(name, _, _)| name.ends_with("}r") || name.ends_with("}t"))
        .map(|(name, _, _)| name.clone())
        .collect();
    assert!(run_names
        .iter()
        .all(|name| name.starts_with(&format!("{{{W}}}"))));
    assert!(part.contains(
        "<w2:r xmlns:w2=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">"
    ));
    let patched = DocxPreservedDocument::parse(&package, DocxArchiveLimits::default()).unwrap();
    assert!(patched.spans().iter().any(
        |span| span.source == "アルファ" && span.relationship_id.as_deref() == Some("rIdLink")
    ));
    // The deterministic patch hash is the rendered open tag.
    assert_eq!(
        patches[0].rendered_open_sha256,
        super::super::sha256(
            b"<w2:r xmlns:w2=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">"
        )
    );
    // gamma carries an unclassified mc attribute: entering the hyperlink is
    // a closure conflict before any write plan; reordering in place is fine.
    assert!(matches!(
        author(
            skeleton,
            vec![
                c(&alpha, vec![]),
                c(hyperlink, vec![c(&beta, vec![]), c(&gamma, vec![])]),
                c(&delta, vec![]),
            ],
        ),
        Err(DocxTargetError::NamespaceClosureConflict(_))
    ));
    assert!(author(
        skeleton,
        vec![
            c(&delta, vec![]),
            c(&gamma, vec![]),
            c(hyperlink, vec![c(&beta, vec![])]),
            c(&alpha, vec![]),
        ],
    )
    .is_ok());
    // delta's mc:Ignorable tokens resolve in the hyperlink too.
    assert!(author(
        skeleton,
        vec![
            c(&alpha, vec![]),
            c(hyperlink, vec![c(&beta, vec![]), c(&delta, vec![])]),
            c(&gamma, vec![]),
        ],
    )
    .is_ok());
    // beta leaving the hyperlink leaves it empty, which is rejected.
    assert!(matches!(
        author(
            skeleton,
            vec![
                c(&alpha, vec![]),
                c(&beta, vec![]),
                c(hyperlink, vec![]),
                c(&gamma, vec![]),
                c(&delta, vec![])
            ],
        ),
        Err(DocxTargetError::InvalidContainerParent(_))
    ));
}

#[test]
fn literal_special_characters_and_whitespace_round_trip_exactly() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 18);
    let run = &runs(skeleton)[0];
    assert_eq!(skeleton.text_templates.len(), 3);
    assert_eq!(skeleton.writable_text_intervals().len(), 1);
    let text = " 右<&>\r左\t\n\u{200f}e\u{301} ";
    let authored = author_docx_plain_target_v1(
        &context(skeleton),
        skeleton,
        text,
        DocxPlainTextPlacementV1::OnlyWritableTextInterval,
    )
    .unwrap();
    assert_eq!(authored.plain_text, text);
    assert_eq!(
        authored.target,
        "<c id=\"1\"><t> 右&lt;&amp;&gt;&#xD;左\t\n\u{200f}e\u{301} </t></c>"
    );
    let projected = project_docx_target_v1(
        &context(skeleton),
        skeleton,
        &target_state(&DocxTargetStateV1::PresentGraph(authored.target.clone())),
        &limits(),
    )
    .unwrap();
    let TargetContentProjection::DocxInline {
        plain_text,
        target_graph_sha256,
        ..
    } = projected
    else {
        panic!("DOCX-bound units always project inline");
    };
    assert_eq!(plain_text, text);
    assert_eq!(target_graph_sha256, authored.target_graph_sha256);
    let (package, _) = export(
        &document,
        &set,
        &[(18, DocxTargetStateV1::PresentGraph(authored.target))],
    );
    let reopened = DocxPreservedDocument::parse(&package, DocxArchiveLimits::default()).unwrap();
    let spans: Vec<_> = reopened
        .spans()
        .iter()
        .filter(|span| span.paragraph_path == paragraph_path(18))
        .collect();
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].source, text);
    assert!(member(&package, "word/document.xml")
        .contains("<w:t xml:space=\"preserve\"> 右&lt;&amp;&gt;&#13;左"));
    let _ = run;
}

#[test]
fn absence_and_present_empty_are_distinct_typed_states() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 0);
    let unset =
        author_docx_target_v1(&context(skeleton), skeleton, DocxTargetIntentV1::Unset).unwrap();
    let clear =
        author_docx_target_v1(&context(skeleton), skeleton, DocxTargetIntentV1::Clear).unwrap();
    assert_eq!((unset.target.as_str(), unset.target_present), ("", false));
    assert_eq!((clear.target.as_str(), clear.target_present), ("", true));
    assert_eq!(unset.plain_text, "");
    assert_eq!(clear.plain_text, "");
    assert_ne!(unset.target_graph_sha256, clear.target_graph_sha256);
    let absent = project_docx_target_v1(
        &context(skeleton),
        skeleton,
        &target_state(&DocxTargetStateV1::Absent),
        &limits(),
    )
    .unwrap();
    let empty = project_docx_target_v1(
        &context(skeleton),
        skeleton,
        &target_state(&DocxTargetStateV1::PresentEmpty),
        &limits(),
    )
    .unwrap();
    let TargetContentProjection::DocxInline {
        present: absent_present,
        nodes: absent_nodes,
        ..
    } = absent
    else {
        panic!()
    };
    let TargetContentProjection::DocxInline {
        present: empty_present,
        nodes: empty_nodes,
        ..
    } = empty
    else {
        panic!()
    };
    assert!(!absent_present && absent_nodes.is_empty());
    assert!(empty_present);
    assert_eq!(
        empty_nodes.len(),
        3,
        "structural clear keeps every container"
    );
    assert!(!empty_nodes
        .iter()
        .any(|node| matches!(node, DocxTargetNodeV1::Text { .. })));
    // The typed pair rule, without any string sniffing.
    assert_eq!(
        DocxTargetStateV1::from_pair("", false).unwrap(),
        DocxTargetStateV1::Absent
    );
    assert_eq!(
        DocxTargetStateV1::from_pair("", true).unwrap(),
        DocxTargetStateV1::PresentEmpty
    );
    assert!(matches!(
        DocxTargetStateV1::from_pair("<c id=\"1\"></c>", false),
        Err(DocxTargetError::MalformedTargetGraph(_))
    ));
    assert_eq!(
        DocxTargetStateV1::from_pair("Hello", true).unwrap(),
        DocxTargetStateV1::PresentGraph("Hello".into())
    );
    // A DOCX-bound plain string never falls back to source or plain text.
    assert!(matches!(
        project_docx_target_v1(
            &context(skeleton),
            skeleton,
            &target_state(&DocxTargetStateV1::PresentGraph("Hello".into())),
            &limits()
        ),
        Err(DocxTargetError::MalformedTargetGraph(_))
    ));
    // Present-empty clears only editable text in the output.
    let (package, receipt) = export(&document, &set, &[(0, DocxTargetStateV1::PresentEmpty)]);
    assert!(receipt.changed);
    let observed = observe(&member(&package, "word/document.xml"), 0);
    assert!(!observed.iter().any(|(name, _, _)| name.ends_with("}t")));
    assert!(observed
        .iter()
        .any(|(name, _, _)| name.ends_with("}footnoteReference")));
    assert!(observed
        .iter()
        .any(|(name, _, _)| name.ends_with("}hyperlink")));
    // Present-identical is a byte-exact no-op with translation intent.
    let (package, receipt) = export(
        &document,
        &set,
        &[(
            0,
            DocxTargetStateV1::PresentGraph(skeleton.source_canonical().into()),
        )],
    );
    assert_eq!(package, FIXTURE);
    assert!(!receipt.changed);
    assert_eq!(receipt.output_package_sha256, receipt.source_package_sha256);
}

#[test]
fn missing_duplicate_wrong_kind_and_wrong_parent_tokens_are_rejected() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 0);
    let source = skeleton.source_canonical();
    assert_eq!(source, "<c id=\"1\"><c id=\"2\"><t>body</t></c></c><c id=\"3\"><t>Link</t></c><c id=\"4\"><t>note</t><x id=\"1\"/></c>");
    type Case = (&'static str, fn(&DocxTargetError) -> bool);
    let cases: [Case; 12] = [
        // missing Run 4
        ("<c id=\"1\"><c id=\"2\"><t>b</t></c></c><c id=\"3\"><t>L</t></c><x id=\"1\"/>", |e| matches!(e, DocxTargetError::MissingReference(_))),
        // duplicate Run 3
        ("<c id=\"1\"><c id=\"2\"><t>b</t></c></c><c id=\"3\"></c><c id=\"3\"></c><c id=\"4\"><x id=\"1\"/></c>", |e| matches!(e, DocxTargetError::DuplicateReference(_))),
        // missing code
        ("<c id=\"1\"><c id=\"2\"><t>b</t></c></c><c id=\"3\"></c><c id=\"4\"></c>", |e| matches!(e, DocxTargetError::MissingReference(_))),
        // duplicate code
        ("<c id=\"1\"><c id=\"2\"><t>b</t></c></c><c id=\"3\"></c><c id=\"4\"><x id=\"1\"/><x id=\"1\"/></c>", |e| matches!(e, DocxTargetError::DuplicateReference(_))),
        // unknown ordinal, zero, overflow, signed, leading zero, whitespace
        ("<c id=\"1\"><c id=\"2\"><t>b</t></c></c><c id=\"3\"></c><c id=\"4\"><x id=\"9\"/></c>", |e| matches!(e, DocxTargetError::UnknownReference(_))),
        ("<c id=\"0\"></c>", |e| matches!(e, DocxTargetError::MalformedTargetGraph(_))),
        ("<c id=\"99999999999999999999999\"></c>", |e| matches!(e, DocxTargetError::MalformedTargetGraph(_))),
        ("<c id=\"+1\"></c>", |e| matches!(e, DocxTargetError::MalformedTargetGraph(_))),
        ("<c id=\"01\"></c>", |e| matches!(e, DocxTargetError::MalformedTargetGraph(_))),
        // text outside a Run, nested hyperlink, Run inside Run
        ("<c id=\"1\"><t>x</t><c id=\"2\"></c></c><c id=\"3\"></c><c id=\"4\"><x id=\"1\"/></c>", |e| matches!(e, DocxTargetError::InvalidContainerParent(_))),
        ("<c id=\"1\"><c id=\"1\"></c></c>", |e| matches!(e, DocxTargetError::InvalidContainerParent(_) | DocxTargetError::DuplicateReference(_))),
        ("<c id=\"2\"><c id=\"3\"></c></c><c id=\"1\"></c><c id=\"4\"><x id=\"1\"/></c>", |e| matches!(e, DocxTargetError::InvalidContainerParent(_))),
    ];
    for (fragment, predicate) in cases {
        let error = decode(skeleton, fragment).unwrap_err();
        assert!(predicate(&error), "{fragment} -> {error:?}");
    }
    // Cross-kind references: a fixed-occurrence ordinal used as a code, and
    // an anchor token where none exists.
    let with_fixed = unit(&set, 4);
    assert!(matches!(
        decode(
            with_fixed,
            &with_fixed
                .source_canonical()
                .replacen("<f id=\"1\"/>", "<x id=\"1\"/>", 1)
        ),
        Err(DocxTargetError::UnknownReference(_)
            | DocxTargetError::DuplicateReference(_)
            | DocxTargetError::MissingReference(_))
    ));
    assert!(matches!(
        decode(skeleton, "<a id=\"1\"/>"),
        Err(DocxTargetError::UnknownReference(_))
    ));
    // Cross-unit: a valid fragment of another unit fails on this unit.
    let other = unit(&set, 4);
    assert!(decode(skeleton, other.source_canonical()).is_err());
    // A code moved out of its Run as a carrier into a *different* paragraph
    // zone is not expressible; here the footnote moves inside the hyperlink,
    // which shares the paragraph zone and is therefore legal.
    assert!(decode(
        skeleton,
        "<c id=\"1\"><c id=\"2\"><t>b</t></c><x id=\"1\"/></c><c id=\"3\"></c><c id=\"4\"></c>"
    )
    .is_ok());
    // Draft references to unknown identities.
    assert!(matches!(
        author(skeleton, vec![c("docx-container:v1:nope", vec![])]),
        Err(DocxTargetError::UnknownReference(_))
    ));
}

#[test]
fn canonical_spelling_is_the_only_durable_encoding() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 0);
    let source = skeleton.source_canonical();
    let variants = [
        source.replacen("id=\"1\"", "id='1'", 1),
        source.replacen("<x id=\"1\"/>", "<x id=\"1\" />", 1),
        source.replacen("<x id=\"1\"/>", "<x id=\"1\"></x>", 1),
        source.replacen("<t>body</t>", "<t>bo</t><t>dy</t>", 1),
        source.replacen("<t>body</t>", "<t>b&#111;dy</t>", 1),
        source.replacen("<t>body</t>", "<t>body</t> ", 1),
        source.replacen("<c id=\"3\">", "<c  id=\"3\">", 1),
        format!("{source}\n"),
        source.replacen(
            "<c id=\"3\"><t>Link</t></c>",
            "<c id=\"3\"><t></t><t>Link</t></c>",
            1,
        ),
    ];
    for variant in variants {
        let error = decode(skeleton, &variant).unwrap_err();
        assert!(
            matches!(
                error,
                DocxTargetError::NonCanonicalTargetGraph | DocxTargetError::MalformedTargetGraph(_)
            ),
            "{variant} -> {error:?}"
        );
    }
    // Escapes are exact: a literal `>` must be `&gt;`, CR must be `&#xD;`.
    let authored = author(
        skeleton,
        vec![
            c(
                &hyperlinks(skeleton)[0],
                vec![c(
                    &runs(skeleton)[0],
                    vec![t(skeleton, &runs(skeleton)[0], "a>b\rc")],
                )],
            ),
            c(&runs(skeleton)[1], vec![]),
            c(&runs(skeleton)[2], vec![x(&codes(skeleton)[0])]),
        ],
    )
    .unwrap();
    assert!(authored.target.contains("<t>a&gt;b&#xD;c</t>"));
    assert_eq!(
        decode(skeleton, &authored.target.replace("&#xD;", "&#13;")).unwrap_err(),
        DocxTargetError::NonCanonicalTargetGraph
    );
    assert_eq!(
        decode(skeleton, &authored.target.replace("&gt;", ">")).unwrap_err(),
        DocxTargetError::NonCanonicalTargetGraph
    );
}

#[test]
fn malformed_and_oversized_fragments_fail_before_materialization() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 0);
    let source = skeleton.source_canonical().to_owned();
    let malformed = [
        format!("<!DOCTYPE x>{source}"),
        format!("<?pi x?>{source}"),
        format!("<!-- c -->{source}"),
        source.replacen("<t>body</t>", "<t><![CDATA[body]]></t>", 1),
        source.replacen("<t>body</t>", "<t>&foo;</t>", 1),
        source.replacen("<t>body</t>", "<t>&#0;</t>", 1),
        source.replacen("<t>body</t>", "<t>\u{1}</t>", 1),
        format!("</hc:target><hc:target xmlns:hc=\"urn:housecat:docx-target:v1\">{source}"),
        format!("<hc:target xmlns:hc=\"urn:housecat:docx-target:v1\">{source}</hc:target>"),
        format!("<target>{source}</target>"),
        format!("<root>{source}</root>"),
        source.replacen("<c id=\"1\">", "<c xmlns=\"urn:x\" id=\"1\">", 1),
        source.replacen("<c id=\"1\">", "<c id=\"1\" extra=\"1\">", 1),
        source.replacen("<c id=\"1\">", "<c id=\"1\" xmlns:z=\"urn:z\">", 1),
        source.replacen("<t>body</t>", "<t id=\"1\">body</t>", 1),
        source.replacen("<t>body</t>", "<t><t>body</t></t>", 1),
        "<c id=\"1\">".into(),
        "text".into(),
    ];
    for fragment in malformed {
        let error = decode(skeleton, &fragment).unwrap_err();
        assert!(
            matches!(
                error,
                DocxTargetError::MalformedTargetGraph(_)
                    | DocxTargetError::NonCanonicalTargetGraph
                    | DocxTargetError::InvalidXmlCharacter
            ),
            "{fragment:?} -> {error:?}"
        );
    }
    assert!(matches!(
        decode_docx_target_fragment_v1(skeleton, &[0xff, 0xfe], &limits()),
        Err(DocxTargetError::MalformedTargetGraph(_))
    ));
    // Every budget boundary.
    let mut tight = limits();
    tight.max_fragment_bytes = source.len() as u64 - 1;
    assert_eq!(
        decode_docx_target_fragment_v1(skeleton, source.as_bytes(), &tight).unwrap_err(),
        DocxTargetError::TargetLimitExceeded("fragment bytes")
    );
    tight.max_fragment_bytes = source.len() as u64;
    assert!(decode_docx_target_fragment_v1(skeleton, source.as_bytes(), &tight).is_ok());
    let mut nodes = limits();
    // 8 elements + 3 text nodes.
    nodes.max_nodes = 10;
    assert_eq!(
        decode_docx_target_fragment_v1(skeleton, source.as_bytes(), &nodes).unwrap_err(),
        DocxTargetError::TargetLimitExceeded("nodes")
    );
    nodes.max_nodes = 11;
    assert!(decode_docx_target_fragment_v1(skeleton, source.as_bytes(), &nodes).is_ok());
    let mut depth = limits();
    depth.max_depth = 2;
    assert_eq!(
        decode_docx_target_fragment_v1(skeleton, source.as_bytes(), &depth).unwrap_err(),
        DocxTargetError::TargetLimitExceeded("depth")
    );
    depth.max_depth = 3;
    assert!(decode_docx_target_fragment_v1(skeleton, source.as_bytes(), &depth).is_ok());
    let mut text = limits();
    text.max_decoded_text_bytes = 11;
    assert_eq!(
        decode_docx_target_fragment_v1(skeleton, source.as_bytes(), &text).unwrap_err(),
        DocxTargetError::TargetLimitExceeded("decoded text")
    );
    text.max_decoded_text_bytes = 12;
    assert!(decode_docx_target_fragment_v1(skeleton, source.as_bytes(), &text).is_ok());
    // Adapters cannot raise the hard caps.
    let mut huge = limits();
    huge.max_fragment_bytes = u64::MAX;
    huge.max_nodes = u64::MAX;
    huge.max_depth = u32::MAX;
    huge.max_decoded_text_bytes = u64::MAX;
    assert_eq!(huge.clamped(), limits());
    let deep = format!("{}{}", "<c id=\"1\">".repeat(600), "</c>".repeat(600));
    assert_eq!(
        decode_docx_target_fragment_v1(skeleton, deep.as_bytes(), &huge).unwrap_err(),
        DocxTargetError::TargetLimitExceeded("depth")
    );
    // Locked units reject every present state before parsing anything.
    let locked = unit(&set, 7);
    assert!(matches!(
        decode(locked, "<!DOCTYPE x>"),
        Err(DocxTargetError::UnsupportedVisibleOpaque(_))
    ));
}

#[test]
fn stale_identity_and_wrong_witnesses_are_rejected() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 0);
    let mut stale = context(skeleton);
    stale.source_graph_sha256 = "00".repeat(32);
    assert_eq!(
        author_docx_target_v1(&stale, skeleton, DocxTargetIntentV1::Unset).unwrap_err(),
        DocxTargetError::StaleSourceGraph
    );
    let mut stale = context(skeleton);
    stale.target_skeleton_sha256 = "00".repeat(32);
    assert_eq!(
        project_docx_target_v1(
            &stale,
            skeleton,
            &target_state(&DocxTargetStateV1::Absent),
            &limits()
        )
        .unwrap_err(),
        DocxTargetError::StaleTargetSkeleton
    );
    let mut stale = context(skeleton);
    stale.document_epoch = Uuid::nil();
    assert_eq!(
        author_docx_target_v1(&stale, skeleton, DocxTargetIntentV1::Clear).unwrap_err(),
        DocxTargetError::StaleDocumentEpoch
    );
    // Another unit's context.
    assert_eq!(
        author_docx_target_v1(&context(unit(&set, 1)), skeleton, DocxTargetIntentV1::Unset)
            .unwrap_err(),
        DocxTargetError::StaleSourceGraph
    );
    // Coverage: stale snapshot digests, wrong package, nil epoch.
    let mut snaps = snapshots(&set, &[]);
    snaps[0].source_graph_sha256 = "00".repeat(32);
    assert_eq!(
        coverage(&document, &set, &snaps).unwrap_err(),
        DocxTargetError::StaleSourceGraph
    );
    let mut snaps = snapshots(&set, &[]);
    snaps[0].target_skeleton_sha256 = "00".repeat(32);
    assert_eq!(
        coverage(&document, &set, &snaps).unwrap_err(),
        DocxTargetError::StaleTargetSkeleton
    );
    assert_eq!(
        verify_docx_target_coverage_v1(
            &document,
            &set,
            Uuid::nil(),
            &snapshots(&set, &[]),
            limits()
        )
        .unwrap_err(),
        DocxTargetError::StaleDocumentEpoch
    );
    let other =
        DocxPreservedDocument::parse(SOURCE_GRAPH_FIXTURE, DocxArchiveLimits::default()).unwrap();
    assert_eq!(
        coverage(&other, &set, &snapshots(&set, &[])).unwrap_err(),
        DocxTargetError::WrongFile
    );
    // Digest witnesses bind epoch and segment identity.
    let coverage = coverage(&document, &set, &snapshots(&set, &[])).unwrap();
    let other_epoch = verify_docx_target_coverage_v1(
        &document,
        &set,
        Uuid::from_u128(9),
        &snapshots(&set, &[]),
        limits(),
    )
    .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let a = write(&document, &set, coverage, &directory.path().join("a.docx")).unwrap();
    let b = write(
        &document,
        &set,
        other_epoch,
        &directory.path().join("b.docx"),
    )
    .unwrap();
    assert_ne!(
        a.witnesses[0].target_graph_sha256,
        b.witnesses[0].target_graph_sha256
    );
    assert_eq!(a.witnesses[0].segment_revision, 3);
}

#[test]
fn full_file_coverage_requires_every_unit_exactly_once() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let complete = snapshots(&set, &[]);
    assert!(coverage(&document, &set, &complete).is_ok());
    let mut missing = complete.clone();
    missing.pop();
    assert!(matches!(
        coverage(&document, &set, &missing),
        Err(DocxTargetError::TargetCoverageMismatch(_))
    ));
    let mut duplicate = complete.clone();
    duplicate[1] = duplicate[0].clone();
    assert!(matches!(
        coverage(&document, &set, &duplicate),
        Err(DocxTargetError::TargetCoverageMismatch(_))
    ));
    let mut extra = complete.clone();
    extra.push(complete[0].clone());
    assert!(matches!(
        coverage(&document, &set, &extra),
        Err(DocxTargetError::TargetCoverageMismatch(_))
    ));
    let mut same_segment = complete.clone();
    same_segment[1].segment_id = same_segment[0].segment_id;
    assert!(matches!(
        coverage(&document, &set, &same_segment),
        Err(DocxTargetError::TargetCoverageMismatch(_))
    ));
    // A malformed present unit fails the whole file before any write.
    let mut shifted = complete.clone();
    shifted[1].segment_index = 5;
    assert!(matches!(
        coverage(&document, &set, &shifted),
        Err(DocxTargetError::TargetCoverageMismatch(_))
    ));
    let mut absent_with_bytes = complete.clone();
    absent_with_bytes[0].target = "<c id=\"1\"></c>".into();
    assert!(matches!(
        coverage(&document, &set, &absent_with_bytes),
        Err(DocxTargetError::MalformedTargetGraph(_))
    ));
    let mut malformed = complete.clone();
    malformed[0].target = "<c id=\"1\">".into();
    malformed[0].target_present = true;
    assert!(matches!(
        coverage(&document, &set, &malformed),
        Err(DocxTargetError::MalformedTargetGraph(_))
    ));
    // Edits in header, footer and footnote parts are delivered together.
    let footer = set
        .unit("word/footer1.xml", &format!("/{{{W}}}ftr[0]/{{{W}}}p[0]"))
        .unwrap();
    let footer_text = author_docx_plain_target_v1(
        &context(footer),
        footer,
        "フッター",
        DocxPlainTextPlacementV1::OnlyWritableTextInterval,
    )
    .unwrap();
    let mut states = complete.clone();
    for snapshot in &mut states {
        if snapshot.part_uri == "word/footer1.xml" {
            snapshot.target = footer_text.target.clone();
            snapshot.target_present = true;
        }
    }
    let verified = coverage(&document, &set, &states).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("footer.docx");
    let receipt = write(&document, &set, verified, &output).unwrap();
    assert_eq!(receipt.changed_paragraph_count, 1);
    let package = fs::read(output).unwrap();
    assert!(member(&package, "word/footer1.xml").contains("<w:t>フッター</w:t>"));
    assert_eq!(
        member(&package, "word/document.xml"),
        member(FIXTURE, "word/document.xml")
    );
}

#[test]
fn failed_writes_leave_an_existing_destination_untouched() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let verified = coverage(&document, &set, &snapshots(&set, &[])).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("sentinel.docx");
    fs::write(&output, b"SENTINEL").unwrap();
    // A lease for another package or epoch never yields a plan.
    let other =
        DocxPreservedDocument::parse(SOURCE_GRAPH_FIXTURE, DocxArchiveLimits::default()).unwrap();
    let other_set = other.target_skeletons_v1().unwrap();
    let wrong_lease = DocxExportLease::unguarded(other.package_sha256(), epoch());
    assert_eq!(
        prepare_docx_export_v1(&wrong_lease, &set, verified.clone()).unwrap_err(),
        DocxTargetError::WrongFile
    );
    let stale_lease = DocxExportLease::unguarded(document.package_sha256(), Uuid::from_u128(2));
    assert_eq!(
        prepare_docx_export_v1(&stale_lease, &set, verified.clone()).unwrap_err(),
        DocxTargetError::StaleDocumentEpoch
    );
    let lease = DocxExportLease::unguarded(document.package_sha256(), epoch());
    assert_eq!(
        prepare_docx_export_v1(&lease, &other_set, verified.clone()).unwrap_err(),
        DocxTargetError::WrongFile
    );
    let plan = prepare_docx_export_v1(&lease, &set, verified.clone()).unwrap();
    // Rendering against another document or into an unwritable place
    // publishes nothing.
    let staged_path = directory.path().join("staged.docx");
    assert_eq!(
        render_docx_export_v1(&other, &set, &plan, &staged_path).unwrap_err(),
        DocxTargetError::WrongFile
    );
    assert!(!staged_path.exists());
    let missing_parent = directory.path().join("missing").join("staged.docx");
    assert!(matches!(
        render_docx_export_v1(&document, &set, &plan, &missing_parent),
        Err(DocxTargetError::Io(_))
    ));
    assert_eq!(fs::read(&output).unwrap(), b"SENTINEL");
    // A staged file altered after rendering, or a lease that no longer
    // matches, is refused before the destination is touched.
    let staged = render_docx_export_v1(&document, &set, &plan, &staged_path).unwrap();
    fs::write(&staged_path, b"TAMPERED").unwrap();
    assert!(matches!(
        publish_docx_export_v1(&lease, &document, &set, staged.clone(), &output),
        Err(DocxTargetError::OutputValidationFailed(_))
    ));
    assert_eq!(fs::read(&output).unwrap(), b"SENTINEL");
    let staged = render_docx_export_v1(&document, &set, &plan, &staged_path).unwrap();
    assert_eq!(
        publish_docx_export_v1(&stale_lease, &document, &set, staged.clone(), &output).unwrap_err(),
        DocxTargetError::StaleDocumentEpoch
    );
    assert_eq!(
        publish_docx_export_v1(&lease, &other, &set, staged.clone(), &output).unwrap_err(),
        DocxTargetError::WrongFile
    );
    assert_eq!(fs::read(&output).unwrap(), b"SENTINEL");
    // A successful publish replaces the sentinel atomically.
    let receipt = publish_docx_export_v1(&lease, &document, &set, staged, &output).unwrap();
    assert!(!receipt.changed);
    assert_eq!(fs::read(&output).unwrap(), FIXTURE);
    assert!(!staged_path.exists());
}

#[test]
fn locked_visible_opaque_rejects_every_present_state() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 7);
    let DocxTargetCapabilityV1::LockedVisibleOpaque { codes } = &skeleton.capability else {
        panic!("{:?}", skeleton.capability);
    };
    assert_eq!(codes[0].1, DocxOpaqueKindV1::RevisionInsertion);
    for intent in [
        DocxTargetIntentV1::Clear,
        DocxTargetIntentV1::Graph(DocxTargetGraphDraftV1 {
            roots: nodes_to_draft(skeleton.source_nodes()),
        }),
    ] {
        assert!(matches!(
            author_docx_target_v1(&context(skeleton), skeleton, intent),
            Err(DocxTargetError::UnsupportedVisibleOpaque(_))
        ));
    }
    for state in [
        DocxTargetStateV1::PresentEmpty,
        DocxTargetStateV1::PresentGraph(skeleton.source_canonical().into()),
    ] {
        assert!(matches!(
            project_docx_target_v1(
                &context(skeleton),
                skeleton,
                &target_state(&state),
                &limits()
            ),
            Err(DocxTargetError::UnsupportedVisibleOpaque(_))
        ));
        assert!(matches!(
            coverage(&document, &set, &snapshots(&set, &[(7, state)])),
            Err(DocxTargetError::UnsupportedVisibleOpaque(_))
        ));
    }
    assert!(matches!(
        author_docx_plain_target_v1(
            &context(skeleton),
            skeleton,
            "x",
            DocxPlainTextPlacementV1::OnlyWritableTextInterval
        ),
        Err(DocxTargetError::UnsupportedVisibleOpaque(_))
    ));
    assert!(author_docx_target_v1(&context(skeleton), skeleton, DocxTargetIntentV1::Unset).is_ok());
    let (package, _) = export(&document, &set, &[(7, DocxTargetStateV1::Absent)]);
    assert_eq!(package, FIXTURE);
    // An unmatched hyperlink relationship also locks its unit.
    assert_eq!(
        unit(&set, 20).capability,
        DocxTargetCapabilityV1::InvalidFixedOccurrenceTopology {
            canonical_code: diagnostic::UNMATCHED_HYPERLINK_RELATIONSHIP.into()
        }
    );
}

#[test]
fn fixed_semantic_container_keeps_parent_while_children_reorder() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 17);
    assert_eq!(skeleton.capability, DocxTargetCapabilityV1::Editable);
    let sdt = skeleton
        .containers
        .iter()
        .find(|item| item.kind == DocxTargetContainerKindV1::InlineSdt)
        .unwrap();
    assert_eq!(
        sdt.movement,
        DocxTargetContainerMovementV1::FixedSemanticBoundary
    );
    let [pre, s1, s2, post] = <[String; 4]>::try_from(runs(skeleton)).unwrap();
    assert_eq!(
        skeleton.container(&s1).unwrap().source_parent,
        DocxTargetContainerParentV1::Container(sdt.container_id.clone())
    );
    let zone = skeleton
        .movement_zones
        .iter()
        .find(|zone| zone.movement_zone_id == skeleton.container(&s1).unwrap().movement_zone_id)
        .unwrap();
    assert_eq!(
        zone.source_parent,
        DocxTargetMovementZoneParentV1::FixedSemanticContainer(sdt.container_id.clone())
    );
    let authored = author(
        skeleton,
        vec![
            c(&pre, vec![t(skeleton, &pre, "前")]),
            c(
                &sdt.container_id,
                vec![
                    c(&s2, vec![t(skeleton, &s2, "二")]),
                    c(&s1, vec![t(skeleton, &s1, "一")]),
                ],
            ),
            c(&post, vec![t(skeleton, &post, "後")]),
        ],
    )
    .unwrap();
    // The container keeps its position: no Run may cross it.
    for roots in [
        vec![
            c(&post, vec![]),
            c(&sdt.container_id, vec![c(&s1, vec![]), c(&s2, vec![])]),
            c(&pre, vec![]),
        ],
        vec![
            c(&pre, vec![]),
            c(&post, vec![]),
            c(&sdt.container_id, vec![c(&s1, vec![]), c(&s2, vec![])]),
        ],
        vec![
            c(&sdt.container_id, vec![c(&s1, vec![]), c(&s2, vec![])]),
            c(&pre, vec![]),
            c(&post, vec![]),
        ],
    ] {
        assert!(matches!(
            author(skeleton, roots),
            Err(DocxTargetError::UnsupportedMovement(_))
        ));
    }
    let (package, _) = export(
        &document,
        &set,
        &[(17, DocxTargetStateV1::PresentGraph(authored.target))],
    );
    let observed = observe(&member(&package, "word/document.xml"), 17);
    let names: Vec<_> = observed
        .iter()
        .map(|(name, _, _)| name.rsplit('}').next().unwrap().to_owned())
        .collect();
    assert_eq!(
        names,
        [
            "r",
            "t",
            "sdt",
            "sdtPr",
            "alias",
            "sdtContent",
            "r",
            "rPr",
            "b",
            "t",
            "r",
            "t",
            "r",
            "t"
        ]
    );
    // Leaving or entering the container is not a same-zone movement.
    assert!(matches!(
        author(
            skeleton,
            vec![
                c(&pre, vec![]),
                c(&sdt.container_id, vec![c(&s2, vec![])]),
                c(&s1, vec![]),
                c(&post, vec![])
            ]
        ),
        Err(DocxTargetError::UnsupportedMovement(_))
    ));
    assert!(matches!(
        author(
            skeleton,
            vec![
                c(
                    &sdt.container_id,
                    vec![c(&s1, vec![]), c(&s2, vec![]), c(&pre, vec![])]
                ),
                c(&post, vec![])
            ]
        ),
        Err(DocxTargetError::UnsupportedMovement(_))
    ));
    // The container cannot change parent.
    let hyperlink_unit = unit(&set, 0);
    assert!(matches!(
        author(
            skeleton,
            vec![
                c(&pre, vec![]),
                c(
                    &post,
                    vec![c(&sdt.container_id, vec![c(&s1, vec![]), c(&s2, vec![])])]
                )
            ]
        ),
        Err(DocxTargetError::InvalidContainerParent(_) | DocxTargetError::UnsupportedMovement(_))
    ));
    let _ = hyperlink_unit;
}

#[test]
fn unwritable_text_shells_lock_the_unit_and_never_lose_source_text() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 19);
    // The foreign attribute on the first `w:t` locks the whole unit rather
    // than letting present-empty or an edit delete "locked shell".
    assert_eq!(
        skeleton.capability,
        DocxTargetCapabilityV1::InvalidFixedOccurrenceTopology {
            canonical_code: diagnostic::UNWRITABLE_TEXT_SHELL.into()
        }
    );
    assert_eq!(skeleton.text_intervals.len(), 2);
    assert!(skeleton.writable_text_intervals().is_empty());
    for intent in [
        DocxTargetIntentV1::Clear,
        DocxTargetIntentV1::Graph(DocxTargetGraphDraftV1 {
            roots: nodes_to_draft(skeleton.source_nodes()),
        }),
    ] {
        assert_eq!(
            author_docx_target_v1(&context(skeleton), skeleton, intent).unwrap_err(),
            DocxTargetError::UnsupportedFixedOccurrenceTopology(
                diagnostic::UNWRITABLE_TEXT_SHELL.into()
            )
        );
    }
    assert_eq!(
        author_docx_plain_target_v1(
            &context(skeleton),
            skeleton,
            "自由",
            DocxPlainTextPlacementV1::OnlyWritableTextInterval,
        )
        .unwrap_err(),
        DocxTargetError::UnsupportedFixedOccurrenceTopology(
            diagnostic::UNWRITABLE_TEXT_SHELL.into()
        )
    );
    for state in [
        DocxTargetStateV1::PresentEmpty,
        DocxTargetStateV1::PresentGraph("<c id=\"1\"></c><c id=\"2\"><t>自由</t></c>".into()),
    ] {
        assert!(matches!(
            coverage(&document, &set, &snapshots(&set, &[(19, state)])),
            Err(DocxTargetError::UnsupportedFixedOccurrenceTopology(_))
        ));
    }
    // Absence keeps the package, and therefore the text, byte-exact.
    let (package, receipt) = export(&document, &set, &[(19, DocxTargetStateV1::Absent)]);
    assert_eq!(package, FIXTURE);
    assert!(!receipt.changed);
    assert!(member(&package, "word/document.xml").contains("locked shell"));
    // Runs with several compatible shells stay writable and render through
    // exactly one shell per chunk.
    let multi = unit(&set, 18);
    assert_eq!(multi.capability, DocxTargetCapabilityV1::Editable);
    assert_eq!(multi.writable_text_intervals().len(), 1);
}

#[test]
fn field_instructions_with_language_text_lock_and_text_free_fields_do_not() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    for index in [24, 25, 26, 27, 28] {
        let skeleton = unit(&set, index);
        let DocxTargetCapabilityV1::LockedVisibleOpaque { codes } = &skeleton.capability else {
            panic!("paragraph {index}: {:?}", skeleton.capability);
        };
        assert_eq!(codes[0].1, DocxOpaqueKindV1::Field, "paragraph {index}");
        assert!(matches!(
            author_docx_target_v1(&context(skeleton), skeleton, DocxTargetIntentV1::Clear),
            Err(DocxTargetError::UnsupportedVisibleOpaque(_))
        ));
    }
    for index in [5, 21] {
        assert_eq!(
            unit(&set, index).capability,
            DocxTargetCapabilityV1::Editable
        );
    }
    use super::skeleton::field_instruction_is_text_free as text_free;
    for instruction in [
        " PAGE ",
        "PAGE \\* MERGEFORMAT",
        " DATE \\@ \"d MMMM yyyy\" ",
        " REF _Ref1 \\h ",
        "= SUM(ABOVE)",
        "toc \\o",
    ] {
        assert!(text_free(instruction), "{instruction}");
    }
    for instruction in [
        "",
        "   ",
        " QUOTE \"x\" ",
        " TC \"x\" ",
        " XE \"x\" ",
        " HYPERLINK \"u\" \\o \"tip\" ",
        " ASK name \"prompt\" ",
        " FILLIN \"p\" ",
        " MACROBUTTON Name Display ",
        " UNKNOWNFIELD ",
    ] {
        assert!(!text_free(instruction), "{instruction}");
    }
    let (package, _) = export(&document, &set, &[]);
    assert_eq!(package, FIXTURE);
}

#[test]
fn text_shell_prefix_is_a_run_dependency_closed_at_the_destination() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 22);
    assert_eq!(skeleton.capability, DocxTargetCapabilityV1::Editable);
    let hyperlink = &hyperlinks(skeleton)[0];
    let [inside, shell_run] = <[String; 2]>::try_from(runs(skeleton)).unwrap();
    assert!(skeleton
        .container(&shell_run)
        .unwrap()
        .namespace_dependencies
        .contains(&DocxNamespaceDependencyV1 {
            prefix: DocxNamespacePrefixV1::Named("w2".into()),
            namespace_uri: W.into(),
            use_site: DocxNamespaceUseV1::ElementName,
        }));
    // Moving the Run under the hyperlink that shadows `w2` is closed by a
    // proven-safe local redeclaration on the Run; the shell keeps its
    // WordprocessingML expanded name in the output.
    let authored = author(
        skeleton,
        vec![c(
            hyperlink,
            vec![
                c(&inside, vec![t(skeleton, &inside, "内")]),
                c(&shell_run, vec![t(skeleton, &shell_run, "殻")]),
            ],
        )],
    )
    .unwrap();
    let decoded = decode(skeleton, &authored.target).unwrap();
    let patches = namespace_closure_patches(skeleton, decoded.nodes()).unwrap();
    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].wrapper_source_id, shell_run);
    assert_eq!(
        patches[0].ordered_declarations,
        [(Some("w2".to_string()), W.to_string())]
    );
    let (package, _) = export(
        &document,
        &set,
        &[(22, DocxTargetStateV1::PresentGraph(authored.target))],
    );
    let part = member(&package, "word/document.xml");
    assert!(part.contains("<w:r xmlns:w2=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w2:t>殻</w2:t></w:r>"));
    let observed = observe(&part, 22);
    let texts: Vec<_> = observed
        .iter()
        .filter(|(name, _, _)| name.ends_with("}t"))
        .map(|(name, _, text)| (name.clone(), text.clone().unwrap()))
        .collect();
    assert_eq!(
        texts,
        [
            (format!("{{{W}}}t"), "内".to_string()),
            (format!("{{{W}}}t"), "殻".to_string())
        ]
    );
    let reopened = DocxPreservedDocument::parse(&package, DocxArchiveLimits::default()).unwrap();
    assert!(reopened
        .spans()
        .iter()
        .any(|span| span.source == "殻" && span.relationship_id.as_deref() == Some("rIdLink")));
}

#[test]
fn anchor_only_hyperlinks_are_locked() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 23);
    assert_eq!(
        skeleton.capability,
        DocxTargetCapabilityV1::InvalidFixedOccurrenceTopology {
            canonical_code: diagnostic::HYPERLINK_WITHOUT_RELATIONSHIP.into()
        }
    );
    assert!(skeleton
        .container(&hyperlinks(skeleton)[0])
        .unwrap()
        .relationship_id
        .is_none());
    assert!(matches!(
        author_docx_target_v1(&context(skeleton), skeleton, DocxTargetIntentV1::Clear),
        Err(DocxTargetError::UnsupportedFixedOccurrenceTopology(_))
    ));
    let (package, _) = export(&document, &set, &[(23, DocxTargetStateV1::Absent)]);
    assert_eq!(package, FIXTURE);
}

#[test]
fn target_graph_digest_matches_independent_oracle_fixture() {
    let case: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/docx-target-graph/target-graph-digest-v1.json"
    ))
    .unwrap();
    let digest = super::codec::target_graph_digest(
        Uuid::parse_str(case["document_epoch"].as_str().unwrap()).unwrap(),
        Uuid::parse_str(case["segment_id"].as_str().unwrap()).unwrap(),
        case["source_graph_sha256"].as_str().unwrap(),
        case["target_skeleton_sha256"].as_str().unwrap(),
        case["target_present"].as_bool().unwrap(),
        case["canonical_target"].as_str().unwrap(),
    )
    .unwrap();
    assert_eq!(
        digest,
        case["expected_target_graph_sha256"].as_str().unwrap()
    );
}

#[test]
fn skeleton_transcript_uses_frozen_framing_not_rust_discriminants() {
    let document = parsed();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = unit(&set, 4);
    // The footer unit's transcript is frozen by an independent Python
    // oracle from literal inputs; the engine must reproduce every ID and
    // the digest exactly.
    let case: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/docx-target-graph/skeleton-transcript-v1.json"
    ))
    .unwrap();
    let footer = set
        .unit(
            case["part_uri"].as_str().unwrap(),
            case["paragraph_path"].as_str().unwrap(),
        )
        .unwrap();
    assert_eq!(
        document.package_sha256(),
        case["package_sha256"].as_str().unwrap()
    );
    assert_eq!(
        footer.source_graph_sha256,
        case["source_graph_sha256"].as_str().unwrap()
    );
    assert_eq!(
        footer.containers[0].container_id,
        case["container_id"].as_str().unwrap()
    );
    assert_eq!(
        footer.containers[0].movement_zone_id,
        case["movement_zone_id"].as_str().unwrap()
    );
    assert_eq!(
        footer.text_intervals[0].interval_id,
        case["interval_id"].as_str().unwrap()
    );
    assert_eq!(
        footer.target_skeleton_sha256,
        case["expected_target_skeleton_sha256"].as_str().unwrap()
    );
    // The digest changes when any catalog field changes.
    let mut altered = skeleton.clone();
    altered.fixed_occurrences[0].source_left_neighbor_id = Some("x".into());
    assert_ne!(
        super::skeleton::target_skeleton_digest(&altered).unwrap(),
        skeleton.target_skeleton_sha256
    );
    // Namespace dependencies are catalog-ordered: Default first, then by
    // prefix, URI and use site.
    let ordered = unit(&set, 6);
    for container in &ordered.containers {
        let mut sorted = container.namespace_dependencies.clone();
        sorted.sort();
        assert_eq!(sorted, container.namespace_dependencies);
    }
    // Payload hashes are framed with their domain, not raw SHA-256.
    let run = skeleton.container(&runs(skeleton)[0]).unwrap();
    assert_ne!(run.open_payload_sha256, super::super::sha256(b"<w:r>"));
    assert_eq!(
        run.open_payload_sha256,
        super::skeleton::framed_payload_hash(b"HOUSECAT-DOCX-CONTAINER-OPEN", &[b"<w:r>"])
    );
}

/// Packet L00-02, item 5 (A4 correction from L07-03's report): present-empty
/// on a text-only paragraph exports. The cleared paragraph is still a unit
/// with empty text — the paragraph element survives with its run shells and
/// no editable text — not a paragraph-count change. Every other paragraph
/// and member is byte-identical, and the strict package parser reopens the
/// output.
#[test]
fn present_empty_on_a_text_only_paragraph_exports_as_a_unit_with_empty_text() {
    const LEGACY_UNIQUE: &[u8] =
        include_bytes!("../../../../tests/fixtures/docx-delivery/legacy-unique.docx");
    let document =
        DocxPreservedDocument::parse(LEGACY_UNIQUE, DocxArchiveLimits::default()).unwrap();
    let set = document.target_skeletons_v1().unwrap();
    // Unit 2 ("Beta " + "two", two runs, one bold) is text only: no opaque
    // code, no anchor.
    let skeleton = unit(&set, 2);
    assert!(skeleton.opaque_codes.is_empty() && skeleton.fixed_anchors.is_empty());
    assert!(!skeleton.source_canonical().is_empty());

    let verified = coverage(&document, &set, &snapshots(&set, &[(2, DocxTargetStateV1::PresentEmpty)])).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("cleared.docx");
    let receipt = write(&document, &set, verified, &output).unwrap();
    assert!(receipt.changed);
    assert_eq!(receipt.changed_paragraph_count, 1);
    let package = fs::read(&output).unwrap();

    // The paragraph is still there, with no editable text.
    let part = member(&package, "word/document.xml");
    let original_part = member(LEGACY_UNIQUE, "word/document.xml");
    assert_eq!(part.matches("<w:p>").count() + part.matches("<w:p ").count(),
        original_part.matches("<w:p>").count() + original_part.matches("<w:p ").count(),
        "paragraph count changed");
    let observed = observe(&part, 2);
    assert!(!observed.iter().any(|(name, _, _)| name.ends_with("}t")), "{observed:?}");
    assert!(observed.iter().any(|(name, _, _)| name.ends_with("}r")), "run shells survive: {observed:?}");
    assert!(observed.iter().any(|(name, _, _)| name.ends_with("}b")), "run properties survive: {observed:?}");
    for index in [0, 1, 3] {
        assert_eq!(observe(&part, index), observe(&original_part, index), "paragraph {index} changed");
    }
    assert!(!part.contains("Beta ") && !part.contains(">two<"), "{part}");
    assert!(part.contains("Alpha one") && part.contains("Gamma three"));
    // Every other member is byte-identical and the output reopens strictly.
    let reopened = DocxPreservedDocument::parse(&package, DocxArchiveLimits::default()).unwrap();
    for original in document.members() {
        if original.uri != "word/document.xml" {
            let output = reopened.members().iter().find(|m| m.uri == original.uri).unwrap();
            assert_eq!(output.uncompressed_sha256, original.uncompressed_sha256, "{}", original.uri);
        }
    }
    // Present-identical on the same unit is still a byte-exact no-op.
    let (noop, noop_receipt) = export(
        &document,
        &set,
        &[(2, DocxTargetStateV1::PresentGraph(skeleton.source_canonical().into()))],
    );
    assert_eq!(noop, LEGACY_UNIQUE);
    assert!(!noop_receipt.changed);
}
