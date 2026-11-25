//! The old-archive reader: what an archive written before schema 11 carries
//! that a schema-11 database no longer has.
//!
//! Two things changed at schema 11. A character card gained `character_id`
//! and `phase_id` (the narrative character and phase it is the sheet of),
//! and the speaker-link table (speaker tag -> card) was retired: tags reach
//! a card only through `character_aliases`. An old archive restored into a
//! new database is converted on the way in with the very functions the v11
//! migration uses ([`card_sheet::sheet_for_card`] and
//! [`card_sheet::plan_link_aliases`]), so it ends up exactly where the same
//! database upgraded in place would.
//!
//! This file and `db/migration_v11.rs` are the only code that may name the
//! retired table (a source scan enforces it). The format-3 codec
//! (`project_archive_v3`) asks here for schema 10's inventory and codecs;
//! the format-2 reader (`project_backup`) asks here what its retired member
//! is and how to convert it. Every refusal the readers make of a hostile
//! archive still applies: a link row outside the project, or naming a card
//! the archive does not carry, is refused before anything is written.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::card_sheet::{self, plan_link_aliases, sheet_for_card, CardSheet, LegacySpeakerLink, PlannedAlias, SheetCard, SkippedLink};
use super::migrations::v11::LEGACY_SPEAKER_LINK_TABLE;
use super::project_archive_v3::{int, invalid, text, text_n, ArchiveV3Result, ColumnSpec, ReadArchive, Row, TableCodec, Value};

/// The source schema of the old archives this module reads.
pub const V10_SOURCE_SCHEMA: i64 = 10;

/// Schema 10's format-3 inventory: the 35 tables, in the fixed order.
pub const V10_TABLE_ORDER: [&str; 35] = [
    "translation_memories",
    "translation_units",
    "glossaries",
    "glossary_entries",
    "projects",
    "project_files",
    "segments",
    "clients",
    "voice_profiles",
    "character_cards",
    "project_character_cards",
    "character_card_revisions",
    LEGACY_SPEAKER_LINK_TABLE,
    "rework_requests",
    "style_references",
    "project_tm_links",
    "project_glossary_links",
    "characters",
    "character_phases",
    "character_aliases",
    "project_characters",
    "character_phase_boundaries",
    "translation_prompts",
    "segment_revisions",
    "operations",
    "operation_changes",
    "edit_drafts",
    "operation_dispatches",
    "operation_dispatch_legacy",
    "preserved_documents",
    "asset_versions",
    "operation_project_provenance",
    "draft_source_contexts",
    "asset_owner_events",
    "asset_retention_references",
];

/// Schema 10's inventory with the four Byron kit tables.
pub const V10_TABLE_ORDER_KITS: [&str; 39] = [
    "translation_memories",
    "translation_units",
    "glossaries",
    "glossary_entries",
    "projects",
    "project_files",
    "segments",
    "clients",
    "voice_profiles",
    "character_cards",
    "project_character_cards",
    "character_card_revisions",
    LEGACY_SPEAKER_LINK_TABLE,
    "rework_requests",
    "style_references",
    "project_tm_links",
    "project_glossary_links",
    "characters",
    "character_phases",
    "character_aliases",
    "project_characters",
    "character_phase_boundaries",
    "translation_prompts",
    "segment_revisions",
    "operations",
    "operation_changes",
    "edit_drafts",
    "operation_dispatches",
    "operation_dispatch_legacy",
    "preserved_documents",
    "asset_versions",
    "operation_project_provenance",
    "draft_source_contexts",
    "asset_owner_events",
    "asset_retention_references",
    "byron_kits",
    "byron_segment_chunks",
    "byron_kit_records",
    "byron_notes",
];

/// Schema 10's inventory with `tables` entries, if it has one.
pub fn v10_table_inventory(tables: usize) -> Option<&'static [&'static str]> {
    if tables == V10_TABLE_ORDER.len() {
        Some(&V10_TABLE_ORDER)
    } else if tables == V10_TABLE_ORDER_KITS.len() {
        Some(&V10_TABLE_ORDER_KITS)
    } else {
        None
    }
}

const V10_CARD_COLUMNS: [ColumnSpec; 8] = [
    text("id"),
    text("project_id"),
    text("name"),
    text("data"),
    text_n("avatar_path"),
    int("revision"),
    text("created_at"),
    text("modified_at"),
];
const V10_CARD_CODEC: TableCodec = TableCodec { name: "character_cards", columns: &V10_CARD_COLUMNS, key: &["id"] };

