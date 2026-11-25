//! Invariant tests for the archive successor producers (packet L14-04).
//! Each test compares `SELECT *` dumps and the asset directory listing
//! before and after the producer under test.

use std::time::Duration;

use rusqlite::{Connection, TransactionBehavior};
use uuid::Uuid;

use super::*;
use crate::db::archive_store::*;
use crate::db::archive_store::archive_store_tests::{
    dump, dump_all, insert_card, insert_file, insert_project, link_card, listing,
    oracle_manifest, sha256_hex, workspace, AVATAR_A, AVATAR_B, SOURCE_GRAPH_DOCX,
    SOURCE_GRAPH_SHA256,
};
use crate::db::{CharacterCardRepository, ProjectRepository};

const CATALOG_TABLES: [&str; 4] = [
    "asset_owner_events",
    "asset_versions",
    "preserved_documents",
    "operation_project_provenance",
];

fn card_owner(card: Uuid) -> OwnerRef {
    OwnerRef { table: OwnerTable::CharacterCards, id: card }
}

fn file_owner(file: Uuid) -> OwnerRef {
    OwnerRef { table: OwnerTable::ProjectFiles, id: file }
}

fn chain(conn: &Connection, project: Uuid, owner: OwnerRef) -> Vec<AssetOwnerEventRow> {
    AssetOwnerEventRepository::new(conn)
        .chain(project, owner.table, owner.id)
        .unwrap()
}

/// Every event's `previous_event_id` is the event before it and sequences
/// are gapless from zero: the chain rule of the contract.
fn assert_well_formed_chain(chain: &[AssetOwnerEventRow]) {
    for (index, event) in chain.iter().enumerate() {
        assert_eq!(event.sequence, index as i64, "sequence of {:?}", event.event_id);
        let expected_previous = if index == 0 { None } else { Some(chain[index - 1].event_id) };
        assert_eq!(event.previous_event_id, expected_previous, "previous of {:?}", event.event_id);
    }
}

fn versions(conn: &Connection, owner: OwnerRef) -> Vec<AssetVersionRow> {
    AssetVersionRepository::new(conn)
        .list_for_owner(owner.table.as_str(), owner.id)
        .unwrap()
}

// ---------------------------------------------------------------------------
// Exclusive lease
// ---------------------------------------------------------------------------

#[test]
fn a_second_producer_for_the_same_project_waits_for_the_lease_and_never_interleaves() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let project = insert_project(&conn);
    let card = insert_card(&conn, project);
    drop(conn);
    let producers = AssetProducers::new(&workspace.db, &workspace.store);
    let adopted = producers.adopt(card_owner(card), Some(AVATAR_A)).unwrap();

    // Producer A holds the lease inside its transaction while producer B
    // starts. B must observe A's event as its predecessor, never a fork.
    let (path, store_root) = (workspace.db.path().clone(), workspace.dir.path().to_path_buf());
    let holder = std::thread::spawn({
        let path = path.clone();
        let store_root = store_root.clone();
        move || {
            let db = crate::db::Database::new(path).unwrap();
            let store = AssetStore::new(&store_root);
            let producers = AssetProducers::new(&db, &store);
            producers
                .update_with_delay(card_owner(card), Duration::from_millis(400), |conn| {
                    conn.execute(
                        "UPDATE character_cards SET name = 'held' WHERE id = ?",
                        [card.to_string()],
                    )?;
                    Ok(())
                })
                .unwrap()
        }
    });
    std::thread::sleep(Duration::from_millis(100));
    let second = std::thread::spawn({
        move || {
            let db = crate::db::Database::new(path).unwrap();
            let store = AssetStore::new(&store_root);
            let producers = AssetProducers::new(&db, &store);
            producers
                .update(card_owner(card), |conn| {
                    conn.execute(
                        "UPDATE character_cards SET name = 'second' WHERE id = ?",
                        [card.to_string()],
                    )?;
                    Ok(())
                })
                .unwrap()
        }
    });
    let held = holder.join().unwrap();
    let second = second.join().unwrap();
    assert_eq!(held.owner_event.previous_event_id, Some(adopted.owner_event.event_id));
    assert_eq!(second.owner_event.previous_event_id, Some(held.owner_event.event_id));

    let conn = workspace.db.get().unwrap();
    let chain = chain(&conn, project, card_owner(card));
    assert_eq!(chain.len(), 3);
    assert_well_formed_chain(&chain);
    assert_eq!(
        chain[2].after_row.as_ref().unwrap().0["name"].as_str().unwrap(),
        "second"
    );
}

#[test]
fn concurrent_producers_on_one_owner_produce_a_gapless_single_chain() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let project = insert_project(&conn);
    let card = insert_card(&conn, project);
    drop(conn);
    AssetProducers::new(&workspace.db, &workspace.store)
        .adopt(card_owner(card), None)
        .unwrap();
    let path = workspace.db.path().clone();
    let root = workspace.dir.path().to_path_buf();
    let workers: Vec<_> = (0..3)
        .map(|worker| {
            let (path, root) = (path.clone(), root.clone());
            std::thread::spawn(move || {
                let db = crate::db::Database::new(path).unwrap();
                let store = AssetStore::new(&root);
                let producers = AssetProducers::new(&db, &store);
                for step in 0..4 {
                    let name = format!("w{worker}-s{step}");
                    producers
                        .update(card_owner(card), |conn| {
                            conn.execute(
                                "UPDATE character_cards SET name = ? WHERE id = ?",
                                rusqlite::params![name, card.to_string()],
                            )?;
                            Ok(())
                        })
                        .unwrap();
                }
            })
        })
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
    let conn = workspace.db.get().unwrap();
    let chain = chain(&conn, project, card_owner(card));
    assert_eq!(chain.len(), 13);
    assert_well_formed_chain(&chain);
    // Consecutive states agree exactly: each before row is the prior after row.
    for pair in chain.windows(2) {
        assert_eq!(pair[1].before_row, pair[0].after_row);
    }
}

// ---------------------------------------------------------------------------
// Adopt -> update -> replace -> delete
// ---------------------------------------------------------------------------

