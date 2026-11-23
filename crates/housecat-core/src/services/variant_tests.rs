//! Acceptance tests for the canonical document-variant service (L08-04).
//!
//! The behavioural tests assert on full row dumps of the durable tables, not
//! merely on the service's return value: "editing form 1 changes form 1 and
//! nothing else" is a claim about rows.

use std::collections::BTreeMap;

use rusqlite::params;
use uuid::Uuid;

use super::{
    adopt_unindexed_po_units, canonical_edit_variant_request_json, edit_document_variant,
    index_po_file_variants, project_file_variants, read_unit_variants,
};
use crate::db::{variant_repo, Database};
use crate::models::{
    ActorId, ApplyOutcome, DraftKey, EditDocumentVariantReceipt, EditDocumentVariantRequest,
    OperationId, RevisionToken, VariantContent, VariantSelector,
};
use crate::parser::{BilingualParser, PoParser};

const ACTOR: &str = "test:variant";

type Row = BTreeMap<String, String>;

struct Fixture {
    project: Uuid,
    file: Uuid,
}

/// A PO fixture imported the way an adapter imports one: parse, project each
/// entry to a segment, insert, then index the variants.
fn seed_po(db: &Database, po: &[u8]) -> (Fixture, Vec<crate::models::Segment>) {
    let fixture = Fixture {
        project: Uuid::new_v4(),
        file: Uuid::new_v4(),
    };
    let conn = db.get().unwrap();
    conn.execute(
        "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
         VALUES (?,'Variants','en','ar','.','{}')",
        [fixture.project.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO project_files (id,project_id,filename,format,relative_path)
         VALUES (?,?,'fixture.po','po','fixture.po')",
        params![fixture.file.to_string(), fixture.project.to_string()],
    )
    .unwrap();
    drop(conn);

    let parsed = PoParser::new().parse_bytes(po).unwrap();
    let segments: Vec<crate::models::Segment> = parsed
        .segments
        .iter()
        .enumerate()
        .map(|(index, segment)| {
            crate::parser::parsed_segment_to_model(
                fixture.file,
                fixture.project,
                index as u32,
                segment,
            )
        })
        .collect();
    crate::db::SegmentRepository::new(db)
        .bulk_insert_segments(&segments)
        .unwrap();
    index_po_file_variants(db, fixture.file).unwrap();
    (fixture, segments)
}

fn dump(db: &Database, table: &str) -> Vec<Row> {
    let conn = db.get().unwrap();
    let mut stmt = conn.prepare(&format!("SELECT * FROM {table}")).unwrap();
    let columns: Vec<String> = stmt.column_names().iter().map(|c| c.to_string()).collect();
    let rows = stmt
        .query_map([], |row| {
            let mut map = Row::new();
            for (index, column) in columns.iter().enumerate() {
                map.insert(
                    column.clone(),
                    row.get::<_, rusqlite::types::Value>(index)
                        .map(|value| format!("{value:?}"))
                        .unwrap_or_default(),
                );
            }
            Ok(map)
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let mut rows = rows;
    rows.sort();
    rows
}

fn request(
    fixture: &Fixture,
    unit_id: Uuid,
    variant_id: Uuid,
    text: &str,
    expected_variant_revision: i64,
    expected_source_epoch: i64,
) -> EditDocumentVariantRequest {
    EditDocumentVariantRequest {
        operation_id: OperationId(Uuid::new_v4()),
        actor_id: ActorId(ACTOR.to_string()),
        file_id: fixture.file,
        unit_id,
        variant_id,
        content: VariantContent::text(text),
        expected_variant_revision: RevisionToken(expected_variant_revision),
        expected_source_epoch: RevisionToken(expected_source_epoch),
        draft_key: None,
    }
}

fn applied(
    outcome: ApplyOutcome<EditDocumentVariantReceipt>,
) -> EditDocumentVariantReceipt {
    match outcome {
        ApplyOutcome::Applied { value, .. } => value,
        other => panic!("expected an applied edit, got {other:?}"),
    }
}

fn rejection(outcome: &ApplyOutcome<EditDocumentVariantReceipt>) -> &str {
    match outcome {
        ApplyOutcome::Rejected { code, .. } => code,
        other => panic!("expected a rejection, got {other:?}"),
    }
}

/// The segment row's authoritative half: target text, presence, lock and the
/// revision. Deliberately not its metadata, which carries the mirror.
fn segment_target_state(db: &Database, unit_id: Uuid) -> (String, i64, i64, i64) {
    db.get()
        .unwrap()
        .query_row(
            "SELECT target, target_present, locked, edit_revision FROM segments WHERE id = ?",
            [unit_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap()
}

fn variant_for(db: &Database, unit_id: Uuid, index: u32) -> crate::models::DocumentVariant {
    let conn = db.get().unwrap();
    variant_repo::list_variants(&conn, unit_id)
        .unwrap()
        .into_iter()
        .find(|variant| variant.selector == VariantSelector::PoPluralIndex { index })
        .unwrap_or_else(|| panic!("no variant for plural index {index}"))
}

const ARABIC_SIX_FORMS: &str = "\
msgid \"\"
msgstr \"\"
\"Language: ar\\n\"
\"Plural-Forms: nplurals=6; plural=(n==0 ? 0 : n==1 ? 1 : n==2 ? 2 : n%100>=3 && n%100<=10 ? 3 : n%100>=11 ? 4 : 5);\\n\"

msgid \"one file\"
msgid_plural \"{count} files\"
msgstr[0] \"AR0\"
msgstr[1] \"AR1\"
msgstr[2] \"AR2\"
msgstr[3] \"AR3\"
msgstr[4] \"AR4\"
msgstr[5] \"AR5\"
";

// ---------------------------------------------------------------------------
// Import
// ---------------------------------------------------------------------------

#[test]
fn six_form_arabic_po_imports_as_six_variants_with_correct_selectors() {
    let db = Database::in_memory().unwrap();
    let (_fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    assert_eq!(segments.len(), 1);
    let unit_id = segments[0].id;

    let read = read_unit_variants(&db, unit_id).unwrap().unwrap();
    assert_eq!(read.variants.len(), 6);
    for index in 0u32..6 {
        let variant = &read.variants[index as usize];
        assert_eq!(
            variant.selector,
            VariantSelector::PoPluralIndex { index },
            "selector for form {index}"
        );
        assert_eq!(variant.content.text, format!("AR{index}"));
        assert_eq!(variant.display_order, index);
        assert_eq!(variant.projects_segment_target, index == 0);
    }
    // Every variant identity is distinct and persistent.
    let ids: std::collections::BTreeSet<Uuid> =
        read.variants.iter().map(|v| v.variant_id).collect();
    assert_eq!(ids.len(), 6);

}

/// The `msgstr_N` properties are kept, as a mirror that is never an
/// authority: the archive carries `segments.metadata` and does not carry
/// `document_variants`, so the mirror plus adoption is what survives a backup
/// and restore. A mirror allowed to go stale would be worse than none, so the
/// edit refreshes it on its own transaction.
#[test]
fn a_variant_edit_refreshes_the_metadata_mirror_it_is_not_read_from() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let unit_id = segments[0].id;
    let form3 = variant_for(&db, unit_id, 3);
    applied(
        edit_document_variant(
            &db,
            &request(&fixture, unit_id, form3.variant_id, "AR3-NEW", 0, 0),
        )
        .unwrap(),
    );
    let metadata: String = db
        .get()
        .unwrap()
        .query_row(
            "SELECT metadata FROM segments WHERE id = ?",
            [unit_id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert!(metadata.contains("AR3-NEW"), "{metadata}");
    assert!(!metadata.contains("\"AR3\""), "{metadata}");

    // And that mirror is exactly what a restored database rebuilds from.
    db.get()
        .unwrap()
        .execute("DELETE FROM document_units WHERE unit_id = ?", [unit_id.to_string()])
        .unwrap();
    assert_eq!(adopt_unindexed_po_units(&db.get().unwrap()).unwrap(), 1);
    assert_eq!(variant_for(&db, unit_id, 3).content.text, "AR3-NEW");
}

#[test]
fn sparse_and_explicitly_empty_forms_stay_distinguishable() {
    let db = Database::in_memory().unwrap();
    // Index 0 is never written; index 3 is written as an explicit empty.
    let sparse = "msgid \"one\"\nmsgid_plural \"many\"\nmsgstr[1] \"present\"\nmsgstr[3] \"\"\n";
    let (_fixture, segments) = seed_po(&db, sparse.as_bytes());
    let read = read_unit_variants(&db, segments[0].id).unwrap().unwrap();
    let selectors: Vec<VariantSelector> =
        read.variants.iter().map(|v| v.selector.clone()).collect();
    assert_eq!(
        selectors,
        vec![
            VariantSelector::PoPluralIndex { index: 1 },
            VariantSelector::PoPluralIndex { index: 3 },
        ],
        "index 0 must not be synthesized for a sparse entry"
    );
    assert_eq!(read.variants[0].content.text, "present");
    assert_eq!(read.variants[1].content.text, "", "an explicit empty form");
    // Display order is a rendering hint, not identity: form 3 is second here
    // and still says 3.
    assert_eq!(read.variants[1].display_order, 1);
    assert!(read.variants.iter().all(|v| !v.projects_segment_target));
}

#[test]
fn an_ordinary_entry_gets_exactly_one_projected_singular_variant() {
    let db = Database::in_memory().unwrap();
    let (_fixture, segments) = seed_po(&db, b"msgid \"Hello\"\nmsgstr \"Bonjour\"\n");
    let read = read_unit_variants(&db, segments[0].id).unwrap().unwrap();
    assert_eq!(read.variants.len(), 1);
    assert_eq!(read.variants[0].selector, VariantSelector::Singular);
    assert!(read.variants[0].projects_segment_target);
    assert_eq!(read.variants[0].content.text, "Bonjour");
}

#[test]
fn indexing_is_idempotent_and_never_reindexes_an_edited_unit() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let unit_id = segments[0].id;
    let form1 = variant_for(&db, unit_id, 1);
    applied(
        edit_document_variant(
            &db,
            &request(&fixture, unit_id, form1.variant_id, "EDITED", 0, 0),
        )
        .unwrap(),
    );
    assert_eq!(index_po_file_variants(&db, fixture.file).unwrap(), 0);
    assert_eq!(adopt_unindexed_po_units(&db.get().unwrap()).unwrap(), 0);
    assert_eq!(variant_for(&db, unit_id, 1).content.text, "EDITED");
}

// ---------------------------------------------------------------------------
// The projection
// ---------------------------------------------------------------------------

#[test]
fn the_projected_variant_is_the_segment_row_and_not_a_mirror_of_it() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let unit_id = segments[0].id;

    // A legacy single-string write through the ordinary edit path moves the
    // projected variant, because there is only one place that value lives.
    let conn = db.get().unwrap();
    conn.execute(
        "UPDATE segments SET target = 'LEGACY', target_present = 1, edit_revision = 7 WHERE id = ?",
        [unit_id.to_string()],
    )
    .unwrap();
    drop(conn);

    let form0 = variant_for(&db, unit_id, 0);
    assert_eq!(form0.content.text, "LEGACY");
    assert_eq!(form0.revision, RevisionToken(7));
    assert!(form0.projects_segment_target);

    // And a variant edit of form zero moves the segment row.
    applied(
        edit_document_variant(
            &db,
            &request(&fixture, unit_id, form0.variant_id, "VIA_VARIANT", 7, 0),
        )
        .unwrap(),
    );
    let conn = db.get().unwrap();
    let (target, present, revision): (String, i64, i64) = conn
        .query_row(
            "SELECT target, target_present, edit_revision FROM segments WHERE id = ?",
            [unit_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(target, "VIA_VARIANT");
    assert_eq!(present, 1);
    assert_eq!(revision, 8);

    // No `document_variants` row ever stored the projected text.
    let stored: Option<String> = conn
        .query_row(
            "SELECT content_text FROM document_variants WHERE variant_id = ?",
            [form0.variant_id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, None);
}

// ---------------------------------------------------------------------------
// Mutation
// ---------------------------------------------------------------------------

#[test]
fn editing_form_one_changes_form_one_and_nothing_else() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let unit_id = segments[0].id;
    let before_variants = dump(&db, "document_variants");
    let before_units = dump(&db, "document_units");
    let before_segment = segment_target_state(&db, unit_id);

    let form1 = variant_for(&db, unit_id, 1);
    let receipt = applied(
        edit_document_variant(
            &db,
            &request(&fixture, unit_id, form1.variant_id, "AR1-EDITED", 0, 0),
        )
        .unwrap(),
    );
    assert!(receipt.changed);
    assert_eq!(receipt.variant_id, form1.variant_id);
    assert_eq!(receipt.variant_revision, RevisionToken(1));
    assert_eq!(receipt.source_epoch, RevisionToken(0));
    assert_eq!(receipt.file_snapshot_revision, RevisionToken(1));

    // Full row dumps: the unit row is untouched, the segment's target state
    // and revision are untouched (only its non-authoritative mirror of form
    // one moved), and exactly one variant row differs.
    assert_eq!(dump(&db, "document_units"), before_units);
    assert_eq!(segment_target_state(&db, unit_id), before_segment);
    let after_variants = dump(&db, "document_variants");
    let differing: Vec<_> = after_variants
        .iter()
        .filter(|row| !before_variants.contains(row))
        .collect();
    assert_eq!(differing.len(), 1, "{differing:?}");
    assert_eq!(after_variants.len(), before_variants.len());
    for index in [0u32, 2, 3, 4, 5] {
        assert_eq!(
            variant_for(&db, unit_id, index).content.text,
            format!("AR{index}")
        );
    }
    assert_eq!(variant_for(&db, unit_id, 1).content.text, "AR1-EDITED");
}

#[test]
fn concurrent_form_zero_and_form_one_edits_both_succeed() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let unit_id = segments[0].id;

    // Both translators read the same unit and see the same source epoch.
    let read = read_unit_variants(&db, unit_id).unwrap().unwrap();
    let epoch = read.unit.source_epoch;
    let form0 = read.variants[0].clone();
    let form1 = read.variants[1].clone();
    assert_eq!(epoch, RevisionToken(0));

    // Neither request is formed after the other's receipt; both carry the
    // tokens they read.
    let first = request(
        &fixture,
        unit_id,
        form0.variant_id,
        "ZERO",
        form0.revision.0,
        epoch.0,
    );
    let second = request(
        &fixture,
        unit_id,
        form1.variant_id,
        "ONE",
        form1.revision.0,
        epoch.0,
    );

    let first = applied(edit_document_variant(&db, &first).unwrap());
    let second = applied(edit_document_variant(&db, &second).unwrap());
    assert!(first.changed && second.changed, "neither may be a conflict");
    assert_eq!(first.source_epoch, epoch);
    assert_eq!(second.source_epoch, epoch, "an edit never advances the epoch");
    assert_eq!(first.variant_revision, RevisionToken(form0.revision.0 + 1));
    assert_eq!(second.variant_revision, RevisionToken(1));

    assert_eq!(variant_for(&db, unit_id, 0).content.text, "ZERO");
    assert_eq!(variant_for(&db, unit_id, 1).content.text, "ONE");
    // Each advanced only its own revision.
    assert_eq!(variant_for(&db, unit_id, 2).revision, RevisionToken(0));
    // And the aggregate observation moved once per committed mutation.
    assert_eq!(second.file_snapshot_revision, RevisionToken(2));
}

#[test]
fn every_form_of_a_six_form_unit_is_editable() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let unit_id = segments[0].id;
    for index in 0u32..6 {
        let variant = variant_for(&db, unit_id, index);
        let receipt = applied(
            edit_document_variant(
                &db,
                &request(
                    &fixture,
                    unit_id,
                    variant.variant_id,
                    &format!("EDITED-{index}"),
                    variant.revision.0,
                    0,
                ),
            )
            .unwrap(),
        );
        assert!(receipt.changed, "form {index} must be editable");
    }
    for index in 0u32..6 {
        assert_eq!(
            variant_for(&db, unit_id, index).content.text,
            format!("EDITED-{index}")
        );
    }
}

#[test]
fn an_edit_that_changes_nothing_is_applied_and_advances_no_revision() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let unit_id = segments[0].id;
    let form2 = variant_for(&db, unit_id, 2);
    let receipt = applied(
        edit_document_variant(
            &db,
            &request(&fixture, unit_id, form2.variant_id, "AR2", 0, 0),
        )
        .unwrap(),
    );
    assert!(!receipt.changed);
    assert_eq!(receipt.variant_revision, RevisionToken(0));
    assert_eq!(receipt.file_snapshot_revision, RevisionToken(0));
}

// ---------------------------------------------------------------------------
// Idempotency
// ---------------------------------------------------------------------------

#[test]
fn a_replayed_operation_returns_the_stored_receipt() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let unit_id = segments[0].id;
    let form1 = variant_for(&db, unit_id, 1);
    let request = request(&fixture, unit_id, form1.variant_id, "ONCE", 0, 0);

    let first = applied(edit_document_variant(&db, &request).unwrap());
    let after_first = dump(&db, "document_variants");
    let replay = applied(edit_document_variant(&db, &request).unwrap());
    assert_eq!(first, replay);
    assert_eq!(dump(&db, "document_variants"), after_first);
}

#[test]
fn the_same_operation_id_with_different_bytes_is_operation_id_reused() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let unit_id = segments[0].id;
    let form1 = variant_for(&db, unit_id, 1);
    let first = request(&fixture, unit_id, form1.variant_id, "ONE", 0, 0);
    applied(edit_document_variant(&db, &first).unwrap());

    let mut second = request(&fixture, unit_id, form1.variant_id, "TWO", 1, 0);
    second.operation_id = first.operation_id;
    let outcome = edit_document_variant(&db, &second).unwrap();
    assert_eq!(rejection(&outcome), "operation_id_reused");
    assert_eq!(variant_for(&db, unit_id, 1).content.text, "ONE");
}

#[test]
fn the_canonical_fingerprint_excludes_the_operation_id() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let form1 = variant_for(&db, segments[0].id, 1);
    let mut left = request(&fixture, segments[0].id, form1.variant_id, "same", 0, 0);
    let right = request(&fixture, segments[0].id, form1.variant_id, "same", 0, 0);
    assert_ne!(left.operation_id, right.operation_id);
    assert_eq!(
        canonical_edit_variant_request_json(&left).unwrap(),
        canonical_edit_variant_request_json(&right).unwrap()
    );
    let json = canonical_edit_variant_request_json(&left).unwrap();
    assert!(!json.contains(&left.operation_id.0.to_string()), "{json}");
    // Every other field is in it, including both expected tokens and the draft key.
    left.draft_key = Some(DraftKey {
        client_id: "client".into(),
        generation: 3,
    });
    let with_draft = canonical_edit_variant_request_json(&left).unwrap();
    assert_ne!(json, with_draft);
    assert!(with_draft.contains("expected_variant_revision"));
    assert!(with_draft.contains("expected_source_epoch"));
}

// ---------------------------------------------------------------------------
// Every rejection in the contract's list
// ---------------------------------------------------------------------------

#[test]
fn not_found_when_the_unit_or_the_file_does_not_match() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let form1 = variant_for(&db, segments[0].id, 1);

    let missing_unit = request(&fixture, Uuid::new_v4(), form1.variant_id, "x", 0, 0);
    assert_eq!(
        rejection(&edit_document_variant(&db, &missing_unit).unwrap()),
        "not_found"
    );

    let wrong_file = Fixture {
        project: fixture.project,
        file: Uuid::new_v4(),
    };
    let mismatched = request(&wrong_file, segments[0].id, form1.variant_id, "x", 0, 0);
    assert_eq!(
        rejection(&edit_document_variant(&db, &mismatched).unwrap()),
        "not_found"
    );
}

