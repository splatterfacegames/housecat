//! Archive successor producers (packet L14-04): every mutation of the asset
//! catalog and every provenance decision goes through here.
//!
//! A producer opens one IMMEDIATE transaction, acquires the
//! [`AssetCatalogLease`] for the owner project inside it, checks the live
//! owner and its current committed generation, captures the complete before
//! row, performs the owner/version switch or deletion, captures the after
//! row, and appends the event with its witness and retention references. A
//! failure anywhere writes nothing; bytes staged for a failed transaction
//! are discarded unless a committed catalog row already names them.
//!
//! Contract: `docs/implementation/attack/archive-successor-contract-proposal.md`,
//! sections "Ordinary historical source/avatar retention has a concrete
//! proof codec", "Inclusion, references and storage records" and "Project
//! history classification and V1 bytes".

use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use uuid::Uuid;

use crate::db::archive_store::{
    require_admitted_profile, sha256_hex, ArchiveStoreError, ArchiveStoreResult,
    AssetCatalogLease, AssetKey, AssetKind, AssetOwnerEventRepository, AssetOwnerEventRow,
    AssetRole, AssetStore, AssetVersionRepository, AssetVersionRow, CapturedMembership,
    CapturedOwnerRow, DocumentContext, DocumentEpoch, DraftBinding, DraftContextKey,
    DraftContextRepository, DraftContextRow, EventAction, EvidenceOrigin, EvidenceReference,
    NewOwnerEvent, Phase, PreservedReference,
    NewProvenanceDecision, OperationProvenanceRepository, OwnerTable, PreservedDocumentRepository,
    PreservedDocumentRow, ProjectWitness, ProvenanceClassification, ProvenanceDecisionRow,
    EvidenceKind, RetainedManifestVerifier, SharedCardLink, DOCX_PRESERVED_V1,
};
use crate::db::Database;
use crate::models::operation_v2::TargetState;

#[cfg(test)]
#[path = "assets_tests.rs"]
mod tests;

fn validation(message: impl Into<String>) -> ArchiveStoreError {
    ArchiveStoreError::Validation(message.into())
}

/// A live owner row of one of the two ordinary owner tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnerRef {
    pub table: OwnerTable,
    pub id: Uuid,
}

/// What a producer did: the owner's own event, the events appended to
/// every linked project's chain (cards only), and the generation it minted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProducerReceipt {
    pub owner_event: AssetOwnerEventRow,
    pub linked_events: Vec<AssetOwnerEventRow>,
    pub version: Option<AssetVersionRow>,
}

/// Registration of one preserved original at one document epoch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreservedOriginalRequest {
    pub project_id: Uuid,
    pub file_id: Uuid,
    pub role: AssetRole,
    pub format_profile: String,
    pub document_epoch: DocumentEpoch,
    pub original_generation: Uuid,
    pub original_bytes: Vec<u8>,
    pub source_binding_manifest: String,
}

pub struct AssetProducers<'a> {
    db: &'a Database,
    store: &'a AssetStore,
}

/// Bytes staged during a transaction, discarded if it does not commit.
///
/// Public so a caller composing a producer into its own transaction
/// (`register_preserved_original_in_tx`) can discard what was staged when
/// that transaction does not commit; a committed catalog row keeps its path.
#[derive(Debug, Default)]
pub struct StagedPaths(Vec<String>);

impl StagedPaths {
    /// Remove every staged path no committed catalog row references.
    pub fn discard(self, store: &AssetStore, conn: &Connection) {
        for path in self.0 {
            let _ = store.discard_unreferenced(conn, &path);
        }
    }
}

impl<'a> AssetProducers<'a> {
    pub fn new(db: &'a Database, store: &'a AssetStore) -> Self {
        Self { db, store }
    }

    /// Run `body` in one IMMEDIATE transaction; clean staged bytes on failure.
    fn transact<T>(
        &self,
        body: impl FnOnce(&Connection, &mut StagedPaths) -> ArchiveStoreResult<T>,
    ) -> ArchiveStoreResult<T> {
        let mut conn = self.db.get().map_err(|e| validation(e.to_string()))?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut staged = StagedPaths(Vec::new());
        match body(&tx, &mut staged) {
            Ok(value) => {
                tx.commit()?;
                Ok(value)
            }
            Err(error) => {
                drop(tx);
                staged.discard(self.store, &conn);
                Err(error)
            }
        }
    }

    // -----------------------------------------------------------------
    // Ordinary assets
    // -----------------------------------------------------------------

    /// Open the owner's chain (contract: `adopt` records the actual initial
    /// owner and stable adopted bytes; it never invents a predecessor).
    pub fn adopt(&self, owner: OwnerRef, bytes: Option<&[u8]>) -> ArchiveStoreResult<ProducerReceipt> {
        self.transact(|tx, staged| {
            let ctx = OwnerContext::open(tx, self.store, owner)?;
            if ctx.has_chain {
                return Err(validation("the owner already has a chain; adopt may only open one"));
            }
            adopt_with(&ctx, tx, self.store, staged, bytes)
        })
    }

    /// Insert a new project file row and adopt the bytes it was read from
    /// as its first source generation, in one transaction: the row never
    /// exists without the chain a complete backup needs.
    pub fn add_file_with_source(
        &self,
        file: &crate::models::ProjectFile,
        bytes: &[u8],
    ) -> ArchiveStoreResult<ProducerReceipt> {
        self.transact(|tx, staged| {
            crate::db::ProjectRepository::insert_file(tx, file)?;
            let owner = OwnerRef { table: OwnerTable::ProjectFiles, id: file.id };
            let ctx = OwnerContext::open(tx, self.store, owner)?;
            adopt_with(&ctx, tx, self.store, staged, Some(bytes))
        })
    }

    /// Give an owner without a current generation its first one.
    pub fn attach(&self, owner: OwnerRef, bytes: &[u8]) -> ArchiveStoreResult<ProducerReceipt> {
        self.switch_generation(owner, EventAction::Attach, Some(bytes))
    }

    /// Replace the current generation with a new one; the old one is retained.
    pub fn replace(&self, owner: OwnerRef, bytes: &[u8]) -> ArchiveStoreResult<ProducerReceipt> {
        self.switch_generation(owner, EventAction::Replace, Some(bytes))
    }

    /// Retire the current generation without a successor (for example,
    /// clearing an avatar). The owner row stays.
    pub fn remove_asset(&self, owner: OwnerRef) -> ArchiveStoreResult<ProducerReceipt> {
        self.switch_generation(owner, EventAction::RemoveAsset, None)
    }

    fn switch_generation(
        &self,
        owner: OwnerRef,
        action: EventAction,
        bytes: Option<&[u8]>,
    ) -> ArchiveStoreResult<ProducerReceipt> {
        self.transact(|tx, staged| {
            let ctx = OwnerContext::open(tx, self.store, owner)?;
            ctx.require_chain()?;
            switch_with(&ctx, tx, self.store, staged, action, bytes)
        })
    }

    /// Record a non-asset owner edit performed by `edit` inside the lease.
    pub fn update(
        &self,
        owner: OwnerRef,
        edit: impl FnOnce(&Connection) -> ArchiveStoreResult<()>,
    ) -> ArchiveStoreResult<ProducerReceipt> {
        self.update_inner(owner, Duration::ZERO, edit)
    }

    #[cfg(test)]
    pub(crate) fn update_with_delay(
        &self,
        owner: OwnerRef,
        hold: Duration,
        edit: impl FnOnce(&Connection) -> ArchiveStoreResult<()>,
    ) -> ArchiveStoreResult<ProducerReceipt> {
        self.update_inner(owner, hold, edit)
    }

    fn update_inner(
        &self,
        owner: OwnerRef,
        hold: Duration,
        edit: impl FnOnce(&Connection) -> ArchiveStoreResult<()>,
    ) -> ArchiveStoreResult<ProducerReceipt> {
        self.transact(|tx, _| {
            if !hold.is_zero() {
                std::thread::sleep(hold);
            }
            update_owner_in_tx(tx, self.store, owner, edit)
        })
    }