const V10_LINK_COLUMNS: [ColumnSpec; 3] = [text("project_id"), text("speaker"), text("card_id")];
const V10_LINK_CODEC: TableCodec =
    TableCodec { name: LEGACY_SPEAKER_LINK_TABLE, columns: &V10_LINK_COLUMNS, key: &["project_id", "speaker"] };

/// A schema-10 codec that differs from schema 11's: the card table without
/// its character columns, and the retired link table.
pub fn v10_codec(name: &str) -> Option<&'static TableCodec> {
    match name {
        "character_cards" => Some(&V10_CARD_CODEC),
        LEGACY_SPEAKER_LINK_TABLE => Some(&V10_LINK_CODEC),
        _ => None,
    }
}

/// What converting an old archive made: the sheets of cards that had no
/// character, the aliases its links became, and the links that did not
/// become one (with why, conflicts included).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyConversion {
    pub sheets: Vec<CardSheet>,
    pub aliases: Vec<PlannedAlias>,
    pub skipped_links: Vec<SkippedLink>,
}

/// What the destination already holds, as the converter needs it.
pub trait Destination {
    /// When the destination already holds card `card_id` with a character:
    /// that card's `(character_id, phase_id)`, and the character and phase
    /// rows in archive form, so the archive carries them and they reconcile.
    fn live_card_sheet(&self, card_id: &str) -> ArchiveV3Result<Option<LiveSheet>>;
    /// The character a normalized tag resolves to through a *global* alias
    /// of the destination (a project alias of the restored project cannot
    /// exist there yet).
    fn global_alias(&self, alias_normalized: &str) -> ArchiveV3Result<Option<String>>;
}

/// A card's sheet as the destination holds it.
#[derive(Debug, Clone)]
pub struct LiveSheet {
    pub character_id: String,
    pub phase_id: Option<String>,
    pub character_row: Row,
    pub phase_row: Option<Row>,
}

fn row_text<'a>(row: &'a Row, column: &str) -> Option<&'a str> {
    row.get(column).and_then(Value::as_text)
}

fn sheet_rows(sheet: &CardSheet) -> (Row, Row) {
    let mut character = Row::new();
    for (column, value) in [
        ("id", Value::Text(sheet.character_id.clone())),
        ("key", Value::Text(sheet.character_key.clone())),
        ("name", Value::Text(sheet.character_name.clone())),
        ("series", Value::Null),
        ("description", Value::Null),
        ("is_placeholder", Value::Integer(0)),
        ("default_phase_id", Value::Text(sheet.phase_id.clone())),
        ("notes", Value::Text(card_sheet::sheet_character_notes(&sheet.card_id))),
        ("created_at", Value::Text(sheet.created_at.clone())),
        ("updated_at", Value::Text(sheet.created_at.clone())),
    ] {
        character.insert(column.into(), value);
    }
    let mut phase = Row::new();
    for (column, value) in [
        ("id", Value::Text(sheet.phase_id.clone())),
        ("character_id", Value::Text(sheet.character_id.clone())),
        ("key", Value::Text(sheet.phase_key.clone())),
        ("phase_index", Value::Integer(0)),
        ("name", Value::Text(sheet.phase_name.clone())),
        ("description", Value::Null),
        ("card_format", Value::Null),
        ("card_json", Value::Null),
        ("voice_spec", Value::Null),
        ("example_segment_ids", Value::Text("[]".into())),
        ("legacy_file_id", Value::Null),
        ("created_at", Value::Text(sheet.created_at.clone())),
        ("updated_at", Value::Text(sheet.created_at.clone())),
    ] {
        phase.insert(column.into(), value);
    }
    (character, phase)
}

fn project_character_row(project: &str, character: &str, phase: Option<&str>) -> Row {
    let mut row = Row::new();
    row.insert("project_id".into(), Value::Text(project.into()));
    row.insert("character_id".into(), Value::Text(character.into()));
    row.insert("default_phase_id".into(), phase.map_or(Value::Null, |p| Value::Text(p.into())));
    row
}

fn push_unique(rows: &mut Vec<Row>, row: Row, key: &[&str]) {
    let same = |other: &Row| key.iter().all(|k| other.get(*k) == row.get(*k));
    if !rows.iter().any(same) {
        rows.push(row);
    }
}