#[test]
fn unknown_variant_and_variant_not_in_unit_are_distinct() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let unit_id = segments[0].id;

    let unknown = request(&fixture, unit_id, Uuid::new_v4(), "x", 0, 0);
    assert_eq!(
        rejection(&edit_document_variant(&db, &unknown).unwrap()),
        "unknown_variant"
    );

    // A second unit in the same file owns the variant the request names.
    let other = {
        let conn = db.get().unwrap();
        let other = Uuid::new_v4();
        conn.execute(
            "INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
             VALUES (?,?,?,9,'other','',0,'draft','[]','{}',0)",
            params![
                other.to_string(),
                fixture.file.to_string(),
                fixture.project.to_string()
            ],
        )
        .unwrap();
        variant_repo::create_unit_with_variants(
            &conn,
            &crate::models::DocumentUnit {
                unit_id: other,
                file_id: fixture.file,
                format_identity: crate::models::DocumentUnitKey::PoGettext {
                    msgctxt: None,
                    msgid: "other".into(),
                    msgid_plural: None,
                },
                source_epoch: RevisionToken(0),
            },
            &[variant_repo::NewVariant {
                variant_id: Uuid::new_v4(),
                selector: VariantSelector::Singular,
                display_order: 0,
                content: None,
            }],
        )
        .unwrap();
        other
    };
    let foreign = variant_repo::list_variants(&db.get().unwrap(), other).unwrap()[0].variant_id;
    let crossed = request(&fixture, unit_id, foreign, "x", 0, 0);
    assert_eq!(
        rejection(&edit_document_variant(&db, &crossed).unwrap()),
        "variant_not_in_unit"
    );
}

