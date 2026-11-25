//! Character cards: per-character voice references in the SillyTavern card format
//!
//! A card describes how one character in a script speaks, so a translator (or an
//! AI assistant, opt-in) can judge whether a line is in keeping with that voice.
//! Cards are stored in the SillyTavern shape so they can be moved in and out of
//! SillyTavern and other card tooling unchanged.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

/// A character card owned by a project
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterCard {
    pub id: Uuid,
    pub project_id: Uuid,
    /// Card payload, in the SillyTavern V2/V3 `data` shape
    pub data: CharacterCardData,
    /// Absolute path of the avatar image on disk, if the user picked one
    pub avatar_path: Option<String>,
    /// Monotonic revision, bumped on every save
    pub revision: u32,
    pub created_at: DateTime<Utc>,
    /// Timestamp of the current revision — segments last edited before this are
    /// "stale" with respect to the card
    pub modified_at: DateTime<Utc>,
    /// The narrative character this card is the sheet of (schema 11). A new
    /// card gets a character of its own, keyed from the card's id;
    /// `None` only after that character was deleted.
    #[serde(default)]
    pub character_id: Option<Uuid>,
    /// The phase of [`Self::character_id`] this card describes.
    #[serde(default)]
    pub phase_id: Option<Uuid>,
}

impl CharacterCard {
    pub fn new(project_id: Uuid, name: String) -> Self {
        let now = Utc::now();
        let id = Uuid::new_v4();
        let card_id = id.to_string();
        Self {
            character_id: Some(crate::db::card_sheet::sheet_character_id(&card_id)),
            phase_id: Some(crate::db::card_sheet::sheet_phase_id(&card_id)),
            id,
            project_id,
            data: CharacterCardData {
                name,
                ..Default::default()
            },
            avatar_path: None,
            revision: 1,
            created_at: now,
            modified_at: now,
        }
    }

    pub fn name(&self) -> &str {
        &self.data.name
    }
}