    /// Delete the owner row (its live cascade included) after capturing
    /// everything the chain needs. Generations are retained; so is every
    /// draft source context bound to a deleted file, which the delete event
    /// names in `retained_draft_keys` before the cascade removes the
    /// segments (contract: deletion preserves every retained context and
    /// its source evidence). A file's current preserved epoch becomes
    /// historical, since a current epoch requires its live file.
    pub fn delete(&self, owner: OwnerRef) -> ArchiveStoreResult<ProducerReceipt> {
        self.transact(|tx, _| delete_owner_in_tx(tx, self.store, owner))
    }

    // -----------------------------------------------------------------
    // Shared cards
    // -----------------------------------------------------------------

    /// Move a shared card's canonical owner to a project that is linked to
    /// it (contract `transfer`). The event lives in the new owner's chain.
    pub fn transfer_card(&self, card_id: Uuid, to_project: Uuid) -> ArchiveStoreResult<ProducerReceipt> {
        self.transact(|tx, _| transfer_card_in_tx(tx, self.store, card_id, to_project))
    }

    /// Link a foreign-owned card to `project_id` and record `share false/true`.
    pub fn grant_share(&self, project_id: Uuid, card_id: Uuid) -> ArchiveStoreResult<AssetOwnerEventRow> {
        self.transact(|tx, _| grant_share_in_tx(tx, self.store, project_id, card_id))
    }

    /// Remove the link and record `share true/false`. Speaker links and
    /// rework rows are the card repository's business, not this producer's.
    pub fn revoke_share(&self, project_id: Uuid, card_id: Uuid) -> ArchiveStoreResult<AssetOwnerEventRow> {
        self.transact(|tx, _| revoke_share_in_tx(tx, self.store, project_id, card_id))
    }

    // -----------------------------------------------------------------
    // Preserved originals
    // -----------------------------------------------------------------

    pub fn register_preserved_original(
        &self,
        request: PreservedOriginalRequest,
        verifier: &dyn RetainedManifestVerifier,
    ) -> ArchiveStoreResult<PreservedDocumentRow> {
        self.transact(|tx, staged| {
            register_preserved_original_in_tx(tx, self.store, staged, request, verifier)
        })
    }

    // -----------------------------------------------------------------
    // Provenance
    // -----------------------------------------------------------------

    pub fn append_provenance_decision(
        &self,
        decision: NewProvenanceDecision,
    ) -> ArchiveStoreResult<ProvenanceDecisionRow> {
        self.transact(|tx, _| OperationProvenanceRepository::new(tx).append(decision))
    }
}

// ---------------------------------------------------------------------------
// Preserved originals: the in-transaction core (L00-02, item 3)
// ---------------------------------------------------------------------------

/// Register one preserved original inside the caller's IMMEDIATE
/// transaction, so the file row, its segments and bindings, and the epoch
/// commit together or not at all. The catalog lease is acquired here for
/// the owner project; bytes are staged content-addressed and their paths
/// recorded in `staged` for the caller to discard if it does not commit.
/// `AssetProducers::register_preserved_original` is this in its own
/// transaction.
/// What an adoption pass did, per draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftAdoptionReport {
    /// Drafts that now have a retained context.
    pub adopted: Vec<DraftContextKey>,
    /// Drafts that could not be adopted, each with the reason. These still
    /// refuse a project backup by name; adoption never invents a witness for
    /// a draft whose segment or file is gone.
    pub unadoptable: Vec<(DraftContextKey, String)>,
}

/// Give pre-cutover drafts the source context the archive requires.
///
/// Drafts written before draft contexts existed have no `draft_source_contexts`
/// row, and a project backup refuses each of them by name rather than dropping
/// a translator's unsaved text. This pass supplies the one thing that is
/// missing, from facts the draft row itself already carries.
///
/// The evidence is derived, never asserted: the digest witnesses the draft's
/// own durable key, base revision and target pair, so re-running the pass over
/// an unchanged row reproduces the same reference. Where the file still has a
/// preserved epoch or an adopted source generation, the producer binds to that
/// instead and the evidence is unused — adoption never downgrades a bindable
/// draft to `legacy_unbound`.
///
/// A draft whose segment is gone is reported, not adopted. There is nothing
/// left to witness, and inventing a binding would be the silent loss this
/// whole path exists to prevent.
pub fn adopt_legacy_draft_contexts(
    db: &Database,
    store: &AssetStore,
    project_id: Uuid,
) -> ArchiveStoreResult<DraftAdoptionReport> {
    let mut conn = db.get().map_err(|error| validation(error.to_string()))?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Held for the whole pass: adoption must not interleave with a producer
    // retiring the very generation a context is about to reference.
    let lease = AssetCatalogLease::acquire(&tx, store, project_id)?;
    let mut report = DraftAdoptionReport { adopted: Vec::new(), unadoptable: Vec::new() };
    let drafts: Vec<(String, Uuid, i64, i64, String, bool)> = {
        let mut statement = tx.prepare(
            "SELECT client_id, segment_id, generation, base_revision, latest_target, latest_target_present
             FROM edit_drafts WHERE project_id = ? ORDER BY client_id, segment_id",
        )?;
        let rows = statement.query_map([project_id.to_string()], |row| {
            let segment: String = row.get(1)?;
            Ok((
                row.get::<_, String>(0)?,
                segment,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)? != 0,
            ))
        })?;
        let mut collected = Vec::new();
        for row in rows {
            let (client_id, segment, generation, base_revision, target, present) = row?;
            let segment_id = Uuid::parse_str(&segment)
                .map_err(|_| validation("edit_drafts holds a non-canonical segment id"))?;
            collected.push((client_id, segment_id, generation, base_revision, target, present));
        }
        collected
    };

    let contexts = DraftContextRepository::new(&tx);
    for (client_id, segment_id, generation, base_revision, target, present) in drafts {
        let key = DraftContextKey { client_id: client_id.clone(), project_id, segment_id, generation };
        if contexts.find(&key)?.is_some() {
            continue;
        }
        // A draft context witnesses a live segment. The producer treats a
        // missing one as a hard error; for an adoption pass over rows nobody
        // is editing, it is a fact to report rather than a reason to abort
        // every other draft in the project.
        let segment_exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM segments WHERE id = ? AND project_id = ?)",
            rusqlite::params![segment_id.to_string(), project_id.to_string()],
            |row| row.get(0),
        )?;
        if !segment_exists {
            report.unadoptable.push((
                key,
                "the draft's segment no longer exists; there is nothing left to witness".to_string(),
            ));
            continue;
        }
        let latest_target = TargetState::try_new(target.clone(), present)
            .map_err(|error| validation(format!("draft holds an impossible target pair: {error}")))?;
        let witness = format!(
            "housecat.draft-adoption.v1
client={client_id}
project={project_id}
segment={segment_id}
generation={generation}
base_revision={base_revision}
present={present}
target={target}"
        );
        let request = DraftContextRequest {
            client_id,
            project_id,
            segment_id,
            generation,
            base_revision,
            latest_target,
            legacy_evidence: Some(LegacyAdoptionEvidence {
                origin: EvidenceOrigin::VerifiedLegacyEvidence,
                references: vec![EvidenceReference {
                    evidence_id: Uuid::new_v4(),
                    artifact_sha256: sha256_hex(witness.as_bytes()),
                    kind: EvidenceKind::RetainedScopeRecord,
                }],
            }),
        };
        match capture_draft_context_in_tx(&tx, &request)? {
            DraftContextOutcome::Captured(row) => report.adopted.push(row.key),
            DraftContextOutcome::Unbindable { file_id, reason } => {
                report.unadoptable.push((key, format!("file {file_id}: {reason}")));
            }
        }
    }
    drop(contexts);
    drop(lease);
    tx.commit()?;
    Ok(report)
}