#[test]
fn adopt_update_replace_delete_on_one_avatar_retains_every_generation_and_reference() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let project = insert_project(&conn);
    let card = insert_card(&conn, project);
    let before_rows = dump_all(&conn, &CATALOG_TABLES);
    assert!(before_rows.values().all(|rows| rows.is_empty()));
    assert!(listing(workspace.dir.path()).iter().all(|p| !p.starts_with("assets/")));
    drop(conn);
    let producers = AssetProducers::new(&workspace.db, &workspace.store);

    let adopted = producers.adopt(card_owner(card), Some(AVATAR_A)).unwrap();
    let generation_a = adopted.version.as_ref().unwrap().generation;
    let updated = producers
        .update(card_owner(card), |conn| {
            conn.execute(
                "UPDATE character_cards SET name = 'Renamed' WHERE id = ?",
                [card.to_string()],
            )?;
            Ok(())
        })
        .unwrap();
    let replaced = producers.replace(card_owner(card), AVATAR_B).unwrap();
    let generation_b = replaced.version.as_ref().unwrap().generation;
    assert_ne!(generation_a, generation_b);
    let deleted = producers.delete(card_owner(card)).unwrap();

    let conn = workspace.db.get().unwrap();
    let chain = chain(&conn, project, card_owner(card));
    assert_eq!(chain.len(), 4);
    assert_well_formed_chain(&chain);
    assert_eq!(
        chain.iter().map(|e| e.action).collect::<Vec<_>>(),
        [EventAction::Adopt, EventAction::Update, EventAction::Replace, EventAction::Delete]
    );
    assert_eq!(chain[0].event_id, adopted.owner_event.event_id);
    assert_eq!(chain[1].event_id, updated.owner_event.event_id);
    assert_eq!(chain[2].event_id, replaced.owner_event.event_id);
    assert_eq!(chain[3].event_id, deleted.owner_event.event_id);

    // Adopt: no before, after is the live row and generation A.
    assert!(chain[0].before_row.is_none() && chain[0].before_asset.is_none());
    assert_eq!(chain[0].after_asset.as_ref().unwrap().generation, generation_a);
    // Update: asset identity fixed, only the row changed.
    assert_eq!(chain[1].before_asset, chain[0].after_asset);
    assert_eq!(chain[1].after_asset, chain[0].after_asset);
    assert_eq!(chain[1].before_row, chain[0].after_row);
    assert_eq!(chain[1].after_row.as_ref().unwrap().0["name"], "Renamed");
    // Replace: distinct generations, both rows present and equal.
    assert_eq!(chain[2].before_asset.as_ref().unwrap().generation, generation_a);
    assert_eq!(chain[2].after_asset.as_ref().unwrap().generation, generation_b);
    assert_eq!(chain[2].before_row, chain[1].after_row);
    assert_eq!(chain[2].after_row, chain[1].after_row);
    // Delete: real before row, nothing after.
    assert_eq!(chain[3].before_row, chain[2].after_row);
    assert!(chain[3].after_row.is_none() && chain[3].after_asset.is_none());
    assert_eq!(chain[3].before_asset.as_ref().unwrap().generation, generation_b);
    for event in &chain {
        assert_eq!(event.project_witness, ProjectWitness::Direct { project_id: project });
    }

    // Retention references: one per non-NULL asset phase, anchored to its event.
    let phases = |event: &AssetOwnerEventRow| -> Vec<(Uuid, Phase)> {
        event
            .retention_references
            .iter()
            .map(|r| match &r.anchor {
                RetentionAnchor::OwnerEvent { event_id, phase } => (*event_id, *phase),
                other => panic!("{other:?}"),
            })
            .collect()
    };
    assert_eq!(phases(&chain[0]), [(chain[0].event_id, Phase::After)]);
    assert_eq!(phases(&chain[1]), [(chain[1].event_id, Phase::Before), (chain[1].event_id, Phase::After)]);
    assert_eq!(phases(&chain[2]), [(chain[2].event_id, Phase::Before), (chain[2].event_id, Phase::After)]);
    assert_eq!(phases(&chain[3]), [(chain[3].event_id, Phase::Before)]);

    // Both generations are retained in the catalog as historical, verified on disk.
    let versions = versions(&conn, card_owner(card));
    assert_eq!(versions.len(), 2);
    assert!(versions.iter().all(|v| v.role == AssetRole::Historical));
    let listed = listing(workspace.dir.path());
    for (version, bytes) in [(generation_a, AVATAR_A), (generation_b, AVATAR_B)] {
        let row = versions.iter().find(|v| v.generation == version).unwrap();
        assert_eq!(row.sha256, sha256_hex(bytes));
        assert!(listed.contains(&row.storage_relative_path), "{listed:?}");
        assert_eq!(workspace.store.read_verified(&row.storage_relative_path, &row.sha256, row.bytes as u64).unwrap(), bytes);
    }
    // The live owner row is gone; the catalog and events remain.
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM character_cards WHERE id = ?", [card.to_string()], |r| r.get::<_, i64>(0)).unwrap(),
        0
    );
    let rows = dump(&conn, "asset_owner_events");
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[3]["after_row"], "NULL");
    assert_eq!(rows[3]["action"], "t:delete");
    assert_eq!(dump(&conn, "asset_versions").len(), 2);

    // A deleted owner accepts no further producer call.
    let error = producers.replace(card_owner(card), AVATAR_A).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    assert_eq!(dump(&conn, "asset_owner_events").len(), 4);
}

