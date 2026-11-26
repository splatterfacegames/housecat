//! A character card is the editable sheet of one narrative character's phase
//! (schema 11).
//!
//! Two character models used to live side by side: SillyTavern cards (with
//! revisions, H-19 to H-21) and narrative characters with voice phases (H-22
//! to H-24). Schema 11 joins them: `character_cards.character_id` and
//! `character_cards.phase_id` say whose phase a card describes, and a speaker
//! tag reaches a card only through the voice model:
//!
//! ```text
//! tag -> character_aliases -> character -> phase -> that phase's card
//! ```
//!
//! This module is the one place that rule is written down, as
//! [`card_for_speaker_on`]. It also holds the pure planning functions the v11
//! migration and the old-archive reader share ([`sheet_for_card`],
//! [`plan_link_aliases`]), so a database upgraded in place and an old archive
//! restored into a new database get exactly the same rows.
//!
//! **A name never identifies anything here.** A card with no character gets a
//! character of its own whose id and key are derived from the card's id, never
//! matched to an existing character by name.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::models::normalize_alias;

/// Prefix of the key of a character made for a card: `card-sheet/<card id>`.
pub const SHEET_CHARACTER_KEY_PREFIX: &str = "card-sheet/";
/// Key of the one phase of a character made for a card.
pub const SHEET_PHASE_KEY: &str = "sheet";

/// A UUID derived from a label and some text, stable across databases.
///
/// SHA-256 over a fixed namespace, folded into a version-8 (custom) UUID.
/// Deterministic on purpose: the migration and the old-archive reader must
/// arrive at the same ids for the same card, so a restored archive reconciles
/// against a database that was upgraded in place instead of colliding.
fn derived_uuid(label: &str, parts: &[&str]) -> Uuid {
    let mut hasher = Sha256::new();
    hasher.update(b"housecat/schema-11/");
    hasher.update(label.as_bytes());
    for part in parts {
        hasher.update([0u8]);
        hasher.update(part.as_bytes());
    }
    let digest = hasher.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

/// The id of the character made for card `card_id`.
pub fn sheet_character_id(card_id: &str) -> Uuid {
    derived_uuid("character", &[card_id])
}

/// The id of the one phase of the character made for card `card_id`.
pub fn sheet_phase_id(card_id: &str) -> Uuid {
    derived_uuid("phase", &[card_id])
}

/// The key of the character made for card `card_id`.
pub fn sheet_character_key(card_id: &str) -> String {
    format!("{SHEET_CHARACTER_KEY_PREFIX}{card_id}")
}

/// The `notes` of the character made for card `card_id`.
pub fn sheet_character_notes(card_id: &str) -> String {
    format!("Made for character card {card_id}")
}

/// The id of the project-scoped alias an old speaker link becomes.
pub fn link_alias_id(project_id: &str, alias_normalized: &str) -> Uuid {
    derived_uuid("alias", &[project_id, alias_normalized])
}

/// What the planners need to know about a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetCard {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub created_at: String,
}

/// The narrative character and phase a card becomes the sheet of, as rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardSheet {
    pub card_id: String,
    pub project_id: String,
    pub character_id: String,
    pub character_key: String,
    pub character_name: String,
    pub phase_id: String,
    pub phase_key: String,
    pub phase_name: String,
    /// Copied from the card, so the rows are the same wherever they are made.
    pub created_at: String,
}

/// The character and phase a card with no character becomes the sheet of.
/// Keyed from the card's id alone.
pub fn sheet_for_card(card: &SheetCard) -> CardSheet {
    let name = if card.name.trim().is_empty() { "Unnamed card".to_string() } else { card.name.clone() };
    CardSheet {
        card_id: card.id.clone(),
        project_id: card.project_id.clone(),
        character_id: sheet_character_id(&card.id).to_string(),
        character_key: sheet_character_key(&card.id),
        character_name: name.clone(),
        phase_id: sheet_phase_id(&card.id).to_string(),
        phase_key: SHEET_PHASE_KEY.to_string(),
        phase_name: name,
        created_at: card.created_at.clone(),
    }
}

/// One speaker tag mapped to one card, as schema 10 recorded it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacySpeakerLink {
    pub project_id: String,
    pub speaker: String,
    pub card_id: String,
}

/// A project-scoped alias a speaker link becomes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedAlias {
    pub id: String,
    pub project_id: String,
    pub character_id: String,
    pub alias: String,
    pub alias_normalized: String,
    pub card_id: String,
    pub created_at: String,
}