/// The body of `adopt` once the owner is open and known to have no chain
/// and no current generation.
fn adopt_with(
    ctx: &OwnerContext<'_>,
    tx: &Connection,
    store: &AssetStore,
    staged: &mut StagedPaths,
    bytes: Option<&[u8]>,
) -> ArchiveStoreResult<ProducerReceipt> {
    let owner = ctx.owner;
    if ctx.current.is_some() {
        return Err(validation("the owner already has a current generation"));
    }
    let version = match bytes {
        Some(bytes) => Some(ctx.commit_generation(tx, store, staged, bytes)?),
        None => None,
    };
    let events = AssetOwnerEventRepository::new(tx);
    let after = events.capture_owner_row(owner.table, owner.id)?;
    let owner_event = events.append(
        &ctx.lease,
        NewOwnerEvent {
            project_id: ctx.project_id,
            owner_table: owner.table,
            owner_row_id: owner.id,
            action: EventAction::Adopt,
            before: None,
            after: Some(after.clone()),
            before_asset: None,
            after_asset: version.as_ref().map(AssetVersionRow::key),
            witness: ProjectWitness::Direct { project_id: ctx.project_id },
            membership_before: None,
            retained_draft_keys: vec![],
            evidence_origin: EvidenceOrigin::Service,
            evidence: vec![],
        },
    )?;
    let linked_events = ctx.fan_out(tx, store, EventAction::Adopt, Some(after), version.as_ref().map(AssetVersionRow::key))?;
    Ok(ProducerReceipt { owner_event, linked_events, version })
}

/// The body of `attach`, `replace` and `remove_asset` once the owner is
/// open and known to have a chain.
fn switch_with(
    ctx: &OwnerContext<'_>,
    tx: &Connection,
    store: &AssetStore,
    staged: &mut StagedPaths,
    action: EventAction,
    bytes: Option<&[u8]>,
) -> ArchiveStoreResult<ProducerReceipt> {
    let owner = ctx.owner;
    match (action, &ctx.current) {
        (EventAction::Attach, Some(_)) => {
            return Err(validation("attach requires an owner without a current generation"))
        }
        (EventAction::Replace | EventAction::RemoveAsset, None) => {
            return Err(validation(format!(
                "{} requires a current generation",
                action.as_str()
            )))
        }
        _ => {}
    }
    let versions = AssetVersionRepository::new(tx);
    if let Some(current) = &ctx.current {
        versions.retire(&ctx.lease, &current.key())?;
    }
    let version = match bytes {
        Some(bytes) => Some(ctx.commit_generation(tx, store, staged, bytes)?),
        None => None,
    };
    let events = AssetOwnerEventRepository::new(tx);
    let after = events.capture_owner_row(owner.table, owner.id)?;
    let after_asset = version.as_ref().map(AssetVersionRow::key);
    let owner_event = events.append(
        &ctx.lease,
        NewOwnerEvent {
            project_id: ctx.project_id,
            owner_table: owner.table,
            owner_row_id: owner.id,
            action,
            before: Some(ctx.before.clone()),
            after: Some(after.clone()),
            before_asset: ctx.before_asset(),
            after_asset: after_asset.clone(),
            witness: ProjectWitness::Direct { project_id: ctx.project_id },
            membership_before: None,
            retained_draft_keys: vec![],
            evidence_origin: EvidenceOrigin::Service,
            evidence: vec![],
        },
    )?;
    let linked_events = ctx.fan_out(tx, store, action, Some(after), after_asset)?;
    Ok(ProducerReceipt { owner_event, linked_events, version })
}

/// What [`record_file_source_in_tx`] found and did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceRecorded {
    /// The file had no chain: these bytes are its adopted first generation.
    Adopted,
    /// The current generation already holds exactly these bytes.
    Unchanged,
    /// The bytes differ from the current generation, which is retained as
    /// historical; these are the new current one.
    Replaced,
    /// The file had a chain and no current generation.
    Attached,
}

/// Record the bytes a project file is being read from as its source
/// generation, inside the caller's transaction.
///
/// This is how every path that creates or re-reads a project file keeps the
/// catalog true: a complete backup needs each live file to have a current
/// source generation anchored by its chain. A new or never-recorded file is
/// adopted with these bytes (`adopt` records the bytes as they are now and
/// invents no predecessor); a file whose source changed gets a new
/// generation through `replace`, never a second adopt; unchanged bytes add
/// no generation and stage nothing. (The chain may still gain an `update`
/// event here: a reimport changes the file row's statistics and
/// modification time, and opening the owner reconciles the chain to the
/// live row.) Bytes staged here are the caller's to discard if its transaction
/// does not commit.
pub fn record_file_source_in_tx(
    tx: &Connection,
    store: &AssetStore,
    staged: &mut StagedPaths,
    file_id: Uuid,
    bytes: &[u8],
) -> ArchiveStoreResult<SourceRecorded> {
    if tx.is_autocommit() {
        return Err(validation("a file source is recorded inside the caller's transaction"));
    }
    let owner = OwnerRef { table: OwnerTable::ProjectFiles, id: file_id };
    let ctx = OwnerContext::open(tx, store, owner)?;
    if !ctx.has_chain {
        adopt_with(&ctx, tx, store, staged, Some(bytes))?;
        return Ok(SourceRecorded::Adopted);
    }
    match &ctx.current {
        Some(current) if current.sha256 == sha256_hex(bytes) && current.bytes == bytes.len() as i64 => {
            Ok(SourceRecorded::Unchanged)
        }
        Some(_) => {
            switch_with(&ctx, tx, store, staged, EventAction::Replace, Some(bytes))?;
            Ok(SourceRecorded::Replaced)
        }
        None => {
            switch_with(&ctx, tx, store, staged, EventAction::Attach, Some(bytes))?;
            Ok(SourceRecorded::Attached)
        }
    }
}

/// A project file whose source could not be adopted by
/// [`adopt_unrecorded_file_sources`], and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnrecordedSource {
    pub file_id: Uuid,
    pub filename: String,
    /// The stored format (`docx`, `txt`, ...), which decides what the user
    /// can do about it: a preserved DOCX cannot be imported over itself.
    pub format: String,
    /// Where the project says the file is.
    pub path: std::path::PathBuf,
    pub reason: String,
}

/// What [`adopt_unrecorded_file_sources`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceBackfill {
    pub adopted: Vec<Uuid>,
    pub unrecorded: Vec<UnrecordedSource>,
}