#[test]
fn four_replaced_generations_stay_on_disk_after_the_owner_is_deleted() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let project = insert_project(&conn);
    let file = insert_file(&conn, project);
    drop(conn);
    let producers = AssetProducers::new(&workspace.db, &workspace.store);
    producers.adopt(file_owner(file), Some(b"generation 1")).unwrap();
    producers.replace(file_owner(file), b"generation 2").unwrap();
    producers.replace(file_owner(file), b"generation 3").unwrap();
    producers.replace(file_owner(file), b"generation 4").unwrap();
    let before_delete = listing(workspace.dir.path());
    producers.delete(file_owner(file)).unwrap();
    let conn = workspace.db.get().unwrap();
    let chain = chain(&conn, project, file_owner(file));
    assert_eq!(chain.len(), 5);
    assert_well_formed_chain(&chain);
    let versions = versions(&conn, file_owner(file));
    assert_eq!(versions.len(), 4);
    assert_eq!(listing(workspace.dir.path()), before_delete);
    for (index, bytes) in [b"generation 1", b"generation 2", b"generation 3", b"generation 4"].iter().enumerate() {
        let row = versions.iter().find(|v| v.sha256 == sha256_hex(*bytes)).unwrap_or_else(|| panic!("generation {}", index + 1));
        assert_eq!(row.role, AssetRole::Historical);
        assert_eq!(workspace.store.read_verified(&row.storage_relative_path, &row.sha256, row.bytes as u64).unwrap(), *bytes);
    }
    // A replace with a same-generation reuse is impossible: every replace minted a fresh UUID.
    let generations: std::collections::BTreeSet<_> = versions.iter().map(|v| v.generation).collect();
    assert_eq!(generations.len(), 4);
}

#[test]
fn attach_and_remove_asset_keep_the_owner_and_record_both_rows() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let project = insert_project(&conn);
    let card = insert_card(&conn, project);
    drop(conn);
    let producers = AssetProducers::new(&workspace.db, &workspace.store);
    producers.adopt(card_owner(card), None).unwrap();
    let error = producers.replace(card_owner(card), AVATAR_A).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "replace needs a current asset: {error}");
    producers.attach(card_owner(card), AVATAR_A).unwrap();
    let error = producers.attach(card_owner(card), AVATAR_B).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "attach needs no current asset: {error}");
    producers.remove_asset(card_owner(card)).unwrap();
    let conn = workspace.db.get().unwrap();
    let chain = chain(&conn, project, card_owner(card));
    assert_well_formed_chain(&chain);
    assert_eq!(
        chain.iter().map(|e| e.action).collect::<Vec<_>>(),
        [EventAction::Adopt, EventAction::Attach, EventAction::RemoveAsset]
    );
    assert!(chain[1].before_asset.is_none() && chain[1].after_asset.is_some());
    assert!(chain[2].before_asset.is_some() && chain[2].after_asset.is_none());
    assert!(chain[2].after_row.is_some());
    let versions = versions(&conn, card_owner(card));
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].role, AssetRole::Historical);
    assert!(AssetVersionRepository::new(&conn)
        .current("character_cards", card, AssetKind::CharacterCardAvatar)
        .unwrap()
        .is_none());
}

// ---------------------------------------------------------------------------
// Share discontinuity
// ---------------------------------------------------------------------------

#[test]
fn share_grant_private_change_revoke_private_change_regrant_records_only_visible_states() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let q = insert_project(&conn);
    let p = insert_project(&conn);
    let card = insert_card(&conn, q);
    drop(conn);
    let producers = AssetProducers::new(&workspace.db, &workspace.store);
    let cards = CharacterCardRepository::new(&workspace.db);
    producers.adopt(card_owner(card), Some(AVATAR_A)).unwrap();

    // Grant through the card repository's new share path.
    let before = dump_all(&workspace.db.get().unwrap(), &CATALOG_TABLES);
    cards.link_card_to_project(&p, &card).unwrap();
    {
        let conn = workspace.db.get().unwrap();
        let linked: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM project_character_cards WHERE project_id=? AND character_card_id=?",
                rusqlite::params![p.to_string(), card.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(linked, 1);
        let after = dump_all(&conn, &CATALOG_TABLES);
        assert_eq!(after["asset_owner_events"].len(), before["asset_owner_events"].len() + 1);
        assert_eq!(after["asset_versions"], before["asset_versions"], "share invents no generation");
        // Linking the same card twice, or the owner linking its own card, is refused.
        assert!(cards.link_card_to_project(&p, &card).is_err());
        assert!(cards.link_card_to_project(&q, &card).is_err());
        assert_eq!(dump_all(&conn, &CATALOG_TABLES), after);
    }

    // Private change while P is linked: visible to P (true/true witness).
    producers
        .update(card_owner(card), |conn| {
            conn.execute("UPDATE character_cards SET name = 'visible-1' WHERE id = ?", [card.to_string()])?;
            Ok(())
        })
        .unwrap();
    // Revoke through unlink.
    cards.unlink_card_from_project(&p, &card).unwrap();
    // Q-only history: a rename and an avatar replacement P must never see.
    producers
        .update(card_owner(card), |conn| {
            conn.execute("UPDATE character_cards SET name = 'q-only' WHERE id = ?", [card.to_string()])?;
            Ok(())
        })
        .unwrap();
    producers.replace(card_owner(card), AVATAR_B).unwrap();
    // Re-grant.
    cards.link_card_to_project(&p, &card).unwrap();

    let conn = workspace.db.get().unwrap();
    let p_chain = chain(&conn, p, card_owner(card));
    assert_well_formed_chain(&p_chain);
    assert_eq!(
        p_chain.iter().map(|e| e.action).collect::<Vec<_>>(),
        [EventAction::Share, EventAction::Update, EventAction::Share, EventAction::Share]
    );
    let witness = |event: &AssetOwnerEventRow| match &event.project_witness {
        ProjectWitness::SharedCard { project_id, link, before_present, after_present } => {
            assert_eq!(*project_id, p);
            assert_eq!(link.project_id, p);
            assert_eq!(link.character_card_id, card);
            (*before_present, *after_present)
        }
        other => panic!("{other:?}"),
    };
    assert_eq!(witness(&p_chain[0]), (false, true));
    assert_eq!(witness(&p_chain[1]), (true, true));
    assert_eq!(witness(&p_chain[2]), (true, false));
    assert_eq!(witness(&p_chain[3]), (false, true));
    // The re-grant references the revocation and records the newly visible
    // state, without the intervening Q-only history.
    assert_eq!(p_chain[3].previous_event_id, Some(p_chain[2].event_id));
    assert_eq!(p_chain[3].after_row.as_ref().unwrap().0["name"], "q-only");
    assert_eq!(p_chain[3].before_row, p_chain[3].after_row);
    assert_eq!(p_chain[2].after_row.as_ref().unwrap().0["name"], "visible-1");
    let sha_of = |key: &AssetKey| {
        AssetVersionRepository::new(&conn)
            .find(key)
            .unwrap()
            .expect("catalog version")
            .sha256
    };
    assert_eq!(sha_of(p_chain[3].after_asset.as_ref().unwrap()), sha256_hex(AVATAR_B));
    assert_eq!(sha_of(p_chain[2].after_asset.as_ref().unwrap()), sha256_hex(AVATAR_A));
    assert!(!p_chain.iter().any(|e| e.after_row.as_ref().is_some_and(|r| r.0["name"] == "q-only") && e.action != EventAction::Share));
    // Q's own chain holds every state.
    let q_chain = chain(&conn, q, card_owner(card));
    assert_well_formed_chain(&q_chain);
    assert_eq!(
        q_chain.iter().map(|e| e.action).collect::<Vec<_>>(),
        [EventAction::Adopt, EventAction::Update, EventAction::Update, EventAction::Replace]
    );
    assert!(q_chain.iter().all(|e| e.project_witness == ProjectWitness::Direct { project_id: q }));
    // Generation B is anchored to P only through the re-grant, never through
    // Q's replace event.
    let anchored_to_p: Vec<Uuid> = p_chain
        .iter()
        .flat_map(|e| e.retention_references.iter().map(|r| r.asset.generation))
        .collect();
    let generation_b = q_chain[3].after_asset.as_ref().unwrap().generation;
    assert!(anchored_to_p.contains(&generation_b));
    assert!(p_chain.iter().all(|e| e.action != EventAction::Replace));
}

