//! Persistence for editable document variants (L08-04).
//!
//! Every function here takes a `&Connection`, so a service can run the whole
//! of a variant edit — the unit read, the CAS, the ledger rows and the file
//! snapshot bump — on one transaction. A `&Transaction` derefs to
//! `&Connection`, so nothing needs a second pooled connection.
//!
//! The one rule that shapes this module: **the projected variant has no
//! storage of its own.** The variant whose `content_text` column is NULL is
//! the one legacy single-string callers see as `Segment.target`, and its
//! text, presence and revision are read from and written to the `segments`
//! row. There is therefore no mirror of `Segment.target` anywhere that could
//! go stale, which is what makes `Segment.target` a projection of this model
//! rather than a second authority beside it.

use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use super::{parse_db_uuid, DbError, DbResult};
use crate::models::{
    DocumentUnit, DocumentUnitKey, DocumentUnitVariants, DocumentVariant, RevisionToken,
    VariantContent, VariantSelector,
};

/// A variant to create at import time. `content` is `None` for the projected
/// variant, whose value already lives in the segment row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewVariant {
    pub variant_id: Uuid,
    pub selector: VariantSelector,
    pub display_order: u32,
    /// `None` marks the projected variant; `Some` stores its own text.
    pub content: Option<VariantContent>,
}

fn json_error(context: &'static str, error: serde_json::Error) -> DbError {
    DbError::Validation(format!("{context}: {error}"))
}

/// Create (or leave alone) the unit row for a segment, then replace its
/// variants with `variants`.
///
/// Import calls this; so does the shape-keyed adoption step for databases
/// whose plural forms were only ever metadata. It is idempotent for the same
/// input in the sense that it never duplicates a unit, but it *does* replace
/// the variant set, so a caller that wants to preserve edits must not call it
/// on an already-indexed unit.
pub fn create_unit_with_variants(
    conn: &Connection,
    unit: &DocumentUnit,
    variants: &[NewVariant],
) -> DbResult<()> {
    let identity_json = serde_json::to_string(&unit.format_identity)
        .map_err(|error| json_error("format identity is not serializable", error))?;
    conn.execute(
        "INSERT INTO document_units (unit_id, file_id, format_identity_kind, format_identity, source_epoch)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(unit_id) DO UPDATE SET
             file_id = excluded.file_id,
             format_identity_kind = excluded.format_identity_kind,
             format_identity = excluded.format_identity",
        params![
            unit.unit_id.to_string(),
            unit.file_id.to_string(),
            unit.format_identity.kind(),
            identity_json,
            unit.source_epoch.0,
        ],
    )?;
    conn.execute(
        "DELETE FROM document_variants WHERE unit_id = ?1",
        [unit.unit_id.to_string()],
    )?;
    for variant in variants {
        let selector_json = serde_json::to_string(&variant.selector)
            .map_err(|error| json_error("selector is not serializable", error))?;
        let inline_codes = match variant.content.as_ref().and_then(|c| c.inline_codes.as_ref()) {
            Some(codes) => Some(
                serde_json::to_string(codes)
                    .map_err(|error| json_error("inline codes are not serializable", error))?,
            ),
            None => None,
        };
        conn.execute(
            "INSERT INTO document_variants
             (variant_id, unit_id, selector_kind, selector, display_order,
              content_text, inline_codes, revision)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                variant.variant_id.to_string(),
                unit.unit_id.to_string(),
                variant.selector.kind(),
                selector_json,
                variant.display_order,
                variant.content.as_ref().map(|c| c.text.clone()),
                inline_codes,
                variant.content.as_ref().map(|_| 0i64),
            ],
        )?;
    }
    ensure_file_snapshot(conn, unit.file_id)?;
    Ok(())
}

/// The unit row for a segment, if that segment has been indexed.
pub fn find_unit(conn: &Connection, unit_id: Uuid) -> DbResult<Option<DocumentUnit>> {
    let row = conn
        .query_row(
            "SELECT file_id, format_identity, source_epoch FROM document_units WHERE unit_id = ?1",
            [unit_id.to_string()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            },
        )
        .optional()?;
    let Some((file_id, identity_json, source_epoch)) = row else {
        return Ok(None);
    };
    let format_identity: DocumentUnitKey = serde_json::from_str(&identity_json)
        .map_err(|error| json_error("stored format identity is invalid", error))?;
    Ok(Some(DocumentUnit {
        unit_id,
        file_id: Uuid::parse_str(&file_id)
            .map_err(|error| DbError::Validation(format!("stored unit file id is invalid: {error}")))?,
        format_identity,
        source_epoch: RevisionToken(source_epoch),
    }))
}