#[test]
fn stale_variant_revision_and_stale_source_epoch_reject_without_mutation() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let unit_id = segments[0].id;
    let form1 = variant_for(&db, unit_id, 1);
    let before = dump(&db, "document_variants");

    let stale_revision = request(&fixture, unit_id, form1.variant_id, "x", 99, 0);
    assert_eq!(
        rejection(&edit_document_variant(&db, &stale_revision).unwrap()),
        "stale_variant_revision"
    );

    let stale_epoch = request(&fixture, unit_id, form1.variant_id, "x", 0, 99);
    assert_eq!(
        rejection(&edit_document_variant(&db, &stale_epoch).unwrap()),
        "stale_source_epoch"
    );
    assert_eq!(dump(&db, "document_variants"), before);

    // And a real structural change makes a previously valid epoch stale.
    variant_repo::bump_source_epoch(&db.get().unwrap(), unit_id).unwrap();
    let now_stale = request(&fixture, unit_id, form1.variant_id, "x", 0, 0);
    assert_eq!(
        rejection(&edit_document_variant(&db, &now_stale).unwrap()),
        "stale_source_epoch"
    );
}

#[test]
fn a_locked_segment_rejects_a_variant_edit() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let unit_id = segments[0].id;
    db.get()
        .unwrap()
        .execute(
            "UPDATE segments SET locked = 1 WHERE id = ?",
            [unit_id.to_string()],
        )
        .unwrap();
    let form1 = variant_for(&db, unit_id, 1);
    let outcome = edit_document_variant(
        &db,
        &request(&fixture, unit_id, form1.variant_id, "x", 0, 0),
    )
    .unwrap();
    assert_eq!(rejection(&outcome), "segment_locked");
    assert_eq!(variant_for(&db, unit_id, 1).content.text, "AR1");
}

