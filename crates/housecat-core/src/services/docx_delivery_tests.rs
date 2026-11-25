//! Invariant tests for preserved DOCX delivery (packet L07-03). Every test
//! asserts row dumps, output digests or an independent oracle run; nothing
//! here trusts a service return value alone.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use rusqlite::Connection;
use uuid::Uuid;

use super::*;
use crate::db::archive_store::archive_store_tests::{dump, dump_all, listing, workspace, Workspace};
use crate::db::{ProjectRepository, SegmentRepository};
use crate::models::{
    ActorId, ApplyOutcome, EditSegmentRequestV2, FileStats, LanguageCode, OperationId, Project,
    ProjectFile, RevisionToken, SegmentPatchV2, TargetChangeV2,
};
use crate::parser::docx::{DocxTargetContainerKindV1, VerifiedDocxTargetSkeletonV1};
use crate::parser::{parsed_segment_to_model, BilingualParser, DocxParser};
use crate::services::edit::apply_edit_v2;

const TARGET_GRAPH_DOCX: &[u8] =
    include_bytes!("../../../../tests/fixtures/docx-target-graph/target-graph.docx");
const LEGACY_UNIQUE_DOCX: &[u8] =
    include_bytes!("../../../../tests/fixtures/docx-delivery/legacy-unique.docx");
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

const TABLES: [&str; 5] = [
    "preserved_documents",
    "asset_versions",
    "asset_owner_events",
    "segments",
    "project_files",
];

fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .canonicalize()
        .unwrap()
}

fn sha256_hex(bytes: &[u8]) -> String {
    crate::db::archive_store::sha256_hex(bytes)
}

fn project(ws: &Workspace) -> Uuid {
    let dir = ws.dir.path().join("project");
    fs::create_dir_all(&dir).unwrap();
    let project = Project::new(
        "docx delivery".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        dir,
    );
    ProjectRepository::new(&ws.db).create_project(&project).unwrap();
    project.id
}

fn project_dir(ws: &Workspace) -> PathBuf {
    ws.dir.path().join("project")
}

/// Import through the service and return the receipt.
fn import(ws: &Workspace, project_id: Uuid, bytes: &[u8], name: &str) -> DocxImportReceipt {
    let source = project_dir(ws).join(name);
    fs::write(&source, bytes).unwrap();
    import_docx_preserved(&ws.db, &ws.store, project_id, &source).unwrap()
}

/// A project imported before preserved delivery landed: the legacy string
/// parser, positional segments, no preserved row.
fn import_legacy(ws: &Workspace, project_id: Uuid, bytes: &[u8], name: &str) -> Uuid {
    let source = project_dir(ws).join(name);
    fs::write(&source, bytes).unwrap();
    let parsed = DocxParser::new().parse_bytes(bytes).unwrap();
    let file = ProjectFile {
        id: Uuid::new_v4(),
        project_id,
        filename: name.into(),
        format: FileFormat::Docx,
        relative_path: PathBuf::from(name),
        imported_at: chrono::Utc::now(),
        modified_at: chrono::Utc::now(),
        stats: FileStats::default(),
        metadata: parsed.metadata.properties.clone(),
    };
    ProjectRepository::new(&ws.db).add_file(&file).unwrap();
    let segments: Vec<Segment> = parsed
        .segments
        .iter()
        .enumerate()
        .map(|(i, s)| parsed_segment_to_model(file.id, project_id, i as u32, s))
        .collect();
    SegmentRepository::new(&ws.db)
        .bulk_insert_segments(&segments)
        .unwrap();
    file.id
}

fn segments_of(ws: &Workspace, file_id: Uuid) -> Vec<Segment> {
    SegmentRepository::new(&ws.db)
        .list_segments_by_file(&file_id)
        .unwrap()
}

/// Revision-checked typed edit through the edit service, so the revision
/// moves exactly as a translator's edit would move it.
fn edit(ws: &Workspace, segment: &Segment, change: TargetChangeV2) -> Segment {
    let outcome = apply_edit_v2(
        &ws.db,
        &EditSegmentRequestV2 {
            operation_id: OperationId(Uuid::new_v4()),
            actor_id: ActorId("test:l07-03".into()),
            segment_id: segment.id,
            expected_revision: RevisionToken(segment.revision),
            patch: SegmentPatchV2 {
                target: change,
                ..Default::default()
            },
            draft_key: None,
        },
    )
    .unwrap();
    assert!(matches!(outcome, ApplyOutcome::Applied { .. }), "{outcome:?}");
    SegmentRepository::new(&ws.db)
        .get_segment(&segment.id)
        .unwrap()
        .unwrap()
}

fn export(ws: &Workspace, file_id: Uuid, destination: &Path) -> Result<DocxExportReceipt> {
    export_docx_preserved(
        &ws.db,
        &ws.store,
        &DocxExportRequest {
            file_id,
            destination,
            expected_revisions: &[],
        },
    )
}

fn member(package: &[u8], name: &str) -> String {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut content = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut content)
        .unwrap();
    content
}

fn member_digests(package: &[u8]) -> BTreeMap<String, String> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut out = BTreeMap::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        out.insert(file.name().to_owned(), sha256_hex(&bytes));
    }
    out
}

/// The fixture generator joins body paragraphs with `"\n  "`, so the part
/// splits into a prologue, one entry per paragraph, and a trailing close.
fn paragraph_chunks(document_xml: &str) -> Vec<String> {
    document_xml.split("\n  ").map(str::to_owned).collect()
}

fn skeleton_of<'a>(
    set: &'a VerifiedDocxTargetSkeletonSetV1,
    index: usize,
) -> &'a VerifiedDocxTargetSkeletonV1 {
    set.unit(
        "word/document.xml",
        &format!("/{{{W}}}document[0]/{{{W}}}body[0]/{{{W}}}p[{index}]"),
    )
    .unwrap()
}

/// Run one of the corpus oracles. `None` when no Python interpreter is
/// available on this machine; the caller then records that the oracle did
/// not run rather than pretending it passed.
fn run_oracle(script: &str, args: &[&str]) -> Option<i32> {
    let script = fixtures_root().join(script);
    match Command::new("python").arg(&script).args(args).output() {
        Ok(output) => {
            eprintln!(
                "{}: {}{}",
                script.display(),
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            Some(output.status.code().unwrap_or(-1))
        }
        Err(error) => {
            eprintln!("python unavailable, oracle not run: {error}");
            None
        }
    }
}

fn staging_files(directory: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.contains(".housecat-export-"))
        })
        .collect();
    out.sort();
    out
}

fn table_dumps(conn: &Connection) -> BTreeMap<String, Vec<BTreeMap<String, String>>> {
    dump_all(conn, &TABLES)
}

// ---------------------------------------------------------------------------
// Binding codec
// ---------------------------------------------------------------------------

