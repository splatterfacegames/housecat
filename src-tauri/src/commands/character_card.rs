//! Character Card Commands — the legacy card surface, over the database.
//!
//! These eleven commands are what `CharacterCardsView` and `characterCardStore`
//! call. Their names, their argument names and the JSON they return are
//! unchanged; only what is underneath them moved. Since schema v5 the database
//! owns characters (locked decision 1 of `MILESTONE-B-PLAN.md`) and
//! `.housecat/characters/` is an import/export format, so this module is a
//! projection between the two models rather than a file manager:
//!
//! | Card concept | Database |
//! |---|---|
//! | a card | a `character_phases` row (its id is the card id) |
//! | a card's name | the owning character's name, suffixed with the phase name when a character has more than one |
//! | a card's voice profile | the five legacy fields of the phase's `VoiceSpec` |
//! | a card's group | `characters.series` |
//! | a group | a record in `app_settings`, plus every distinct `series` in use |
//!
//! **The one visible change is that card ids are now UUIDs rather than 8-hex
//! short ids.** That was verified safe before the switch: nothing in the real
//! database references card ids — `translation_prompts` has no rows and every
//! `segment_revisions.character_card_id` is NULL — so there was nothing to
//! remap.
//!
//! Groups have no table of their own. `characters.series` is a name, not a
//! foreign key, so a group needs somewhere to keep its id, description and
//! timestamps between being created and having its first card; that is the
//! `app_settings` record. Groups that arrived with ingested cards have no such
//! record and are derived from the series in use, with an id hashed from the
//! name so it is stable across restarts.
//!
//! Listing a project's cards runs the legacy ingest first. It is marker-guarded
//! and idempotent, so this costs one `app_settings` lookup after the first call;
//! it is here so that a user's existing card files still appear in the editor.
//! The natural home for it is project open — see the note on
//! [`ensure_legacy_ingest`].

use tauri::State;
use uuid::Uuid;

use housecat_core::character::{CharacterCard, CharacterGroup, CharacterVoiceProfile};
use housecat_core::db::CharacterRepository;
use housecat_core::models::{Character, CharacterPhase, VoiceSpec};
use housecat_core::services::character as service;

use super::character::project_path;
use super::AppState;

// ============================================================
// Argument parsing
// ============================================================

fn parse_id(label: &str, value: &str) -> Result<Uuid, String> {
    Uuid::parse_str(value).map_err(|e| format!("Invalid {}: {}", label, e))
}

// ============================================================
// Legacy ingest
// ============================================================

/// Copy the project's card files into the database if that has not happened
/// yet, and never fail the caller for it.
///
/// This is the one place the desktop shell triggers the ingest. The better hook
/// point is project open — `commands::project::get_project`, which the frontend
/// calls exactly once per project — but that file belongs to another step, so
/// the trigger sits on the card listing commands, which is the next-earliest
/// point at which a stale card list would be visible.
///
/// An ingest failure is logged and swallowed: a project whose `.housecat`
/// directory is unreadable must still be able to list the cards it already has.
fn ensure_legacy_ingest(state: &AppState, project_id: &Uuid) {
    let path = match project_path(state, project_id) {
        Ok(path) => path,
        Err(e) => {
            log::warn!("character cards: cannot locate project {}: {}", project_id, e);
            return;
        }
    };

    match service::ingest_legacy_cards(&state.db, project_id, &path) {
        Ok(report) if report.phases_created > 0 => {
            log::info!(
                "character cards: ingested {} legacy card(s) for project {}",
                report.phases_created,
                project_id
            );
        }
        Ok(_) => {}
        Err(e) => log::warn!(
            "character cards: legacy ingest failed for project {}: {}",
            project_id,
            e
        ),
    }
}

// ============================================================
// Group storage
// ============================================================

/// `app_settings` key holding a project's group records.
fn groups_key(project_id: &Uuid) -> String {
    format!("character_card_groups/{}", project_id)
}

/// Groups explicitly created through this API.
fn stored_groups(state: &AppState, project_id: &Uuid) -> Result<Vec<CharacterGroup>, String> {
    let conn = state.db.get().map_err(|e| e.to_string())?;

    let stored = conn.query_row(
        "SELECT value FROM app_settings WHERE key = ?",
        [groups_key(project_id)],
        |row| row.get::<_, String>(0),
    );

    match stored {
        Ok(json) => Ok(serde_json::from_str(&json).unwrap_or_default()),
        Err(_) => Ok(Vec::new()),
    }
}

