//! The canonical document-variant service (L08-04).
//!
//! This is the one place a plural form, and later an ICU branch or a typed
//! JSON leaf, may be written. It follows `services::edit` exactly: a durable
//! operation row, its `operation_changes` row and its provenance decision are
//! written in the same IMMEDIATE transaction as the CAS, and a replayed
//! `operation_id` returns the stored receipt rather than doing the work twice.
//! A variant edit is a ledger operation like any other.
//!
//! Two invariants the contract cares about and that are easy to break:
//!
//! - **`source_epoch` is never advanced by an edit.** It guards source,
//!   template and reconciliation structure. If an edit advanced it, the
//!   second of two concurrent sibling edits would see a false
//!   `stale_source_epoch` — which is exactly the false conflict per-variant
//!   revisions exist to prevent.
//! - **The projected variant has no storage of its own.** Its text, presence
//!   and revision are the segment row's, so `Segment.target` is a projection
//!   of this model rather than a mirror that can drift from it.

use rusqlite::TransactionBehavior;
use serde::Serialize;
use thiserror::Error;
use uuid::Uuid;

use crate::db::{
    variant_repo, Commit, Database, DbError, OperationRepoError, OperationRepository,
};
use crate::models::{
    ActorId, ApplyOutcome, DocumentUnitVariants, DocumentVariant, DraftKey,
    EditDocumentVariantReceipt, EditDocumentVariantRequest, OperationId, RevisionToken,
    VariantContent,
};
use crate::services::edit::{
    insert_outcome, rejected, sha256, verify_stored_metadata, verify_stored_operation,
    ProvenanceScope,
};

/// Canonical request schema for `edit_document_variant`.
pub const VARIANT_EDIT_REQUEST_SCHEMA: i64 = 1;
pub const VARIANT_EDIT_OPERATION_KIND: &str = "edit_document_variant";

const MAX_ID_BYTES: usize = 255;