#[test]
fn unit_binding_codec_is_canonical_and_strict() {
    let binding = DecodedDocxUnitBindingV1 {
        document_epoch: Uuid::parse_str("12345678-1234-4234-8234-123456789abc").unwrap(),
        package_sha256: "00".repeat(32),
        part_uri: "word/document.xml".into(),
        paragraph_path: format!("/{{{W}}}document[0]/{{{W}}}body[0]/{{{W}}}p[0]"),
        source_graph_sha256: "ff".repeat(32),
    };
    let encoded = binding.encode();
    assert!(encoded.starts_with("{\"document_epoch\":\"12345678-1234-4234-8234-123456789abc\""));
    assert!(encoded.contains("\"schema\":\"housecat.docx.unit\""));
    assert!(encoded.contains("\"version\":1"));
    assert_eq!(DecodedDocxUnitBindingV1::decode(&encoded).unwrap(), binding);

    let reject = |mutated: String, why: &str| {
        assert!(
            DecodedDocxUnitBindingV1::decode(&mutated).is_err(),
            "{why} was accepted: {mutated}"
        );
    };
    reject(encoded.replace("\"version\":1", "\"version\":2"), "unknown version");
    reject(
        encoded.replace("housecat.docx.unit", "housecat.docx.unit2"),
        "unknown schema",
    );
    reject(
        encoded.replace("12345678-1234-4234-8234-123456789abc", "12345678-1234-4234-8234-123456789ABC"),
        "uppercase UUID",
    );
    reject(
        encoded.replace("12345678-1234-4234-8234-123456789abc", "00000000-0000-0000-0000-000000000000"),
        "nil UUID",
    );
    reject(encoded.replace(&"ff".repeat(32), &"FF".repeat(32)), "uppercase digest");
    reject(encoded.replace(&"ff".repeat(32), &"ff".repeat(31)), "short digest");
    reject(encoded.replace("word/document.xml", "/word/document.xml"), "absolute part URI");
    reject(encoded.replace("word/document.xml", "word/../document.xml"), "dot-dot part URI");
    reject(encoded.replace("word/document.xml", ""), "empty part URI");
    reject(encoded.replacen("{", "{\"extra\":1,", 1), "unknown field");
    reject(encoded.replace("\"version\":1", "\"version\":\"1\""), "wrong type");
    reject(encoded.replace("\"version\":1", "\"version\":1,\"version\":1"), "duplicate field");
    reject("[]".into(), "not an object");

    // A segment without the property is unbound; one with a malformed
    // property is an error, not "unbound".
    let mut segment = Segment::new(Uuid::new_v4(), Uuid::new_v4(), 0, "s".into());
    assert!(DecodedDocxUnitBindingV1::from_segment(&segment).unwrap().is_none());
    segment
        .metadata
        .properties
        .insert(DOCX_UNIT_BINDING_KEY.into(), "{}".into());
    assert!(matches!(
        DecodedDocxUnitBindingV1::from_segment(&segment),
        Err(DocxDeliveryError::MalformedBinding { .. })
    ));
}

// ---------------------------------------------------------------------------
// Import
// ---------------------------------------------------------------------------

#[test]
fn import_registers_current_epoch_and_absent_bound_segments_in_manifest_order() {
    let ws = workspace();
    let project_id = project(&ws);
    let receipt = import(&ws, project_id, TARGET_GRAPH_DOCX, "target-graph.docx");
    let package_sha256 = sha256_hex(TARGET_GRAPH_DOCX);
    assert_eq!(receipt.package_sha256, package_sha256);
    assert_eq!(receipt.unit_count, 35, "29 body + header + footer + 4 footnote units");
    assert_eq!(receipt.relative_path, PathBuf::from("target-graph.docx"));

    let conn = ws.db.get().unwrap();
    // One current preserved row with the verified manifest.
    let preserved = dump(&conn, "preserved_documents");
    assert_eq!(preserved.len(), 1);
    assert_eq!(preserved[0]["file_id"], format!("t:{}", receipt.file_id));
    assert_eq!(preserved[0]["project_id"], format!("t:{project_id}"));
    assert_eq!(preserved[0]["role"], "t:current");
    assert_eq!(preserved[0]["format_profile"], "t:docx_preserved_v1");
    assert_eq!(preserved[0]["document_epoch_kind"], "t:uuid");
    assert_eq!(
        preserved[0]["document_epoch_value"],
        format!("t:{}", receipt.document_epoch)
    );
    assert_eq!(
        preserved[0]["original_generation"],
        format!("t:{}", receipt.document_epoch)
    );
    assert_eq!(preserved[0]["original_sha256"], format!("t:{package_sha256}"));
    assert_eq!(
        preserved[0]["original_bytes"],
        format!("i:{}", TARGET_GRAPH_DOCX.len())
    );
    assert_eq!(
        preserved[0]["unit_manifest_sha256"],
        format!("t:{}", receipt.unit_manifest_sha256)
    );
    let manifest = DocxRetainedManifestVerifier::derive_manifest(
        TARGET_GRAPH_DOCX,
        receipt.document_epoch,
    )
    .unwrap();
    assert_eq!(preserved[0]["source_binding_manifest"], format!("t:{manifest}"));
    // The package is the file's ordinary source generation (what a project
    // backup requires of every file) and, under its own identity, the
    // preserved original: catalogued once each, with the same digest.
    let all_versions = dump(&conn, "asset_versions");
    assert_eq!(all_versions.len(), 2);
    let source: Vec<_> = all_versions.iter().filter(|v| v["owner_table"] == "t:project_files").collect();
    assert_eq!(source.len(), 1);
    assert_eq!(source[0]["owner_row_id"], format!("t:{}", receipt.file_id));
    assert_eq!(source[0]["kind"], "t:project_file_source");
    assert_eq!(source[0]["sha256"], format!("t:{package_sha256}"));
    assert_eq!(source[0]["role"], "t:current");
    let versions: Vec<_> = all_versions.iter().filter(|v| v["owner_table"] != "t:project_files").collect();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0]["owner_table"], "t:preserved_documents");
    assert_eq!(versions[0]["owner_row_id"], format!("t:{}", receipt.record_id));
    assert_eq!(versions[0]["kind"], "t:preserved_document_original");
    assert_eq!(versions[0]["sha256"], format!("t:{package_sha256}"));
    assert_eq!(versions[0]["role"], "t:current");
    assert!(listing(ws.dir.path()).contains(&format!(
        "assets/{project_id}/preserved_document_original/{package_sha256}"
    )));
    // The project file names the profile explicitly.
    let files = dump(&conn, "project_files");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0]["format"], "t:docx");
    assert!(files[0]["metadata"].contains("\"housecat:format-profile\":\"docx_preserved_v1\""));

    // N segments, all absent `("", 0)`, in manifest order, each bound.
    let rows = dump(&conn, "segments");
    assert_eq!(rows.len(), 35);
    let document =
        DocxPreservedDocument::parse(TARGET_GRAPH_DOCX, DocxArchiveLimits::default()).unwrap();
    let manifests = document.paragraph_manifests_v1();
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(row["idx"], format!("i:{index}"));
        assert_eq!(row["target"], "t:");
        assert_eq!(row["target_present"], "i:0");
        assert_eq!(row["status"], "t:draft");
        assert_eq!(row["edit_revision"], "i:0");
        assert_eq!(
            row["source"],
            format!("t:{}", DocxPreservedDocument::annotated_source_v1(&manifests[index]))
        );
    }
    let segments = segments_of(&ws, receipt.file_id);
    for (index, segment) in segments.iter().enumerate() {
        let binding = DecodedDocxUnitBindingV1::from_segment(segment)
            .unwrap()
            .expect("every imported segment is bound");
        assert_eq!(binding.document_epoch, receipt.document_epoch);
        assert_eq!(binding.package_sha256, package_sha256);
        assert_eq!(binding.part_uri, manifests[index].part_uri);
        assert_eq!(binding.paragraph_path, manifests[index].paragraph_path);
        assert_eq!(
            binding.source_graph_sha256,
            document.source_graph_sha256_v1(&manifests[index]).unwrap()
        );
    }
    assert_eq!(
        docx_file_binding(&ws.db, receipt.file_id).unwrap(),
        DocxFileBinding::Preserved {
            document_epoch: receipt.document_epoch,
            record_id: receipt.record_id,
        }
    );

    // Importing the same path again is refused, naming the current epoch,
    // with zero writes.
    let before = table_dumps(&conn);
    let before_listing = listing(ws.dir.path());
    let error = import_docx_preserved(
        &ws.db,
        &ws.store,
        project_id,
        &project_dir(&ws).join("target-graph.docx"),
    )
    .unwrap_err();
    match error {
        DocxDeliveryError::AlreadyImported {
            file_id,
            document_epoch,
        } => {
            assert_eq!(file_id, receipt.file_id);
            assert_eq!(document_epoch, Some(receipt.document_epoch));
        }
        other => panic!("{other}"),
    }
    assert_eq!(table_dumps(&conn), before);
    assert_eq!(listing(ws.dir.path()), before_listing);
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