/// Adopt the source of every file of `project_id` that has no chain yet,
/// from the project's own copy of the file on disk.
///
/// Files imported before imports recorded their source have no chain, and
/// nothing recorded what their bytes were. The project's copy (project path
/// plus `relative_path`) is the file reimport and export already read as the
/// source, so it is adopted as it stands now: the adopt event says "these
/// bytes, at this moment" and claims nothing about the day of the import.
/// Idempotent: a file with a chain is never touched, so a second call, or a
/// call racing an import, adopts nothing twice. Each file is its own
/// transaction; one that cannot be read is reported, not fatal, and the
/// caller decides what a file without a source means.
pub fn adopt_unrecorded_file_sources(
    db: &Database,
    store: &AssetStore,
    project_id: Uuid,
) -> ArchiveStoreResult<SourceBackfill> {
    let candidates: Vec<(String, String, String, String)>;
    let root: Option<String>;
    {
        let conn = db.get().map_err(|error| validation(error.to_string()))?;
        root = conn
            .query_row("SELECT path FROM projects WHERE id = ?", [project_id.to_string()], |row| row.get(0))
            .optional()?;
        let mut statement = conn.prepare(
            "SELECT f.id, f.filename, f.relative_path, f.format FROM project_files f
             WHERE f.project_id = ?1
               AND NOT EXISTS (SELECT 1 FROM asset_owner_events e
                               WHERE e.owner_table = 'project_files' AND e.owner_row_id = f.id)
               AND NOT EXISTS (SELECT 1 FROM asset_versions v
                               WHERE v.owner_table = 'project_files' AND v.owner_row_id = f.id)
             ORDER BY f.id",
        )?;
        candidates = statement
            .query_map([project_id.to_string()], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?
            .collect::<Result<_, _>>()?;
    }
    let mut report = SourceBackfill::default();
    let Some(root) = root else {
        return Ok(report);
    };
    let producers = AssetProducers::new(db, store);
    for (id, filename, relative_path, format) in candidates {
        let path = std::path::Path::new(&root).join(&relative_path);
        let unrecorded = |file_id: Uuid, reason: String| UnrecordedSource {
            file_id,
            filename: filename.clone(),
            format: format.clone(),
            path: path.clone(),
            reason,
        };
        let Ok(file_id) = Uuid::parse_str(&id) else {
            report.unrecorded.push(unrecorded(Uuid::nil(), format!("its id {id:?} is not a UUID")));
            continue;
        };
        // The filesystem is read before the transaction opens.
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                report.unrecorded.push(unrecorded(file_id, format!("the file cannot be read: {error}")));
                continue;
            }
        };
        let adopted = producers.transact(|tx, staged| {
            let owner = OwnerRef { table: OwnerTable::ProjectFiles, id: file_id };
            let ctx = OwnerContext::open(tx, store, owner)?;
            if ctx.has_chain || ctx.current.is_some() {
                return Ok(false);
            }
            adopt_with(&ctx, tx, store, staged, Some(&bytes))?;
            Ok(true)
        });
        match adopted {
            Ok(true) => report.adopted.push(file_id),
            Ok(false) => {}
            Err(error @ ArchiveStoreError::LeaseHeld { .. }) => return Err(error),
            Err(error) => report.unrecorded.push(unrecorded(file_id, error.to_string())),
        }
    }
    Ok(report)
}

/// Delete an owner row inside the caller's transaction.
///
/// The in-transaction core of [`AssetProducers::delete`], for repositories
/// that already own a transaction. Generations and draft contexts are
/// retained exactly as the producer retains them.
pub fn delete_owner_in_tx(
    tx: &Connection,
    store: &AssetStore,
    owner: OwnerRef,
) -> ArchiveStoreResult<ProducerReceipt> {
    if tx.is_autocommit() {
        return Err(validation("an owner is deleted inside the caller's transaction"));
    }
        let ctx = OwnerContext::open(tx, store, owner)?;
        ctx.require_chain()?;
        let versions = AssetVersionRepository::new(tx);
        if let Some(current) = &ctx.current {
            versions.retire(&ctx.lease, &current.key())?;
        }
        let retained_draft_keys = match owner.table {
            OwnerTable::ProjectFiles => {
                PreservedDocumentRepository::new(tx)
                    .retire_current(&ctx.lease, owner.id, ctx.project_id)?;
                DraftContextRepository::new(tx)
                    .list_for_file(ctx.project_id, owner.id)?
                    .into_iter()
                    .map(|context| context.key)
                    .collect()
            }
            OwnerTable::CharacterCards => vec![],
        };
        tx.execute(
            &format!("DELETE FROM {} WHERE id = ?", owner.table.as_str()),
            [owner.id.to_string()],
        )?;
        let events = AssetOwnerEventRepository::new(tx);
        let owner_event = events.append(
            &ctx.lease,
            NewOwnerEvent {
                project_id: ctx.project_id,
                owner_table: owner.table,
                owner_row_id: owner.id,
                action: EventAction::Delete,
                before: Some(ctx.before.clone()),
                after: None,
                before_asset: ctx.before_asset(),
                after_asset: None,
                witness: ProjectWitness::Direct { project_id: ctx.project_id },
                membership_before: None,
                retained_draft_keys,
                evidence_origin: EvidenceOrigin::Service,
                evidence: vec![],
            },
        )?;
        let linked_events = ctx.fan_out(tx, store, EventAction::Delete, None, None)?;
        Ok(ProducerReceipt { owner_event, linked_events, version: None })

}

/// Open an owner's chain inside the caller's transaction, if it has none.
///
/// Rows that predate the asset catalog have no chain, and every producer
/// requires one. Adopting at the moment such a row is first edited records
/// its pre-edit state as the chain's opening fact, which is the same rule
/// [`transfer_card_in_tx`] applies to a link that predates the catalog.
/// Returns whether a chain was opened.
pub fn adopt_owner_if_new_in_tx(
    tx: &Connection,
    store: &AssetStore,
    owner: OwnerRef,
) -> ArchiveStoreResult<bool> {
    if tx.is_autocommit() {
        return Err(validation("an owner is adopted inside the caller's transaction"));
    }
    let ctx = OwnerContext::open(tx, store, owner)?;
    if ctx.has_chain {
        return Ok(false);
    }
    let events = AssetOwnerEventRepository::new(tx);
    let after = events.capture_owner_row(owner.table, owner.id)?;
    let asset = ctx.before_asset();
    events.append(
        &ctx.lease,
        NewOwnerEvent {
            project_id: ctx.project_id,
            owner_table: owner.table,
            owner_row_id: owner.id,
            action: EventAction::Adopt,
            before: None,
            after: Some(after.clone()),
            before_asset: None,
            after_asset: asset.clone(),
            witness: ProjectWitness::Direct { project_id: ctx.project_id },
            membership_before: None,
            retained_draft_keys: vec![],
            evidence_origin: EvidenceOrigin::Service,
            evidence: vec![],
        },
    )?;
    ctx.fan_out(tx, store, EventAction::Adopt, Some(after), asset)?;
    Ok(true)
}

/// Record an owner-row edit inside the caller's transaction.
///
/// The in-transaction core of [`AssetProducers::update`], for repositories
/// that already own a transaction and must not open a second one. An owner
/// edited outside the producers leaves a gap in its chain that every later
/// producer has to reconcile, so the ordinary edit paths record themselves.
pub fn update_owner_in_tx(
    tx: &Connection,
    store: &AssetStore,
    owner: OwnerRef,
    edit: impl FnOnce(&Connection) -> ArchiveStoreResult<()>,
) -> ArchiveStoreResult<ProducerReceipt> {
    if tx.is_autocommit() {
        return Err(validation("an owner edit is recorded inside the caller's transaction"));
    }
    let ctx = OwnerContext::open(tx, store, owner)?;
    ctx.require_chain()?;
    edit(tx)?;
    let events = AssetOwnerEventRepository::new(tx);
    let after = events.capture_owner_row(owner.table, owner.id)?;
    let asset = ctx.before_asset();
    let owner_event = events.append(
        &ctx.lease,
        NewOwnerEvent {
            project_id: ctx.project_id,
            owner_table: owner.table,
            owner_row_id: owner.id,
            action: EventAction::Update,
            before: Some(ctx.before.clone()),
            after: Some(after.clone()),
            before_asset: asset.clone(),
            after_asset: asset.clone(),
            witness: ProjectWitness::Direct { project_id: ctx.project_id },
            membership_before: None,
            retained_draft_keys: vec![],
            evidence_origin: EvidenceOrigin::Service,
            evidence: vec![],
        },
    )?;
    let linked_events = ctx.fan_out(tx, store, EventAction::Update, Some(after), asset)?;
    Ok(ProducerReceipt { owner_event, linked_events, version: None })
}

/// Retire a file's current preserved epoch inside the caller's transaction.
///
/// Registering a replacement epoch requires the previous one to be historical
/// first — a file may hold only one current. Conversion and reimport go
/// through here so the transition is recorded once, in one place, under the
/// catalog lease, instead of each caller flipping `role` for itself.
pub fn retire_current_epoch_in_tx(
    tx: &Connection,
    store: &AssetStore,
    file_id: Uuid,
    project_id: Uuid,
) -> ArchiveStoreResult<Option<PreservedDocumentRow>> {
    if tx.is_autocommit() {
        return Err(validation(
            "a preserved epoch is retired inside the producer's transaction",
        ));
    }
    let lease = AssetCatalogLease::acquire(tx, store, project_id)?;
    PreservedDocumentRepository::new(tx).retire_current(&lease, file_id, project_id)
}