/// Why a speaker link did not become an alias.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkOutcome {
    /// The tag already resolved to the card's character; nothing to add.
    AlreadyResolves,
    /// The tag already resolves to a different character. The existing
    /// alias is kept, never overwritten.
    Conflict { resolves_to_character_id: String },
    /// The card the link named does not exist (the link was dangling).
    CardMissing,
    /// The tag is blank once normalized.
    BlankTag,
}

/// A speaker link that did not become an alias, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedLink {
    pub link: LegacySpeakerLink,
    /// The card's character, when the card exists.
    pub card_character_id: Option<String>,
    pub outcome: LinkOutcome,
}

/// What [`plan_link_aliases`] decided.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkPlan {
    pub aliases: Vec<PlannedAlias>,
    pub skipped: Vec<SkippedLink>,
}

/// Decide what each old speaker link becomes. The one function both the v11
/// migration and the old-archive reader convert links with.
///
/// * `card_character` gives a card's character (after its sheet exists), or
///   `None` when the card does not exist.
/// * `resolves` gives the character a normalized tag already resolves to in
///   a project (a project alias, else a global one), before this plan.
///
/// A link whose tag already resolves to another character is a conflict and
/// is left as it is; two links in one project whose tags normalize alike are
/// planned once, the second checked against the first. Links are taken in
/// `(project, speaker)` order so the outcome does not depend on input order.
pub fn plan_link_aliases(
    links: &[LegacySpeakerLink],
    card_created_at: impl Fn(&str) -> Option<String>,
    card_character: impl Fn(&str) -> Option<String>,
    mut resolves: impl FnMut(&str, &str) -> Option<String>,
) -> LinkPlan {
    let mut ordered: Vec<&LegacySpeakerLink> = links.iter().collect();
    ordered.sort_by(|a, b| (&a.project_id, &a.speaker, &a.card_id).cmp(&(&b.project_id, &b.speaker, &b.card_id)));
    let mut planned: HashMap<(String, String), String> = HashMap::new();
    let mut plan = LinkPlan::default();
    for link in ordered {
        let normalized = normalize_alias(&link.speaker);
        let Some(character) = card_character(&link.card_id) else {
            plan.skipped.push(SkippedLink { link: link.clone(), card_character_id: None, outcome: LinkOutcome::CardMissing });
            continue;
        };
        if normalized.is_empty() {
            plan.skipped.push(SkippedLink {
                link: link.clone(),
                card_character_id: Some(character),
                outcome: LinkOutcome::BlankTag,
            });
            continue;
        }
        let key = (link.project_id.clone(), normalized.clone());
        let existing = planned.get(&key).cloned().or_else(|| resolves(&link.project_id, &normalized));
        match existing {
            Some(existing) if existing == character => plan.skipped.push(SkippedLink {
                link: link.clone(),
                card_character_id: Some(character),
                outcome: LinkOutcome::AlreadyResolves,
            }),
            Some(existing) => plan.skipped.push(SkippedLink {
                link: link.clone(),
                card_character_id: Some(character),
                outcome: LinkOutcome::Conflict { resolves_to_character_id: existing },
            }),
            None => {
                planned.insert(key, character.clone());
                plan.aliases.push(PlannedAlias {
                    id: link_alias_id(&link.project_id, &normalized).to_string(),
                    project_id: link.project_id.clone(),
                    character_id: character,
                    alias: link.speaker.clone(),
                    alias_normalized: normalized,
                    card_id: link.card_id.clone(),
                    created_at: card_created_at(&link.card_id).unwrap_or_else(now_text),
                });
            }
        }
    }
    plan
}

fn now_text() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

// ============================================================================
// Database side: the rule, written once
// ============================================================================

/// The character a speaker tag resolves to in a project: a project alias
/// wins over a global one, as `CharacterRepository::resolve_speaker` has it.
pub fn alias_character_on(conn: &Connection, project_id: &str, alias_normalized: &str) -> rusqlite::Result<Option<String>> {
    if alias_normalized.is_empty() {
        return Ok(None);
    }
    conn.query_row(
        "SELECT character_id FROM character_aliases
         WHERE alias_normalized = ?1 AND (project_id = ?2 OR project_id IS NULL)
         ORDER BY CASE WHEN project_id IS NULL THEN 1 ELSE 0 END
         LIMIT 1",
        params![alias_normalized, project_id],
        |row| row.get(0),
    )
    .optional()
}

/// The card of `phase_id`, when that card is visible from `project_id`
/// (owned by it, or shared with it).
pub fn phase_card_on(conn: &Connection, project_id: &str, phase_id: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT c.id FROM character_cards c
         WHERE c.phase_id = ?1
           AND (c.project_id = ?2 OR EXISTS (
                SELECT 1 FROM project_character_cards pcc
                WHERE pcc.project_id = ?2 AND pcc.character_card_id = c.id))
         ORDER BY c.id LIMIT 1",
        params![phase_id, project_id],
        |row| row.get(0),
    )
    .optional()
}