#[test]
fn a_pre_existing_link_opens_the_chain_with_adopt_true_true_when_it_is_revoked() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let q = insert_project(&conn);
    let p = insert_project(&conn);
    let card = insert_card(&conn, q);
    link_card(&conn, p, card);
    drop(conn);
    CharacterCardRepository::new(&workspace.db)
        .unlink_card_from_project(&p, &card)
        .unwrap();
    let conn = workspace.db.get().unwrap();
    let p_chain = chain(&conn, p, card_owner(card));
    assert_well_formed_chain(&p_chain);
    assert_eq!(p_chain.iter().map(|e| e.action).collect::<Vec<_>>(), [EventAction::Adopt, EventAction::Share]);
    assert!(matches!(
        p_chain[0].project_witness,
        ProjectWitness::SharedCard { before_present: true, after_present: true, .. }
    ));
    assert!(matches!(
        p_chain[1].project_witness,
        ProjectWitness::SharedCard { before_present: true, after_present: false, .. }
    ));
    assert_eq!(p_chain[1].before_row, p_chain[0].after_row);
    assert_eq!(p_chain[1].after_row, p_chain[0].after_row);
    // Unlink semantics are unchanged: the link, speaker links and rework rows are gone.
    let linked: i64 = conn
        .query_row("SELECT COUNT(*) FROM project_character_cards WHERE project_id=?", [p.to_string()], |r| r.get(0))
        .unwrap();
    assert_eq!(linked, 0);
    // The owner's chain gained nothing: Q never adopted the card.
    assert!(chain(&conn, q, card_owner(card)).is_empty());
}

// ---------------------------------------------------------------------------
// Transfer on delete_project
// ---------------------------------------------------------------------------

#[test]
fn deleting_the_owner_transfers_a_shared_card_into_the_linked_projects_chain() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let q = insert_project(&conn);
    let p = insert_project(&conn);
    let card = insert_card(&conn, q);
    let private = insert_card(&conn, q);
    drop(conn);
    let producers = AssetProducers::new(&workspace.db, &workspace.store);
    producers.adopt(card_owner(card), Some(AVATAR_A)).unwrap();
    producers.adopt(card_owner(private), Some(AVATAR_B)).unwrap();
    CharacterCardRepository::new(&workspace.db)
        .link_card_to_project(&p, &card)
        .unwrap();
    let conn = workspace.db.get().unwrap();
    let q_chain_before = chain(&conn, q, card_owner(card));
    let versions_before = dump(&conn, "asset_versions");
    let listing_before = listing(workspace.dir.path());
    drop(conn);

    ProjectRepository::new(&workspace.db).delete_project(&q).unwrap();

    let conn = workspace.db.get().unwrap();
    // The card now belongs to P, live.
    let owner: String = conn
        .query_row("SELECT project_id FROM character_cards WHERE id = ?", [card.to_string()], |r| r.get(0))
        .unwrap();
    assert_eq!(owner, p.to_string());
    // P's chain continues with the transfer; asset identity is unchanged.
    let p_chain = chain(&conn, p, card_owner(card));
    assert_well_formed_chain(&p_chain);
    assert_eq!(p_chain.iter().map(|e| e.action).collect::<Vec<_>>(), [EventAction::Share, EventAction::Transfer]);
    let transfer = &p_chain[1];
    assert_eq!(transfer.project_witness, ProjectWitness::Direct { project_id: p });
    assert_eq!(transfer.before_row.as_ref().unwrap().project_id().unwrap(), q);
    assert_eq!(transfer.after_row.as_ref().unwrap().project_id().unwrap(), p);
    assert_eq!(transfer.before_asset, transfer.after_asset);
    assert_eq!(transfer.before_asset, p_chain[0].after_asset);
    // Q's chain ends where it was and is retained; the private card's chain too.
    assert_eq!(chain(&conn, q, card_owner(card)), q_chain_before);
    assert_eq!(chain(&conn, q, card_owner(private)).len(), 1);
    // Catalog rows and bytes are untouched by the deletion.
    assert_eq!(dump(&conn, "asset_versions"), versions_before);
    assert_eq!(listing(workspace.dir.path()), listing_before);
    // A further producer call on the transferred card continues P's chain.
    drop(conn);
    producers.replace(card_owner(card), AVATAR_B).unwrap();
    let conn = workspace.db.get().unwrap();
    let p_chain = chain(&conn, p, card_owner(card));
    assert_eq!(p_chain.len(), 3);
    assert_well_formed_chain(&p_chain);
    assert_eq!(p_chain[2].before_row, p_chain[1].after_row);
}