pub fn register_preserved_original_in_tx(
    tx: &Connection,
    store: &AssetStore,
    staged: &mut StagedPaths,
    request: PreservedOriginalRequest,
    verifier: &dyn RetainedManifestVerifier,
) -> ArchiveStoreResult<PreservedDocumentRow> {
    if tx.is_autocommit() {
        return Err(validation(
            "a preserved original is registered inside the producer's transaction",
        ));
    }
    require_admitted_profile(&request.format_profile)?;
    if verifier.format_profile() != request.format_profile {
        return Err(validation(format!(
            "verifier for {} cannot verify {}",
            verifier.format_profile(),
            request.format_profile
        )));
    }
    if request.format_profile == DOCX_PRESERVED_V1 {
        // DOCX v1 profile rule: UUID epoch, and generation == epoch.
        match &request.document_epoch {
            DocumentEpoch::Uuid(epoch) if *epoch == request.original_generation => {}
            DocumentEpoch::Uuid(_) => {
                return Err(validation("docx_preserved_v1 requires original_generation == document_epoch"))
            }
            DocumentEpoch::Revision(_) => {
                return Err(validation("docx_preserved_v1 uses a UUID epoch; a revision is never coerced"))
            }
        }
    }
    if request.source_binding_manifest.trim().is_empty() {
        return Err(validation("a preserved epoch requires its complete source binding manifest"));
    }
    let verified = verifier.verify_retained_manifest(
        &request.original_bytes,
        &request.document_epoch,
        &request.source_binding_manifest,
    )?;
    let original_sha256 = sha256_hex(&request.original_bytes);
    if verified.package_sha256 != original_sha256 {
        return Err(ArchiveStoreError::Integrity(
            "verified package digest disagrees with the original bytes".into(),
        ));
    }
    let profile_dir = match request.format_profile.as_str() {
        DOCX_PRESERVED_V1 => "docx",
        _ => unreachable!("admitted profiles are enumerated above"),
    };
    let artifact_relative_path = format!(
        ".housecat/preserved/{profile_dir}/{}/{}.{profile_dir}",
        request.file_id,
        request.document_epoch.storage_value()
    );

    let lease = AssetCatalogLease::acquire(tx, store, request.project_id)?;
    let documents = PreservedDocumentRepository::new(tx);
    if documents.find_epoch(request.file_id, &request.document_epoch)?.is_some() {
        return Err(validation("this document epoch is already retained for the file"));
    }
    match request.role {
        AssetRole::Current => {
            let live: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM project_files WHERE id = ? AND project_id = ?)",
                rusqlite::params![request.file_id.to_string(), request.project_id.to_string()],
                |row| row.get(0),
            )?;
            if !live {
                return Err(validation("a current epoch requires its live project file"));
            }
            if documents.current_for_file(request.file_id)?.is_some() {
                return Err(validation("the file already has a current epoch"));
            }
        }
        AssetRole::Historical => {
            if !documents.project_owns_file(request.project_id, request.file_id)? {
                return Err(validation(
                    "a historical epoch requires positive retained project ownership of the file",
                ));
            }
        }
    }
    let stage = store.stage(
        request.project_id,
        AssetKind::PreservedDocumentOriginal,
        &request.original_bytes,
    )?;
    staged.0.push(stage.relative_path.clone());
    let record = PreservedDocumentRow {
        record_id: Uuid::new_v4(),
        file_id: request.file_id,
        project_id: request.project_id,
        role: request.role,
        format_profile: request.format_profile.clone(),
        document_epoch: request.document_epoch.clone(),
        original_generation: request.original_generation,
        artifact_relative_path,
        original_bytes: request.original_bytes.len() as i64,
        original_sha256,
        unit_manifest_sha256: verified.unit_manifest_sha256.clone(),
        source_binding_manifest: request.source_binding_manifest.clone(),
    };
    documents.insert(&lease, &record)?;
    AssetVersionRepository::new(tx).insert(
        &lease,
        &AssetVersionRow {
            owner_project_id: request.project_id,
            owner_table: "preserved_documents".into(),
            owner_row_id: record.record_id,
            kind: AssetKind::PreservedDocumentOriginal,
            generation: request.original_generation,
            role: request.role,
            storage_relative_path: stage.relative_path,
            bytes: stage.bytes as i64,
            sha256: stage.sha256,
        },
    )?;
    Ok(record)
}

// ---------------------------------------------------------------------------
// Owner context shared by the ordinary-asset producers
// ---------------------------------------------------------------------------

/// Everything a producer needs, captured before it mutates anything: the
/// owner's live row, its current generation, the lease, and every linked
/// project's membership. Chains that exist are brought up to the live row
/// here, so the event each producer appends starts from an agreed state.
struct OwnerContext<'a> {
    owner: OwnerRef,
    project_id: Uuid,
    lease: AssetCatalogLease<'a>,
    current: Option<AssetVersionRow>,
    /// The live row before the producer's change.
    before: CapturedOwnerRow,
    has_chain: bool,
    /// Linked projects (cards only) with their captured membership and
    /// whether they already hold a chain for this card.
    linked: Vec<LinkedProject>,
}

#[derive(Clone, Copy)]
struct LinkedProject {
    project_id: Uuid,
    membership: CapturedMembership,
    has_chain: bool,
}

impl<'a> OwnerContext<'a> {
    fn open(tx: &'a Connection, store: &AssetStore, owner: OwnerRef) -> ArchiveStoreResult<Self> {
        let events = AssetOwnerEventRepository::new(tx);
        let captured = events.capture_owner_row(owner.table, owner.id)?;
        let Some(row) = captured.row() else {
            return Err(validation(format!(
                "{} {} does not exist",
                owner.table.as_str(),
                owner.id
            )));
        };
        let project_id = row.project_id()?;
        let lease = AssetCatalogLease::acquire(tx, store, project_id)?;
        let current = AssetVersionRepository::new(tx).current(owner.table.as_str(), owner.id, owner.table.asset_kind())?;
        let has_chain = events.latest(project_id, owner.table, owner.id)?.is_some();
        let before = if has_chain {
            reconcile_chain(tx, store, project_id, owner, ProjectWitness::Direct { project_id }, None, Some(&lease))?
        } else {
            captured
        };
        let mut linked = Vec::new();
        if owner.table == OwnerTable::CharacterCards {
            for project in events.linked_projects(owner.id)? {
                if project == project_id {
                    continue;
                }
                let membership = events.capture_membership(project, owner.id)?;
                let has_chain = events.latest(project, owner.table, owner.id)?.is_some();
                if has_chain {
                    reconcile_chain(tx, store, project, owner, shared_witness(project, owner.id, true, true), Some(membership), Some(&lease))?;
                }
                linked.push(LinkedProject { project_id: project, membership, has_chain });
            }
        }
        Ok(Self { owner, project_id, lease, current, before, has_chain, linked })
    }

    fn require_chain(&self) -> ArchiveStoreResult<()> {
        if self.has_chain {
            Ok(())
        } else {
            Err(validation("the owner has no chain yet; adopt it first"))
        }
    }

    fn before_asset(&self) -> Option<AssetKey> {
        self.current.as_ref().map(AssetVersionRow::key)
    }

    fn commit_generation(
        &self,
        tx: &Connection,
        store: &AssetStore,
        staged: &mut StagedPaths,
        bytes: &[u8],
    ) -> ArchiveStoreResult<AssetVersionRow> {
        let stage = store.stage(self.project_id, self.owner.table.asset_kind(), bytes)?;
        staged.0.push(stage.relative_path.clone());
        let version = AssetVersionRow {
            owner_project_id: self.project_id,
            owner_table: self.owner.table.as_str().into(),
            owner_row_id: self.owner.id,
            kind: self.owner.table.asset_kind(),
            generation: Uuid::new_v4(),
            role: AssetRole::Current,
            storage_relative_path: stage.relative_path,
            bytes: stage.bytes as i64,
            sha256: stage.sha256,
        };
        AssetVersionRepository::new(tx).insert(&self.lease, &version)?;
        Ok(version)
    }