/// The segment-backed half of the projection: text, presence and revision.
fn projected_state(conn: &Connection, unit_id: Uuid) -> DbResult<Option<(String, bool, i64)>> {
    Ok(conn
        .query_row(
            "SELECT target, target_present, edit_revision FROM segments WHERE id = ?1",
            [unit_id.to_string()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)? != 0,
                    row.get::<_, i64>(2)?,
                ))
            },
        )
        .optional()?)
}

/// Whether the segment behind a unit refuses target changes.
pub fn segment_is_locked(conn: &Connection, unit_id: Uuid) -> DbResult<Option<bool>> {
    Ok(conn
        .query_row(
            "SELECT locked FROM segments WHERE id = ?1",
            [unit_id.to_string()],
            |row| Ok(row.get::<_, i64>(0)? != 0),
        )
        .optional()?)
}

/// Every variant of a unit, in display order, with the projected one resolved
/// through its segment row.
pub fn list_variants(conn: &Connection, unit_id: Uuid) -> DbResult<Vec<DocumentVariant>> {
    let projected = projected_state(conn, unit_id)?;
    let mut stmt = conn.prepare(
        "SELECT variant_id, selector, display_order, content_text, inline_codes, revision
         FROM document_variants WHERE unit_id = ?1
         ORDER BY display_order, variant_id",
    )?;
    let rows = stmt
        .query_map([unit_id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<i64>>(5)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    let mut variants = Vec::with_capacity(rows.len());
    for (variant_id, selector_json, display_order, content_text, inline_codes, revision) in rows {
        let selector: VariantSelector = serde_json::from_str(&selector_json)
            .map_err(|error| json_error("stored selector is invalid", error))?;
        let inline_codes = match inline_codes {
            Some(raw) => Some(
                serde_json::from_str(&raw)
                    .map_err(|error| json_error("stored inline codes are invalid", error))?,
            ),
            None => None,
        };
        let (text, revision, projects_segment_target) = match (content_text, revision) {
            (Some(text), Some(revision)) => (text, revision, false),
            _ => {
                let (target, _present, edit_revision) =
                    projected.clone().ok_or_else(|| {
                        DbError::Validation(
                            "a projected variant has no segment row to project onto".into(),
                        )
                    })?;
                (target, edit_revision, true)
            }
        };
        variants.push(DocumentVariant {
            variant_id: Uuid::parse_str(&variant_id).map_err(|error| {
                DbError::Validation(format!("stored variant id is invalid: {error}"))
            })?,
            unit_id,
            selector,
            display_order: display_order as u32,
            content: VariantContent {
                text,
                inline_codes,
            },
            revision: RevisionToken(revision),
            projects_segment_target,
        });
    }
    Ok(variants)
}

/// A unit with its variants and the file's aggregate snapshot revision.
pub fn read_unit_variants(
    conn: &Connection,
    unit_id: Uuid,
) -> DbResult<Option<DocumentUnitVariants>> {
    let Some(unit) = find_unit(conn, unit_id)? else {
        return Ok(None);
    };
    let variants = list_variants(conn, unit_id)?;
    let file_snapshot_revision = file_snapshot_revision(conn, unit.file_id)?;
    Ok(Some(DocumentUnitVariants {
        unit,
        file_snapshot_revision,
        variants,
    }))
}

/// One variant by its persistent id, wherever it lives.
pub fn find_variant(conn: &Connection, variant_id: Uuid) -> DbResult<Option<DocumentVariant>> {
    let owner: Option<String> = conn
        .query_row(
            "SELECT unit_id FROM document_variants WHERE variant_id = ?1",
            [variant_id.to_string()],
            |row| row.get(0),
        )
        .optional()?;
    let Some(owner) = owner else {
        return Ok(None);
    };
    let unit_id = parse_db_uuid(&owner)
        .map_err(|error| DbError::Validation(format!("stored variant unit id is invalid: {error}")))?;
    Ok(list_variants(conn, unit_id)?
        .into_iter()
        .find(|variant| variant.variant_id == variant_id))
}

/// Write a non-projected variant's content and set its revision. Returns
/// false when the CAS found no row at `expected_revision`.
pub fn update_variant_cas(
    conn: &Connection,
    variant_id: Uuid,
    expected_revision: RevisionToken,
    content: &VariantContent,
    next_revision: RevisionToken,
) -> DbResult<bool> {
    let inline_codes = match content.inline_codes.as_ref() {
        Some(codes) => Some(
            serde_json::to_string(codes)
                .map_err(|error| json_error("inline codes are not serializable", error))?,
        ),
        None => None,
    };
    let changed = conn.execute(
        "UPDATE document_variants
         SET content_text = ?1, inline_codes = ?2, revision = ?3
         WHERE variant_id = ?4 AND content_text IS NOT NULL AND revision = ?5",
        params![
            content.text,
            inline_codes,
            next_revision.0,
            variant_id.to_string(),
            expected_revision.0,
        ],
    )?;
    Ok(changed == 1)
}

/// Write the projected variant, which means writing the segment row: text,
/// presence and `edit_revision` together. Returns false on a CAS miss.
///
/// Presence follows the contract's rule for a variant: a variant that exists
/// has content, so writing it makes the target present. Clearing a form to
/// absent is a structural change (deleting the `msgstr[N]` line), not a
/// content edit, and this slice does not offer it.
pub fn update_projected_variant_cas(
    conn: &Connection,
    unit_id: Uuid,
    expected_revision: RevisionToken,
    content: &VariantContent,
    next_revision: RevisionToken,
) -> DbResult<bool> {
    let changed = conn.execute(
        "UPDATE segments
         SET target = ?1, target_present = 1, edit_revision = ?2,
             modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now')
         WHERE id = ?3 AND edit_revision = ?4",
        params![
            content.text,
            next_revision.0,
            unit_id.to_string(),
            expected_revision.0,
        ],
    )?;
    Ok(changed == 1)
}

/// Ensure the file has a snapshot row, and return its current revision.
pub fn ensure_file_snapshot(conn: &Connection, file_id: Uuid) -> DbResult<RevisionToken> {
    conn.execute(
        "INSERT OR IGNORE INTO document_file_snapshots (file_id, snapshot_revision)
         VALUES (?1, 0)",
        [file_id.to_string()],
    )?;
    file_snapshot_revision(conn, file_id)
}

/// The file's aggregate observation. Zero when the file has no snapshot row.
pub fn file_snapshot_revision(conn: &Connection, file_id: Uuid) -> DbResult<RevisionToken> {
    let revision: Option<i64> = conn
        .query_row(
            "SELECT snapshot_revision FROM document_file_snapshots WHERE file_id = ?1",
            [file_id.to_string()],
            |row| row.get(0),
        )
        .optional()?;
    Ok(RevisionToken(revision.unwrap_or(0)))
}

/// Move the file's aggregate observation after a committed mutation.
pub fn bump_file_snapshot(conn: &Connection, file_id: Uuid) -> DbResult<RevisionToken> {
    ensure_file_snapshot(conn, file_id)?;
    conn.execute(
        "UPDATE document_file_snapshots
         SET snapshot_revision = snapshot_revision + 1 WHERE file_id = ?1",
        [file_id.to_string()],
    )?;
    file_snapshot_revision(conn, file_id)
}

/// Advance a unit's source epoch. Reserved for import and reconciliation: a
/// variant edit must never call this, or a concurrent sibling edit would see
/// a false `stale_source_epoch`.
pub fn bump_source_epoch(conn: &Connection, unit_id: Uuid) -> DbResult<RevisionToken> {
    conn.execute(
        "UPDATE document_units SET source_epoch = source_epoch + 1 WHERE unit_id = ?1",
        [unit_id.to_string()],
    )?;
    Ok(find_unit(conn, unit_id)?
        .map(|unit| unit.source_epoch)
        .unwrap_or(RevisionToken(0)))
}

/// Every indexed unit of a file, in segment order.
pub fn list_file_unit_ids(conn: &Connection, file_id: Uuid) -> DbResult<Vec<Uuid>> {
    let mut stmt = conn.prepare(
        "SELECT u.unit_id FROM document_units u
         JOIN segments s ON s.id = u.unit_id
         WHERE u.file_id = ?1
         ORDER BY s.idx, u.unit_id",
    )?;
    let ids = stmt
        .query_map([file_id.to_string()], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    ids.iter()
        .map(|id| {
            Uuid::parse_str(id)
                .map_err(|error| DbError::Validation(format!("stored unit id is invalid: {error}")))
        })
        .collect()
}