#[test]
fn deleting_the_owner_of_a_pre_catalog_shared_card_opens_the_new_owners_chain_before_transfer() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let q = insert_project(&conn);
    let p = insert_project(&conn);
    let r = insert_project(&conn);
    let card = insert_card(&conn, q);
    link_card(&conn, p, card);
    link_card(&conn, r, card);
    drop(conn);
    ProjectRepository::new(&workspace.db).delete_project(&q).unwrap();
    let conn = workspace.db.get().unwrap();
    let owner: String = conn
        .query_row("SELECT project_id FROM character_cards WHERE id = ?", [card.to_string()], |r| r.get(0))
        .unwrap();
    let new_owner = Uuid::parse_str(&owner).unwrap();
    // Deterministic choice: the lowest linked project id.
    assert_eq!(new_owner, std::cmp::min(p, r));
    let chain = chain(&conn, new_owner, card_owner(card));
    assert_well_formed_chain(&chain);
    assert_eq!(chain.iter().map(|e| e.action).collect::<Vec<_>>(), [EventAction::Adopt, EventAction::Transfer]);
    assert!(matches!(
        chain[0].project_witness,
        ProjectWitness::SharedCard { before_present: true, after_present: true, .. }
    ));
    assert_eq!(chain[1].project_witness, ProjectWitness::Direct { project_id: new_owner });
    let other = std::cmp::max(p, r);
    assert!(AssetOwnerEventRepository::new(&conn)
        .chain(other, OwnerTable::CharacterCards, card)
        .unwrap()
        .is_empty());
}

/// Contract M1 root decision: `delete_project` retains operation bytes and
/// records a `project_deleted` provenance decision for each of them, so the
/// dispatch-ledger open check admits the database afterwards.
#[test]
fn deleting_a_project_retains_its_operations_and_provenance_rows() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let q = insert_project(&conn);
    let operation = Uuid::new_v4();
    let request_json = format!(
        r#"{{"request_schema":1,"kind":"edit_segment_batch","actor_id":"desktop:local","project_id":"{q}"}}"#
    );
    let request_sha256 = sha256_hex(request_json.as_bytes());
    conn.execute(
        "INSERT INTO operations (id, kind, actor_id, request_schema, request_sha256, request_json, outcome_json, created_at, committed_at)
         VALUES (?, 'edit_segment_batch', 'desktop:local', 1, ?, ?, '{}', 't', 't')",
        rusqlite::params![operation.to_string(), request_sha256, request_json],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO operation_changes (operation_id, ordinal, entity_kind, entity_id, before_json, after_json)
         VALUES (?, 0, 'segment', ?, '{}', '{}')",
        rusqlite::params![operation.to_string(), Uuid::new_v4().to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO operation_dispatches (operation_id, project_id, kind, actor_id, request_schema, request_sha256, request_json, state, created_at, completed_at)
         VALUES (?, ?, 'edit_segment_batch', 'desktop:local', 1, ?, ?, 'completed', 't', 't')",
        rusqlite::params![operation.to_string(), q.to_string(), request_sha256, request_json],
    )
    .unwrap();
    drop(conn);
    // An earlier service decision scopes the operation to Q with a plain context.
    AssetProducers::new(&workspace.db, &workspace.store)
        .append_provenance_decision(NewProvenanceDecision {
            operation_id: operation,
            classification: ProvenanceClassification::Project { project_id: q },
            kind: "edit_segment_batch".into(),
            request_schema: 1,
            actor_id: "desktop:local".into(),
            request_sha256: request_sha256.clone(),
            document_context: DocumentContext::Plain,
            evidence_origin: EvidenceOrigin::Service,
            evidence_references: vec![],
            decided_by: "test".into(),
        })
        .unwrap();
    let before = dump(&workspace.db.get().unwrap(), "operation_project_provenance");
    let operations_before = dump(&workspace.db.get().unwrap(), "operations");
    let changes_before = dump(&workspace.db.get().unwrap(), "operation_changes");
    ProjectRepository::new(&workspace.db).delete_project(&q).unwrap();
    let conn = workspace.db.get().unwrap();
    // Bytes retained exactly; the dispatch row cascaded with its project.
    assert_eq!(dump(&conn, "operations"), operations_before);
    assert_eq!(dump(&conn, "operation_changes"), changes_before);
    assert!(dump(&conn, "operation_dispatches").is_empty());
    // The earlier decision survives and is superseded by the deletion decision.
    let after = dump(&conn, "operation_project_provenance");
    assert_eq!(after.len(), before.len() + 1);
    assert_eq!(after[0], before[0]);
    assert_eq!(after[1]["decision_sequence"], "i:1");
    assert_eq!(after[1]["supersedes_decision_id"], format!("t:{}", &before[0]["decision_id"][2..]));
    assert_eq!(
        after[1]["classification"],
        format!("t:{{\"kind\":\"project_deleted\",\"project_id\":\"{q}\"}}")
    );
    assert_eq!(after[1]["document_context"], after[0]["document_context"], "context carried forward");
    assert_eq!(after[1]["decided_by"], "t:service:delete_project");
    assert_eq!(after[1]["evidence_origin"], "t:service");
    let trail = OperationProvenanceRepository::new(&conn).trail(operation).unwrap();
    assert_eq!(trail.len(), 2);
    assert_eq!(trail[1].classification, ProvenanceClassification::ProjectDeleted { project_id: q });
    drop(conn);
    // Reopen: the retained batch operation is admitted by the ledger check.
    let path = workspace.db.path().clone();
    drop(workspace.db);
    let reopened = crate::db::Database::new(path).unwrap();
    let conn = reopened.get().unwrap();
    assert_eq!(dump(&conn, "operations"), operations_before);
    assert_eq!(dump(&conn, "operation_project_provenance"), after);
}