    /// Append the owner's transition to every linked project's chain with a
    /// shared-card witness. A linked project without a chain opens it with
    /// `adopt true/true` (contract: pre-existing links); after a delete the
    /// link is gone, which the witness records as `true/false`.
    fn fan_out(
        &self,
        tx: &Connection,
        store: &AssetStore,
        action: EventAction,
        after: Option<CapturedOwnerRow>,
        after_asset: Option<AssetKey>,
    ) -> ArchiveStoreResult<Vec<AssetOwnerEventRow>> {
        let events = AssetOwnerEventRepository::new(tx);
        let mut appended = Vec::new();
        for link in &self.linked {
            let after_present = after.is_some();
            let witness = shared_witness(link.project_id, self.owner.id, true, after_present);
            let (action, before, before_asset) = match (link.has_chain, action) {
                // Nothing of the linked project's own to end.
                (false, EventAction::Delete) => continue,
                (false, _) => (EventAction::Adopt, None, None),
                // The linked chain predates the owner's adoption (a share
                // grant came first); the owner's adoption is visible to it
                // only as the bytes it committed.
                (true, EventAction::Adopt) => {
                    if after_asset.is_none() {
                        continue;
                    }
                    (EventAction::Attach, Some(self.before.clone()), None)
                }
                (true, action) => (action, Some(self.before.clone()), self.before_asset()),
            };
            let lease = AssetCatalogLease::acquire(tx, store, link.project_id)?;
            appended.push(events.append(
                &lease,
                NewOwnerEvent {
                    project_id: link.project_id,
                    owner_table: self.owner.table,
                    owner_row_id: self.owner.id,
                    action,
                    before,
                    after: after.clone(),
                    before_asset,
                    after_asset: after_asset.clone(),
                    witness,
                    membership_before: Some(link.membership),
                    retained_draft_keys: vec![],
                    evidence_origin: EvidenceOrigin::Service,
                    evidence: vec![],
                },
            )?);
        }
        Ok(appended)
    }
}

fn shared_witness(project_id: Uuid, card_id: Uuid, before_present: bool, after_present: bool) -> ProjectWitness {
    ProjectWitness::SharedCard {
        project_id,
        link: SharedCardLink { project_id, character_card_id: card_id },
        before_present,
        after_present,
    }
}

/// Bring one project/owner chain up to the live row. Returns the live
/// capture. When the chain's latest after-row differs from the live row (an
/// edit made outside the producers), an `update` event records exactly that
/// transition first; the chain never silently skips a state.
fn reconcile_chain(
    tx: &Connection,
    store: &AssetStore,
    project_id: Uuid,
    owner: OwnerRef,
    witness: ProjectWitness,
    membership: Option<CapturedMembership>,
    held: Option<&AssetCatalogLease<'_>>,
) -> ArchiveStoreResult<CapturedOwnerRow> {
    let events = AssetOwnerEventRepository::new(tx);
    let live = events.capture_owner_row(owner.table, owner.id)?;
    let Some(latest) = events.latest(project_id, owner.table, owner.id)? else {
        return Ok(live);
    };
    if latest.after_row.as_ref() == live.row() {
        return Ok(live);
    }
    if latest.action == EventAction::Delete {
        return Err(validation("the owner chain ended with a delete event"));
    }
    // The lease is an exclusive file lock, so it is taken once. A caller
    // that already holds this project's lease passes it in; taking it again
    // here was refused as `LeaseHeld` by the caller's own hold, which made
    // every producer fail on an owner whose row had been edited outside the
    // producers. A lease held for another project is not this chain's.
    let own;
    let lease = match held {
        Some(lease) if lease.owner_project_id() == project_id => lease,
        _ => {
            own = AssetCatalogLease::acquire(tx, store, project_id)?;
            &own
        }
    };
    events.append(
        lease,
        NewOwnerEvent {
            project_id,
            owner_table: owner.table,
            owner_row_id: owner.id,
            action: EventAction::Update,
            before: Some(events.chain_state_of(&latest)?),
            after: Some(live.clone()),
            before_asset: latest.after_asset.clone(),
            after_asset: latest.after_asset.clone(),
            witness,
            membership_before: membership,
            retained_draft_keys: vec![],
            evidence_origin: EvidenceOrigin::Service,
            evidence: vec![],
        },
    )?;
    Ok(live)
}

// ---------------------------------------------------------------------------
// In-transaction cores shared with the repositories that own the live rows
// ---------------------------------------------------------------------------

/// `transfer` inside the caller's transaction (used by
/// `ProjectRepository::delete_project` before `DELETE FROM projects`).
pub(crate) fn transfer_card_in_tx(
    tx: &Connection,
    store: &AssetStore,
    card_id: Uuid,
    to_project: Uuid,
) -> ArchiveStoreResult<ProducerReceipt> {
    let owner = OwnerRef { table: OwnerTable::CharacterCards, id: card_id };
    let events = AssetOwnerEventRepository::new(tx);
    let captured = events.capture_owner_row(owner.table, owner.id)?;
    let Some(row) = captured.row() else {
        return Err(validation(format!("character card {card_id} does not exist")));
    };
    let from_project = row.project_id()?;
    if from_project == to_project {
        return Err(validation("the card already belongs to that project"));
    }
    let membership = events.capture_membership(to_project, card_id)?;
    if !membership.present() {
        return Err(validation("a card can only be transferred to a project linked to it"));
    }
    let lease = AssetCatalogLease::acquire(tx, store, to_project)?;
    let current = AssetVersionRepository::new(tx).current(owner.table.as_str(), card_id, AssetKind::CharacterCardAvatar)?;
    let asset = current.as_ref().map(AssetVersionRow::key);
    let shared_witness = ProjectWitness::SharedCard {
        project_id: to_project,
        link: SharedCardLink { project_id: to_project, character_card_id: card_id },
        before_present: true,
        after_present: true,
    };
    // The new owner was a linked project: its chain exists, or the link
    // predates the catalog and opens the chain now with `adopt true/true`.
    let before = if events.latest(to_project, owner.table, card_id)?.is_none() {
        events.append(
            &lease,
            NewOwnerEvent {
                project_id: to_project,
                owner_table: owner.table,
                owner_row_id: card_id,
                action: EventAction::Adopt,
                before: None,
                after: Some(captured.clone()),
                before_asset: None,
                after_asset: asset.clone(),
                witness: shared_witness,
                membership_before: Some(membership),
                retained_draft_keys: vec![],
                evidence_origin: EvidenceOrigin::Service,
                evidence: vec![],
            },
        )?;
        captured
    } else {
        reconcile_chain(tx, store, to_project, owner, shared_witness, Some(membership), Some(&lease))?
    };
    tx.execute(
        "UPDATE character_cards SET project_id = ? WHERE id = ?",
        rusqlite::params![to_project.to_string(), card_id.to_string()],
    )?;
    let after = events.capture_owner_row(owner.table, card_id)?;
    let owner_event = events.append(
        &lease,
        NewOwnerEvent {
            project_id: to_project,
            owner_table: owner.table,
            owner_row_id: card_id,
            action: EventAction::Transfer,
            before: Some(before),
            after: Some(after),
            before_asset: asset.clone(),
            after_asset: asset,
            witness: ProjectWitness::Direct { project_id: to_project },
            membership_before: None,
            retained_draft_keys: vec![],
            evidence_origin: EvidenceOrigin::Service,
            evidence: vec![],
        },
    )?;
    Ok(ProducerReceipt { owner_event, linked_events: vec![], version: None })
}