/// Convert a schema-10 format-3 archive, in memory, into the schema-11 shape
/// the rest of the restore expects: every card gets its character columns
/// (and, when it had no character, the sheet rows made for it), every link
/// becomes a project alias through [`plan_link_aliases`], and the link table
/// leaves the archive. Does nothing to an archive of any other schema.
///
/// The link rows are checked first with the refusals the codec always made
/// of them: outside the project, or naming a card the archive does not carry.
pub fn upgrade_v10_archive(read: &mut ReadArchive, destination: &dyn Destination) -> ArchiveV3Result<Option<LegacyConversion>> {
    if read.manifest.source_database_schema != V10_SOURCE_SCHEMA {
        return Ok(None);
    }
    let p = read.manifest.project_id.to_string();
    let link_rows = read.tables.remove(LEGACY_SPEAKER_LINK_TABLE).unwrap_or_default();
    let card_ids: HashSet<String> = read
        .tables
        .get("character_cards")
        .map(|rows| rows.iter().filter_map(|r| row_text(r, "id").map(String::from)).collect())
        .unwrap_or_default();
    let mut links = Vec::with_capacity(link_rows.len());
    for row in &link_rows {
        let project = row_text(row, "project_id").unwrap_or_default();
        if project != p {
            return Err(invalid(format!("{LEGACY_SPEAKER_LINK_TABLE} row is outside the project")));
        }
        let card = row_text(row, "card_id").unwrap_or_default();
        if !card_ids.contains(card) {
            return Err(invalid(format!("{LEGACY_SPEAKER_LINK_TABLE} references a card outside the archive")));
        }
        links.push(LegacySpeakerLink {
            project_id: project.to_string(),
            speaker: row_text(row, "speaker").unwrap_or_default().to_string(),
            card_id: card.to_string(),
        });
    }

    let mut conversion = LegacyConversion::default();
    let mut characters = read.tables.remove("characters").unwrap_or_default();
    let mut phases = read.tables.remove("character_phases").unwrap_or_default();
    let mut project_characters = read.tables.remove("project_characters").unwrap_or_default();
    let mut aliases = read.tables.remove("character_aliases").unwrap_or_default();
    let mut cards = read.tables.remove("character_cards").unwrap_or_default();
    let mut card_character: HashMap<String, String> = HashMap::new();
    let mut card_created: HashMap<String, String> = HashMap::new();
    for card in &mut cards {
        let id = row_text(card, "id").unwrap_or_default().to_string();
        card_created.insert(id.clone(), row_text(card, "created_at").unwrap_or_default().to_string());
        if let Some(live) = destination.live_card_sheet(&id)? {
            // The destination holds this card already, as the sheet of a
            // character; carry that character so the card reconciles.
            card.insert("character_id".into(), Value::Text(live.character_id.clone()));
            card.insert("phase_id".into(), live.phase_id.clone().map_or(Value::Null, Value::Text));
            push_unique(&mut characters, live.character_row, &["id"]);
            if let Some(phase) = live.phase_row {
                push_unique(&mut phases, phase, &["id"]);
            }
            card_character.insert(id, live.character_id);
            continue;
        }
        let sheet = sheet_for_card(&SheetCard {
            id: id.clone(),
            project_id: p.clone(),
            name: row_text(card, "name").unwrap_or_default().to_string(),
            created_at: row_text(card, "created_at").unwrap_or_default().to_string(),
        });
        card.insert("character_id".into(), Value::Text(sheet.character_id.clone()));
        card.insert("phase_id".into(), Value::Text(sheet.phase_id.clone()));
        let (character, phase) = sheet_rows(&sheet);
        push_unique(&mut characters, character, &["id"]);
        push_unique(&mut phases, phase, &["id"]);
        push_unique(
            &mut project_characters,
            project_character_row(&p, &sheet.character_id, Some(&sheet.phase_id)),
            &["project_id", "character_id"],
        );
        card_character.insert(id, sheet.character_id.clone());
        conversion.sheets.push(sheet);
    }

    // The archive's own aliases first (a project alias over a global one),
    // then the destination's global aliases.
    let archived: Vec<(Option<String>, String, String)> = aliases
        .iter()
        .map(|r| {
            (
                row_text(r, "project_id").map(String::from),
                row_text(r, "alias_normalized").unwrap_or_default().to_string(),
                row_text(r, "character_id").unwrap_or_default().to_string(),
            )
        })
        .collect();
    let mut lookup_error = None;
    let plan = plan_link_aliases(
        &links,
        |card| card_created.get(card).cloned(),
        |card| card_character.get(card).cloned(),
        |project, tag| {
            let scoped = archived.iter().find(|(pid, t, _)| pid.as_deref() == Some(project) && t == tag);
            let global = archived.iter().find(|(pid, t, _)| pid.is_none() && t == tag);
            if let Some((_, _, character)) = scoped.or(global) {
                return Some(character.clone());
            }
            match destination.global_alias(tag) {
                Ok(found) => found,
                Err(error) => {
                    lookup_error.get_or_insert(error);
                    None
                }
            }
        },
    );
    if let Some(error) = lookup_error {
        return Err(error);
    }
    for alias in &plan.aliases {
        aliases.push(alias_row(alias));
        push_unique(&mut project_characters, project_character_row(&p, &alias.character_id, None), &["project_id", "character_id"]);
    }
    conversion.aliases = plan.aliases;
    conversion.skipped_links = plan.skipped;

    read.tables.insert("characters".into(), characters);
    read.tables.insert("character_phases".into(), phases);
    read.tables.insert("project_characters".into(), project_characters);
    read.tables.insert("character_aliases".into(), aliases);
    read.tables.insert("character_cards".into(), cards);
    Ok(Some(conversion))
}