#[test]
fn provenance_rows_survive_project_deletion() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let q = insert_project(&conn);
    drop(conn);
    let operation = Uuid::new_v4();
    AssetProducers::new(&workspace.db, &workspace.store)
        .append_provenance_decision(NewProvenanceDecision {
            operation_id: operation,
            classification: ProvenanceClassification::Project { project_id: q },
            kind: "edit_segment".into(),
            request_schema: 1,
            actor_id: "desktop:local".into(),
            request_sha256: "a".repeat(64),
            document_context: DocumentContext::LegacyUnbound,
            evidence_origin: EvidenceOrigin::VerifiedLegacyEvidence,
            evidence_references: vec![EvidenceReference {
                evidence_id: Uuid::new_v4(),
                artifact_sha256: "b".repeat(64),
                kind: EvidenceKind::RetainedScopeRecord,
            }],
            decided_by: "repair".into(),
        })
        .unwrap();
    let before = dump(&workspace.db.get().unwrap(), "operation_project_provenance");
    assert_eq!(before.len(), 1);
    ProjectRepository::new(&workspace.db).delete_project(&q).unwrap();
    assert_eq!(dump(&workspace.db.get().unwrap(), "operation_project_provenance"), before);
}

// ---------------------------------------------------------------------------
// Preserved documents
// ---------------------------------------------------------------------------

fn preserved_request(project: Uuid, file: Uuid, role: AssetRole, epoch: Uuid) -> PreservedOriginalRequest {
    PreservedOriginalRequest {
        project_id: project,
        file_id: file,
        role,
        format_profile: "docx_preserved_v1".into(),
        document_epoch: DocumentEpoch::Uuid(epoch),
        original_generation: epoch,
        original_bytes: SOURCE_GRAPH_DOCX.to_vec(),
        source_binding_manifest: oracle_manifest(epoch),
    }
}

/// Packet L00-02, item 9 (B3c finding 3): retiring a file's current epoch has
/// exactly one writer. A file may hold only one current epoch, so registering a
/// replacement means demoting the previous one first; before this producer
/// existed, callers flipped `preserved_documents.role` by hand.
#[test]
fn retiring_the_current_epoch_demotes_exactly_one_row_and_admits_a_replacement() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let project = insert_project(&conn);
    let file = insert_file(&conn, project);
    drop(conn);
    let producers = AssetProducers::new(&workspace.db, &workspace.store);
    let e1 = Uuid::parse_str("00000000-0000-4000-8000-000000000015").unwrap();
    let e2 = Uuid::parse_str("00000000-0000-4000-8000-000000000016").unwrap();
    let first = producers
        .register_preserved_original(preserved_request(project, file, AssetRole::Current, e1), &DocxRetainedManifestVerifier)
        .unwrap();

    // A second current is refused while the first still holds the role.
    let blocked = producers
        .register_preserved_original(preserved_request(project, file, AssetRole::Current, e2), &DocxRetainedManifestVerifier);
    assert!(blocked.is_err(), "a file cannot hold two current epochs");

    let mut conn = workspace.db.get().unwrap();
    let tx = conn.transaction().unwrap();
    let retired = retire_current_epoch_in_tx(&tx, &workspace.store, file, project)
        .unwrap()
        .expect("the current epoch is retired");
    tx.commit().unwrap();
    assert_eq!(retired.record_id, first.record_id);
    assert_eq!(retired.role, AssetRole::Historical);
    drop(conn);

    // The replacement is admitted now, and the first epoch survives as history.
    let second = producers
        .register_preserved_original(preserved_request(project, file, AssetRole::Current, e2), &DocxRetainedManifestVerifier)
        .unwrap();
    let conn = workspace.db.get().unwrap();
    let repo = PreservedDocumentRepository::new(&conn);
    assert_eq!(repo.current_for_file(file).unwrap().unwrap().record_id, second.record_id);
    let roles: Vec<_> = repo.list_for_file(file).unwrap().into_iter().map(|row| (row.record_id, row.role)).collect();
    assert!(roles.contains(&(first.record_id, AssetRole::Historical)));
    assert!(roles.contains(&(second.record_id, AssetRole::Current)));

    // Retiring when there is nothing current is not an error, and it is not a
    // licence to demote another project's row.
    drop(conn);
    let mut conn = workspace.db.get().unwrap();
    let tx = conn.transaction().unwrap();
    retire_current_epoch_in_tx(&tx, &workspace.store, file, project).unwrap();
    assert!(retire_current_epoch_in_tx(&tx, &workspace.store, file, project).unwrap().is_none());
    tx.commit().unwrap();
}