/// `share false/true` inside the caller's transaction: inserts the link row
/// and appends the grant to `project_id`'s chain for the card.
pub(crate) fn grant_share_in_tx(
    tx: &Connection,
    store: &AssetStore,
    project_id: Uuid,
    card_id: Uuid,
) -> ArchiveStoreResult<AssetOwnerEventRow> {
    let owner = OwnerRef { table: OwnerTable::CharacterCards, id: card_id };
    let events = AssetOwnerEventRepository::new(tx);
    let captured = events.capture_owner_row(owner.table, card_id)?;
    let Some(row) = captured.row() else {
        return Err(validation(format!("character card {card_id} does not exist")));
    };
    if row.project_id()? == project_id {
        return Err(validation("the owning project does not share its own card with itself"));
    }
    let project_exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?)",
        [project_id.to_string()],
        |r| r.get(0),
    )?;
    if !project_exists {
        return Err(validation(format!("project {project_id} does not exist")));
    }
    let membership = events.capture_membership(project_id, card_id)?;
    if membership.present() {
        return Err(validation("that character card is already linked to the project"));
    }
    let lease = AssetCatalogLease::acquire(tx, store, project_id)?;
    tx.execute(
        "INSERT INTO project_character_cards (project_id, character_card_id) VALUES (?, ?)",
        rusqlite::params![project_id.to_string(), card_id.to_string()],
    )?;
    let asset = AssetVersionRepository::new(tx)
        .current(owner.table.as_str(), card_id, AssetKind::CharacterCardAvatar)?
        .map(|v| v.key());
    let after = events.capture_owner_row(owner.table, card_id)?;
    events.append(
        &lease,
        NewOwnerEvent {
            project_id,
            owner_table: owner.table,
            owner_row_id: card_id,
            action: EventAction::Share,
            before: Some(after.clone()),
            after: Some(after),
            before_asset: asset.clone(),
            after_asset: asset,
            witness: ProjectWitness::SharedCard {
                project_id,
                link: SharedCardLink { project_id, character_card_id: card_id },
                before_present: false,
                after_present: true,
            },
            membership_before: Some(membership),
            retained_draft_keys: vec![],
            evidence_origin: EvidenceOrigin::Service,
            evidence: vec![],
        },
    )
}

/// `share true/false` inside the caller's transaction: removes the link row
/// and appends the revocation. A link that predates the catalog first
/// opens the chain with `adopt true/true`.
pub(crate) fn revoke_share_in_tx(
    tx: &Connection,
    store: &AssetStore,
    project_id: Uuid,
    card_id: Uuid,
) -> ArchiveStoreResult<AssetOwnerEventRow> {
    let owner = OwnerRef { table: OwnerTable::CharacterCards, id: card_id };
    let events = AssetOwnerEventRepository::new(tx);
    let captured = events.capture_owner_row(owner.table, card_id)?;
    let Some(row) = captured.row() else {
        return Err(validation(format!("character card {card_id} does not exist")));
    };
    if row.project_id()? == project_id {
        return Err(validation("the owning project cannot unlink its character card"));
    }
    let membership = events.capture_membership(project_id, card_id)?;
    if !membership.present() {
        return Err(validation("that character card is not linked to the project"));
    }
    let lease = AssetCatalogLease::acquire(tx, store, project_id)?;
    let asset = AssetVersionRepository::new(tx)
        .current(owner.table.as_str(), card_id, AssetKind::CharacterCardAvatar)?
        .map(|v| v.key());
    let linked_witness = ProjectWitness::SharedCard {
        project_id,
        link: SharedCardLink { project_id, character_card_id: card_id },
        before_present: true,
        after_present: true,
    };
    let before = if events.latest(project_id, owner.table, card_id)?.is_none() {
        events.append(
            &lease,
            NewOwnerEvent {
                project_id,
                owner_table: owner.table,
                owner_row_id: card_id,
                action: EventAction::Adopt,
                before: None,
                after: Some(captured.clone()),
                before_asset: None,
                after_asset: asset.clone(),
                witness: linked_witness,
                membership_before: Some(membership),
                retained_draft_keys: vec![],
                evidence_origin: EvidenceOrigin::Service,
                evidence: vec![],
            },
        )?;
        captured
    } else {
        reconcile_chain(tx, store, project_id, owner, linked_witness, Some(membership), Some(&lease))?
    };
    tx.execute(
        "DELETE FROM project_character_cards WHERE project_id = ? AND character_card_id = ?",
        rusqlite::params![project_id.to_string(), card_id.to_string()],
    )?;
    events.append(
        &lease,
        NewOwnerEvent {
            project_id,
            owner_table: owner.table,
            owner_row_id: card_id,
            action: EventAction::Share,
            before: Some(before.clone()),
            after: Some(before),
            before_asset: asset.clone(),
            after_asset: asset,
            witness: ProjectWitness::SharedCard {
                project_id,
                link: SharedCardLink { project_id, character_card_id: card_id },
                before_present: true,
                after_present: false,
            },
            membership_before: Some(membership),
            retained_draft_keys: vec![],
            evidence_origin: EvidenceOrigin::Service,
            evidence: vec![],
        },
    )
}