fn alias_row(alias: &PlannedAlias) -> Row {
    let mut row = Row::new();
    row.insert("id".into(), Value::Text(alias.id.clone()));
    row.insert("character_id".into(), Value::Text(alias.character_id.clone()));
    row.insert("project_id".into(), Value::Text(alias.project_id.clone()));
    row.insert("alias".into(), Value::Text(alias.alias.clone()));
    row.insert("alias_normalized".into(), Value::Text(alias.alias_normalized.clone()));
    row.insert("created_at".into(), Value::Text(alias.created_at.clone()));
    row
}

// ============================================================================
// Format 2 (`project_backup`)
// ============================================================================

/// A format-2 row: column name -> JSON value, as `project_backup` holds it.
pub type JsonRow = BTreeMap<String, serde_json::Value>;

/// The format-2 member list's entry for the retired table. Format 2 has a
/// fixed member set, so a schema-11 writer still writes the member (with no
/// rows) and the reader still expects it.
pub const FORMAT2_RETIRED_TABLE: (&str, &str) = (LEGACY_SPEAKER_LINK_TABLE, "project_id = ?1");

/// Whether a format-2 member is the retired table, which a schema-11 writer
/// writes empty and a reader converts rather than inserts.
pub fn is_format2_retired_table(name: &str) -> bool {
    name == LEGACY_SPEAKER_LINK_TABLE
}

/// Tables a format-2 restore inserts that the archive itself does not carry:
/// the converter makes their rows. In insertion order, the first two before
/// the cards, the last two after everything else.
pub const FORMAT2_SHEET_TABLES: [&str; 2] = ["characters", "character_phases"];
pub const FORMAT2_ALIAS_TABLES: [&str; 2] = ["project_characters", "character_aliases"];

/// What a format-2 destination already holds.
pub trait Format2Destination {
    /// `(character_id, phase_id)` of card `card_id` when the destination holds it.
    fn live_card(&self, card_id: &str) -> rusqlite::Result<Option<(Option<String>, Option<String>)>>;
    fn character_exists(&self, character_id: &str) -> rusqlite::Result<bool>;
    fn phase_exists(&self, phase_id: &str) -> rusqlite::Result<bool>;
    fn global_alias(&self, alias_normalized: &str) -> rusqlite::Result<Option<String>>;
}

/// Rows a format-2 conversion adds. Format 2's journal can only key a row by
/// a single `id`, and a project-scoped row it did not journal would keep the
/// restored project alive through a rollback, so a format-2 restore adds no
/// `project_characters` row (`project_characters` stays empty; a sheet
/// character's own `default_phase_id` is what resolution reads). The sheet
/// characters and phases are inserted but not journaled: a rolled-back
/// restore leaves them behind as unattached sheets, which a later restore of
/// the same archive reuses rather than collides with.
#[derive(Debug, Default)]
pub struct Format2Additions {
    pub characters: Vec<JsonRow>,
    pub phases: Vec<JsonRow>,
    pub project_characters: Vec<JsonRow>,
    pub aliases: Vec<JsonRow>,
    pub conversion: LegacyConversion,
}

fn json_text<'a>(row: &'a JsonRow, column: &str) -> Option<&'a str> {
    row.get(column).and_then(serde_json::Value::as_str)
}

fn to_json_row(row: Row) -> JsonRow {
    row.into_iter()
        .map(|(k, v)| {
            let json = match v {
                Value::Null => serde_json::Value::Null,
                Value::Integer(i) => serde_json::Value::from(i),
                Value::Text(t) => serde_json::Value::String(t),
                other => serde_json::Value::String(format!("{other:?}")),
            };
            (k, json)
        })
        .collect()
}