/// The card a character's lines are read against in a project when no phase
/// is known: the project's default phase, else the character's default
/// phase, else the earliest phase (by narrative order) that has a card here.
pub fn character_card_on(conn: &Connection, project_id: &str, character_id: &str) -> rusqlite::Result<Option<String>> {
    let defaults: Vec<Option<String>> = vec![
        conn.query_row(
            "SELECT default_phase_id FROM project_characters WHERE project_id = ?1 AND character_id = ?2",
            params![project_id, character_id],
            |row| row.get(0),
        )
        .optional()?
        .flatten(),
        conn.query_row("SELECT default_phase_id FROM characters WHERE id = ?1", [character_id], |row| row.get(0))
            .optional()?
            .flatten(),
    ];
    for phase in defaults.into_iter().flatten() {
        let belongs: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM character_phases WHERE id = ?1 AND character_id = ?2)",
            params![phase, character_id],
            |row| row.get(0),
        )?;
        if belongs {
            if let Some(card) = phase_card_on(conn, project_id, &phase)? {
                return Ok(Some(card));
            }
        }
    }
    conn.query_row(
        "SELECT c.id FROM character_cards c
         JOIN character_phases p ON p.id = c.phase_id
         WHERE p.character_id = ?1
           AND (c.project_id = ?2 OR EXISTS (
                SELECT 1 FROM project_character_cards pcc
                WHERE pcc.project_id = ?2 AND pcc.character_card_id = c.id))
         ORDER BY p.phase_index, p.id LIMIT 1",
        params![character_id, project_id],
        |row| row.get(0),
    )
    .optional()
}

/// **The** resolution of a speaker tag to a card:
/// tag -> alias -> character -> phase -> that phase's card.
///
/// `segment_phase` is the phase a line was attributed to (`segments.phase_id`).
/// When it belongs to the resolved character only that phase's card answers;
/// a line in a phase that has no card has no card, rather than borrowing
/// another phase's. Without it, [`character_card_on`] picks the phase.
/// Resolve the card for a known `character_id` and optional `segment_phase`
/// in `project_id`: if `segment_phase` belongs to `character_id`, use that
/// phase's card; otherwise fall back to [`character_card_on`].
pub fn card_for_character_phase_on(
    conn: &Connection,
    project_id: &str,
    character_id: &str,
    segment_phase: Option<&str>,
) -> rusqlite::Result<Option<String>> {
    if let Some(phase) = segment_phase {
        let belongs: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM character_phases WHERE id = ?1 AND character_id = ?2)",
            params![phase, character_id],
            |row| row.get(0),
        )?;
        if belongs {
            return phase_card_on(conn, project_id, phase);
        }
    }
    character_card_on(conn, project_id, character_id)
}

pub fn card_for_speaker_on(
    conn: &Connection,
    project_id: &str,
    speaker: &str,
    segment_phase: Option<&str>,
) -> rusqlite::Result<Option<String>> {
    let Some(character) = alias_character_on(conn, project_id, &normalize_alias(speaker))? else {
        return Ok(None);
    };
    card_for_character_phase_on(conn, project_id, &character, segment_phase)
}

/// Insert a card's sheet rows: the character, its one phase, and the link of
/// the character into the card's project. Rows that already exist with the
/// same id are kept; the character's `default_phase_id` is set when it has
/// none. Returns whether the character row was new.
pub fn insert_sheet_rows_on(conn: &Connection, sheet: &CardSheet) -> rusqlite::Result<bool> {
    let created = conn.execute(
        "INSERT OR IGNORE INTO characters
         (id, key, name, series, description, is_placeholder, default_phase_id, notes, created_at, updated_at)
         VALUES (?1, ?2, ?3, NULL, NULL, 0, ?4, ?5, ?6, ?6)",
        params![
            sheet.character_id,
            sheet.character_key,
            sheet.character_name,
            sheet.phase_id,
            sheet_character_notes(&sheet.card_id),
            sheet.created_at,
        ],
    )? > 0;
    conn.execute(
        "INSERT OR IGNORE INTO character_phases
         (id, character_id, key, phase_index, name, description, card_format, card_json, voice_spec,
          example_segment_ids, legacy_file_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, 0, ?4, NULL, NULL, NULL, NULL, '[]', NULL, ?5, ?5)",
        params![sheet.phase_id, sheet.character_id, sheet.phase_key, sheet.phase_name, sheet.created_at],
    )?;
    conn.execute(
        "UPDATE characters SET default_phase_id = ?2 WHERE id = ?1 AND default_phase_id IS NULL",
        params![sheet.character_id, sheet.phase_id],
    )?;
    let project_exists: bool =
        conn.query_row("SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?1)", [&sheet.project_id], |row| row.get(0))?;
    if project_exists {
        conn.execute(
            "INSERT OR IGNORE INTO project_characters (project_id, character_id, default_phase_id) VALUES (?1, ?2, ?3)",
            params![sheet.project_id, sheet.character_id, sheet.phase_id],
        )?;
    }
    Ok(created)
}