#[test]
fn noop_export_is_byte_identical_to_the_original_through_the_service() {
    let ws = workspace();
    let project_id = project(&ws);
    let receipt = import(&ws, project_id, TARGET_GRAPH_DOCX, "target-graph.docx");
    let out_dir = ws.dir.path().join("out");
    fs::create_dir_all(&out_dir).unwrap();
    let destination = out_dir.join("noop.docx");
    let exported = export(&ws, receipt.file_id, &destination).unwrap();
    let bytes = fs::read(&destination).unwrap();
    assert_eq!(bytes, TARGET_GRAPH_DOCX);
    assert_eq!(exported.output_package_sha256, sha256_hex(TARGET_GRAPH_DOCX));
    assert_eq!(exported.source_package_sha256, exported.output_package_sha256);
    assert_eq!(exported.document_epoch, receipt.document_epoch);
    assert_eq!(exported.unit_manifest_sha256, receipt.unit_manifest_sha256);
    assert!(!exported.changed);
    assert_eq!(exported.changed_paragraph_count, 0);
    assert_eq!(exported.byte_length as usize, TARGET_GRAPH_DOCX.len());
    assert_eq!(exported.witnesses.len(), 35);
    let segments = segments_of(&ws, receipt.file_id);
    for (witness, segment) in exported.witnesses.iter().zip(&segments) {
        assert_eq!(witness.segment_id, segment.id);
        assert_eq!(witness.segment_revision, 0);
        assert_eq!(witness.target_graph_sha256.len(), 64);
    }
    assert!(staging_files(&out_dir).is_empty(), "staging file left behind");
    // The export touched no row.
    let conn = ws.db.get().unwrap();
    assert_eq!(dump(&conn, "segments").len(), 35);
    assert!(dump(&conn, "segments")
        .iter()
        .all(|row| row["edit_revision"] == "i:0"));
}

#[test]
fn present_text_in_unit_3_changes_only_that_paragraph_and_the_oracle_accepts() {
    let ws = workspace();
    let project_id = project(&ws);
    let receipt = import(&ws, project_id, TARGET_GRAPH_DOCX, "target-graph.docx");
    let document =
        DocxPreservedDocument::parse(TARGET_GRAPH_DOCX, DocxArchiveLimits::default()).unwrap();
    let set = document.target_skeletons_v1().unwrap();
    let skeleton = skeleton_of(&set, 3);
    let segments = segments_of(&ws, receipt.file_id);
    let segment = &segments[3];
    // Unit 3 has four writable Runs, so plain placement must be explicit:
    // "X" goes into the first Run's interval, the others stay text-empty.
    let first_run = skeleton
        .containers
        .iter()
        .find(|item| item.kind == DocxTargetContainerKindV1::Run)
        .unwrap();
    let interval = skeleton
        .text_intervals
        .iter()
        .find(|item| item.source_run_id == first_run.container_id)
        .unwrap();
    let authored = author_docx_plain_target_v1(
        &DocxTargetAuthoringContextV1 {
            segment_id: segment.id,
            expected_segment_revision: segment.revision,
            document_epoch: receipt.document_epoch,
            source_graph_sha256: skeleton.source_graph_sha256.clone(),
            target_skeleton_sha256: skeleton.target_skeleton_sha256.clone(),
        },
        skeleton,
        "X",
        DocxPlainTextPlacementV1::ExactTextInterval {
            interval_id: interval.interval_id.clone(),
        },
    )
    .unwrap();
    assert_eq!(authored.plain_text, "X");
    let edited = edit(&ws, segment, TargetChangeV2::Set(authored.target.clone()));
    assert_eq!(edited.revision, 1);
    assert!(edited.target_present);

    let out_dir = ws.dir.path().join("out");
    fs::create_dir_all(&out_dir).unwrap();
    let destination = out_dir.join("unit3.docx");
    let exported = export(&ws, receipt.file_id, &destination).unwrap();
    assert!(exported.changed);
    assert_eq!(exported.changed_paragraph_count, 1);
    let witness = &exported.witnesses[3];
    assert_eq!(witness.segment_id, segment.id);
    assert_eq!(witness.segment_revision, 1);
    assert_eq!(witness.target_graph_sha256, authored.target_graph_sha256);
    let bytes = fs::read(&destination).unwrap();
    assert_eq!(sha256_hex(&bytes), exported.output_package_sha256);
    assert_ne!(bytes, TARGET_GRAPH_DOCX);

    // Every member but the document part is byte-identical.
    let original_members = member_digests(TARGET_GRAPH_DOCX);
    let output_members = member_digests(&bytes);
    assert_eq!(original_members.len(), output_members.len());
    for (name, digest) in &original_members {
        if name != "word/document.xml" {
            assert_eq!(&output_members[name], digest, "{name} changed");
        }
    }
    // Inside the document part only paragraph 3's bytes changed.
    let original_part = member(TARGET_GRAPH_DOCX, "word/document.xml");
    let output_part = member(&bytes, "word/document.xml");
    let original_chunks = paragraph_chunks(&original_part);
    let output_chunks = paragraph_chunks(&output_part);
    assert_eq!(original_chunks.len(), output_chunks.len());
    for (index, (before, after)) in original_chunks.iter().zip(&output_chunks).enumerate() {
        if index == 4 {
            assert_ne!(before, after, "paragraph 3 did not change");
        } else {
            assert_eq!(before, after, "chunk {index} changed");
        }
    }
    // The independent expanded-name oracle observes exactly the expected
    // paragraph 3 tree.
    let part_path = out_dir.join("unit3-document.xml");
    fs::write(&part_path, output_part.as_bytes()).unwrap();
    let expect = fixtures_root().join("docx-delivery/expected-unit3-observations.json");
    if let Some(code) = run_oracle(
        "docx-target-graph/expanded_name_oracle.py",
        &[
            "--part",
            part_path.to_str().unwrap(),
            "--expect",
            expect.to_str().unwrap(),
            "--paragraph",
            "3",
        ],
    ) {
        assert_eq!(code, 0, "expanded-name oracle rejected the exported paragraph");
    }
    assert!(staging_files(&out_dir).is_empty());
}