/// Provenance for every terminal operation a project's dispatches reference,
/// appended by `delete_project` before the cascade removes those dispatch
/// rows (contract M1). The decision keeps the operation's identity fields
/// from its live row and classifies it `project_deleted`; the document
/// context is carried forward from the operation's latest decision when one
/// exists, otherwise `legacy_unbound`: at deletion time the service can
/// verify that no preserved binding was ever recorded for the operation, and
/// it must not guess one.
pub(crate) fn record_project_deletion_provenance_in_tx(
    tx: &Connection,
    project_id: Uuid,
) -> ArchiveStoreResult<Vec<ProvenanceDecisionRow>> {
    let mut statement = tx.prepare(
        "SELECT o.id, o.kind, o.actor_id, o.request_schema, o.request_sha256
         FROM operations o
         WHERE o.id IN (SELECT operation_id FROM operation_dispatches WHERE project_id = ?)
         ORDER BY o.id",
    )?;
    let operations = statement
        .query_map([project_id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(statement);
    let repository = OperationProvenanceRepository::new(tx);
    let mut decisions = Vec::with_capacity(operations.len());
    for (id, kind, actor_id, request_schema, request_sha256) in operations {
        let operation_id = Uuid::parse_str(&id)
            .map_err(|e| validation(format!("operations.id {id:?} is not a UUID: {e}")))?;
        let document_context = match repository.latest(operation_id)? {
            Some(latest) => latest.document_context,
            None => DocumentContext::LegacyUnbound,
        };
        decisions.push(repository.append(NewProvenanceDecision {
            operation_id,
            classification: ProvenanceClassification::ProjectDeleted { project_id },
            kind,
            request_schema,
            actor_id,
            request_sha256,
            document_context,
            evidence_origin: EvidenceOrigin::Service,
            evidence_references: vec![],
            decided_by: "service:delete_project".into(),
        })?);
    }
    Ok(decisions)
}

// ---------------------------------------------------------------------------
// Operation provenance at first durable record (L00-02, item 4)
// ---------------------------------------------------------------------------

/// The identity columns of an `operations` row, as the edit services hold
/// them when they insert it. A decision appended in the same transaction
/// must agree with them exactly (the repository checks).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationIdentity {
    pub operation_id: Uuid,
    pub kind: String,
    pub request_schema: i64,
    pub actor_id: String,
    pub request_sha256: String,
}

/// Resolve the document context of an operation from the segments it
/// addressed, in this transaction: every distinct file with a current
/// preserved epoch contributes one `PreservedReference` (phase `before`,
/// the addressed segments of that file); no preserved file means `plain`.
/// Segments that no longer exist contribute nothing. Nothing is inferred
/// from text, timestamps or catalog pointers beyond the file's own current
/// epoch.
///
/// The terminal `preserved` variant carries outcome and change-transcript
/// digests whose byte form the contract marks as proposed until root
/// freezes it; until then the immutable reference list is recorded as
/// `preserved_pending`, which is exact and never empty.
pub(crate) fn resolve_document_context(
    tx: &Connection,
    segment_ids: &[Uuid],
) -> ArchiveStoreResult<DocumentContext> {
    use std::collections::BTreeMap;

    let mut by_file: BTreeMap<(Uuid, Uuid), Vec<Uuid>> = BTreeMap::new();
    for segment_id in segment_ids {
        let live: Option<(String, String)> = tx
            .query_row(
                "SELECT file_id, project_id FROM segments WHERE id = ?",
                [segment_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((file_id, project_id)) = live else {
            continue;
        };
        let file_id = Uuid::parse_str(&file_id)
            .map_err(|e| validation(format!("segments.file_id is not a UUID: {e}")))?;
        let project_id = Uuid::parse_str(&project_id)
            .map_err(|e| validation(format!("segments.project_id is not a UUID: {e}")))?;
        let segments = by_file.entry((project_id, file_id)).or_default();
        if !segments.contains(segment_id) {
            segments.push(*segment_id);
        }
    }
    let documents = PreservedDocumentRepository::new(tx);
    let mut references = Vec::new();
    for ((project_id, file_id), segment_ids) in by_file {
        if let Some(epoch) = documents.current_for_file(file_id)? {
            references.push(PreservedReference {
                project_id,
                file_id,
                preserved_record_id: epoch.record_id,
                document_epoch: epoch.document_epoch.clone(),
                original_generation: epoch.original_generation,
                original_sha256: epoch.original_sha256.clone(),
                unit_manifest_sha256: epoch.unit_manifest_sha256.clone(),
                phase: Phase::Before,
                segment_ids,
            });
        }
    }
    Ok(if references.is_empty() {
        DocumentContext::Plain
    } else {
        DocumentContext::PreservedPending { references }
    })
}

/// Append the first provenance decision of an operation in the transaction
/// that inserts its `operations` row (contract "Project history
/// classification": provenance at first durable record). `evidence_origin`
/// is `service`; the classification is the caller's typed scope; the
/// document context is resolved from the addressed segments. A retry of a
/// known operation never reaches this: it returns the stored outcome
/// before any insert.
pub(crate) fn record_operation_provenance_in_tx(
    tx: &Connection,
    operation: &OperationIdentity,
    classification: ProvenanceClassification,
    segment_ids: &[Uuid],
    decided_by: &str,
) -> ArchiveStoreResult<ProvenanceDecisionRow> {
    let document_context = resolve_document_context(tx, segment_ids)?;
    OperationProvenanceRepository::new(tx).append(NewProvenanceDecision {
        operation_id: operation.operation_id,
        classification,
        kind: operation.kind.clone(),
        request_schema: operation.request_schema,
        actor_id: operation.actor_id.clone(),
        request_sha256: operation.request_sha256.clone(),
        document_context,
        evidence_origin: EvidenceOrigin::Service,
        evidence_references: vec![],
        decided_by: decided_by.to_owned(),
    })
}

// ---------------------------------------------------------------------------
// Draft source contexts (L14-06)
// ---------------------------------------------------------------------------

/// Verified adoption evidence for a pre-cutover draft whose file has no
/// preserved epoch and no adopted source generation. Never defaulted: a
/// caller that has no such evidence gets [`DraftContextOutcome::Unbindable`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyAdoptionEvidence {
    pub origin: EvidenceOrigin,
    pub references: Vec<EvidenceReference>,
}

/// What the draft persistence / acknowledgement path hands the producer:
/// the draft's exact key and the values its context must witness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftContextRequest {
    pub client_id: String,
    pub project_id: Uuid,
    pub segment_id: Uuid,
    pub generation: i64,
    pub base_revision: i64,
    pub latest_target: TargetState,
    pub legacy_evidence: Option<LegacyAdoptionEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftContextOutcome {
    /// The context row now retained (or the identical row already retained).
    Captured(DraftContextRow),
    /// The segment's file has neither a preserved epoch nor an adopted
    /// source generation and no verified adoption evidence was supplied:
    /// a pre-cutover draft. Nothing was written; backup will refuse the
    /// draft by name until adoption evidence exists.
    Unbindable { file_id: Uuid, reason: String },
}

impl AssetProducers<'_> {
    /// Capture a draft context in its own transaction (tests and future
    /// persistence writers). The in-transaction core is
    /// [`capture_draft_context_in_tx`].
    pub fn capture_draft_context(&self, request: &DraftContextRequest) -> ArchiveStoreResult<DraftContextOutcome> {
        self.transact(|tx, _| capture_draft_context_in_tx(tx, request))
    }
}

/// Resolve the binding of one draft generation from the segment's actual
/// file in this transaction and retain the immutable context row
/// (contract "Draft identity and generation are independent source
/// witnesses"). Resolution order: the file's current preserved epoch
/// (`preserved`, phase before, exactly this segment), else the file's
/// current adopted source generation (`plain`), else — only with verified
/// adoption evidence — `legacy_unbound`. Nothing is inferred from text,
/// timestamps or catalog pointers beyond the file's own current binding.
///
/// The catalog lease is not taken: the row references a generation and
/// never mutates the catalog, and the read of the current generation is
/// serialized with producers by the caller's write transaction.
pub(crate) fn capture_draft_context_in_tx(
    tx: &Connection,
    request: &DraftContextRequest,
) -> ArchiveStoreResult<DraftContextOutcome> {
    if request.client_id.is_empty() {
        return Err(validation("client_id is empty"));
    }
    let live: Option<(String, String)> = tx
        .query_row(
            "SELECT file_id, project_id FROM segments WHERE id = ?",
            [request.segment_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((file_id, project_id)) = live else {
        return Err(validation(format!("segment {} does not exist; a draft context witnesses a live segment", request.segment_id)));
    };
    if project_id != request.project_id.to_string() {
        return Err(validation(format!(
            "segment {} belongs to project {project_id}, not {}",
            request.segment_id, request.project_id
        )));
    }
    let file_id = Uuid::parse_str(&file_id).map_err(|e| validation(format!("segments.file_id is not a UUID: {e}")))?;
    let binding = if let Some(epoch) = PreservedDocumentRepository::new(tx).current_for_file(file_id)? {
        if epoch.project_id != request.project_id {
            return Err(validation("the file's current preserved epoch is owned by another project"));
        }
        DraftBinding::Preserved {
            reference: PreservedReference {
                project_id: request.project_id,
                file_id,
                preserved_record_id: epoch.record_id,
                document_epoch: epoch.document_epoch.clone(),
                original_generation: epoch.original_generation,
                original_sha256: epoch.original_sha256.clone(),
                unit_manifest_sha256: epoch.unit_manifest_sha256.clone(),
                phase: Phase::Before,
                segment_ids: vec![request.segment_id],
            },
        }
    } else if let Some(current) = AssetVersionRepository::new(tx).current("project_files", file_id, AssetKind::ProjectFileSource)? {
        if current.owner_project_id != request.project_id {
            return Err(validation("the file's current source generation is owned by another project"));
        }
        DraftBinding::Plain { source: current.key() }
    } else if let Some(evidence) = &request.legacy_evidence {
        if evidence.origin == EvidenceOrigin::Service || evidence.references.is_empty() {
            return Err(validation(
                "legacy_unbound requires verified (non-service) adoption evidence; it is never implied",
            ));
        }
        DraftBinding::LegacyUnbound { evidence: evidence.references.clone() }
    } else {
        return Ok(DraftContextOutcome::Unbindable {
            file_id,
            reason: format!(
                "file {file_id} has no preserved epoch and no adopted source generation; a pre-cutover draft needs verified adoption evidence"
            ),
        });
    };
    let row = DraftContextRow {
        key: DraftContextKey {
            client_id: request.client_id.clone(),
            project_id: request.project_id,
            segment_id: request.segment_id,
            generation: request.generation,
        },
        file_id,
        base_revision: request.base_revision,
        latest_target: request.latest_target.target().to_owned(),
        latest_target_present: request.latest_target.is_present(),
        binding,
        captured_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    };
    Ok(DraftContextOutcome::Captured(DraftContextRepository::new(tx).insert(&row)?))
}
