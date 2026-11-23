//! The C2 P0 round trip for editable plural forms (packet L08-04).
//!
//! An English→Arabic project has six plural forms. Before this slice a
//! translator could edit exactly one of them: `msgstr[N]` for N>0 was stashed
//! in `SegmentMetadata.properties`, and nothing in the repository writes
//! segment metadata properties. The other five were frozen at their imported
//! values for the life of the project.
//!
//! This drives the whole loop headlessly — import, edit **every** form
//! through the canonical service, export — and hands the deliverable to the
//! independent Python fixture oracle, positively and then with a deliberate
//! mutation so the oracle is shown to be capable of failing.
//!
//! It does **not** claim the P0's "edit every form through the UI" clause.
//! There is no editor control in this slice; there is now a service one can
//! be built on.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use rusqlite::params;
use uuid::Uuid;

use housecat_core::db::{Database, SegmentRepository};
use housecat_core::models::{
    ActorId, ApplyOutcome, EditDocumentVariantRequest, FileFormat, OperationId, Segment,
    VariantContent, VariantSelector,
};
use housecat_core::parser::{parse_file_by_format, segments_to_parsed_file, write_file_by_format};
use housecat_core::services::variant::{
    edit_document_variant, index_po_file_variants, project_file_variants, read_unit_variants,
};

const ACTOR: &str = "test:l08-p0";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("tests/acceptance/competitive/variants")
        .join(name)
}

fn oracle(case: &str, output: &Path) -> std::process::ExitStatus {
    Command::new("python")
        .arg(fixture("validate_variants.py"))
        .arg(case)
        .arg(output)
        .status()
        .expect("the Python standard-library fixture oracle is available")
}

struct Imported {
    db: Database,
    file_id: Uuid,
    file_properties: HashMap<String, String>,
}