#[test]
fn present_empty_unit_5_clears_only_its_admitted_text() {
    let ws = workspace();
    let project_id = project(&ws);
    let receipt = import(&ws, project_id, TARGET_GRAPH_DOCX, "target-graph.docx");
    let segments = segments_of(&ws, receipt.file_id);
    let edited = edit(&ws, &segments[5], TargetChangeV2::Set(String::new()));
    assert!(edited.target_present);
    assert_eq!(edited.target, "");
    assert_eq!(edited.revision, 1);
    // The row is present-empty, not absent: presence is the pair, not text.
    let conn = ws.db.get().unwrap();
    let row = dump(&conn, "segments")
        .into_iter()
        .find(|row| row["id"] == format!("t:{}", edited.id))
        .unwrap();
    assert_eq!(row["target_present"], "i:1");
    assert_eq!(row["target"], "t:");
    drop(conn);

    let out_dir = ws.dir.path().join("out");
    fs::create_dir_all(&out_dir).unwrap();
    let destination = out_dir.join("unit5.docx");
    let exported = export(&ws, receipt.file_id, &destination).unwrap();
    assert!(exported.changed);
    assert_eq!(exported.changed_paragraph_count, 1);
    let bytes = fs::read(&destination).unwrap();
    let original_part = member(TARGET_GRAPH_DOCX, "word/document.xml");
    let output_part = member(&bytes, "word/document.xml");
    let original_chunks = paragraph_chunks(&original_part);
    let output_chunks = paragraph_chunks(&output_part);
    for (index, (before, after)) in original_chunks.iter().zip(&output_chunks).enumerate() {
        if index != 6 {
            assert_eq!(before, after, "chunk {index} changed");
        }
    }
    let paragraph = &output_chunks[6];
    assert!(!paragraph.contains("<w:t"), "editable text survived a clear: {paragraph}");
    assert!(paragraph.contains("<w:instrText> PAGE </w:instrText>"));
    assert_eq!(paragraph.matches("<w:fldChar").count(), 2);
    assert!(!paragraph.contains("Page "));
    assert!(!paragraph.contains(" end"));
    for (name, digest) in &member_digests(TARGET_GRAPH_DOCX) {
        if name != "word/document.xml" {
            assert_eq!(&member_digests(&bytes)[name], digest, "{name} changed");
        }
    }
}

#[test]
fn stale_expected_revision_fails_before_rendering_and_keeps_the_sentinel() {
    let ws = workspace();
    let project_id = project(&ws);
    let receipt = import(&ws, project_id, TARGET_GRAPH_DOCX, "target-graph.docx");
    let segments = segments_of(&ws, receipt.file_id);
    let edited = edit(&ws, &segments[5], TargetChangeV2::Set(String::new()));
    assert_eq!(edited.revision, 1);
    let out_dir = ws.dir.path().join("out");
    fs::create_dir_all(&out_dir).unwrap();
    let destination = out_dir.join("stale.docx");
    fs::write(&destination, b"SENTINEL").unwrap();
    let error = export_docx_preserved(
        &ws.db,
        &ws.store,
        &DocxExportRequest {
            file_id: receipt.file_id,
            destination: &destination,
            expected_revisions: &[(edited.id, 0)],
        },
    )
    .unwrap_err();
    match error {
        DocxDeliveryError::StaleSegmentRevision {
            segment_id,
            expected,
            actual,
        } => {
            assert_eq!(segment_id, edited.id);
            assert_eq!((expected, actual), (0, 1));
        }
        other => panic!("{other}"),
    }
    assert_eq!(fs::read(&destination).unwrap(), b"SENTINEL");
    assert!(staging_files(&out_dir).is_empty());
    // A revision guard that matches passes.
    let exported = export_docx_preserved(
        &ws.db,
        &ws.store,
        &DocxExportRequest {
            file_id: receipt.file_id,
            destination: &destination,
            expected_revisions: &[(edited.id, 1)],
        },
    )
    .unwrap();
    assert!(exported.changed);
    assert_ne!(fs::read(&destination).unwrap(), b"SENTINEL");
}

#[test]
fn a_deleted_segment_fails_coverage_with_no_output() {
    let ws = workspace();
    let project_id = project(&ws);
    let receipt = import(&ws, project_id, TARGET_GRAPH_DOCX, "target-graph.docx");
    let segments = segments_of(&ws, receipt.file_id);
    SegmentRepository::new(&ws.db)
        .delete_segment(&segments[7].id)
        .unwrap();
    let out_dir = ws.dir.path().join("out");
    fs::create_dir_all(&out_dir).unwrap();
    let destination = out_dir.join("missing.docx");
    fs::write(&destination, b"SENTINEL").unwrap();
    let error = export(&ws, receipt.file_id, &destination).unwrap_err();
    assert!(
        matches!(
            error,
            DocxDeliveryError::Engine(DocxTargetError::TargetCoverageMismatch(_))
        ),
        "{error}"
    );
    assert_eq!(error.code(), "target_coverage_mismatch");
    assert_eq!(fs::read(&destination).unwrap(), b"SENTINEL");
    assert!(staging_files(&out_dir).is_empty());
    // An untagged plain string on a bound segment is malformed, never
    // "plain text": nothing is written either.
    let ws2 = workspace();
    let project2 = project(&ws2);
    let receipt2 = import(&ws2, project2, TARGET_GRAPH_DOCX, "target-graph.docx");
    let segments2 = segments_of(&ws2, receipt2.file_id);
    edit(&ws2, &segments2[0], TargetChangeV2::Set("plain words".into()));
    let out2 = ws2.dir.path().join("out");
    fs::create_dir_all(&out2).unwrap();
    let destination2 = out2.join("malformed.docx");
    fs::write(&destination2, b"SENTINEL").unwrap();
    let error = export(&ws2, receipt2.file_id, &destination2).unwrap_err();
    assert!(
        matches!(
            error,
            DocxDeliveryError::Engine(DocxTargetError::MalformedTargetGraph(_))
        ),
        "{error}"
    );
    assert_eq!(fs::read(&destination2).unwrap(), b"SENTINEL");
}