#[derive(Debug, Error)]
pub enum VariantServiceError {
    #[error(transparent)]
    Database(#[from] DbError),
    #[error("provenance decision failed: {0}")]
    Provenance(#[from] crate::db::archive_store::ArchiveStoreError),
    #[error("database operation failed: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Repository(#[from] OperationRepoError),
    #[error("operation serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("revision token overflow for variant {0}")]
    RevisionOverflow(Uuid),
    #[error("edit service failure: {0}")]
    Edit(#[from] crate::services::edit::EditServiceError),
}

/// The canonical fingerprint. It deliberately **excludes `operation_id`**:
/// that is the durable idempotency lookup key, and reuse is detected by
/// comparing the stored fingerprint against this one.
#[derive(Serialize)]
struct CanonicalEditVariantRequest<'a> {
    request_schema: i64,
    kind: &'static str,
    actor_id: &'a ActorId,
    file_id: Uuid,
    unit_id: Uuid,
    variant_id: Uuid,
    expected_variant_revision: RevisionToken,
    expected_source_epoch: RevisionToken,
    content: &'a VariantContent,
    draft_key: &'a Option<DraftKey>,
}

pub fn canonical_edit_variant_request_json(
    request: &EditDocumentVariantRequest,
) -> Result<String, serde_json::Error> {
    serde_json::to_string(&CanonicalEditVariantRequest {
        request_schema: VARIANT_EDIT_REQUEST_SCHEMA,
        kind: VARIANT_EDIT_OPERATION_KIND,
        actor_id: &request.actor_id,
        file_id: request.file_id,
        unit_id: request.unit_id,
        variant_id: request.variant_id,
        expected_variant_revision: request.expected_variant_revision,
        expected_source_epoch: request.expected_source_epoch,
        content: &request.content,
        draft_key: &request.draft_key,
    })
}

/// Read one unit's variants: the selector list a control needs, plus the
/// tokens an edit must present back.
pub fn read_unit_variants(
    db: &Database,
    unit_id: Uuid,
) -> Result<Option<DocumentUnitVariants>, VariantServiceError> {
    let conn = db.get()?;
    Ok(variant_repo::read_unit_variants(&conn, unit_id)?)
}

/// Edit exactly one variant. See the contract's "Mutation and revision
/// contract" section; every rejection code below is from its list.
pub fn edit_document_variant(
    db: &Database,
    request: &EditDocumentVariantRequest,
) -> Result<ApplyOutcome<EditDocumentVariantReceipt>, VariantServiceError> {
    edit_document_variant_with(db, request, Commit::Write)
}

/// [`edit_document_variant`], kept or rolled back: with [`Commit::RollBack`]
/// the edit runs on its transaction, which is then dropped, so the outcome is
/// the one a real edit would give and the operation id is not used up.
pub fn edit_document_variant_with(
    db: &Database,
    request: &EditDocumentVariantRequest,
    commit: Commit,
) -> Result<ApplyOutcome<EditDocumentVariantReceipt>, VariantServiceError> {
    let request_json = canonical_edit_variant_request_json(request)?;
    let request_sha256 = sha256(&request_json);

    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let repo = OperationRepository::new(&tx);

    // 1. Replay by ID, before any live-state read. A stored operation whose
    //    canonical bytes differ is `operation_id_reused`.
    if let Some(stored) = repo.find_operation(request.operation_id)? {
        verify_stored_operation(&stored)?;
        let outcome = if stored.request_json == request_json {
            verify_stored_metadata(
                &stored,
                VARIANT_EDIT_OPERATION_KIND,
                VARIANT_EDIT_REQUEST_SCHEMA,
                &request.actor_id,
            )?;
            serde_json::from_str(&stored.outcome_json)?
        } else {
            rejected(
                "operation_id_reused",
                "operation ID is already bound to a different canonical request",
            )
        };
        commit.finish(tx)?;
        return Ok(outcome);
    }

    let scope = ProvenanceScope::for_segment(&tx, request.unit_id)?;
    let record =
        |outcome: &ApplyOutcome<EditDocumentVariantReceipt>| -> Result<(), VariantServiceError> {
            insert_outcome(
                &tx,
                &repo,
                request.operation_id,
                &request.actor_id,
                VARIANT_EDIT_OPERATION_KIND,
                VARIANT_EDIT_REQUEST_SCHEMA,
                &request_sha256,
                &request_json,
                outcome,
                &scope,
            )?;
            Ok(())
        };

    macro_rules! reject {
        ($code:expr, $message:expr) => {{
            let outcome = rejected($code, $message);
            record(&outcome)?;
            commit.finish(tx)?;
            return Ok(outcome);
        }};
    }

    // 2. Validate the request on its own terms.
    if let Some((code, message)) = validate_request(request) {
        reject!(code, message);
    }

    // 3. The unit, and the file it must belong to.
    let Some(unit) = variant_repo::find_unit(&tx, request.unit_id)? else {
        reject!("not_found", "unit does not exist");
    };
    if unit.file_id != request.file_id {
        reject!("not_found", "unit does not belong to the named file");
    }

    // 4. Variant identity and scope, kept distinct: a variant that exists
    //    somewhere else is a different failure from one that exists nowhere.
    let Some(variant) = variant_repo::find_variant(&tx, request.variant_id)? else {
        reject!("unknown_variant", "variant does not exist");
    };
    if variant.unit_id != request.unit_id {
        reject!(
            "variant_not_in_unit",
            "variant belongs to a different unit"
        );
    }

    // 5. The existing lock policy, unchanged: a locked segment refuses target
    //    changes, and every variant of it is a target.
    if variant_repo::segment_is_locked(&tx, request.unit_id)?.unwrap_or(false) {
        reject!(
            "segment_locked",
            "locked segments reject variant content changes"
        );
    }

    // 6. Both CAS tokens. The source epoch first: a structural change
    //    invalidates the selector the request named, so reporting a stale
    //    revision instead would be misleading.
    if unit.source_epoch != request.expected_source_epoch {
        reject!(
            "stale_source_epoch",
            "the unit's source or structure changed since this request was formed"
        );
    }
    if variant.revision != request.expected_variant_revision {
        reject!(
            "stale_variant_revision",
            "this variant changed since this request was formed"
        );
    }

    // 7. Apply. An edit that changes nothing is applied and not changed: it
    //    advances no revision and writes no history, exactly as
    //    `services::edit` does.
    let changed = variant.content != request.content;
    let file_snapshot_revision = if changed {
        let Some(next_revision) = variant.revision.0.checked_add(1) else {
            reject!(
                "revision_overflow",
                "variant revision cannot be incremented"
            );
        };
        let next_revision = RevisionToken(next_revision);
        let written = if variant.projects_segment_target {
            variant_repo::update_projected_variant_cas(
                &tx,
                request.unit_id,
                variant.revision,
                &request.content,
                next_revision,
            )?
        } else {
            variant_repo::update_variant_cas(
                &tx,
                request.variant_id,
                variant.revision,
                &request.content,
                next_revision,
            )?
        };
        if !written {
            // The IMMEDIATE lock excludes every concurrent writer, so a CAS
            // miss after a matching read is corruption: fail closed and let
            // the transaction drop without committing.
            return Err(VariantServiceError::Repository(
                OperationRepoError::InvalidStoredData(format!(
                    "CAS changed no row for variant {} at revision {} inside an immediate transaction",
                    request.variant_id, variant.revision.0
                )),
            ));
        }
        variant_repo::bump_file_snapshot(&tx, unit.file_id)?
    } else {
        variant_repo::file_snapshot_revision(&tx, unit.file_id)?
    };

    let after = variant_repo::find_variant(&tx, request.variant_id)?.ok_or_else(|| {
        OperationRepoError::InvalidStoredData("edited variant disappeared".to_string())
    })?;

    let outcome = ApplyOutcome::Applied {
        operation_id: request.operation_id,
        value: EditDocumentVariantReceipt {
            operation_id: request.operation_id,
            unit_id: request.unit_id,
            variant_id: request.variant_id,
            changed,
            variant_revision: after.revision,
            // Unchanged on purpose: a variant edit is not a structural change.
            source_epoch: unit.source_epoch,
            file_snapshot_revision,
        },
    };
    // The operation row precedes its change row: `operation_changes` carries
    // an immediate foreign key to `operations(id)`.
    record(&outcome)?;
    if changed {
        insert_variant_change(&tx, request.operation_id, &variant, &after)?;
        refresh_plural_mirror(&tx, request.unit_id, &after)?;
    }
    commit.finish(tx)?;
    Ok(outcome)
}

/// Keep `SegmentMetadata.properties`'s `msgstr_N` agreeing with the variant
/// row it mirrors, on the edit's own transaction.
///
/// The mirror is **not** an authority — export renders from the variant rows
/// through `project_file_variants`, and this function never decides what a
/// form says. It exists because `segments.metadata` is inside a project
/// archive and `document_variants` is not, so the mirror plus the shape-keyed
/// adoption step is what carries a translator's plural work through a backup
/// and restore. A mirror that is allowed to go stale would be worse than no
/// mirror at all: a restore would silently resurrect the imported text.
///
/// Form zero is skipped on purpose: its text lives in `segments.target`, and
/// the mirrored key only records that index zero exists.
fn refresh_plural_mirror(
    tx: &rusqlite::Connection,
    unit_id: Uuid,
    variant: &DocumentVariant,
) -> Result<(), VariantServiceError> {
    use crate::models::{SegmentMetadata, VariantSelector};
    use crate::parser::po::PoParser;

    let VariantSelector::PoPluralIndex { index } = variant.selector else {
        return Ok(());
    };
    if index == 0 {
        return Ok(());
    }
    let metadata_json: Option<String> = tx.query_row(
        "SELECT metadata FROM segments WHERE id = ?1",
        [unit_id.to_string()],
        |row| row.get(0),
    )?;
    let mut metadata: SegmentMetadata = match metadata_json.as_deref() {
        Some(raw) => serde_json::from_str(raw)?,
        None => SegmentMetadata::default(),
    };
    metadata.properties.insert(
        format!("{}{index}", PoParser::PLURAL_PROPERTY_PREFIX),
        variant.content.text.clone(),
    );
    tx.execute(
        "UPDATE segments SET metadata = ?1 WHERE id = ?2",
        rusqlite::params![serde_json::to_string(&metadata)?, unit_id.to_string()],
    )?;
    Ok(())
}

fn insert_variant_change(
    tx: &rusqlite::Connection,
    operation_id: OperationId,
    before: &DocumentVariant,
    after: &DocumentVariant,
) -> Result<(), VariantServiceError> {
    tx.execute(
        "INSERT INTO operation_changes
         (operation_id, ordinal, entity_kind, entity_id, before_revision,
          after_revision, before_json, after_json)
         VALUES (?1, 0, 'document_variant', ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![
            operation_id.0.to_string(),
            after.variant_id.to_string(),
            before.revision.0,
            after.revision.0,
            serde_json::to_string(before)?,
            serde_json::to_string(after)?,
        ],
    )?;
    Ok(())
}

fn validate_request(
    request: &EditDocumentVariantRequest,
) -> Option<(&'static str, &'static str)> {
    if !valid_scoped_id(&request.actor_id.0) {
        return Some((
            "invalid_actor",
            "actor ID must be a bounded, non-whitespace, surface-scoped identifier",
        ));
    }
    if request.expected_variant_revision.0 < 0 || request.expected_source_epoch.0 < 0 {
        return Some(("invalid_revision", "expected tokens cannot be negative"));
    }
    if let Some(draft) = &request.draft_key {
        if !valid_id(&draft.client_id) || draft.generation < 0 {
            return Some((
                "invalid_draft_key",
                "draft client ID and generation must be valid",
            ));
        }
    }
    if request.content.text.contains('\0') {
        return Some((
            "invalid_content",
            "variant text cannot contain a NUL character",
        ));
    }
    if request.content.inline_codes.is_some() {
        // No adapter in this slice declares an inline-code graph. Accepting
        // one would mean storing a graph nothing can validate against a
        // format profile, which is precisely what `invalid_content` is for.
        return Some((
            "invalid_content",
            "no adapter in this build accepts an inline-code graph for a variant",
        ));
    }
    None
}

fn valid_scoped_id(value: &str) -> bool {
    if !valid_id(value) {
        return false;
    }
    let Some((scope, identity)) = value.split_once(':') else {
        return false;
    };
    !scope.is_empty() && !identity.is_empty()
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_ID_BYTES
        && value.trim() == value
        && !value.chars().any(char::is_control)
}

// ---------------------------------------------------------------------------
// Import and export: making a form real, and writing it back out.
// ---------------------------------------------------------------------------

/// Index every not-yet-indexed PO segment of one file: give it a unit and a
/// real, addressable variant per form.
///
/// The `msgstr_N` properties are left in place, as a mirror that is never an
/// authority — see `refresh_plural_mirror` for why it must exist and why it
/// must not be allowed to go stale.
///
/// Adapters call this immediately after an import inserts the segments — the
/// variant rows carry a foreign key to `segments(id)`, so they cannot be
/// written before them.
///
/// Already-indexed units are skipped, so a second call after a reimport
/// cannot overwrite a translator's variant edits with whatever the file on
/// disk happened to say.
pub fn index_po_file_variants(
    db: &Database,
    file_id: Uuid,
) -> Result<usize, VariantServiceError> {
    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let indexed = index_po_segments_in_tx(&tx, Some(file_id))?;
    tx.commit()?;
    Ok(indexed)
}

/// The one-shot data step for databases whose plural forms were only ever
/// metadata, keyed by **shape** (a PO segment with no `document_units` row),
/// never by a schema version: every database in the wild is already at the
/// current version, so a version-keyed arm would never fire.
///
/// Idempotent: the second call finds every unit indexed and writes nothing.
pub fn adopt_unindexed_po_units(conn: &rusqlite::Connection) -> Result<usize, VariantServiceError> {
    index_po_segments_in_tx(conn, None)
}

fn index_po_segments_in_tx(
    conn: &rusqlite::Connection,
    file_id: Option<Uuid>,
) -> Result<usize, VariantServiceError> {
    use crate::models::SegmentMetadata;
    use crate::parser::po::PoParser;

    let mut stmt = conn.prepare(
        "SELECT s.id, s.file_id, s.source, s.metadata
         FROM segments s
         JOIN project_files f ON f.id = s.file_id
         WHERE lower(f.format) IN ('po', 'pot')
           AND (?1 IS NULL OR s.file_id = ?1)
           AND NOT EXISTS (SELECT 1 FROM document_units u WHERE u.unit_id = s.id)
         ORDER BY s.file_id, s.idx",
    )?;
    let rows = stmt
        .query_map([file_id.map(|id| id.to_string())], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    let mut indexed = 0usize;
    for (segment_id, segment_file_id, source, metadata_json) in rows {
        let unit_id = Uuid::parse_str(&segment_id).map_err(|error| {
            DbError::Validation(format!("stored segment id is invalid: {error}"))
        })?;
        let file_id = Uuid::parse_str(&segment_file_id).map_err(|error| {
            DbError::Validation(format!("stored segment file id is invalid: {error}"))
        })?;
        let metadata: SegmentMetadata = match metadata_json.as_deref() {
            Some(raw) => serde_json::from_str(raw)?,
            None => SegmentMetadata::default(),
        };
        // A PO construct this model cannot represent must fail explicitly,
        // not be hidden: `variant_plan` propagates the parser's own error for
        // a malformed or out-of-range plural index.
        let plan = PoParser::variant_plan(&metadata.properties).map_err(|error| {
            DbError::Validation(format!(
                "PO segment {unit_id} cannot be represented as variants: {error}"
            ))
        })?;
        let format_identity =
            PoParser::format_identity(metadata.resname.as_deref(), &source, &metadata.properties);
        let variants: Vec<variant_repo::NewVariant> = plan
            .into_iter()
            .enumerate()
            .map(|(order, (selector, text))| variant_repo::NewVariant {
                variant_id: Uuid::new_v4(),
                selector,
                display_order: order as u32,
                content: text.map(VariantContent::text),
            })
            .collect();
        variant_repo::create_unit_with_variants(
            conn,
            &crate::models::DocumentUnit {
                unit_id,
                file_id,
                format_identity,
                source_epoch: RevisionToken(0),
            },
            &variants,
        )?;
        indexed += 1;
    }
    Ok(indexed)
}

/// Write the variant rows into the parsed file the writer is about to
/// render, so the PO writer's plural branch emits what the variants say.
///
/// `parsed.segments` must be `segments` projected in the same order — which
/// is what `parser::segments_to_parsed_file` produces. A segment with no unit
/// row is left exactly as it was: an unindexed legacy row still exports from
/// its own metadata, so nothing regresses while adoption has not run.
pub fn project_file_variants(
    db: &Database,
    segments: &[crate::models::Segment],
    parsed: &mut crate::parser::ParsedFile,
) -> Result<(), VariantServiceError> {
    use crate::models::{DocumentUnitKey, VariantSelector};
    use crate::parser::po::PoParser;

    if segments.len() != parsed.segments.len() {
        return Err(VariantServiceError::Repository(
            OperationRepoError::InvalidStoredData(
                "variant projection was given a parsed file of a different length".into(),
            ),
        ));
    }
    let conn = db.get()?;
    for (segment, parsed_segment) in segments.iter().zip(parsed.segments.iter_mut()) {
        let Some(unit) = variant_repo::find_unit(&conn, segment.id)? else {
            continue;
        };
        if !matches!(unit.format_identity, DocumentUnitKey::PoGettext { .. }) {
            continue;
        }
        let variants = variant_repo::list_variants(&conn, segment.id)?;
        let mut forms: Vec<(u32, String)> = Vec::new();
        for variant in &variants {
            match &variant.selector {
                VariantSelector::PoPluralIndex { index } => {
                    forms.push((*index, variant.content.text.clone()));
                }
                VariantSelector::Singular => {
                    // The projected variant *is* `Segment.target`, which
                    // `model_to_parsed_segment` already carried out.
                }
                _ => {}
            }
        }
        if forms.is_empty() {
            continue;
        }
        forms.sort_unstable_by_key(|(index, _)| *index);
        PoParser::write_variant_projection(&mut parsed_segment.properties, &forms);
    }
    Ok(())
}

#[cfg(test)]
#[path = "variant_tests.rs"]
mod variant_tests;