/// The SillyTavern character-card payload.
///
/// Unrecognised keys are captured in `extra` and written back out verbatim, so a
/// card authored by another tool survives a round trip through HouseCat.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CharacterCardData {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub personality: String,
    #[serde(default)]
    pub scenario: String,
    #[serde(default)]
    pub first_mes: String,
    #[serde(default)]
    pub mes_example: String,
    #[serde(default)]
    pub creator_notes: String,
    #[serde(default)]
    pub system_prompt: String,
    #[serde(default)]
    pub post_history_instructions: String,
    #[serde(default)]
    pub alternate_greetings: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub creator: String,
    #[serde(default)]
    pub character_version: String,
    /// `extensions` and any character book are kept as opaque JSON
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extensions: Map<String, Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl CharacterCardData {
    /// The fields that describe how the character speaks, as prompt-ready text.
    ///
    /// Empty sections are omitted so the caller never sends dangling headings to
    /// a translation or review model.
    pub fn voice_brief(&self) -> String {
        let sections: [(&str, &str); 6] = [
            ("Name", self.name.as_str()),
            ("Description", self.description.as_str()),
            ("Personality", self.personality.as_str()),
            ("Scenario", self.scenario.as_str()),
            ("Speech examples", self.mes_example.as_str()),
            ("Notes for translators", self.creator_notes.as_str()),
        ];
        sections
            .iter()
            .filter(|(_, value)| !value.trim().is_empty())
            .map(|(label, value)| format!("{}: {}", label, value.trim()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Whether the card carries enough voice information to be worth sending to
    /// a model or showing as a reference
    pub fn is_substantive(&self) -> bool {
        !self.description.trim().is_empty()
            || !self.personality.trim().is_empty()
            || !self.mes_example.trim().is_empty()
    }
}

/// A saved snapshot of a card, written on every save
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterCardRevision {
    pub card_id: Uuid,
    pub revision: u32,
    pub data: CharacterCardData,
    /// Optional note the user attached when saving
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// A speaker tag found in the source text, and the card it points at
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeakerMapping {
    pub project_id: Uuid,
    /// Speaker tag exactly as it appears in the imported file
    pub speaker: String,
    /// The card the tag resolves to: tag -> alias -> character -> phase ->
    /// that phase's card (`db::card_sheet::card_for_speaker_on`).
    pub card_id: Option<Uuid>,
    /// The narrative character the tag resolves to, card or not.
    #[serde(default)]
    pub character_id: Option<Uuid>,
    /// How many segments carry this speaker
    pub segment_count: u32,
}

/// A line flagged as predating the current revision of its character's card
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaleSegment {
    pub segment_id: Uuid,
    pub index: u32,
    pub source: String,
    pub target: String,
    pub speaker: String,
    pub modified_at: DateTime<Utc>,
}

/// An explicit, provider-agnostic request to rework a line against a card revision.
///
/// Created only when the user asks for it: editing a card never rewrites or
/// retranslates anything on its own.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReworkRequest {
    pub id: Uuid,
    pub project_id: Uuid,
    pub segment_id: Uuid,
    pub card_id: Uuid,
    /// Card revision the rework should bring the line in line with
    pub card_revision: u32,
    pub status: ReworkStatus,
    /// Who is expected to do the work; deliberately unassigned by default
    pub assignee: ReworkAssignee,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReworkStatus {
    Pending,
    InProgress,
    Done,
    Dismissed,
}

impl ReworkStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ReworkStatus::Pending => "pending",
            ReworkStatus::InProgress => "in_progress",
            ReworkStatus::Done => "done",
            ReworkStatus::Dismissed => "dismissed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pending" => Some(ReworkStatus::Pending),
            "in_progress" => Some(ReworkStatus::InProgress),
            "done" => Some(ReworkStatus::Done),
            "dismissed" => Some(ReworkStatus::Dismissed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReworkAssignee {
    Unassigned,
    Human,
    Ai,
}

impl ReworkAssignee {
    pub fn as_str(&self) -> &'static str {
        match self {
            ReworkAssignee::Unassigned => "unassigned",
            ReworkAssignee::Human => "human",
            ReworkAssignee::Ai => "ai",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "unassigned" => Some(ReworkAssignee::Unassigned),
            "human" => Some(ReworkAssignee::Human),
            "ai" => Some(ReworkAssignee::Ai),
            _ => None,
        }
    }
}

/// Whether a translated line reads like the character the card describes.
///
/// The verdict is advisory: it is never written to the segment and never changes
/// its review state. `checked_by` records which model produced it so a
/// translator can weigh it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceConsistencyResult {
    pub verdict: VoiceVerdict,
    pub rationale: String,
    pub character_name: String,
    pub card_revision: u32,
    pub checked_by: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceVerdict {
    InVoice,
    OffVoice,
    Unclear,
}

impl VoiceVerdict {
    /// Read a verdict out of free-form model output.
    ///
    /// Models rarely answer with a bare label, so the first recognised keyword
    /// wins and anything unrecognised stays `Unclear` rather than guessing.
    pub fn from_reply(reply: &str) -> Self {
        let lowered = reply.to_lowercase();
        let in_voice = lowered.find("in voice").or_else(|| lowered.find("in_voice"));
        let off_voice = lowered
            .find("off voice")
            .or_else(|| lowered.find("off_voice"))
            .or_else(|| lowered.find("out of character"));

        match (in_voice, off_voice) {
            (Some(a), Some(b)) => {
                if a <= b {
                    VoiceVerdict::InVoice
                } else {
                    VoiceVerdict::OffVoice
                }
            }
            (Some(_), None) => VoiceVerdict::InVoice,
            (None, Some(_)) => VoiceVerdict::OffVoice,
            (None, None) => VoiceVerdict::Unclear,
        }
    }
}

/// Speaker tag carried by a segment, as produced by the game-text parsers.
///
/// The Lua parser stores `{TAG, defining/file.moon}` comments in
/// `SegmentMetadata::resname`; the speaker is the part before the first comma.
pub fn speaker_from_resname(resname: &str) -> Option<String> {
    let speaker = resname
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches(|c| c == '{' || c == '}')
        .trim();
    if speaker.is_empty() {
        None
    } else {
        Some(speaker.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts_are_read_from_prose_replies() {
        assert_eq!(
            VoiceVerdict::from_reply("IN VOICE — she is always this curt."),
            VoiceVerdict::InVoice
        );
        assert_eq!(
            VoiceVerdict::from_reply("This is off voice; far too polite."),
            VoiceVerdict::OffVoice
        );
        assert_eq!(
            VoiceVerdict::from_reply("The line reads out of character."),
            VoiceVerdict::OffVoice
        );
        // A reply that mentions both is taken at its first, i.e. leading, verdict.
        assert_eq!(
            VoiceVerdict::from_reply("In voice, not off voice."),
            VoiceVerdict::InVoice
        );
        assert_eq!(VoiceVerdict::from_reply("Hard to say."), VoiceVerdict::Unclear);
    }

    /// Verbatim replies captured from a real Ollama model (qwen2.5:1.5b,
    /// aliased to translategemma:12b) answering the `check_voice_consistency`
    /// prompt on the LocJAM EN→JA project. Guards the first-verdict-wins rule
    /// against the shapes a small model actually emits.
    #[test]
    fn verdicts_are_read_from_real_model_replies() {
        assert_eq!(
            VoiceVerdict::from_reply(
                "IN VOICE\nThe translated line reads as something this character would say, \
                 maintaining her sharp, dry wit and guarded demeanor."
            ),
            VoiceVerdict::InVoice
        );
        // The model's first line is authoritative even when its own
        // justification argues the opposite verdict.
        assert_eq!(
            VoiceVerdict::from_reply(
                "IN VOICE\n\nThe translated line does not read as something this character would \
                 say. The character is described as brusque, guarded, and dryly funny, and the \
                 translated line is formal and polite, which is inconsistent with the character's \
                 personality."
            ),
            VoiceVerdict::InVoice
        );
        // A bare leading label followed by the opposite label still resolves
        // to the leading one.
        assert_eq!(
            VoiceVerdict::from_reply("IN VOICE\nOFF VOICE"),
            VoiceVerdict::InVoice
        );
        // Echo-style justification keeps the verdict.
        assert_eq!(
            VoiceVerdict::from_reply("IN VOICE\n\nFine."),
            VoiceVerdict::InVoice
        );
    }

    #[test]
    fn voice_brief_skips_empty_sections() {
        let data = CharacterCardData {
            name: "Ines".to_string(),
            personality: "  brusque, impatient  ".to_string(),
            ..Default::default()
        };

        assert_eq!(
            data.voice_brief(),
            "Name: Ines\nPersonality: brusque, impatient"
        );
    }

    #[test]
    fn a_card_with_only_a_name_is_not_substantive() {
        let data = CharacterCardData {
            name: "Ines".to_string(),
            ..Default::default()
        };
        assert!(!data.is_substantive());

        let described = CharacterCardData {
            description: "A tired detective.".to_string(),
            ..data
        };
        assert!(described.is_substantive());
    }

    #[test]
    fn speaker_comes_from_the_part_before_the_defining_file() {
        assert_eq!(
            speaker_from_resname("INES, rooms/present.moon").as_deref(),
            Some("INES")
        );
        assert_eq!(speaker_from_resname("NARRATOR").as_deref(), Some("NARRATOR"));
        assert_eq!(speaker_from_resname("  , rooms/present.moon"), None);
        assert_eq!(speaker_from_resname(""), None);
    }

    #[test]
    fn unknown_card_keys_survive_a_round_trip() {
        let json = r#"{"name":"Ines","description":"Detective","depth_prompt":{"depth":4},
            "talkativeness":"0.5"}"#;

        let data: CharacterCardData = serde_json::from_str(json).unwrap();
        let out = serde_json::to_value(&data).unwrap();

        assert_eq!(out["depth_prompt"]["depth"], 4);
        assert_eq!(out["talkativeness"], "0.5");
        assert_eq!(out["name"], "Ines");
    }
}