#[test]
fn a_crash_between_render_and_publish_leaves_no_output_and_the_temp_is_swept() {
    let ws = workspace();
    let project_id = project(&ws);
    let receipt = import(&ws, project_id, TARGET_GRAPH_DOCX, "target-graph.docx");
    let segments = segments_of(&ws, receipt.file_id);
    edit(&ws, &segments[5], TargetChangeV2::Set(String::new()));
    let out_dir = ws.dir.path().join("out");
    fs::create_dir_all(&out_dir).unwrap();
    let destination = out_dir.join("crash.docx");
    fs::write(&destination, b"SENTINEL").unwrap();
    let request = DocxExportRequest {
        file_id: receipt.file_id,
        destination: &destination,
        expected_revisions: &[],
    };
    // A process death after rendering: the staged temp is orphaned beside
    // the destination and the destination is untouched.
    let crash: FailPoint<'_> = &|| panic!("simulated crash after render");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        export_docx_preserved_with_failpoint(&ws.db, &ws.store, &request, Some(crash))
    }));
    assert!(result.is_err());
    assert_eq!(fs::read(&destination).unwrap(), b"SENTINEL");
    let orphaned = staging_files(&out_dir);
    assert_eq!(orphaned.len(), 1, "{orphaned:?}");
    // Restart: the sweep removes exactly the orphaned temp.
    let removed = sweep_orphaned_export_staging(&out_dir).unwrap();
    assert_eq!(removed, orphaned);
    assert!(staging_files(&out_dir).is_empty());
    assert_eq!(fs::read(&destination).unwrap(), b"SENTINEL");
    assert!(sweep_orphaned_export_staging(&out_dir).unwrap().is_empty());
    // An ordinary error after rendering cleans its own temp.
    let fail: FailPoint<'_> = &|| Err(DocxDeliveryError::Validation("injected".into()));
    let error =
        export_docx_preserved_with_failpoint(&ws.db, &ws.store, &request, Some(fail)).unwrap_err();
    assert!(matches!(error, DocxDeliveryError::Validation(_)));
    assert_eq!(fs::read(&destination).unwrap(), b"SENTINEL");
    assert!(staging_files(&out_dir).is_empty());
    // The database was never blocked afterwards: the lease was released.
    let exported = export(&ws, receipt.file_id, &destination).unwrap();
    assert!(exported.changed);
}

// ---------------------------------------------------------------------------
// Legacy projects
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Atomic registration (packet L00-02, item 3)
// ---------------------------------------------------------------------------

/// A failure injected after the segments are written and before the epoch
/// is registered leaves zero rows in every table and no unreferenced bytes
/// under the asset store: import is one transaction, not a write plus a
/// compensating delete.
#[test]
fn import_failure_after_segments_are_written_leaves_zero_rows_and_no_staged_bytes() {
    let ws = workspace();
    let project_id = project(&ws);
    let source = project_dir(&ws).join("target-graph.docx");
    fs::write(&source, TARGET_GRAPH_DOCX).unwrap();
    let conn = ws.db.get().unwrap();
    let before_rows = table_dumps(&conn);
    drop(conn);
    let before_listing = listing(ws.dir.path());

    let failure: &dyn Fn() -> Result<()> =
        &|| Err(DocxDeliveryError::Validation("injected after segments".into()));
    let error = import_docx_preserved_with_failpoint(&ws.db, &ws.store, project_id, &source, Some(failure))
        .unwrap_err();
    assert_eq!(error.code(), "validation");
    assert!(error.to_string().contains("injected after segments"));

    let conn = ws.db.get().unwrap();
    let after_rows = table_dumps(&conn);
    for table in TABLES {
        assert_eq!(after_rows[table], before_rows[table], "{table} gained rows");
        assert!(after_rows[table].is_empty(), "{table} has rows after a failed import");
    }
    drop(conn);
    // The project copy of the source stays (it is the translator's file);
    // nothing else appeared: no staged catalog bytes.
    assert_eq!(listing(ws.dir.path()), before_listing);

    // The same import then succeeds in full, proving nothing half-written
    // stands in its way.
    let receipt = import_docx_preserved(&ws.db, &ws.store, project_id, &source).unwrap();
    let conn = ws.db.get().unwrap();
    assert_eq!(dump(&conn, "preserved_documents").len(), 1);
    assert_eq!(dump(&conn, "project_files").len(), 1);
    assert_eq!(dump(&conn, "segments").len(), receipt.unit_count);
}

/// A failure injected into the conversion's write transaction (a trigger
/// refusing the final file-metadata update) rolls the registered epoch
/// back with the rows: no epoch without its bindings, no bytes without a
/// catalog row.
#[test]
fn conversion_failure_rolls_the_epoch_back_with_the_rows() {
    let ws = workspace();
    let project_id = project(&ws);
    let file_id = import_legacy(&ws, project_id, LEGACY_UNIQUE_DOCX, "legacy-unique.docx");
    let conn = ws.db.get().unwrap();
    conn.execute_batch(
        "CREATE TRIGGER fail_conversion BEFORE UPDATE OF metadata ON project_files
         BEGIN SELECT RAISE(ABORT, 'injected before commit'); END;",
    )
    .unwrap();
    let before_rows = table_dumps(&conn);
    drop(conn);
    let before_listing = listing(ws.dir.path());

    let error = convert_legacy_docx_project(&ws.db, &ws.store, file_id, None).unwrap_err();
    assert!(error.to_string().contains("injected before commit"), "{error}");

    let conn = ws.db.get().unwrap();
    assert_eq!(table_dumps(&conn), before_rows, "a failed conversion writes nothing");
    assert_eq!(dump(&conn, "preserved_documents").len(), 0);
    assert_eq!(dump(&conn, "asset_versions").len(), 0);
    conn.execute_batch("DROP TRIGGER fail_conversion").unwrap();
    drop(conn);
    assert_eq!(listing(ws.dir.path()), before_listing, "no staged bytes survive");
    assert_eq!(docx_file_binding(&ws.db, file_id).unwrap(), DocxFileBinding::Legacy);

    // Without the injected failure the same conversion succeeds.
    let outcome = convert_legacy_docx_project(&ws.db, &ws.store, file_id, None).unwrap();
    assert!(matches!(outcome, DocxConversionOutcome::Converted(_)), "{outcome:?}");
    assert_eq!(dump(&ws.db.get().unwrap(), "preserved_documents").len(), 1);
}