#[test]
fn invalid_content_covers_nul_text_and_an_unsupported_inline_code_graph() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let unit_id = segments[0].id;
    let form1 = variant_for(&db, unit_id, 1);

    let nul = request(&fixture, unit_id, form1.variant_id, "bad\0text", 0, 0);
    assert_eq!(
        rejection(&edit_document_variant(&db, &nul).unwrap()),
        "invalid_content"
    );

    let mut graph = request(&fixture, unit_id, form1.variant_id, "fine", 0, 0);
    graph.content.inline_codes = Some(serde_json::json!({"g": []}));
    assert_eq!(
        rejection(&edit_document_variant(&db, &graph).unwrap()),
        "invalid_content"
    );
    assert_eq!(variant_for(&db, unit_id, 1).content.text, "AR1");
}

#[test]
fn an_unscoped_actor_is_refused() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let form1 = variant_for(&db, segments[0].id, 1);
    let mut bad = request(&fixture, segments[0].id, form1.variant_id, "x", 0, 0);
    bad.actor_id = ActorId("no-scope".into());
    assert_eq!(
        rejection(&edit_document_variant(&db, &bad).unwrap()),
        "invalid_actor"
    );
}

// ---------------------------------------------------------------------------
// The ledger
// ---------------------------------------------------------------------------