fn save_stored_groups(
    state: &AppState,
    project_id: &Uuid,
    groups: &[CharacterGroup],
) -> Result<(), String> {
    let conn = state.db.get().map_err(|e| e.to_string())?;
    let json = serde_json::to_string(groups).map_err(|e| e.to_string())?;

    conn.execute(
        "INSERT OR REPLACE INTO app_settings (key, value) VALUES (?, ?)",
        [groups_key(project_id), json],
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

/// Every group a project's cards can belong to: the explicitly created ones,
/// plus one derived from each distinct `characters.series` not already covered.
///
/// Sorted by name, as the file-based manager sorted them.
fn all_groups(state: &AppState, project_id: &Uuid) -> Result<Vec<CharacterGroup>, String> {
    let mut groups = stored_groups(state, project_id)?;

    for character in
        service::list_characters_for_project(&state.db, project_id).map_err(|e| e.to_string())?
    {
        let Some(series) = character.series.as_deref().map(str::trim).filter(|s| !s.is_empty())
        else {
            continue;
        };
        if groups.iter().any(|g| g.name == series) {
            continue;
        }

        // Hashed rather than random so the id survives a restart, exactly as the
        // export's directory name does.
        groups.push(CharacterGroup {
            id: short_hash(series),
            name: series.to_string(),
            description: String::new(),
            created_at: character.created_at,
            updated_at: character.updated_at,
        });
    }

    groups.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(groups)
}

/// The display name of a group id, which is what a character's `series` holds.
fn group_name(state: &AppState, project_id: &Uuid, group_id: &str) -> Result<String, String> {
    all_groups(state, project_id)?
        .into_iter()
        .find(|g| g.id == group_id)
        .map(|g| g.name)
        .ok_or_else(|| format!("Group not found: {}", group_id))
}

// ============================================================
// Card projection
// ============================================================

/// A card resolved to the rows behind it.
struct CardRef {
    character: Character,
    phase: CharacterPhase,
    /// Whether the character has more than one phase, which is what decides
    /// whether the card's name carries a phase suffix.
    multi_phase: bool,
}

/// Project a phase onto the legacy card shape.
///
/// The struct is `housecat_core::character::CharacterCard` itself, so the JSON
/// cannot drift from what the file-based manager produced.
fn to_card(character: &Character, phase: &CharacterPhase, multi_phase: bool) -> CharacterCard {
    let spec = phase.voice_spec.clone().unwrap_or_default();

    let mut voice_profile = spec.to_voice_profile();
    // A card distilled from a SillyTavern card states no formality, and the
    // frontend's select expects one of the four legacy values.
    if voice_profile.formality.trim().is_empty() {
        voice_profile.formality = CharacterVoiceProfile::default().formality;
    }

    CharacterCard {
        id: phase.id.to_string(),
        name: if multi_phase {
            format!("{} ({})", character.name, phase.name)
        } else {
            character.name.clone()
        },
        group: character.series.clone(),
        voice_profile,
        vocabulary_notes: spec.vocabulary_notes.clone(),
        example_segment_ids: phase.example_segment_ids.clone(),
        created_at: phase.created_at,
        updated_at: phase.updated_at,
    }
}

/// Resolve a card id to its phase and character, within one project.
///
/// A phase whose character is not linked to the project is not a card of that
/// project, exactly as a card file outside the project directory was not.
fn find_card(
    state: &AppState,
    project_id: &Uuid,
    card_id: &Uuid,
) -> Result<Option<CardRef>, String> {
    let repo = CharacterRepository::new(&state.db);

    let Some(phase) = repo.get_phase(card_id).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let Some(character) = repo
        .get_character(&phase.character_id)
        .map_err(|e| e.to_string())?
    else {
        return Ok(None);
    };
    if repo
        .get_project_character(project_id, &character.id)
        .map_err(|e| e.to_string())?
        .is_none()
    {
        return Ok(None);
    }

    let multi_phase = repo
        .list_phases(&character.id)
        .map_err(|e| e.to_string())?
        .len()
        > 1;

    Ok(Some(CardRef {
        character,
        phase,
        multi_phase,
    }))
}

/// Every card of a project, sorted by name.
fn project_cards(state: &AppState, project_id: &Uuid) -> Result<Vec<CharacterCard>, String> {
    let repo = CharacterRepository::new(&state.db);
    let mut cards = Vec::new();

    for character in
        service::list_characters_for_project(&state.db, project_id).map_err(|e| e.to_string())?
    {
        let phases = repo
            .list_phases(&character.id)
            .map_err(|e| e.to_string())?;
        let multi_phase = phases.len() > 1;
        for phase in &phases {
            cards.push(to_card(&character, phase, multi_phase));
        }
    }

    cards.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(cards)
}

// ============================================================
// Character Card Group Commands
// ============================================================

/// Create a new character card group.
#[tauri::command]
pub async fn create_character_card_group(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
    description: Option<String>,
) -> Result<CharacterGroup, String> {
    let project_id = parse_id("project_id", &project_id)?;

    let group = CharacterGroup::new(name, description.unwrap_or_default());
    let mut groups = stored_groups(&state, &project_id)?;
    groups.push(group.clone());
    save_stored_groups(&state, &project_id, &groups)?;

    Ok(group)
}

/// Update a character card group.
///
/// Renaming a group renames the `series` of every character in it, so the cards
/// stay in it.
#[tauri::command]
pub async fn update_character_card_group(
    state: State<'_, AppState>,
    project_id: String,
    id: String,
    name: String,
    description: Option<String>,
) -> Result<(), String> {
    let project_id = parse_id("project_id", &project_id)?;
    let description = description.unwrap_or_default();

    let previous_name = group_name(&state, &project_id, &id)?;
    let now = chrono::Utc::now();

    let mut groups = stored_groups(&state, &project_id)?;
    match groups.iter_mut().find(|g| g.id == id) {
        Some(group) => {
            group.name = name.clone();
            group.description = description;
            group.updated_at = now;
        }
        // A derived group has no record yet; give it one so the edit sticks,
        // keeping the id it was already listed under.
        None => groups.push(CharacterGroup {
            id: id.clone(),
            name: name.clone(),
            description,
            created_at: now,
            updated_at: now,
        }),
    }
    save_stored_groups(&state, &project_id, &groups)?;

    if previous_name != name {
        for mut character in service::list_characters_for_project(&state.db, &project_id)
            .map_err(|e| e.to_string())?
        {
            if character.series.as_deref() == Some(previous_name.as_str()) {
                character.series = Some(name.clone());
                service::update_character(&state.db, &character).map_err(|e| e.to_string())?;
            }
        }
    }

    Ok(())
}

/// Delete a character card group and every card in it.
///
/// The cards go the way [`delete_character_card`] takes them: the phase is
/// deleted, and a character left with no phases is unlinked from the project
/// rather than deleted from the library. **No file is touched** — the card files
/// under `.housecat/characters/` stay where they are, so this is reversible by
/// re-ingesting them.
#[tauri::command]
pub async fn delete_character_card_group(
    state: State<'_, AppState>,
    project_id: String,
    id: String,
) -> Result<(), String> {
    let project_id = parse_id("project_id", &project_id)?;
    let name = group_name(&state, &project_id, &id)?;

    for character in
        service::list_characters_for_project(&state.db, &project_id).map_err(|e| e.to_string())?
    {
        if character.series.as_deref() != Some(name.as_str()) {
            continue;
        }
        for phase in service::list_phases(&state.db, &character.id).map_err(|e| e.to_string())? {
            service::delete_phase(&state.db, &phase.id).map_err(|e| e.to_string())?;
        }
        service::unlink_from_project(&state.db, &project_id, &character.id)
            .map_err(|e| e.to_string())?;
    }

    let groups: Vec<CharacterGroup> = stored_groups(&state, &project_id)?
        .into_iter()
        .filter(|g| g.id != id)
        .collect();
    save_stored_groups(&state, &project_id, &groups)?;

    Ok(())
}

/// List all character card groups.
#[tauri::command]
pub async fn list_character_card_groups(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<CharacterGroup>, String> {
    let project_id = parse_id("project_id", &project_id)?;
    ensure_legacy_ingest(&state, &project_id);
    all_groups(&state, &project_id)
}

// ============================================================
// Character Card Commands
// ============================================================

/// Create a new character card.
///
/// A card is a phase of a character. When a character with the derived key
/// already exists the card becomes another phase of it rather than a second
/// character, so the identity translation units key off stays stable.
#[tauri::command]
pub async fn create_character_card(
    state: State<'_, AppState>,
    project_id: String,
    group_id: Option<String>,
    name: String,
    voice_profile: CharacterVoiceProfile,
    vocabulary_notes: Option<String>,
    example_segment_ids: Option<Vec<String>>,
) -> Result<CharacterCard, String> {
    let project_id = parse_id("project_id", &project_id)?;

    let series = match group_id.as_deref() {
        Some(id) => Some(group_name(&state, &project_id, id)?),
        None => None,
    };

    let key = match series.as_deref() {
        Some(group) => format!("{}/{}", slugify(group, "group"), slugify(&name, "character")),
        None => slugify(&name, "character"),
    };

    let (mut character, created) =
        service::get_or_create_character(&state.db, &key, &name).map_err(|e| e.to_string())?;
    if created && character.series.is_none() && series.is_some() {
        character.series = series;
        service::update_character(&state.db, &character).map_err(|e| e.to_string())?;
    }

    let mut spec = VoiceSpec::from(&voice_profile);
    spec.vocabulary_notes = vocabulary_notes.unwrap_or_default();

    let phase_key = unique_phase_key(&state, &character.id, "default")?;
    let mut phase = service::create_phase(&state.db, &character.id, &phase_key, "Default", None)
        .map_err(|e| e.to_string())?;
    phase.voice_spec = Some(spec);
    phase.example_segment_ids = example_segment_ids.unwrap_or_default();
    service::update_phase(&state.db, &phase).map_err(|e| e.to_string())?;

    // A character with phases but no default phase would give every unbounded
    // segment a NULL voice.
    if character.default_phase_id.is_none() {
        character = service::set_default_phase(&state.db, &character.id, Some(&phase.id))
            .map_err(|e| e.to_string())?;
    }
    service::link_to_project(&state.db, &project_id, &character.id, Some(&phase.id))
        .map_err(|e| e.to_string())?;

    let multi_phase = service::list_phases(&state.db, &character.id)
        .map_err(|e| e.to_string())?
        .len()
        > 1;

    Ok(to_card(&character, &phase, multi_phase))
}

/// Update a character card.
///
/// The name goes to the character when the card is its only phase, and to the
/// phase otherwise — a multi-phase character's card name is
/// `"Character (Phase)"`, and writing that back as the character's name would
/// corrupt it. `group_id` of null leaves the group alone, as the file-based
/// manager did.
#[tauri::command]
pub async fn update_character_card(
    state: State<'_, AppState>,
    project_id: String,
    id: String,
    group_id: Option<String>,
    name: String,
    voice_profile: CharacterVoiceProfile,
    vocabulary_notes: Option<String>,
    example_segment_ids: Option<Vec<String>>,
) -> Result<(), String> {
    let project_id = parse_id("project_id", &project_id)?;
    let card_id = parse_id("id", &id)?;

    let card = find_card(&state, &project_id, &card_id)?
        .ok_or_else(|| format!("Card not found: {}", id))?;
    let CardRef {
        mut character,
        mut phase,
        multi_phase,
    } = card;

    let mut spec = phase.voice_spec.clone().unwrap_or_default();
    let updated = VoiceSpec::from(&voice_profile);
    spec.formality = updated.formality;
    spec.speech_patterns = updated.speech_patterns;
    spec.pronouns = updated.pronouns;
    spec.sentence_endings = updated.sentence_endings;
    spec.notes = updated.notes;
    spec.vocabulary_notes = vocabulary_notes.unwrap_or_default();

    phase.voice_spec = Some(spec);
    phase.example_segment_ids = example_segment_ids.unwrap_or_default();
    if multi_phase {
        phase.name = name.clone();
    }
    service::update_phase(&state.db, &phase).map_err(|e| e.to_string())?;

    let series = match group_id.as_deref() {
        Some(group_id) => Some(group_name(&state, &project_id, group_id)?),
        None => None,
    };

    let rename = !multi_phase && character.name != name;
    let regroup = series.is_some() && character.series != series;
    if rename || regroup {
        if rename {
            character.name = name;
        }
        if regroup {
            character.series = series;
        }
        service::update_character(&state.db, &character).map_err(|e| e.to_string())?;
    }

    Ok(())
}

/// Delete a character card.
///
/// Deletes the phase. A character left with no phases is unlinked from the
/// project but kept in the library: characters are library-global, and deleting
/// one would cascade into phase boundaries and clear `segments.speaker_id`.
#[tauri::command]
pub async fn delete_character_card(
    state: State<'_, AppState>,
    project_id: String,
    id: String,
) -> Result<(), String> {
    let project_id = parse_id("project_id", &project_id)?;
    let card_id = parse_id("id", &id)?;

    let card = find_card(&state, &project_id, &card_id)?
        .ok_or_else(|| format!("Card not found: {}", id))?;

    service::delete_phase(&state.db, &card.phase.id).map_err(|e| e.to_string())?;

    if service::list_phases(&state.db, &card.character.id)
        .map_err(|e| e.to_string())?
        .is_empty()
    {
        service::unlink_from_project(&state.db, &project_id, &card.character.id)
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}

/// Get a character card by ID.
#[tauri::command]
pub async fn get_character_card(
    state: State<'_, AppState>,
    project_id: String,
    id: String,
) -> Result<Option<CharacterCard>, String> {
    let project_id = parse_id("project_id", &project_id)?;
    let card_id = parse_id("id", &id)?;

    Ok(find_card(&state, &project_id, &card_id)?
        .map(|card| to_card(&card.character, &card.phase, card.multi_phase)))
}

/// List character cards, optionally filtered by group.
#[tauri::command]
pub async fn list_character_cards(
    state: State<'_, AppState>,
    project_id: String,
    group_id: Option<String>,
) -> Result<Vec<CharacterCard>, String> {
    let project_id = parse_id("project_id", &project_id)?;
    ensure_legacy_ingest(&state, &project_id);

    let cards = project_cards(&state, &project_id)?;

    match group_id.as_deref() {
        None => Ok(cards),
        Some(group_id) => {
            let name = group_name(&state, &project_id, group_id)?;
            Ok(cards
                .into_iter()
                .filter(|c| c.group.as_deref() == Some(name.as_str()))
                .collect())
        }
    }
}

// ============================================================
// Import/Export Commands
// ============================================================

/// Import a character card from another project.
///
/// Characters are library-global, so this links the existing character into the
/// target project rather than copying it — the same voice in a sequel is the
/// same voice, and forking it would split the translation-unit scope in two. A
/// `target_group_id` is applied only when the character has no series yet;
/// overwriting one would regroup the character in the source project too.
#[tauri::command]
pub async fn import_character_card(
    state: State<'_, AppState>,
    source_project_id: String,
    target_project_id: String,
    card_id: String,
    target_group_id: Option<String>,
) -> Result<CharacterCard, String> {
    let source_project_id = parse_id("source_project_id", &source_project_id)?;
    let target_project_id = parse_id("target_project_id", &target_project_id)?;
    let card_uuid = parse_id("card_id", &card_id)?;

    let card = find_card(&state, &source_project_id, &card_uuid)?
        .ok_or_else(|| format!("Card not found: {}", card_id))?;
    let CardRef {
        mut character,
        phase,
        multi_phase,
    } = card;

    if let Some(group_id) = target_group_id.as_deref() {
        let series = group_name(&state, &target_project_id, group_id)?;
        if character
            .series
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_none()
        {
            character.series = Some(series);
            service::update_character(&state.db, &character).map_err(|e| e.to_string())?;
        }
    }

    service::link_to_project(&state.db, &target_project_id, &character.id, Some(&phase.id))
        .map_err(|e| e.to_string())?;

    Ok(to_card(&character, &phase, multi_phase))
}

/// List character cards from another project (for the import picker).
#[tauri::command]
pub async fn list_importable_character_cards(
    state: State<'_, AppState>,
    source_project_id: String,
) -> Result<Vec<CharacterCard>, String> {
    let project_id = parse_id("source_project_id", &source_project_id)?;
    ensure_legacy_ingest(&state, &project_id);
    project_cards(&state, &project_id)
}

// ============================================================
// Helpers
// ============================================================

/// Find a free phase key within a character: `base`, `base-2`, `base-3`, ...
///
/// `(character_id, key)` is UNIQUE, so two cards created for one character must
/// not collide.
fn unique_phase_key(state: &AppState, character_id: &Uuid, base: &str) -> Result<String, String> {
    let repo = CharacterRepository::new(&state.db);

    if repo
        .get_phase_by_key(character_id, base)
        .map_err(|e| e.to_string())?
        .is_none()
    {
        return Ok(base.to_string());
    }
    for n in 2..1000 {
        let candidate = format!("{}-{}", base, n);
        if repo
            .get_phase_by_key(character_id, &candidate)
            .map_err(|e| e.to_string())?
            .is_none()
        {
            return Ok(candidate);
        }
    }
    Ok(format!("{}-{}", base, Uuid::new_v4()))
}

/// URL-safe slug, falling back to `fallback` when nothing survives (a name like
/// `"???"` slugifies to nothing).
///
/// Matches the key derivation the legacy ingest uses, so a card created here and
/// the same card ingested from a file land on the same character.
fn slugify(s: &str, fallback: &str) -> String {
    let slug: String = s
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");

    if slug.is_empty() {
        fallback.to_string()
    } else {
        slug
    }
}

/// FNV-1a as 8 hex digits, the shape of a legacy short id.
///
/// Deterministic on purpose: a derived group's id must not move between calls,
/// or the frontend's selected group would evaporate on every refresh. Mirrors
/// the hash the character export names its directories with.
fn short_hash(input: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in input.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{:08x}", hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The derived group id must be stable and short-id shaped, or the frontend
    /// loses its group selection whenever the list is refetched.
    #[test]
    fn short_hash_is_stable_and_eight_hex_digits() {
        assert_eq!(short_hash("Ikusa Otome Valkyrie").len(), 8);
        assert_eq!(
            short_hash("Ikusa Otome Valkyrie"),
            short_hash("Ikusa Otome Valkyrie")
        );
        assert_ne!(short_hash("a"), short_hash("b"));
        assert!(short_hash("a").chars().all(|c| c.is_ascii_hexdigit()));
    }

    /// Key derivation has to agree with `services::character`'s, or a card
    /// created here and the same card ingested from a file would become two
    /// characters.
    #[test]
    fn slugify_matches_the_ingest_key_derivation() {
        assert_eq!(slugify("Miyako Amane", "x"), "miyako-amane");
        assert_eq!(slugify("Special@#$Chars!", "x"), "special-chars");
        assert_eq!(slugify("???", "character"), "character");
        assert_eq!(slugify("", "character"), "character");
    }

    /// The card JSON is the legacy struct itself, so the field names the
    /// frontend reads cannot drift. This pins the ones it actually uses.
    #[test]
    fn a_projected_card_serializes_with_the_legacy_field_names() {
        let character = Character::new("miyako".to_string(), "Miyako".to_string());
        let phase = CharacterPhase::new(character.id, "default".to_string(), "Default".to_string(), 0);

        let card = to_card(&character, &phase, false);
        let json = serde_json::to_value(&card).unwrap();

        for key in [
            "id",
            "name",
            "group",
            "voiceProfile",
            "vocabularyNotes",
            "exampleSegmentIds",
            "createdAt",
            "updatedAt",
        ] {
            assert!(json.get(key).is_some(), "card JSON lost `{}`", key);
        }
        for key in [
            "formality",
            "speechPatterns",
            "pronouns",
            "sentenceEndings",
            "notes",
        ] {
            assert!(
                json["voiceProfile"].get(key).is_some(),
                "voiceProfile lost `{}`",
                key
            );
        }

        // A phase with no card carries no voice spec; the frontend's select
        // still needs one of the four legacy formality values.
        assert_eq!(json["voiceProfile"]["formality"], "neutral");
        assert_eq!(json["id"], phase.id.to_string());
        assert_eq!(json["name"], "Miyako");
        assert_eq!(json["group"], serde_json::Value::Null);
    }

    /// A character with several phases needs distinguishable card names.
    #[test]
    fn a_multi_phase_character_names_its_cards_after_the_phase() {
        let character = Character::new("miyako".to_string(), "Miyako".to_string());
        let phase = CharacterPhase::new(character.id, "p3".to_string(), "Act 3".to_string(), 2);

        assert_eq!(to_card(&character, &phase, false).name, "Miyako");
        assert_eq!(to_card(&character, &phase, true).name, "Miyako (Act 3)");
    }
}
