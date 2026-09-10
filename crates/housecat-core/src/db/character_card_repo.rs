//! Character card repository: cards, revisions, speaker links and the rework queue

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension, Row};
use uuid::Uuid;

use crate::models::{
    speaker_from_resname, CharacterCard, CharacterCardData, CharacterCardRevision, ReworkAssignee,
    ReworkRequest, ReworkStatus, SegmentMetadata, SpeakerMapping, StaleSegment,
};

use super::{Database, DbResult};

pub struct CharacterCardRepository<'a> {
    db: &'a Database,
}

impl<'a> CharacterCardRepository<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    // =========================================================
    // Cards
    // =========================================================

    /// Insert a card and its first revision
    pub fn create_card(&self, card: &CharacterCard) -> DbResult<()> {
        let mut conn = self.db.get()?;
        let tx = conn.transaction()?;
        let data = serde_json::to_string(&card.data).unwrap_or_else(|_| "{}".to_string());
        tx.execute(
            r#"
            INSERT INTO character_cards
            (id, project_id, name, data, avatar_path, revision, created_at, modified_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                card.id.to_string(),
                card.project_id.to_string(),
                card.data.name,
                data,
                card.avatar_path,
                card.revision,
                card.created_at.to_rfc3339(),
                card.modified_at.to_rfc3339(),
            ],
        )?;
        tx.execute(
            "INSERT INTO character_card_revisions (card_id, revision, data, note, created_at)
             VALUES (?, ?, ?, NULL, ?)",
            params![
                card.id.to_string(),
                card.revision,
                data,
                card.created_at.to_rfc3339(),
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn get_card(&self, id: &Uuid) -> DbResult<Option<CharacterCard>> {
        let conn = self.db.get()?;
        Self::card_on(&conn, id)
    }

    /// Card lookup on an existing connection.
    ///
    /// The pool can be as small as one connection, so nothing in this module may
    /// take a second connection while holding one.
    fn card_on(conn: &Connection, id: &Uuid) -> DbResult<Option<CharacterCard>> {
        let card = conn
            .query_row(
                "SELECT * FROM character_cards WHERE id = ?",
                [id.to_string()],
                Self::row_to_card,
            )
            .optional()?;
        Ok(card)
    }

    /// Return a card only when it is visible from the active project.  A card
    /// may either be owned by the project or be explicitly linked to it.
    fn card_for_project_on(
        conn: &Connection,
        project_id: &Uuid,
        id: &Uuid,
    ) -> DbResult<Option<CharacterCard>> {
        let Some(card) = Self::card_on(conn, id)? else {
            return Ok(None);
        };
        if card.project_id == *project_id {
            return Ok(Some(card));
        }
        let linked: bool = conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM project_character_cards
                WHERE project_id = ? AND character_card_id = ?
            )",
            rusqlite::params![project_id.to_string(), id.to_string()],
            |row| row.get(0),
        )?;
        Ok(linked.then_some(card))
    }

    pub fn list_cards(&self, project_id: &Uuid) -> DbResult<Vec<CharacterCard>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT c.* FROM character_cards c
             WHERE c.project_id = ? OR EXISTS (
               SELECT 1 FROM project_character_cards pcc
               WHERE pcc.project_id = ? AND pcc.character_card_id = c.id
             ) ORDER BY c.name COLLATE NOCASE",
        )?;
        let cards = stmt
            .query_map(rusqlite::params![project_id.to_string(), project_id.to_string()], Self::row_to_card)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(cards)
    }

    /// Save an edited card, bumping its revision and recording a snapshot.
    ///
    /// This never touches segments or translations: bringing lines in line with
    /// the new revision is a separate, explicit action.
    pub fn save_card(
        &self,
        id: &Uuid,
        data: &CharacterCardData,
        avatar_path: Option<&str>,
        note: Option<&str>,
    ) -> DbResult<CharacterCard> {
        let mut conn = self.db.get()?;
        let tx = conn.transaction()?;

        let current: u32 = tx.query_row(
            "SELECT revision FROM character_cards WHERE id = ?",
            [id.to_string()],
            |row| row.get(0),
        )?;
        let revision = current + 1;
        let now = chrono::Utc::now();
        let json = serde_json::to_string(data).unwrap_or_else(|_| "{}".to_string());

        // The writes run inside the producer's edit closure so the card's
        // owner chain records the exact before and after of this save. A card
        // edited outside the producers leaves a gap every later producer has
        // to reconcile, and an archive cannot then show what changed.
        Self::record_card_update(&tx, &super::archive_store::AssetStore::for_database(self.db), id, |tx| {
            tx.execute(
                "UPDATE character_cards
                 SET name = ?, data = ?, avatar_path = ?, revision = ?, modified_at = ?
                 WHERE id = ?",
                params![
                    data.name,
                    json,
                    avatar_path,
                    revision,
                    now.to_rfc3339(),
                    id.to_string(),
                ],
            )?;
            tx.execute(
                "INSERT INTO character_card_revisions (card_id, revision, data, note, created_at)
                 VALUES (?, ?, ?, ?, ?)",
                params![id.to_string(), revision, json, note, now.to_rfc3339()],
            )?;
            Ok(())
        })?;
        let saved = Self::card_on(&tx, id)?.ok_or(super::DbError::NotInitialized)?;
        tx.commit()?;

        Ok(saved)
    }

    /// Record an ordinary card edit in the card's owner chain.
    ///
    /// A card edited outside the producers leaves a gap every later producer
    /// has to reconcile, and an archive cannot show what changed. The rows are
    /// already written when this runs, so the producer's own edit closure has
    /// nothing left to do — it captures the before and after around them.
    fn record_card_update(
        tx: &Connection,
        store: &super::archive_store::AssetStore,
        id: &Uuid,
        edit: impl FnOnce(&Connection) -> crate::db::archive_store::ArchiveStoreResult<()>,
    ) -> DbResult<()> {
        let owner = crate::services::assets::OwnerRef {
            table: super::archive_store::OwnerTable::CharacterCards,
            id: *id,
        };
        // A card that predates the asset catalog has no chain; adopting it here
        // records its pre-edit state as the chain's opening fact.
        crate::services::assets::adopt_owner_if_new_in_tx(tx, store, owner)
            .map_err(|error| super::DbError::Validation(error.to_string()))?;
        crate::services::assets::update_owner_in_tx(tx, store, owner, edit)
            .map(|_| ())
            .map_err(|error| super::DbError::Validation(error.to_string()))
    }

    /// Save a card through an active project context.  Shared cards retain a
    /// single global revision history, but the caller must prove that the
    /// card is visible from this project before editing it.
    pub fn save_card_for_project(
        &self,
        project_id: &Uuid,
        id: &Uuid,
        data: &CharacterCardData,
        avatar_path: Option<&str>,
        note: Option<&str>,
    ) -> DbResult<CharacterCard> {
        let mut conn = self.db.get()?;
        let tx = conn.transaction()?;
        let Some(_visible) = Self::card_for_project_on(&tx, project_id, id)? else {
            return Err(super::DbError::Validation(
                "That character card is not available in the active project".to_string(),
            ));
        };

        let current: u32 = tx.query_row(
            "SELECT revision FROM character_cards WHERE id = ?",
            [id.to_string()],
            |row| row.get(0),
        )?;
        let revision = current.saturating_add(1);
        let now = chrono::Utc::now();
        let json = serde_json::to_string(data).unwrap_or_else(|_| "{}".to_string());

        Self::record_card_update(&tx, &super::archive_store::AssetStore::for_database(self.db), id, |tx| {
            tx.execute(
                "UPDATE character_cards
                 SET name = ?, data = ?, avatar_path = ?, revision = ?, modified_at = ?
                 WHERE id = ?",
                params![
                    data.name,
                    json,
                    avatar_path,
                    revision,
                    now.to_rfc3339(),
                    id.to_string(),
                ],
            )?;
            tx.execute(
                "INSERT INTO character_card_revisions (card_id, revision, data, note, created_at)
                 VALUES (?, ?, ?, ?, ?)",
                params![id.to_string(), revision, json, note, now.to_rfc3339()],
            )?;
            Ok(())
        })?;
        let saved = Self::card_on(&tx, id)?.ok_or(super::DbError::NotInitialized)?;
        tx.commit()?;
        Ok(saved)
    }

    /// Share a card owned by another project with `project_id`.
    ///
    /// This is the share-grant producer the archive contract was missing:
    /// the link row and the `share false/true` event on the project's chain
    /// for the card are written in one transaction (archive contract,
    /// "Ordinary historical source/avatar retention"). The owner cannot
    /// share its own card, and an existing link is refused rather than
    /// recorded twice.
    pub fn link_card_to_project(&self, project_id: &Uuid, id: &Uuid) -> DbResult<()> {
        let mut conn = self.db.get()?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let store = super::archive_store::AssetStore::for_database(self.db);
        crate::services::assets::grant_share_in_tx(&tx, &store, *project_id, *id)
            .map_err(|e| super::DbError::Validation(e.to_string()))?;
        tx.commit()?;
        Ok(())
    }

    /// Remove a shared card from one project without touching its owner or any
    /// other project's state.
    ///
    /// The link removal is recorded as a `share true/false` event on the
    /// project's chain for the card; a link that predates the catalog opens
    /// that chain with `adopt true/true` first. The rest of the unlink
    /// (speaker links, rework requests) is unchanged.
    pub fn unlink_card_from_project(&self, project_id: &Uuid, id: &Uuid) -> DbResult<()> {
        let mut conn = self.db.get()?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let Some(card) = Self::card_for_project_on(&tx, project_id, id)? else {
            return Err(super::DbError::Validation(
                "That character card is not available in the active project".to_string(),
            ));
        };

        if card.project_id == *project_id {
            return Err(super::DbError::Validation(
                "The owning project cannot unlink its character card".to_string(),
            ));
        }

        let store = super::archive_store::AssetStore::for_database(self.db);
        crate::services::assets::revoke_share_in_tx(&tx, &store, *project_id, *id).map_err(|e| {
            super::DbError::Validation(format!(
                "That character card is not linked to the active project: {e}"
            ))
        })?;
        tx.execute(
            "DELETE FROM speaker_card_links WHERE project_id = ? AND card_id = ?",
            params![project_id.to_string(), id.to_string()],
        )?;
        tx.execute(
            "DELETE FROM rework_requests WHERE project_id = ? AND card_id = ?",
            params![project_id.to_string(), id.to_string()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Delete a card and every dependent row, but only when the supplied
    /// project is the card's owner.
    pub fn delete_card_globally(&self, owner_project_id: &Uuid, id: &Uuid) -> DbResult<()> {
        let mut conn = self.db.get()?;
        let tx = conn.transaction()?;
        let Some(card) = Self::card_on(&tx, id)? else {
            return Err(super::DbError::Validation(
                "That character card does not exist".to_string(),
            ));
        };
        if card.project_id != *owner_project_id {
            return Err(super::DbError::Validation(
                "Only the owning project can delete a character card globally".to_string(),
            ));
        }

        // The delete producer removes the row and closes the card's chain,
        // retaining every asset generation as history.
        let store = super::archive_store::AssetStore::for_database(self.db);
        let owner = crate::services::assets::OwnerRef {
            table: super::archive_store::OwnerTable::CharacterCards,
            id: *id,
        };
        crate::services::assets::adopt_owner_if_new_in_tx(&tx, &store, owner)
            .map_err(|error| super::DbError::Validation(error.to_string()))?;
        crate::services::assets::delete_owner_in_tx(&tx, &store, owner)
            .map_err(|error| super::DbError::Validation(error.to_string()))?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_revisions(&self, card_id: &Uuid) -> DbResult<Vec<CharacterCardRevision>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT * FROM character_card_revisions WHERE card_id = ? ORDER BY revision DESC",
        )?;
        let revisions = stmt
            .query_map([card_id.to_string()], |row| {
                Ok(CharacterCardRevision {
                    card_id: parse_uuid(row, "card_id")?,
                    revision: row.get::<_, i64>("revision")? as u32,
                    data: serde_json::from_str(&row.get::<_, String>("data")?)
                        .unwrap_or_default(),
                    note: row.get("note")?,
                    created_at: crate::db::parse_datetime(&row.get::<_, String>("created_at")?),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(revisions)
    }

    // =========================================================
    // Speakers
    // =========================================================

    /// Speaker tags present in a project's segments, with their card links.
    ///
    /// Speakers come from parser-provided context (the Lua parser's
    /// `{SPEAKER, file.moon}` comments), so this reflects the imported script
    /// rather than anything the user has to enter by hand.
    pub fn list_speakers(&self, project_id: &Uuid) -> DbResult<Vec<SpeakerMapping>> {
        let conn = self.db.get()?;
        let mut stmt =
            conn.prepare("SELECT metadata FROM segments WHERE project_id = ?")?;
        let metadata_rows = stmt
            .query_map([project_id.to_string()], |row| {
                row.get::<_, Option<String>>("metadata")
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut counts: HashMap<String, u32> = HashMap::new();
        for raw in metadata_rows.into_iter().flatten() {
            let metadata: SegmentMetadata = match serde_json::from_str(&raw) {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };
            if let Some(speaker) = metadata.resname.as_deref().and_then(speaker_from_resname) {
                *counts.entry(speaker).or_insert(0) += 1;
            }
        }

        let links = Self::speaker_links_on(&conn, project_id)?;
        let mut speakers: Vec<SpeakerMapping> = counts
            .into_iter()
            .map(|(speaker, segment_count)| SpeakerMapping {
                project_id: *project_id,
                card_id: links.get(&speaker).copied(),
                speaker,
                segment_count,
            })
            .collect();
        speakers.sort_by(|a, b| {
            b.segment_count
                .cmp(&a.segment_count)
                .then_with(|| a.speaker.cmp(&b.speaker))
        });
        Ok(speakers)
    }

    /// Link a speaker tag to a card, or clear the link when `card_id` is None
    pub fn set_speaker_link(
        &self,
        project_id: &Uuid,
        speaker: &str,
        card_id: Option<&Uuid>,
    ) -> DbResult<()> {
        let conn = self.db.get()?;
        match card_id {
            Some(card_id) => {
                // Keep the visibility check in the same write statement as
                // the upsert.  An unlink transaction can therefore win the
                // interleaving and make this a no-op, instead of a stale
                // pre-check recreating a relation after unlink commits.
                let changed = conn.execute(
                    "INSERT INTO speaker_card_links (project_id, speaker, card_id)
                     SELECT ?, ?, ?
                     WHERE EXISTS (
                         SELECT 1 FROM character_cards
                         WHERE id = ? AND project_id = ?
                     ) OR EXISTS (
                         SELECT 1 FROM project_character_cards
                         WHERE project_id = ? AND character_card_id = ?
                     )
                     ON CONFLICT(project_id, speaker) DO UPDATE SET card_id = excluded.card_id",
                    params![
                        project_id.to_string(),
                        speaker,
                        card_id.to_string(),
                        card_id.to_string(),
                        project_id.to_string(),
                        project_id.to_string(),
                        card_id.to_string(),
                    ],
                )?;
                if changed == 0 {
                    return Err(super::DbError::Validation(
                        "That character card is not available in the active project".to_string(),
                    ));
                }
            }
            None => {
                conn.execute(
                    "DELETE FROM speaker_card_links WHERE project_id = ? AND speaker = ?",
                    params![project_id.to_string(), speaker],
                )?;
            }
        }
        Ok(())
    }

    fn speaker_links_on(
        conn: &Connection,
        project_id: &Uuid,
    ) -> DbResult<HashMap<String, Uuid>> {
        let mut stmt = conn
            .prepare("SELECT speaker, card_id FROM speaker_card_links WHERE project_id = ?")?;
        let links = stmt
            .query_map([project_id.to_string()], |row| {
                Ok((row.get::<_, String>("speaker")?, parse_uuid(row, "card_id")?))
            })?
            .collect::<Result<HashMap<_, _>, _>>()?;
        Ok(links)
    }

    /// The card mapped to a segment's speaker, if any
    pub fn card_for_segment(&self, segment_id: &Uuid) -> DbResult<Option<CharacterCard>> {
        let conn = self.db.get()?;
        let segment: Option<(String, Option<String>)> = conn
            .query_row(
                "SELECT project_id, metadata FROM segments WHERE id = ?",
                [segment_id.to_string()],
                |row| Ok((row.get("project_id")?, row.get("metadata")?)),
            )
            .optional()?;
        let Some((project_id, metadata)) = segment else {
            return Ok(None);
        };
        let Ok(project_id) = Uuid::parse_str(&project_id) else {
            return Ok(None);
        };
        let speaker = metadata
            .and_then(|raw| serde_json::from_str::<SegmentMetadata>(&raw).ok())
            .and_then(|metadata| metadata.resname)
            .as_deref()
            .and_then(speaker_from_resname);
        let Some(speaker) = speaker else {
            return Ok(None);
        };

        match Self::speaker_links_on(&conn, &project_id)?.get(&speaker) {
            Some(card_id) => Self::card_on(&conn, card_id),
            None => Ok(None),
        }
    }

    // =========================================================
    // Stale lines and rework requests
    // =========================================================

    /// Translated lines by this card's character that were last edited before
    /// the card's current revision was saved.
    pub fn list_stale_segments(&self, card_id: &Uuid) -> DbResult<Vec<StaleSegment>> {
        let conn = self.db.get()?;
        let Some(card) = Self::card_on(&conn, card_id)? else {
            return Ok(Vec::new());
        };
        let speakers: Vec<String> = Self::speaker_links_on(&conn, &card.project_id)?
            .into_iter()
            .filter(|(_, id)| id == card_id)
            .map(|(speaker, _)| speaker)
            .collect();
        if speakers.is_empty() {
            return Ok(Vec::new());
        }

        let mut stmt = conn.prepare(
            "SELECT id, idx, source, target, metadata, modified_at
             FROM segments
             WHERE project_id = ? AND target != '' AND modified_at < ?
             ORDER BY CAST(idx AS INTEGER)",
        )?;
        let rows = stmt
            .query_map(
                params![card.project_id.to_string(), card.modified_at.to_rfc3339()],
                |row| {
                    let metadata: Option<SegmentMetadata> = row
                        .get::<_, Option<String>>("metadata")?
                        .and_then(|raw| serde_json::from_str(&raw).ok());
                    let speaker = metadata
                        .and_then(|metadata| metadata.resname)
                        .as_deref()
                        .and_then(speaker_from_resname);
                    Ok((
                        StaleSegment {
                            segment_id: parse_uuid(row, "id")?,
                            index: row.get::<_, i64>("idx")? as u32,
                            source: row.get("source")?,
                            target: row.get("target")?,
                            speaker: speaker.clone().unwrap_or_default(),
                            modified_at: crate::db::parse_datetime(
                                &row.get::<_, String>("modified_at")?,
                            ),
                        },
                        speaker,
                    ))
                },
            )?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(rows
            .into_iter()
            .filter(|(_, speaker)| {
                speaker
                    .as_ref()
                    .is_some_and(|speaker| speakers.contains(speaker))
            })
            .map(|(segment, _)| segment)
            .collect())
    }

    /// List stale lines using the active project for all scope checks.  This
    /// matters for a shared card: each project has its own speaker links and
    /// translated segments even though the card revision is global.
    pub fn list_stale_segments_for_project(
        &self,
        project_id: &Uuid,
        card_id: &Uuid,
    ) -> DbResult<Vec<StaleSegment>> {
        let conn = self.db.get()?;
        let Some(card) = Self::card_for_project_on(&conn, project_id, card_id)? else {
            return Err(super::DbError::Validation(
                "That character card is not available in the active project".to_string(),
            ));
        };
        let speakers: Vec<String> = Self::speaker_links_on(&conn, project_id)?
            .into_iter()
            .filter(|(_, id)| id == card_id)
            .map(|(speaker, _)| speaker)
            .collect();
        if speakers.is_empty() {
            return Ok(Vec::new());
        }

        let mut stmt = conn.prepare(
            "SELECT id, idx, source, target, metadata, modified_at
             FROM segments
             WHERE project_id = ? AND target != '' AND modified_at < ?
             ORDER BY CAST(idx AS INTEGER)",
        )?;
        let rows = stmt
            .query_map(
                params![project_id.to_string(), card.modified_at.to_rfc3339()],
                |row| {
                    let metadata: Option<SegmentMetadata> = row
                        .get::<_, Option<String>>("metadata")?
                        .and_then(|raw| serde_json::from_str(&raw).ok());
                    let speaker = metadata
                        .and_then(|metadata| metadata.resname)
                        .as_deref()
                        .and_then(speaker_from_resname);
                    Ok((
                        StaleSegment {
                            segment_id: parse_uuid(row, "id")?,
                            index: row.get::<_, i64>("idx")? as u32,
                            source: row.get("source")?,
                            target: row.get("target")?,
                            speaker: speaker.clone().unwrap_or_default(),
                            modified_at: crate::db::parse_datetime(
                                &row.get::<_, String>("modified_at")?,
                            ),
                        },
                        speaker,
                    ))
                },
            )?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(rows
            .into_iter()
            .filter(|(_, speaker)| {
                speaker
                    .as_ref()
                    .is_some_and(|speaker| speakers.contains(speaker))
            })
            .map(|(segment, _)| segment)
            .collect())
    }

    /// Queue lines for rework against a card revision. Caller-driven only.
    ///
    /// Returns the number of requests created; segments that already have an
    /// open request for this card are skipped.
    pub fn create_rework_requests(
        &self,
        card_id: &Uuid,
        segment_ids: &[Uuid],
        note: Option<&str>,
    ) -> DbResult<u32> {
        let mut conn = self.db.get()?;
        let tx = conn.transaction()?;
        let Some(card) = Self::card_on(&tx, card_id)? else {
            return Ok(0);
        };
        let now = chrono::Utc::now().to_rfc3339();
        let mut created = 0;
        for segment_id in segment_ids {
            let rows = tx.execute(
                "INSERT OR IGNORE INTO rework_requests
                 (id, project_id, segment_id, card_id, card_revision, status, assignee, note, created_at)
                 VALUES (?, ?, ?, ?, ?, 'pending', 'unassigned', ?, ?)",
                params![
                    Uuid::new_v4().to_string(),
                    card.project_id.to_string(),
                    segment_id.to_string(),
                    card_id.to_string(),
                    card.revision,
                    note,
                    now,
                ],
            )?;
            created += rows as u32;
        }
        tx.commit()?;
        Ok(created)
    }

    /// Queue requests in the active project.  Every segment is checked before
    /// insertion so a request can never smuggle a foreign project's segment
    /// into the queue, and the request's project is always the active one.
    pub fn create_rework_requests_for_project(
        &self,
        project_id: &Uuid,
        card_id: &Uuid,
        segment_ids: &[Uuid],
        note: Option<&str>,
    ) -> DbResult<u32> {
        let mut conn = self.db.get()?;
        let tx = conn.transaction()?;
        let Some(card) = Self::card_for_project_on(&tx, project_id, card_id)? else {
            return Err(super::DbError::Validation(
                "That character card is not available in the active project".to_string(),
            ));
        };

        for segment_id in segment_ids {
            let segment: Option<(Option<String>, String, String)> = tx
                .query_row(
                    "SELECT metadata, target, modified_at FROM segments
                     WHERE id = ? AND project_id = ?",
                    params![segment_id.to_string(), project_id.to_string()],
                    |row| Ok((row.get("metadata")?, row.get("target")?, row.get("modified_at")?)),
                )
                .optional()?;
            let Some((metadata, target, modified_at)) = segment else {
                return Err(super::DbError::Validation(
                    "Every rework segment must belong to the active project".to_string(),
                ));
            };
            if target.trim().is_empty()
                || crate::db::parse_datetime(&modified_at) >= card.modified_at
            {
                return Err(super::DbError::Validation(
                    "Every rework segment must be stale for the current character card".to_string(),
                ));
            }
            let speaker = metadata
                .as_deref()
                .and_then(|raw| serde_json::from_str::<SegmentMetadata>(raw).ok())
                .and_then(|metadata| metadata.resname)
                .and_then(|resname| speaker_from_resname(&resname))
                .ok_or_else(|| {
                    super::DbError::Validation(
                        "Every rework segment must have a speaker linked to this card".to_string(),
                    )
                })?;
            let linked: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM speaker_card_links
                     WHERE project_id = ? AND speaker = ? AND card_id = ?",
                    params![project_id.to_string(), speaker, card_id.to_string()],
                    |row| row.get(0),
                )
                .optional()?;
            if linked.is_none() {
                return Err(super::DbError::Validation(
                    "Every rework segment must have a speaker linked to this card".to_string(),
                ));
            }
        }

        let now = chrono::Utc::now().to_rfc3339();
        let mut created = 0;
        for segment_id in segment_ids {
            let rows = tx.execute(
                "INSERT OR IGNORE INTO rework_requests
                 (id, project_id, segment_id, card_id, card_revision, status, assignee, note, created_at)
                 VALUES (?, ?, ?, ?, ?, 'pending', 'unassigned', ?, ?)",
                params![
                    Uuid::new_v4().to_string(),
                    project_id.to_string(),
                    segment_id.to_string(),
                    card_id.to_string(),
                    card.revision,
                    note,
                    now,
                ],
            )?;
            created += rows as u32;
        }
        tx.commit()?;
        Ok(created)
    }

    pub fn list_rework_requests(
        &self,
        project_id: &Uuid,
        status: Option<ReworkStatus>,
    ) -> DbResult<Vec<ReworkRequest>> {
        let conn = self.db.get()?;
        match status {
            Some(status) => {
                let mut stmt = conn.prepare(
                    "SELECT * FROM rework_requests
                     WHERE project_id = ? AND status = ? ORDER BY created_at DESC",
                )?;
                let requests = stmt
                    .query_map(
                        params![project_id.to_string(), status.as_str()],
                        Self::row_to_rework,
                    )?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(requests)
            }
            None => {
                let mut stmt = conn.prepare(
                    "SELECT * FROM rework_requests WHERE project_id = ? ORDER BY created_at DESC",
                )?;
                let requests = stmt
                    .query_map([project_id.to_string()], Self::row_to_rework)?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(requests)
            }
        }
    }

    /// Count of open (pending or in-progress) requests for a project
    pub fn open_rework_count(&self, project_id: &Uuid) -> DbResult<u32> {
        let conn = self.db.get()?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM rework_requests
             WHERE project_id = ? AND status IN ('pending', 'in_progress')",
            [project_id.to_string()],
            |row| row.get(0),
        )?;
        Ok(count as u32)
    }

    pub fn update_rework_request(
        &self,
        id: &Uuid,
        status: ReworkStatus,
        assignee: ReworkAssignee,
    ) -> DbResult<()> {
        let conn = self.db.get()?;
        let resolved_at = match status {
            ReworkStatus::Done | ReworkStatus::Dismissed => {
                Some(chrono::Utc::now().to_rfc3339())
            }
            _ => None,
        };
        conn.execute(
            "UPDATE rework_requests SET status = ?, assignee = ?, resolved_at = ? WHERE id = ?",
            params![
                status.as_str(),
                assignee.as_str(),
                resolved_at,
                id.to_string()
            ],
        )?;
        Ok(())
    }

    pub fn update_rework_request_patch(
        &self,
        id: &Uuid,
        status: Option<ReworkStatus>,
        assignee: Option<ReworkAssignee>,
    ) -> DbResult<()> {
        let conn = self.db.get()?;
        if status.is_none() {
            if let Some(assignee) = assignee {
                conn.execute(
                    "UPDATE rework_requests SET assignee = ? WHERE id = ?",
                    params![assignee.as_str(), id.to_string()],
                )?;
            }
            return Ok(());
        }
        let Some(status) = status else {
            return Ok(());
        };
        let resolved_at = match status {
            ReworkStatus::Done | ReworkStatus::Dismissed => {
                Some(chrono::Utc::now().to_rfc3339())
            }
            _ => None,
        };
        conn.execute(
            "UPDATE rework_requests
             SET status = ?, assignee = COALESCE(?, assignee), resolved_at = ?
             WHERE id = ?",
            params![
                status.as_str(),
                assignee.map(|value| value.as_str()),
                resolved_at,
                id.to_string()
            ],
        )?;
        Ok(())
    }

    // =========================================================
    // Row mapping
    // =========================================================

    fn row_to_card(row: &Row) -> rusqlite::Result<CharacterCard> {
        Ok(CharacterCard {
            id: parse_uuid(row, "id")?,
            project_id: parse_uuid(row, "project_id")?,
            data: serde_json::from_str(&row.get::<_, String>("data")?).unwrap_or_default(),
            avatar_path: row.get("avatar_path")?,
            revision: row.get::<_, i64>("revision")? as u32,
            created_at: crate::db::parse_datetime(&row.get::<_, String>("created_at")?),
            modified_at: crate::db::parse_datetime(&row.get::<_, String>("modified_at")?),
        })
    }

    fn row_to_rework(row: &Row) -> rusqlite::Result<ReworkRequest> {
        Ok(ReworkRequest {
            id: parse_uuid(row, "id")?,
            project_id: parse_uuid(row, "project_id")?,
            segment_id: parse_uuid(row, "segment_id")?,
            card_id: parse_uuid(row, "card_id")?,
            card_revision: row.get::<_, i64>("card_revision")? as u32,
            status: ReworkStatus::parse(&row.get::<_, String>("status")?)
                .unwrap_or(ReworkStatus::Pending),
            assignee: ReworkAssignee::parse(&row.get::<_, String>("assignee")?)
                .unwrap_or(ReworkAssignee::Unassigned),
            note: row.get("note")?,
            created_at: crate::db::parse_datetime(&row.get::<_, String>("created_at")?),
            resolved_at: crate::db::parse_datetime_opt(
                row.get::<_, Option<String>>("resolved_at")?.as_deref(),
            ),
        })
    }
}

fn parse_uuid(row: &Row, column: &str) -> rusqlite::Result<Uuid> {
    let raw: String = row.get(column)?;
    Uuid::parse_str(&raw).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Segment, SegmentStatus};

    fn setup() -> (Database, Uuid) {
        let db = Database::in_memory().unwrap();
        let project_id = Uuid::new_v4();
        let file_id = Uuid::new_v4();
        {
            let conn = db.get().unwrap();
            conn.execute(
                "INSERT INTO projects (id, name, source_lang, target_lang, path, settings)
                 VALUES (?, 'LocJAM', 'en', 'ja', '/tmp/locjam', '{}')",
                [project_id.to_string()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO project_files (id, project_id, filename, format, relative_path)
                 VALUES (?, ?, 'text_english.lua', 'lua', 'text_english.lua')",
                params![file_id.to_string(), project_id.to_string()],
            )
            .unwrap();
        }
        (db, project_id)
    }

    fn insert_segment(
        db: &Database,
        project_id: &Uuid,
        index: u32,
        target: &str,
        resname: Option<&str>,
        modified_at: &str,
    ) -> Uuid {
        let conn = db.get().unwrap();
        let file_id: String = conn
            .query_row(
                "SELECT id FROM project_files WHERE project_id = ?",
                [project_id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        let mut segment = Segment::new(
            Uuid::parse_str(&file_id).unwrap(),
            *project_id,
            index,
            format!("line {index}"),
        );
        segment.set_target(target.to_string());
        segment.status = SegmentStatus::Translated;
        segment.metadata.resname = resname.map(str::to_string);
        conn.execute(
            "INSERT INTO segments
             (id, file_id, project_id, idx, source, target, target_present, status, locked, staged, metadata, created_at, modified_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, 'translated', 0, 0, ?, ?, ?)",
            params![
                segment.id.to_string(),
                file_id,
                project_id.to_string(),
                index,
                segment.source,
                segment.target,
                segment.target_present,
                serde_json::to_string(&segment.metadata).unwrap(),
                modified_at,
                modified_at,
            ],
        )
        .unwrap();
        segment.id
    }

    fn card(project_id: &Uuid, name: &str) -> CharacterCard {
        CharacterCard::new(*project_id, name.to_string())
    }

    #[test]
    fn creating_a_card_records_its_first_revision() {
        let (db, project_id) = setup();
        let repo = CharacterCardRepository::new(&db);
        let card = card(&project_id, "Ines");

        repo.create_card(&card).unwrap();

        let stored = repo.get_card(&card.id).unwrap().unwrap();
        assert_eq!(stored.name(), "Ines");
        assert_eq!(stored.revision, 1);
        assert_eq!(repo.list_revisions(&card.id).unwrap().len(), 1);
        assert_eq!(repo.list_cards(&project_id).unwrap().len(), 1);
    }

    /// Packet L00-02, item 7: the ordinary card paths record themselves in the
    /// card's owner chain. A card edited or deleted outside the producers
    /// leaves a gap every later producer has to reconcile, and an archive
    /// cannot show what changed.
    #[test]
    fn ordinary_card_edits_and_deletion_are_recorded_in_the_owner_chain() {
        let (db, project_id) = setup();
        let repo = CharacterCardRepository::new(&db);
        let card = card(&project_id, "Ines");
        repo.create_card(&card).unwrap();

        let actions = |card_id: &Uuid| -> Vec<String> {
            let conn = db.get().unwrap();
            let mut statement = conn
                .prepare("SELECT action FROM asset_owner_events WHERE owner_row_id = ? ORDER BY sequence")
                .unwrap();
            let rows = statement
                .query_map([card_id.to_string()], |row| row.get::<_, String>(0))
                .unwrap()
                .map(Result::unwrap)
                .collect::<Vec<_>>();
            rows
        };

        // A card that predates the catalog opens its chain at its first edit,
        // with the pre-edit state as the opening fact.
        let edited = CharacterCardData { name: "Ines".to_string(), personality: "brusque".to_string(), ..Default::default() };
        repo.save_card(&card.id, &edited, None, Some("tightened her voice")).unwrap();
        assert_eq!(actions(&card.id), vec!["adopt", "update"]);

        // A second edit appends one more update, not another adopt.
        let again = CharacterCardData { name: "Ines".to_string(), personality: "warmer".to_string(), ..Default::default() };
        repo.save_card(&card.id, &again, None, None).unwrap();
        assert_eq!(actions(&card.id), vec!["adopt", "update", "update"]);

        // The before/after of the last edit are exactly the two texts.
        let conn = db.get().unwrap();
        let (before, after): (String, String) = conn
            .query_row(
                "SELECT before_row, after_row FROM asset_owner_events WHERE owner_row_id = ? ORDER BY sequence DESC LIMIT 1",
                [card.id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert!(before.contains("brusque"), "{before}");
        assert!(after.contains("warmer"), "{after}");
        drop(conn);

        // Deleting closes the chain and retains every event.
        repo.delete_card_globally(&project_id, &card.id).unwrap();
        assert_eq!(actions(&card.id), vec!["adopt", "update", "update", "delete"]);
        assert!(repo.get_card(&card.id).unwrap().is_none());
    }

    #[test]
    fn saving_bumps_the_revision_and_snapshots_the_previous_text() {
        let (db, project_id) = setup();
        let repo = CharacterCardRepository::new(&db);
        let card = card(&project_id, "Ines");
        repo.create_card(&card).unwrap();

        let edited = CharacterCardData {
            name: "Ines".to_string(),
            personality: "brusque".to_string(),
            ..Default::default()
        };
        let saved = repo
            .save_card(&card.id, &edited, None, Some("tightened her voice"))
            .unwrap();

        assert_eq!(saved.revision, 2);
        assert_eq!(saved.data.personality, "brusque");
        let revisions = repo.list_revisions(&card.id).unwrap();
        assert_eq!(revisions.len(), 2);
        assert_eq!(revisions[0].revision, 2);
        assert_eq!(revisions[0].note.as_deref(), Some("tightened her voice"));
        assert_eq!(revisions[1].data.personality, "");
    }

    #[test]
    fn speakers_are_derived_from_segment_context_and_counted() {
        let (db, project_id) = setup();
        let repo = CharacterCardRepository::new(&db);
        insert_segment(&db, &project_id, 1, "", Some("INES, rooms/hall.moon"), "2026-01-01T00:00:00Z");
        insert_segment(&db, &project_id, 2, "", Some("INES, rooms/present.moon"), "2026-01-01T00:00:00Z");
        insert_segment(&db, &project_id, 3, "", Some("MARCO, rooms/hall.moon"), "2026-01-01T00:00:00Z");
        insert_segment(&db, &project_id, 4, "", None, "2026-01-01T00:00:00Z");

        let speakers = repo.list_speakers(&project_id).unwrap();

        assert_eq!(speakers.len(), 2);
        assert_eq!(speakers[0].speaker, "INES");
        assert_eq!(speakers[0].segment_count, 2);
        assert!(speakers[0].card_id.is_none());
        assert_eq!(speakers[1].speaker, "MARCO");
    }

    #[test]
    fn linking_and_unlinking_a_speaker() {
        let (db, project_id) = setup();
        let repo = CharacterCardRepository::new(&db);
        let card = card(&project_id, "Ines");
        repo.create_card(&card).unwrap();
        let segment_id = insert_segment(
            &db,
            &project_id,
            1,
            "いや。",
            Some("INES, rooms/hall.moon"),
            "2026-01-01T00:00:00Z",
        );

        repo.set_speaker_link(&project_id, "INES", Some(&card.id))
            .unwrap();
        assert_eq!(
            repo.card_for_segment(&segment_id).unwrap().unwrap().id,
            card.id
        );
        assert_eq!(
            repo.list_speakers(&project_id).unwrap()[0].card_id,
            Some(card.id)
        );

        repo.set_speaker_link(&project_id, "INES", None).unwrap();
        assert!(repo.card_for_segment(&segment_id).unwrap().is_none());
    }

    #[test]
    fn stale_segments_are_this_characters_lines_edited_before_the_current_revision() {
        let (db, project_id) = setup();
        let repo = CharacterCardRepository::new(&db);
        let card = card(&project_id, "Ines");
        repo.create_card(&card).unwrap();
        repo.set_speaker_link(&project_id, "INES", Some(&card.id))
            .unwrap();
        let old = insert_segment(
            &db,
            &project_id,
            1,
            "いや。",
            Some("INES, rooms/hall.moon"),
            "2020-01-01T00:00:00Z",
        );
        // untranslated, so nothing to rework
        insert_segment(&db, &project_id, 2, "", Some("INES, rooms/hall.moon"), "2020-01-01T00:00:00Z");
        // another character
        insert_segment(&db, &project_id, 3, "やあ。", Some("MARCO, rooms/hall.moon"), "2020-01-01T00:00:00Z");

        repo.save_card(&card.id, &card.data, None, None).unwrap();
        let stale = repo.list_stale_segments(&card.id).unwrap();

        assert_eq!(stale.len(), 1);
        assert_eq!(stale[0].segment_id, old);
        assert_eq!(stale[0].speaker, "INES");
    }

    #[test]
    fn an_unmapped_card_has_no_stale_segments() {
        let (db, project_id) = setup();
        let repo = CharacterCardRepository::new(&db);
        let card = card(&project_id, "Ines");
        repo.create_card(&card).unwrap();
        insert_segment(&db, &project_id, 1, "いや。", Some("INES, rooms/hall.moon"), "2020-01-01T00:00:00Z");

        assert!(repo.list_stale_segments(&card.id).unwrap().is_empty());
    }

    #[test]
    fn rework_requests_are_created_once_per_segment_and_card() {
        let (db, project_id) = setup();
        let repo = CharacterCardRepository::new(&db);
        let card = card(&project_id, "Ines");
        repo.create_card(&card).unwrap();
        let segment_id = insert_segment(
            &db,
            &project_id,
            1,
            "いや。",
            Some("INES, rooms/hall.moon"),
            "2020-01-01T00:00:00Z",
        );

        let created = repo
            .create_rework_requests(&card.id, &[segment_id], Some("voice changed"))
            .unwrap();
        let again = repo
            .create_rework_requests(&card.id, &[segment_id], None)
            .unwrap();

        assert_eq!(created, 1);
        assert_eq!(again, 0);
        let requests = repo.list_rework_requests(&project_id, None).unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].status, ReworkStatus::Pending);
        assert_eq!(requests[0].assignee, ReworkAssignee::Unassigned);
        assert_eq!(requests[0].card_revision, 1);
        assert_eq!(repo.open_rework_count(&project_id).unwrap(), 1);
    }

    #[test]
    fn resolving_a_request_stamps_it_and_frees_the_segment() {
        let (db, project_id) = setup();
        let repo = CharacterCardRepository::new(&db);
        let card = card(&project_id, "Ines");
        repo.create_card(&card).unwrap();
        let segment_id = insert_segment(
            &db,
            &project_id,
            1,
            "いや。",
            Some("INES, rooms/hall.moon"),
            "2020-01-01T00:00:00Z",
        );
        repo.create_rework_requests(&card.id, &[segment_id], None)
            .unwrap();
        let request = repo.list_rework_requests(&project_id, None).unwrap()[0].clone();

        repo.update_rework_request(&request.id, ReworkStatus::Done, ReworkAssignee::Human)
            .unwrap();

        let done = repo
            .list_rework_requests(&project_id, Some(ReworkStatus::Done))
            .unwrap();
        assert_eq!(done.len(), 1);
        assert!(done[0].resolved_at.is_some());
        assert_eq!(done[0].assignee, ReworkAssignee::Human);
        assert_eq!(repo.open_rework_count(&project_id).unwrap(), 0);
        // a later card edit can queue the same line again
        assert_eq!(
            repo.create_rework_requests(&card.id, &[segment_id], None)
                .unwrap(),
            1
        );
    }

    #[test]
    fn partial_rework_updates_preserve_the_other_field() {
        let (db, project_id) = setup();
        let repo = CharacterCardRepository::new(&db);
        let card = card(&project_id, "Ines");
        repo.create_card(&card).unwrap();
        let segment_id = insert_segment(
            &db,
            &project_id,
            1,
            "いや。",
            Some("INES, rooms/hall.moon"),
            "2020-01-01T00:00:00Z",
        );
        repo.create_rework_requests(&card.id, &[segment_id], None)
            .unwrap();
        let request = repo.list_rework_requests(&project_id, None).unwrap()[0].clone();

        repo.update_rework_request_patch(&request.id, None, Some(ReworkAssignee::Ai))
            .unwrap();
        let assigned = repo.list_rework_requests(&project_id, None).unwrap()[0].clone();
        assert_eq!(assigned.status, ReworkStatus::Pending);
        assert_eq!(assigned.assignee, ReworkAssignee::Ai);

        repo.update_rework_request_patch(&request.id, Some(ReworkStatus::Done), None)
            .unwrap();
        let done = repo.list_rework_requests(&project_id, Some(ReworkStatus::Done)).unwrap()[0].clone();
        assert_eq!(done.assignee, ReworkAssignee::Ai);
        assert!(done.resolved_at.is_some());
    }

    #[test]
    fn deleting_a_card_removes_its_revisions_links_and_requests() {
        let (db, project_id) = setup();
        let repo = CharacterCardRepository::new(&db);
        let card = card(&project_id, "Ines");
        repo.create_card(&card).unwrap();
        repo.set_speaker_link(&project_id, "INES", Some(&card.id))
            .unwrap();
        let segment_id = insert_segment(
            &db,
            &project_id,
            1,
            "いや。",
            Some("INES, rooms/hall.moon"),
            "2020-01-01T00:00:00Z",
        );
        repo.create_rework_requests(&card.id, &[segment_id], None)
            .unwrap();

        repo.delete_card_globally(&project_id, &card.id).unwrap();

        assert!(repo.get_card(&card.id).unwrap().is_none());
        assert!(repo.list_revisions(&card.id).unwrap().is_empty());
        assert!(repo.list_rework_requests(&project_id, None).unwrap().is_empty());
        assert!(repo.card_for_segment(&segment_id).unwrap().is_none());
    }

    fn linked_project_count(conn: &Connection, card_id: Uuid) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM project_character_cards WHERE character_card_id = ?",
            [card_id.to_string()],
            |row| row.get(0),
        )
        .unwrap()
    }

    #[test]
    fn shared_card_unlink_and_global_delete_are_distinct() {
        let (db, owner_project) = setup();
        let shared_project = Uuid::new_v4();
        {
            let conn = db.get().unwrap();
            conn.execute(
                "INSERT INTO projects (id, name, source_lang, target_lang, path, settings)
                 VALUES (?, 'Shared project', 'en', 'ja', '/tmp/shared', '{}')",
                [shared_project.to_string()],
            )
            .unwrap();
        }

        let repo = CharacterCardRepository::new(&db);
        let card = card(&owner_project, "Ines");
        repo.create_card(&card).unwrap();
        db.get()
            .unwrap()
            .execute(
                "INSERT INTO project_character_cards (project_id, character_card_id)
                 VALUES (?, ?)",
                params![shared_project.to_string(), card.id.to_string()],
            )
            .unwrap();

        assert!(repo
            .unlink_card_from_project(&owner_project, &card.id)
            .is_err());
        repo.unlink_card_from_project(&shared_project, &card.id)
            .unwrap();
        let conn = db.get().unwrap();
        assert_eq!(linked_project_count(&conn, card.id), 0);
        drop(conn);
        assert!(repo.get_card(&card.id).unwrap().is_some());

        assert!(repo
            .delete_card_globally(&shared_project, &card.id)
            .is_err());
        repo.delete_card_globally(&owner_project, &card.id)
            .unwrap();
        assert!(repo.get_card(&card.id).unwrap().is_none());
    }

    #[test]
    fn shared_card_operations_are_scoped_to_the_active_project() {
        let (db, owner_project) = setup();
        let shared_project = Uuid::new_v4();
        let shared_file = Uuid::new_v4();
        {
            let conn = db.get().unwrap();
            conn.execute(
                "INSERT INTO projects (id, name, source_lang, target_lang, path, settings)
                 VALUES (?, 'Shared project', 'en', 'ja', '/tmp/shared', '{}')",
                [shared_project.to_string()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO project_files (id, project_id, filename, format, relative_path)
                 VALUES (?, ?, 'shared.lua', 'lua', 'shared.lua')",
                params![shared_file.to_string(), shared_project.to_string()],
            )
            .unwrap();
        }

        let repo = CharacterCardRepository::new(&db);
        let card = card(&owner_project, "Ines");
        repo.create_card(&card).unwrap();
        db.get()
            .unwrap()
            .execute(
                "INSERT INTO project_character_cards (project_id, character_card_id)
                 VALUES (?, ?)",
                params![shared_project.to_string(), card.id.to_string()],
            )
            .unwrap();
        repo.set_speaker_link(&owner_project, "INES", Some(&card.id))
            .unwrap();
        repo.set_speaker_link(&shared_project, "INES", Some(&card.id))
            .unwrap();

        let owner_segment = insert_segment(
            &db,
            &owner_project,
            1,
            "old owner",
            Some("INES, owner.moon"),
            "2020-01-01T00:00:00Z",
        );
        let shared_segment = insert_segment(
            &db,
            &shared_project,
            1,
            "old shared",
            Some("INES, shared.moon"),
            "2020-01-01T00:00:00Z",
        );
        assert_ne!(owner_segment, shared_segment);

        repo.save_card_for_project(&owner_project, &card.id, &card.data, None, None)
            .unwrap();
        let shared_data = CharacterCardData {
            personality: "shared revision".to_string(),
            ..card.data.clone()
        };
        let shared_saved = repo
            .save_card_for_project(&shared_project, &card.id, &shared_data, None, None)
            .unwrap();
        assert_eq!(shared_saved.data.personality, "shared revision");
        let rejected = repo.create_rework_requests_for_project(
            &shared_project,
            &card.id,
            &[owner_segment],
            Some("must reject foreign segment"),
        );
        assert!(matches!(rejected, Err(crate::db::DbError::Validation(message)) if message.contains("active project")));
        assert!(repo.list_rework_requests(&shared_project, None).unwrap().is_empty());
        let stale = repo
            .list_stale_segments_for_project(&shared_project, &card.id)
            .unwrap();
        assert_eq!(stale.len(), 1);
        assert_eq!(stale[0].segment_id, shared_segment);

        assert_eq!(
            repo.create_rework_requests_for_project(
                &shared_project,
                &card.id,
                &[shared_segment],
                Some("shared voice")
            )
            .unwrap(),
            1
        );
        let requests = repo.list_rework_requests(&shared_project, None).unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].project_id, shared_project);

        repo.unlink_card_from_project(&shared_project, &card.id)
            .unwrap();
        assert!(repo.set_speaker_link(&shared_project, "INES", Some(&card.id)).is_err());
        assert!(repo.get_card(&card.id).unwrap().is_some());
        assert_eq!(repo.list_cards(&shared_project).unwrap().len(), 0);
        assert_eq!(repo.list_cards(&owner_project).unwrap().len(), 1);
        assert!(repo.list_rework_requests(&shared_project, None).unwrap().is_empty());
        assert!(repo.card_for_segment(&shared_segment).unwrap().is_none());
        assert_eq!(
            repo.card_for_segment(&owner_segment).unwrap().unwrap().id,
            card.id
        );
    }
}