#[test]
fn legacy_export_names_the_conversion_entry_and_conversion_binds_unique_sources() {
    let ws = workspace();
    let project_id = project(&ws);
    let file_id = import_legacy(&ws, project_id, LEGACY_UNIQUE_DOCX, "legacy-unique.docx");
    let legacy = segments_of(&ws, file_id);
    assert_eq!(
        legacy.iter().map(|s| s.source.as_str()).collect::<Vec<_>>(),
        ["Alpha one", "Beta two", "Gamma three"],
        "the legacy parser dropped the whitespace-only paragraph"
    );
    // A translator's plain targets on the first and last paragraphs. (A
    // present-empty legacy target converts too, but the engine refuses to
    // export a cleared text-only paragraph — it no longer counts as a
    // manifest unit, "paragraph count changed" — so it is not used here.)
    let alpha = edit(&ws, &legacy[0], TargetChangeV2::Set("Alpha uno".into()));
    let gamma = edit(&ws, &legacy[2], TargetChangeV2::Set("Gamma tres".into()));
    assert_eq!(docx_file_binding(&ws.db, file_id).unwrap(), DocxFileBinding::Legacy);

    let out_dir = ws.dir.path().join("out");
    fs::create_dir_all(&out_dir).unwrap();
    let destination = out_dir.join("legacy.docx");
    fs::write(&destination, b"SENTINEL").unwrap();
    let error = export(&ws, file_id, &destination).unwrap_err();
    match &error {
        DocxDeliveryError::LegacyProject {
            file_id: named,
            conversion_entry,
        } => {
            assert_eq!(*named, file_id);
            assert_eq!(*conversion_entry, "convert_legacy_docx_project");
        }
        other => panic!("{other}"),
    }
    assert!(error.to_string().contains("convert_legacy_docx_project"));
    assert_eq!(error.code(), "legacy_project");
    assert_eq!(fs::read(&destination).unwrap(), b"SENTINEL");

    // Conversion: every legacy segment binds to exactly one unit, the
    // dropped whitespace unit becomes a new absent segment, targets are
    // converted through the authoring API, all in manifest order.
    let outcome = convert_legacy_docx_project(&ws.db, &ws.store, file_id, None).unwrap();
    let converted = match outcome {
        DocxConversionOutcome::Converted(receipt) => receipt,
        DocxConversionOutcome::Review(review) => panic!("{review:?}"),
    };
    assert_eq!(converted.file_id, file_id);
    assert_eq!(converted.package_sha256, sha256_hex(LEGACY_UNIQUE_DOCX));
    assert_eq!(converted.bound_segments, 3);
    assert_eq!(converted.created_segments, 1);
    assert_eq!(converted.converted_targets, 2);
    let conn = ws.db.get().unwrap();
    let preserved = dump(&conn, "preserved_documents");
    assert_eq!(preserved.len(), 1);
    assert_eq!(preserved[0]["file_id"], format!("t:{file_id}"));
    assert_eq!(preserved[0]["role"], "t:current");
    assert_eq!(
        preserved[0]["document_epoch_value"],
        format!("t:{}", converted.document_epoch)
    );
    assert_eq!(
        preserved[0]["original_sha256"],
        format!("t:{}", sha256_hex(LEGACY_UNIQUE_DOCX))
    );
    assert_eq!(dump(&conn, "asset_versions").len(), 1);
    // Row dumps are in rowid order; the created segment is the newest row,
    // so order by the manifest index the conversion assigned.
    let mut rows = dump(&conn, "segments");
    rows.sort_by_key(|row| row["idx"].trim_start_matches("i:").parse::<u32>().unwrap());
    assert_eq!(rows.len(), 4);
    let document =
        DocxPreservedDocument::parse(LEGACY_UNIQUE_DOCX, DocxArchiveLimits::default()).unwrap();
    let manifests = document.paragraph_manifests_v1();
    let set = document.target_skeletons_v1().unwrap();
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(row["idx"], format!("i:{index}"));
        assert_eq!(
            row["source"],
            format!("t:{}", DocxPreservedDocument::annotated_source_v1(&manifests[index]))
        );
    }
    // Row identities survive: the legacy segment IDs are the bound ones.
    assert_eq!(rows[0]["id"], format!("t:{}", alpha.id));
    assert_eq!(rows[2]["id"], format!("t:{}", legacy[1].id));
    assert_eq!(rows[3]["id"], format!("t:{}", gamma.id));
    // Targets: a canonical graph whose plain text is the legacy string,
    // absent stays absent, and the new segment is absent.
    let expected = |segment: &Segment, index: usize, text: &str| {
        author_docx_plain_target_v1(
            &DocxTargetAuthoringContextV1 {
                segment_id: segment.id,
                expected_segment_revision: segment.revision,
                document_epoch: converted.document_epoch,
                source_graph_sha256: skeleton_of(&set, index).source_graph_sha256.clone(),
                target_skeleton_sha256: skeleton_of(&set, index).target_skeleton_sha256.clone(),
            },
            skeleton_of(&set, index),
            text,
            DocxPlainTextPlacementV1::OnlyWritableTextInterval,
        )
        .unwrap()
    };
    let expected_alpha = expected(&alpha, 0, "Alpha uno");
    let expected_gamma = expected(&gamma, 3, "Gamma tres");
    assert_eq!(expected_alpha.plain_text, "Alpha uno");
    assert_eq!(rows[0]["target"], format!("t:{}", expected_alpha.target));
    assert_eq!(rows[0]["target_present"], "i:1");
    assert_eq!(rows[0]["edit_revision"], "i:2", "a changed target moves the revision");
    assert_eq!(rows[1]["target"], "t:");
    assert_eq!(rows[1]["target_present"], "i:0");
    assert_eq!(rows[1]["edit_revision"], "i:0");
    assert_eq!(rows[2]["target"], "t:");
    assert_eq!(rows[2]["target_present"], "i:0");
    assert_eq!(rows[2]["edit_revision"], "i:0", "an untouched legacy row keeps its revision");
    assert_eq!(rows[3]["target"], format!("t:{}", expected_gamma.target));
    assert_eq!(rows[3]["target_present"], "i:1");
    assert_eq!(rows[3]["edit_revision"], "i:2");
    drop(conn);
    let segments = segments_of(&ws, file_id);
    for (index, segment) in segments.iter().enumerate() {
        let binding = DecodedDocxUnitBindingV1::from_segment(segment)
            .unwrap()
            .expect("bound after conversion");
        assert_eq!(binding.document_epoch, converted.document_epoch);
        assert_eq!(binding.paragraph_path, manifests[index].paragraph_path);
    }
    assert_eq!(
        docx_file_binding(&ws.db, file_id).unwrap(),
        DocxFileBinding::Preserved {
            document_epoch: converted.document_epoch,
            record_id: converted.record_id,
        }
    );

    // A second conversion is refused; the export now works and carries the
    // legacy translation.
    assert!(matches!(
        convert_legacy_docx_project(&ws.db, &ws.store, file_id, None).unwrap_err(),
        DocxDeliveryError::AlreadyPreserved { .. }
    ));
    let exported = export(&ws, file_id, &destination).unwrap();
    assert!(exported.changed);
    assert_eq!(exported.changed_paragraph_count, 2);
    let bytes = fs::read(&destination).unwrap();
    let part = member(&bytes, "word/document.xml");
    assert!(part.contains("<w:t>Alpha uno</w:t>"), "{part}");
    assert!(part.contains("<w:t>Gamma tres</w:t>"), "{part}");
    assert!(!part.contains("Gamma three"), "{part}");
    assert!(part.contains("Beta "), "{part}");
    assert_eq!(sha256_hex(&bytes), exported.output_package_sha256);
}