/// Convert a format-2 archive's cards and retired links in place, with the
/// migration's functions. `cards` are the archive's card rows (already
/// projected to `project_id`); `links` the retired member's rows. Every card
/// gets its character columns: the destination's when it holds the card,
/// the archive's own when they name a character the destination holds, and
/// otherwise a sheet made for it keyed from its id. Refuses a link row
/// outside the project or naming a card the archive does not carry.
pub fn upgrade_format2(
    project_id: &str,
    cards: &mut [JsonRow],
    links: &[JsonRow],
    destination: &dyn Format2Destination,
) -> Result<Format2Additions, String> {
    let card_ids: HashSet<String> = cards.iter().filter_map(|c| json_text(c, "id").map(String::from)).collect();
    let mut parsed = Vec::with_capacity(links.len());
    for row in links {
        if json_text(row, "project_id") != Some(project_id) {
            return Err(format!("{LEGACY_SPEAKER_LINK_TABLE} row outside project"));
        }
        let card = json_text(row, "card_id").unwrap_or_default();
        if !card_ids.contains(card) {
            return Err("speaker link references foreign card".into());
        }
        parsed.push(LegacySpeakerLink {
            project_id: project_id.to_string(),
            speaker: json_text(row, "speaker").unwrap_or_default().to_string(),
            card_id: card.to_string(),
        });
    }
    let db = |e: rusqlite::Error| e.to_string();
    let mut additions = Format2Additions::default();
    let mut card_character: HashMap<String, String> = HashMap::new();
    let mut card_created: HashMap<String, String> = HashMap::new();
    for card in cards.iter_mut() {
        let id = json_text(card, "id").unwrap_or_default().to_string();
        card_created.insert(id.clone(), json_text(card, "created_at").unwrap_or_default().to_string());
        let live = destination.live_card(&id).map_err(db)?;
        let own = json_text(card, "character_id").map(String::from);
        let own_phase = json_text(card, "phase_id").map(String::from);
        if let Some((character, phase)) = live {
            // The destination holds the card: the archive's row reconciles
            // against it only if it carries the same character columns, and
            // the live card is not rewritten.
            card.insert("character_id".into(), character.clone().map_or(serde_json::Value::Null, Into::into));
            card.insert("phase_id".into(), phase.map_or(serde_json::Value::Null, Into::into));
            if let Some(character) = character {
                card_character.insert(id, character);
            }
            continue;
        }
        // A card written by a schema-11 build keeps a character the
        // destination already holds; any other gets the sheet made for it.
        let kept = match own {
            Some(character) if destination.character_exists(&character).map_err(db)? => {
                let phase = match own_phase {
                    Some(phase) if destination.phase_exists(&phase).map_err(db)? => Some(phase),
                    _ => None,
                };
                Some((character, phase))
            }
            _ => None,
        };
        if let Some((character, phase)) = kept {
            card.insert("character_id".into(), character.clone().into());
            card.insert("phase_id".into(), phase.map_or(serde_json::Value::Null, Into::into));
            card_character.insert(id, character);
            continue;
        }
        let sheet = sheet_for_card(&SheetCard {
            id: id.clone(),
            project_id: project_id.to_string(),
            name: json_text(card, "name").unwrap_or_default().to_string(),
            created_at: json_text(card, "created_at").unwrap_or_default().to_string(),
        });
        card.insert("character_id".into(), sheet.character_id.clone().into());
        card.insert("phase_id".into(), sheet.phase_id.clone().into());
        if !destination.character_exists(&sheet.character_id).map_err(db)? {
            let (character, phase) = sheet_rows(&sheet);
            additions.characters.push(to_json_row(character));
            additions.phases.push(to_json_row(phase));
        }
        card_character.insert(id, sheet.character_id.clone());
        additions.conversion.sheets.push(sheet);
    }
    let mut lookup_error = None;
    let plan = plan_link_aliases(
        &parsed,
        |card| card_created.get(card).cloned(),
        |card| card_character.get(card).cloned(),
        |_, tag| match destination.global_alias(tag) {
            Ok(found) => found,
            Err(error) => {
                lookup_error.get_or_insert(error);
                None
            }
        },
    );
    if let Some(error) = lookup_error {
        return Err(error.to_string());
    }
    for alias in &plan.aliases {
        additions.aliases.push(to_json_row(alias_row(alias)));
    }
    additions.conversion.aliases = plan.aliases;
    additions.conversion.skipped_links = plan.skipped;
    Ok(additions)
}

#[cfg(test)]
#[path = "legacy_archive_tests.rs"]
mod legacy_archive_tests;