/// Import a PO fixture exactly as the three adapters do: parse, project each
/// entry to a segment, insert, then index the variants.
fn import(fixture_name: &str) -> Imported {
    let db = Database::in_memory().unwrap();
    let project = Uuid::new_v4();
    let file_id = Uuid::new_v4();
    let conn = db.get().unwrap();
    conn.execute(
        "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
         VALUES (?,'Arabic plurals','en','ar','.','{}')",
        [project.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO project_files (id,project_id,filename,format,relative_path)
         VALUES (?,?,?,'po',?)",
        params![
            file_id.to_string(),
            project.to_string(),
            fixture_name,
            fixture_name
        ],
    )
    .unwrap();
    drop(conn);

    let parsed = parse_file_by_format(&fixture(fixture_name), FileFormat::Po).unwrap();
    let segments: Vec<Segment> = parsed
        .segments
        .iter()
        .enumerate()
        .map(|(index, segment)| {
            housecat_core::parser::parsed_segment_to_model(
                file_id,
                project,
                index as u32,
                segment,
            )
        })
        .collect();
    SegmentRepository::new(&db)
        .bulk_insert_segments(&segments)
        .unwrap();
    index_po_file_variants(&db, file_id).unwrap();
    Imported {
        db,
        file_id,
        file_properties: parsed.metadata.properties.clone(),
    }
}

/// Export exactly as the three adapters do, including the variant projection.
fn export(imported: &Imported, filename: &str, to: &Path) {
    let segments = SegmentRepository::new(&imported.db)
        .list_segments_by_file(&imported.file_id)
        .unwrap();
    let mut parsed = segments_to_parsed_file(
        &segments,
        FileFormat::Po,
        filename,
        &imported.file_properties,
    )
    .unwrap();
    project_file_variants(&imported.db, &segments, &mut parsed).unwrap();
    write_file_by_format(to, &parsed).unwrap();
}

fn unit_id(imported: &Imported) -> Uuid {
    SegmentRepository::new(&imported.db)
        .list_segments_by_file(&imported.file_id)
        .unwrap()[0]
        .id
}

fn edit_form(imported: &Imported, unit: Uuid, index: u32, text: &str) {
    let read = read_unit_variants(&imported.db, unit).unwrap().unwrap();
    let variant = read
        .variants
        .iter()
        .find(|v| v.selector == VariantSelector::PoPluralIndex { index })
        .unwrap_or_else(|| panic!("no variant for plural form {index}"));
    let outcome = edit_document_variant(
        &imported.db,
        &EditDocumentVariantRequest {
            operation_id: OperationId(Uuid::new_v4()),
            actor_id: ActorId(ACTOR.into()),
            file_id: read.unit.file_id,
            unit_id: unit,
            variant_id: variant.variant_id,
            content: VariantContent::text(text),
            expected_variant_revision: variant.revision,
            expected_source_epoch: read.unit.source_epoch,
            draft_key: None,
        },
    )
    .unwrap();
    match outcome {
        ApplyOutcome::Applied { value, .. } => {
            assert!(value.changed, "form {index} did not change");
            assert_eq!(value.variant_id, variant.variant_id);
        }
        other => panic!("form {index} was not editable: {other:?}"),
    }
}

const EDITED: &str = "\u{645}\u{64f}\u{639}\u{627}\u{644}\u{64e}\u{62c}";

/// The six Arabic forms as the expected fixture spells them, so the product's
/// output and the oracle's expectation are the same claim.
fn edited_forms() -> Vec<String> {
    let source = std::fs::read_to_string(fixture("po-arabic-six-forms.edit-all-forms.expected.po"))
        .unwrap();
    let forms: Vec<String> = source
        .lines()
        .filter(|line| line.starts_with("msgstr["))
        .map(|line| {
            let value = line.split_once(" \"").unwrap().1;
            value.strip_suffix('"').unwrap().to_string()
        })
        .collect();
    assert_eq!(forms.len(), 6);
    for (index, form) in forms.iter().enumerate() {
        assert!(form.starts_with(&format!("{EDITED}-{index} ")), "{form}");
    }
    forms
}

#[test]
fn a_six_form_arabic_po_round_trips_and_every_form_is_editable() {
    let temp = tempfile::tempdir().unwrap();
    let imported = import("po-arabic-six-forms.input.po");
    let unit = unit_id(&imported);

    // Six variants, one per declared form, each with its own identity.
    let read = read_unit_variants(&imported.db, unit).unwrap().unwrap();
    assert_eq!(read.variants.len(), 6);

    // 1. A no-op export is byte-identical to the input.
    let noop = temp.path().join("noop.po");
    export(&imported, "po-arabic-six-forms.input.po", &noop);
    let status = oracle("po-arabic-noop", &noop);
    assert!(status.success(), "no-op oracle failed: {status:?}");

    // 2. Edit every one of the six forms through the canonical service.
    for (index, text) in edited_forms().iter().enumerate() {
        edit_form(&imported, unit, index as u32, text);
    }

    // 3. Export, and assert every edited form appears in the deliverable.
    let edited = temp.path().join("edited.po");
    export(&imported, "po-arabic-six-forms.input.po", &edited);
    let rendered = std::fs::read_to_string(&edited).unwrap();
    for (index, text) in edited_forms().iter().enumerate() {
        assert!(
            rendered.contains(&format!("msgstr[{index}] \"{text}\"")),
            "form {index} did not reach the deliverable:\n{rendered}"
        );
    }

    // 4. The independent oracle accepts the product's output...
    let status = oracle("po-arabic-edit-all-forms", &edited);
    assert!(status.success(), "edit-all-forms oracle failed: {status:?}");

    // 5. ...and rejects a mutation of it, so the acceptance above is a claim
    //    the oracle was capable of refusing.
    let mutated = temp.path().join("mutated.po");
    let forms = edited_forms();
    std::fs::write(
        &mutated,
        rendered.replace(
            &format!("msgstr[4] \"{}\"", forms[4]),
            "msgstr[4] \"\u{627}\u{62d}\u{630}\u{641} {count} \u{645}\u{644}\u{641}\u{64b}\u{627}\"",
        ),
    )
    .unwrap();
    let status = oracle("po-arabic-edit-all-forms", &mutated);
    assert!(
        !status.success(),
        "the oracle accepted a form reverted to its imported value; it cannot prove anything"
    );
}

/// The fixture written for L08-01's "edit form one and only form one" case,
/// which no test could reference because the capability did not exist.
#[test]
fn editing_only_form_one_produces_the_l08_01_expected_fixture() {
    let temp = tempfile::tempdir().unwrap();
    let imported = import("po-all-forms.input.po");
    let unit = unit_id(&imported);

    edit_form(
        &imported,
        unit,
        1,
        "Supprimer {count} fichiers s\u{e9}lectionn\u{e9}s",
    );

    let output = temp.path().join("edit-variant-1.po");
    export(&imported, "po-all-forms.input.po", &output);
    let status = oracle("po-edit-variant-1", &output);
    assert!(status.success(), "edit-variant-1 oracle failed: {status:?}");

    // Form zero is untouched: the oracle checks it, and so does the row.
    let read = read_unit_variants(&imported.db, unit).unwrap().unwrap();
    let form0 = read
        .variants
        .iter()
        .find(|v| v.selector == VariantSelector::PoPluralIndex { index: 0 })
        .unwrap();
    assert_eq!(form0.content.text, "Supprimer un fichier");
    assert_eq!(form0.revision.0, 0, "form zero's revision did not move");
}

/// The sparse fixture keeps its gaps through the whole loop: nothing
/// synthesizes index zero, and an explicitly empty form stays a form.
#[test]
fn a_sparse_entry_keeps_its_gaps_through_import_and_export() {
    let temp = tempfile::tempdir().unwrap();
    let imported = import("po-sparse-empty.input.po");
    let unit = unit_id(&imported);
    let read = read_unit_variants(&imported.db, unit).unwrap().unwrap();
    let selectors: Vec<VariantSelector> = read.variants.iter().map(|v| v.selector.clone()).collect();
    assert_eq!(
        selectors,
        vec![
            VariantSelector::PoPluralIndex { index: 1 },
            VariantSelector::PoPluralIndex { index: 3 },
        ]
    );

    let output = temp.path().join("sparse.po");
    export(&imported, "po-sparse-empty.input.po", &output);
    let status = oracle("po-noop-sparse", &output);
    assert!(status.success(), "sparse no-op oracle failed: {status:?}");
}