#[test]
fn duplicate_legacy_source_text_yields_review_with_zero_writes() {
    let ws = workspace();
    let project_id = project(&ws);
    let file_id = import_legacy(&ws, project_id, TARGET_GRAPH_DOCX, "target-graph.docx");
    let conn = ws.db.get().unwrap();
    let before = table_dumps(&conn);
    let before_listing = listing(ws.dir.path());
    let outcome = convert_legacy_docx_project(&ws.db, &ws.store, file_id, None).unwrap();
    let review = match outcome {
        DocxConversionOutcome::Review(review) => review,
        DocxConversionOutcome::Converted(receipt) => panic!("{receipt:?}"),
    };
    assert_eq!(review.file_id, file_id);
    // Paragraphs 8..=11 flatten to the same "outin1in2".
    let duplicates: Vec<usize> = review
        .items
        .iter()
        .filter(|item| item.reason == DocxReviewReason::DuplicateSourceText)
        .filter_map(|item| item.unit_index)
        .collect();
    assert!(
        [8usize, 9, 10, 11].iter().all(|index| duplicates.contains(index)),
        "{:?}",
        review.items
    );
    assert!(review
        .items
        .iter()
        .all(|item| item.reason != DocxReviewReason::PlacementRequired || !item.segment_ids.is_empty()));
    assert_eq!(table_dumps(&conn), before);
    assert_eq!(listing(ws.dir.path()), before_listing);
    assert_eq!(docx_file_binding(&ws.db, file_id).unwrap(), DocxFileBinding::Legacy);
}

#[test]
fn ambiguous_legacy_placement_yields_review_and_missing_original_is_explicit() {
    let ws = workspace();
    let project_id = project(&ws);
    let file_id = import_legacy(&ws, project_id, LEGACY_UNIQUE_DOCX, "legacy-unique.docx");
    let legacy = segments_of(&ws, file_id);
    // "Beta two" spans two styled Runs: a plain string has two writable
    // intervals and no heuristic picks one.
    edit(&ws, &legacy[1], TargetChangeV2::Set("Beta dos".into()));
    let conn = ws.db.get().unwrap();
    let before = table_dumps(&conn);
    let outcome = convert_legacy_docx_project(&ws.db, &ws.store, file_id, None).unwrap();
    let review = match outcome {
        DocxConversionOutcome::Review(review) => review,
        DocxConversionOutcome::Converted(receipt) => panic!("{receipt:?}"),
    };
    assert_eq!(review.items.len(), 1, "{:?}", review.items);
    assert_eq!(review.items[0].reason, DocxReviewReason::PlacementRequired);
    assert_eq!(review.items[0].unit_index, Some(2));
    assert_eq!(review.items[0].segment_ids, vec![legacy[1].id]);
    assert_eq!(table_dumps(&conn), before);

    // Without the original bytes the conversion cannot even start.
    fs::remove_file(project_dir(&ws).join("legacy-unique.docx")).unwrap();
    let error = convert_legacy_docx_project(&ws.db, &ws.store, file_id, None).unwrap_err();
    assert!(
        matches!(error, DocxDeliveryError::OriginalUnavailable { .. }),
        "{error}"
    );
    assert_eq!(error.code(), "original_unavailable");
    assert_eq!(table_dumps(&conn), before);
    // An explicit original path is accepted, but only when its bytes are
    // the ones the legacy segments came from.
    let elsewhere = ws.dir.path().join("elsewhere.docx");
    fs::write(&elsewhere, TARGET_GRAPH_DOCX).unwrap();
    let outcome =
        convert_legacy_docx_project(&ws.db, &ws.store, file_id, Some(&elsewhere)).unwrap();
    assert!(matches!(outcome, DocxConversionOutcome::Review(_)));
    assert_eq!(table_dumps(&conn), before);
}

#[test]
fn a_bound_segment_set_without_a_preserved_row_is_inconsistent_not_legacy() {
    let ws = workspace();
    let project_id = project(&ws);
    let receipt = import(&ws, project_id, TARGET_GRAPH_DOCX, "target-graph.docx");
    let conn = ws.db.get().unwrap();
    conn.execute("DELETE FROM asset_versions", []).unwrap();
    conn.execute("DELETE FROM preserved_documents", []).unwrap();
    drop(conn);
    assert!(matches!(
        docx_file_binding(&ws.db, receipt.file_id).unwrap(),
        DocxFileBinding::Inconsistent { .. }
    ));
    let destination = ws.dir.path().join("inconsistent.docx");
    let error = export(&ws, receipt.file_id, &destination).unwrap_err();
    assert!(matches!(error, DocxDeliveryError::Inconsistent { .. }), "{error}");
    assert!(!destination.exists());
    assert!(matches!(
        convert_legacy_docx_project(&ws.db, &ws.store, receipt.file_id, None).unwrap_err(),
        DocxDeliveryError::Inconsistent { .. }
    ));
}

// ---------------------------------------------------------------------------
// A translation typed in the editor's display form goes through the engine.
// ---------------------------------------------------------------------------

/// The `<w:rPr>` blocks of a paragraph, in order: its runs' formatting.
fn run_properties(paragraph: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = paragraph;
    while let Some(start) = rest.find("<w:rPr") {
        let end = rest[start..].find("</w:rPr>").map(|end| start + end + "</w:rPr>".len()).unwrap_or(start + 6);
        out.push(rest[start..end].to_owned());
        rest = &rest[end..];
    }
    out
}

/// `source` with the text of every `<g id="N">` replaced by `T<seg>.<N>`,
/// keeping every tag where it is: what a translator types with F9.
fn typed(source: &str, segment: usize) -> String {
    let mut out = String::new();
    let mut rest = source;
    while let Some(start) = rest.find("<g id=\"") {
        let open_end = start + rest[start..].find('>').unwrap() + 1;
        let id = &rest[start + 7..open_end - 2];
        let close = open_end + rest[open_end..].find("</g>").unwrap();
        out.push_str(&rest[..open_end]);
        out.push_str(&format!("T{segment}.{id} &amp; 訳"));
        out.push_str("</g>");
        rest = &rest[close + 4..];
    }
    out.push_str(rest);
    out
}