#[test]
fn a_variant_edit_writes_an_operation_a_change_row_and_a_provenance_decision() {
    let db = Database::in_memory().unwrap();
    let (fixture, segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let unit_id = segments[0].id;
    let form1 = variant_for(&db, unit_id, 1);
    let request = request(&fixture, unit_id, form1.variant_id, "LEDGERED", 0, 0);
    let operation_id = request.operation_id;
    applied(edit_document_variant(&db, &request).unwrap());

    let conn = db.get().unwrap();
    let (kind, schema, actor): (String, i64, String) = conn
        .query_row(
            "SELECT kind, request_schema, actor_id FROM operations WHERE id = ?",
            [operation_id.0.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(kind, "edit_document_variant");
    assert_eq!(schema, 1);
    assert_eq!(actor, ACTOR);

    let (entity_kind, entity_id, before_rev, after_rev): (String, String, i64, i64) = conn
        .query_row(
            "SELECT entity_kind, entity_id, before_revision, after_revision
             FROM operation_changes WHERE operation_id = ?",
            [operation_id.0.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(entity_kind, "document_variant");
    assert_eq!(entity_id, form1.variant_id.to_string());
    assert_eq!((before_rev, after_rev), (0, 1));

    let decisions: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM operation_project_provenance WHERE operation_id = ?",
            [operation_id.0.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(decisions, 1);
}

// ---------------------------------------------------------------------------
// Export projection
// ---------------------------------------------------------------------------

#[test]
fn export_renders_what_the_variants_say_not_what_the_metadata_said() {
    let db = Database::in_memory().unwrap();
    let (fixture, _segments) = seed_po(&db, ARABIC_SIX_FORMS.as_bytes());
    let segments = crate::db::SegmentRepository::new(&db)
        .list_segments_by_file(&fixture.file)
        .unwrap();
    let unit_id = segments[0].id;
    for index in [1u32, 4] {
        let variant = variant_for(&db, unit_id, index);
        applied(
            edit_document_variant(
                &db,
                &request(
                    &fixture,
                    unit_id,
                    variant.variant_id,
                    &format!("NEW{index}"),
                    variant.revision.0,
                    0,
                ),
            )
            .unwrap(),
        );
    }
    let segments = crate::db::SegmentRepository::new(&db)
        .list_segments_by_file(&fixture.file)
        .unwrap();
    let mut parsed = crate::parser::segments_to_parsed_file(
        &segments,
        crate::models::FileFormat::Po,
        "fixture.po",
        &Default::default(),
    )
    .unwrap();
    project_file_variants(&db, &segments, &mut parsed).unwrap();

    let temp = tempfile::tempdir().unwrap();
    let output = temp.path().join("out.po");
    PoParser::new().write_file(&output, &parsed).unwrap();
    let text = std::fs::read_to_string(&output).unwrap();
    assert!(text.contains("msgstr[0] \"AR0\""), "{text}");
    assert!(text.contains("msgstr[1] \"NEW1\""), "{text}");
    assert!(text.contains("msgstr[4] \"NEW4\""), "{text}");
    assert!(text.contains("msgstr[5] \"AR5\""), "{text}");
}

#[test]
fn adoption_indexes_a_legacy_database_and_is_idempotent() {
    let db = Database::in_memory().unwrap();
    // Seed the way a pre-L08-04 build did: metadata only, no unit rows.
    let project = Uuid::new_v4();
    let file = Uuid::new_v4();
    let segment = Uuid::new_v4();
    let conn = db.get().unwrap();
    conn.execute(
        "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
         VALUES (?,'Legacy','en','fr','.','{}')",
        [project.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO project_files (id,project_id,filename,format,relative_path)
         VALUES (?,?,'legacy.po','po','legacy.po')",
        params![file.to_string(), project.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
         VALUES (?,?,?,0,'one','UN',1,'translated','[]',
                 '{\"properties\":{\"msgid_plural\":\"many\",\"msgstr_0\":\"UN\",\"msgstr_1\":\"DES\"}}',0)",
        params![segment.to_string(), file.to_string(), project.to_string()],
    )
    .unwrap();

    assert_eq!(adopt_unindexed_po_units(&conn).unwrap(), 1);
    assert_eq!(adopt_unindexed_po_units(&conn).unwrap(), 0);
    drop(conn);

    let read = read_unit_variants(&db, segment).unwrap().unwrap();
    assert_eq!(read.variants.len(), 2);
    assert_eq!(read.variants[0].content.text, "UN");
    assert_eq!(read.variants[1].content.text, "DES");
}