/// Give a card with no character its sheet: create the character and phase
/// keyed from its id and point the card at them. A card that already has a
/// character is left alone. Returns the sheet when one was made.
pub fn ensure_card_sheet_on(conn: &Connection, card_id: &str) -> rusqlite::Result<Option<CardSheet>> {
    let card: Option<(String, String, String, Option<String>)> = conn
        .query_row(
            "SELECT project_id, name, created_at, character_id FROM character_cards WHERE id = ?1",
            [card_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    let Some((project_id, name, created_at, character)) = card else {
        return Ok(None);
    };
    if character.is_some() {
        return Ok(None);
    }
    let sheet = sheet_for_card(&SheetCard { id: card_id.to_string(), project_id, name, created_at });
    insert_sheet_rows_on(conn, &sheet)?;
    // The derived phase may already carry another card (a card restored
    // under a new id cannot, but a hand-edited database could); the unique
    // index then refuses, loudly.
    conn.execute(
        "UPDATE character_cards SET character_id = ?2, phase_id = ?3 WHERE id = ?1",
        params![card_id, sheet.character_id, sheet.phase_id],
    )?;
    Ok(Some(sheet))
}

/// Insert a planned alias. One that exists with the same id is kept.
pub fn insert_planned_alias_on(conn: &Connection, alias: &PlannedAlias) -> rusqlite::Result<bool> {
    Ok(conn.execute(
        "INSERT OR IGNORE INTO character_aliases (id, character_id, project_id, alias, alias_normalized, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![alias.id, alias.character_id, alias.project_id, alias.alias, alias.alias_normalized, alias.created_at],
    )? > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(project: &str, speaker: &str, card: &str) -> LegacySpeakerLink {
        LegacySpeakerLink { project_id: project.into(), speaker: speaker.into(), card_id: card.into() }
    }

    #[test]
    fn sheet_ids_come_from_the_card_id_alone() {
        let a = sheet_for_card(&SheetCard { id: "c1".into(), project_id: "p".into(), name: "Hero".into(), created_at: "t".into() });
        let b = sheet_for_card(&SheetCard { id: "c1".into(), project_id: "q".into(), name: "Other".into(), created_at: "u".into() });
        let c = sheet_for_card(&SheetCard { id: "c2".into(), project_id: "p".into(), name: "Hero".into(), created_at: "t".into() });
        assert_eq!(a.character_id, b.character_id);
        assert_eq!(a.phase_id, b.phase_id);
        // Same name, different card: different character.
        assert_ne!(a.character_id, c.character_id);
        assert_eq!(a.character_key, "card-sheet/c1");
        assert!(Uuid::parse_str(&a.character_id).is_ok());
    }

    #[test]
    fn a_link_whose_tag_resolves_elsewhere_is_a_conflict_and_never_overwrites() {
        let links = vec![link("p", "Hero", "c1"), link("p", "HERO", "c2"), link("p", "Villain", "c3"), link("p", "Ghost", "gone")];
        let plan = plan_link_aliases(
            &links,
            |_| Some("t".into()),
            |card| (card != "gone").then(|| format!("char-{card}")),
            |_, tag| (tag == "villain").then(|| "someone-else".to_string()),
        );
        assert_eq!(plan.aliases.len(), 1);
        // Sorted by speaker: "HERO" < "Hero", so c2's link is planned first.
        assert_eq!(plan.aliases[0].alias_normalized, "hero");
        let outcomes: Vec<&LinkOutcome> = plan.skipped.iter().map(|s| &s.outcome).collect();
        assert!(outcomes.contains(&&LinkOutcome::CardMissing));
        assert_eq!(
            plan.skipped.iter().filter(|s| matches!(s.outcome, LinkOutcome::Conflict { .. })).count(),
            2
        );
    }

    #[test]
    fn a_link_that_already_resolves_to_its_character_adds_nothing() {
        let plan = plan_link_aliases(&[link("p", "Hero", "c1")], |_| None, |_| Some("x".into()), |_, _| Some("x".into()));
        assert!(plan.aliases.is_empty());
        assert_eq!(plan.skipped[0].outcome, LinkOutcome::AlreadyResolves);
    }
}