#[test]
fn a_translation_typed_in_display_form_exports_and_reimports_as_typed() {
    let ws = workspace();
    let project_id = project(&ws);
    let receipt = import(&ws, project_id, TARGET_GRAPH_DOCX, "target-graph.docx");
    let document = DocxPreservedDocument::parse(TARGET_GRAPH_DOCX, DocxArchiveLimits::default()).unwrap();
    let set = document.target_skeletons_v1().unwrap();
    let segments = segments_of(&ws, receipt.file_id);

    // Every editable line with text, the multi-run ones (inline formatting)
    // included; a locked line cannot be edited and is left alone.
    let mut edited = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        let binding = segment_unit_binding(segment).unwrap().unwrap();
        let skeleton = set.unit(&binding.part_uri, &binding.paragraph_path).unwrap();
        // Body paragraphs only, so the other parts must come back untouched.
        if binding.part_uri != "word/document.xml"
            || skeleton.writable_text_intervals().is_empty()
            || !segment.source.contains("<g ")
        {
            continue;
        }
        let target = typed(&segment.source, index);
        edit(&ws, segment, TargetChangeV2::Set(target.clone()));
        edited.push((index, target, segment.source.matches("<g ").count()));
    }
    assert!(edited.len() >= 3, "only {} editable lines in the fixture", edited.len());
    assert!(edited.iter().any(|(_, _, runs)| *runs > 1), "no line with inline formatting was edited");

    let out = project_dir(&ws).join("translated.docx");
    let exported = export(&ws, receipt.file_id, &out).unwrap();
    assert_eq!(exported.changed_paragraph_count, edited.len(), "{exported:?}");
    let bytes = fs::read(&out).unwrap();

    // Every other member of the package is byte-identical.
    let before = member_digests(TARGET_GRAPH_DOCX);
    let after = member_digests(&bytes);
    for (name, digest) in &before {
        if name != "word/document.xml" {
            assert_eq!(after.get(name), Some(digest), "{name} changed");
        }
    }
    // In the body, the untouched paragraphs are byte-identical, and every
    // edited one keeps its runs' formatting exactly.
    let original = paragraph_chunks(&member(TARGET_GRAPH_DOCX, "word/document.xml"));
    let translated = paragraph_chunks(&member(&bytes, "word/document.xml"));
    assert_eq!(original.len(), translated.len());
    let changed: Vec<usize> = (0..original.len()).filter(|i| original[*i] != translated[*i]).collect();
    assert_eq!(changed.len(), edited.len(), "paragraphs changed: {changed:?}");
    for index in changed {
        assert_eq!(run_properties(&original[index]), run_properties(&translated[index]), "paragraph {index} lost formatting");
    }

    // Imported again, the translated document's lines are what was typed.
    let again = import(&ws, project_id, &bytes, "roundtrip.docx");
    let reread = segments_of(&ws, again.file_id);
    assert_eq!(reread.len(), segments.len());
    let mut joined = 0;
    for (index, segment) in segments.iter().enumerate() {
        let expected = edited
            .iter()
            .find(|(edited_index, _, _)| *edited_index == index)
            .map_or(segment.source.clone(), |(_, target, _)| target.clone());
        if reread[index].source == expected {
            continue;
        }
        // Slots that share one text interval (adjacent <w:t> in one run,
        // nothing between them) are one interval to the engine: they come
        // back as one slot of that run, with the same text.
        let binding = segment_unit_binding(segment).unwrap().unwrap();
        let skeleton = set.unit(&binding.part_uri, &binding.paragraph_path).unwrap();
        let shared = skeleton.text_intervals.iter().any(|interval| interval.source_span_ids.len() > 1);
        assert!(shared, "line {index}: {:?} came back as {:?}", expected, reread[index].source);
        assert_eq!(plain(&reread[index].source), plain(&expected), "line {index}: the text differs");
        assert!(reread[index].source.matches("<g ").count() < expected.matches("<g ").count(), "line {index}");
        joined += 1;
    }
    assert!(joined <= 1, "{joined} lines came back with joined slots");
}

/// The text of a display form, without its tags.
fn plain(display: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for character in display.chars() {
        match character {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(character),
            _ => {}
        }
    }
    out
}

#[test]
fn a_display_target_with_text_outside_a_tag_is_refused_by_line() {
    let ws = workspace();
    let project_id = project(&ws);
    let receipt = import(&ws, project_id, TARGET_GRAPH_DOCX, "target-graph.docx");
    let segments = segments_of(&ws, receipt.file_id);
    let segment = segments.iter().find(|segment| segment.source.contains("<g ")).unwrap();
    edit(&ws, segment, TargetChangeV2::Set(format!("loose {}", segment.source)));
    let error = export(&ws, receipt.file_id, &project_dir(&ws).join("out.docx")).unwrap_err().to_string();
    assert!(error.contains("text outside a tag"), "{error}");
    assert!(error.contains(&format!("line {}", segment.index + 1)), "{error}");
    assert!(!project_dir(&ws).join("out.docx").exists());
}

#[test]
fn a_translation_that_reorders_fixed_runs_is_refused_by_name_and_writes_nothing() {
    let ws = workspace();
    let project_id = project(&ws);
    let receipt = import(&ws, project_id, TARGET_GRAPH_DOCX, "target-graph.docx");
    let document = DocxPreservedDocument::parse(TARGET_GRAPH_DOCX, DocxArchiveLimits::default()).unwrap();
    let set = document.target_skeletons_v1().unwrap();
    let segments = segments_of(&ws, receipt.file_id);
    // A body line of plain runs (no codes) with at least two of them, each
    // in its own interval.
    let (index, segment) = segments
        .iter()
        .enumerate()
        .find(|(_, segment)| {
            let binding = segment_unit_binding(segment).unwrap().unwrap();
            let skeleton = set.unit(&binding.part_uri, &binding.paragraph_path).unwrap();
            binding.part_uri == "word/document.xml"
                && !segment.source.contains("<x ")
                && segment.source.matches("<g ").count() >= 2
                && skeleton.writable_text_intervals().len() == segment.source.matches("<g ").count()
        })
        .expect("a line with two plain runs");
    let mut slots: Vec<String> = segment.source.split("</g>").filter(|part| !part.is_empty()).map(|part| format!("{part}</g>")).collect();
    slots.reverse();
    let target = slots.join("");
    edit(&ws, segment, TargetChangeV2::Set(target.clone()));
    let out = project_dir(&ws).join("reordered.docx");
    // These runs are not movable containers, so the engine refuses the move
    // by name and writes nothing; it never puts one run's text into another
    // run's formatting.
    let error = export(&ws, receipt.file_id, &out).unwrap_err();
    assert!(matches!(error, DocxDeliveryError::Engine(DocxTargetError::UnsupportedMovement(_))), "{error}");
    assert!(!out.exists());
    let _ = index;
}

#[test]
fn slots_of_one_run_swapped_by_the_translator_come_back_in_the_typed_order() {
    let ws = workspace();
    let project_id = project(&ws);
    let receipt = import(&ws, project_id, TARGET_GRAPH_DOCX, "target-graph.docx");
    let document = DocxPreservedDocument::parse(TARGET_GRAPH_DOCX, DocxArchiveLimits::default()).unwrap();
    let set = document.target_skeletons_v1().unwrap();
    let segments = segments_of(&ws, receipt.file_id);
    // The fixture's run with adjacent <w:t>s: one text interval, three slots.
    let (index, segment) = segments
        .iter()
        .enumerate()
        .find(|(_, segment)| {
            let binding = segment_unit_binding(segment).unwrap().unwrap();
            let skeleton = set.unit(&binding.part_uri, &binding.paragraph_path).unwrap();
            !skeleton.writable_text_intervals().is_empty()
                && skeleton.text_intervals.iter().any(|interval| interval.source_span_ids.len() > 1)
                && !segment.source.contains("<x ")
        })
        .expect("a run with adjacent text elements");
    let ids: Vec<String> = segment
        .source
        .match_indices("<g id=\"")
        .map(|(at, _)| segment.source[at + 7..].split('"').next().unwrap().to_string())
        .collect();
    // Typed in reverse, with R&D and a < typed as they are.
    let target: String = ids.iter().rev().map(|id| format!("<g id=\"{id}\">w{id} R&D x < y </g>")).collect();
    edit(&ws, segment, TargetChangeV2::Set(target.clone()));
    let out = project_dir(&ws).join("swapped.docx");
    export(&ws, receipt.file_id, &out).unwrap();
    let again = import(&ws, project_id, &fs::read(&out).unwrap(), "swapped-again.docx");
    let reread = segments_of(&ws, again.file_id);
    let typed: String = ids.iter().rev().map(|id| format!("w{id} R&D x < y ")).collect();
    let back = plain(&reread[index].source).replace("&amp;", "&").replace("&lt;", "<");
    assert_eq!(back, typed, "the slots did not come back in the typed order");
}