#[test]
fn a_current_preserved_original_is_registered_once_with_its_verified_manifest() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let project = insert_project(&conn);
    let file = insert_file(&conn, project);
    drop(conn);
    let producers = AssetProducers::new(&workspace.db, &workspace.store);
    let e1 = Uuid::parse_str("00000000-0000-4000-8000-000000000005").unwrap();
    let e2 = Uuid::parse_str("00000000-0000-4000-8000-000000000006").unwrap();
    let record = producers
        .register_preserved_original(preserved_request(project, file, AssetRole::Current, e1), &DocxRetainedManifestVerifier)
        .unwrap();
    assert_eq!(record.file_id, file);
    assert_eq!(record.role, AssetRole::Current);
    assert_eq!(record.document_epoch, DocumentEpoch::Uuid(e1));
    assert_eq!(record.original_generation, e1);
    assert_eq!(record.original_sha256, SOURCE_GRAPH_SHA256);
    assert_eq!(record.original_bytes as usize, SOURCE_GRAPH_DOCX.len());
    assert_eq!(record.artifact_relative_path, format!(".housecat/preserved/docx/{file}/{e1}.docx"));
    assert_eq!(record.unit_manifest_sha256, sha256_hex(oracle_manifest(e1).as_bytes()));

    let conn = workspace.db.get().unwrap();
    let rows = dump(&conn, "preserved_documents");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["document_epoch_kind"], "t:uuid");
    assert_eq!(rows[0]["document_epoch_value"], format!("t:{e1}"));
    assert_eq!(rows[0]["format_profile"], "t:docx_preserved_v1");
    let versions = dump(&conn, "asset_versions");
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0]["owner_table"], "t:preserved_documents");
    assert_eq!(versions[0]["owner_row_id"], format!("t:{}", record.record_id));
    assert_eq!(versions[0]["kind"], "t:preserved_document_original");
    assert_eq!(versions[0]["generation"], format!("t:{e1}"));
    assert_eq!(versions[0]["sha256"], format!("t:{SOURCE_GRAPH_SHA256}"));
    let listed = listing(workspace.dir.path());
    assert!(listed.contains(&format!("assets/{project}/preserved_document_original/{SOURCE_GRAPH_SHA256}")), "{listed:?}");

    // A second current epoch for the file is rejected by the producer with
    // zero writes (the partial unique index stands behind it).
    let before = dump_all(&conn, &CATALOG_TABLES);
    let before_listing = listing(workspace.dir.path());
    let error = producers
        .register_preserved_original(preserved_request(project, file, AssetRole::Current, e2), &DocxRetainedManifestVerifier)
        .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    assert_eq!(dump_all(&conn, &CATALOG_TABLES), before);
    assert_eq!(listing(workspace.dir.path()), before_listing);
    // The same epoch again is a duplicate.
    let error = producers
        .register_preserved_original(preserved_request(project, file, AssetRole::Historical, e1), &DocxRetainedManifestVerifier)
        .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    assert_eq!(dump_all(&conn, &CATALOG_TABLES), before);
    // A historical epoch beside the current one is retained with identical
    // bytes under a distinct generation: two catalog identities, one file.
    let historical = producers
        .register_preserved_original(preserved_request(project, file, AssetRole::Historical, e2), &DocxRetainedManifestVerifier)
        .unwrap();
    assert_eq!(historical.role, AssetRole::Historical);
    assert_eq!(dump(&conn, "asset_versions").len(), 2);
    assert_eq!(listing(workspace.dir.path()), before_listing, "identical bytes share one content-addressed file");
    let current = PreservedDocumentRepository::new(&conn).current_for_file(file).unwrap().unwrap();
    assert_eq!(current.record_id, record.record_id);
}

#[test]
fn a_historical_epoch_needs_positive_ownership_and_a_complete_manifest() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let project = insert_project(&conn);
    let other_project = insert_project(&conn);
    let file = insert_file(&conn, project);
    drop(conn);
    let producers = AssetProducers::new(&workspace.db, &workspace.store);
    let e1 = Uuid::parse_str("00000000-0000-4000-8000-000000000005").unwrap();
    let conn = workspace.db.get().unwrap();
    let before = dump_all(&conn, &CATALOG_TABLES);
    let before_listing = listing(workspace.dir.path());

    // No manifest at all.
    let mut request = preserved_request(project, file, AssetRole::Historical, e1);
    request.source_binding_manifest = String::new();
    let error = producers.register_preserved_original(request, &DocxRetainedManifestVerifier).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    // An incomplete manifest (a unit missing).
    let mut request = preserved_request(project, file, AssetRole::Historical, e1);
    let mut value: serde_json::Value = serde_json::from_str(&request.source_binding_manifest).unwrap();
    value["units"].as_array_mut().unwrap().pop();
    request.source_binding_manifest = value.to_string();
    let error = producers.register_preserved_original(request, &DocxRetainedManifestVerifier).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Integrity(_) | ArchiveStoreError::Validation(_)), "{error}");
    // Ownership the project cannot prove: the file belongs to another project
    // and nothing preserved was ever retained for it there.
    let error = producers
        .register_preserved_original(preserved_request(other_project, file, AssetRole::Historical, e1), &DocxRetainedManifestVerifier)
        .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    // A file that does not exist anywhere.
    let error = producers
        .register_preserved_original(preserved_request(project, Uuid::new_v4(), AssetRole::Historical, e1), &DocxRetainedManifestVerifier)
        .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    // A current epoch for a file that does not exist live.
    let error = producers
        .register_preserved_original(preserved_request(project, Uuid::new_v4(), AssetRole::Current, e1), &DocxRetainedManifestVerifier)
        .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    // DOCX v1: generation must equal the epoch; a revision epoch is refused.
    let mut request = preserved_request(project, file, AssetRole::Historical, e1);
    request.original_generation = Uuid::new_v4();
    let error = producers.register_preserved_original(request, &DocxRetainedManifestVerifier).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    let mut request = preserved_request(project, file, AssetRole::Historical, e1);
    request.document_epoch = DocumentEpoch::Revision(1);
    let error = producers.register_preserved_original(request, &DocxRetainedManifestVerifier).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    assert_eq!(dump_all(&conn, &CATALOG_TABLES), before);
    assert_eq!(listing(workspace.dir.path()), before_listing);

    // With the file live in the project, a historical epoch is retained; once
    // the file is deleted, another historical epoch may still be retained
    // because a preserved record proves the project's ownership, and no
    // current row is invented.
    producers
        .register_preserved_original(preserved_request(project, file, AssetRole::Historical, e1), &DocxRetainedManifestVerifier)
        .unwrap();
    conn.execute("DELETE FROM project_files WHERE id = ?", [file.to_string()]).unwrap();
    let e2 = Uuid::new_v4();
    producers
        .register_preserved_original(preserved_request(project, file, AssetRole::Historical, e2), &DocxRetainedManifestVerifier)
        .unwrap();
    assert_eq!(dump(&conn, "preserved_documents").len(), 2);
    let files: i64 = conn.query_row("SELECT COUNT(*) FROM project_files", [], |r| r.get(0)).unwrap();
    assert_eq!(files, 0);
    // But a current epoch for the deleted file is still refused.
    let error = producers
        .register_preserved_original(preserved_request(project, file, AssetRole::Current, Uuid::new_v4()), &DocxRetainedManifestVerifier)
        .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
}

#[test]
fn the_reserved_and_unknown_profiles_are_rejected_explicitly() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let project = insert_project(&conn);
    let file = insert_file(&conn, project);
    drop(conn);
    let producers = AssetProducers::new(&workspace.db, &workspace.store);
    let mut request = preserved_request(project, file, AssetRole::Current, Uuid::new_v4());
    request.format_profile = "sdlxliff12_preserved_v1".into();
    request.document_epoch = DocumentEpoch::Revision(1);
    let error = producers.register_preserved_original(request, &DocxRetainedManifestVerifier).unwrap_err();
    assert!(error.to_string().contains("reserved"), "{error}");
    let mut request = preserved_request(project, file, AssetRole::Current, Uuid::new_v4());
    request.format_profile = "docx_preserved_v2".into();
    let error = producers.register_preserved_original(request, &DocxRetainedManifestVerifier).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    let conn = workspace.db.get().unwrap();
    assert!(dump(&conn, "preserved_documents").is_empty());
    assert!(dump(&conn, "asset_versions").is_empty());
}

#[test]
fn preserved_original_bytes_are_verified_against_their_catalog_hash_on_read() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let project = insert_project(&conn);
    let file = insert_file(&conn, project);
    drop(conn);
    let producers = AssetProducers::new(&workspace.db, &workspace.store);
    let epoch = Uuid::new_v4();
    let record = producers
        .register_preserved_original(preserved_request(project, file, AssetRole::Current, epoch), &DocxRetainedManifestVerifier)
        .unwrap();
    let conn = workspace.db.get().unwrap();
    let version = AssetVersionRepository::new(&conn)
        .current("preserved_documents", record.record_id, AssetKind::PreservedDocumentOriginal)
        .unwrap()
        .unwrap();
    assert_eq!(workspace.store.read_verified(&version.storage_relative_path, &version.sha256, version.bytes as u64).unwrap(), SOURCE_GRAPH_DOCX);
    std::fs::write(workspace.dir.path().join(&version.storage_relative_path), b"corrupted").unwrap();
    let error = workspace.store.read_verified(&version.storage_relative_path, &version.sha256, version.bytes as u64).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Integrity(_)), "{error}");
}

// ---------------------------------------------------------------------------
// Zero-write guarantees of the producers
// ---------------------------------------------------------------------------

#[test]
fn a_producer_on_an_unknown_or_foreign_owner_writes_nothing() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let project = insert_project(&conn);
    let card = insert_card(&conn, project);
    drop(conn);
    let producers = AssetProducers::new(&workspace.db, &workspace.store);
    producers.adopt(card_owner(card), Some(AVATAR_A)).unwrap();
    let conn = workspace.db.get().unwrap();
    let before = dump_all(&conn, &CATALOG_TABLES);
    let before_listing = listing(workspace.dir.path());
    let error = producers.adopt(card_owner(Uuid::new_v4()), Some(AVATAR_B)).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    let error = producers.adopt(card_owner(card), Some(AVATAR_B)).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "adopt twice: {error}");
    let error = producers
        .update(card_owner(card), |_| Err(ArchiveStoreError::Validation("caller abort".into())))
        .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    let error = producers.transfer_card(card, Uuid::new_v4()).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "transfer to unlinked: {error}");
    let error = producers.grant_share(project, card).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "owner sharing its own card: {error}");
    let error = producers.revoke_share(Uuid::new_v4(), card).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "revoking a missing link: {error}");
    assert_eq!(dump_all(&conn, &CATALOG_TABLES), before);
    assert_eq!(listing(workspace.dir.path()), before_listing);
    let name: String = conn
        .query_row("SELECT name FROM character_cards WHERE id = ?", [card.to_string()], |r| r.get(0))
        .unwrap();
    assert_eq!(name, "Card");
}

#[test]
fn producers_require_a_workspace_with_a_lease_directory() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let project = insert_project(&conn);
    let card = insert_card(&conn, project);
    drop(conn);
    // The store for a file-backed database is rooted beside it.
    let derived = AssetStore::for_database(&workspace.db);
    assert_eq!(derived.data_dir(), workspace.dir.path());
    let producers = AssetProducers::new(&workspace.db, &derived);
    producers.adopt(card_owner(card), Some(AVATAR_A)).unwrap();
    let mut conn = workspace.db.get().unwrap();
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).unwrap();
    let _lease = AssetCatalogLease::acquire(&tx, &workspace.store, project).unwrap();
    assert!(workspace.dir.path().join("assets").join(project.to_string()).is_dir());
}

/// A card row edited outside the producers leaves its chains behind the live
/// row, and the next producer reconciles them. It does so under the lease it
/// already holds: taking the project's lease a second time is refused by the
/// first hold, which used to fail the producer with `LeaseHeld`. Covered here
/// for the three callers: an ordinary producer, `revoke_share` and
/// `transfer_card`.
#[test]
fn a_row_edited_outside_the_producers_is_reconciled_under_the_lease_already_held() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let q = insert_project(&conn);
    let p = insert_project(&conn);
    let card = insert_card(&conn, q);
    drop(conn);
    let producers = AssetProducers::new(&workspace.db, &workspace.store);
    producers.adopt(card_owner(card), Some(AVATAR_A)).unwrap();
    producers.grant_share(p, card).unwrap();
    let drift = |name: &str| {
        workspace
            .db
            .get()
            .unwrap()
            .execute("UPDATE character_cards SET name = ?1 WHERE id = ?2", rusqlite::params![name, card.to_string()])
            .unwrap();
    };

    // An ordinary producer: the owner's chain and the linked project's.
    drift("edited elsewhere once");
    producers.update(card_owner(card), |_| Ok(())).unwrap();

    // Unsharing: the linked project's chain, under that project's lease.
    drift("edited elsewhere twice");
    producers.revoke_share(p, card).unwrap();

    // Transfer: the new owner's chain, under the new owner's lease.
    producers.grant_share(p, card).unwrap();
    drift("edited elsewhere a third time");
    producers.transfer_card(card, p).unwrap();

    let conn = workspace.db.get().unwrap();
    for project in [q, p] {
        assert_well_formed_chain(&chain(&conn, project, card_owner(card)));
    }
    let owner: String = conn
        .query_row("SELECT project_id FROM character_cards WHERE id = ?", [card.to_string()], |r| r.get(0))
        .unwrap();
    assert_eq!(owner, p.to_string());
}
