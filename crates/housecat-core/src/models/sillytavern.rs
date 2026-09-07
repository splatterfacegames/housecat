//! SillyTavern character card import model, and the distilled [`VoiceSpec`].
//!
//! Scope: **JSON cards only**. PNG-embedded cards (tEXt `chara` chunks) are out
//! of scope for this milestone.
//!
//! Every field is `#[serde(default)]` so that partial cards, V1 flat cards,
//! V3 cards and vendor variants all import without error. A card that is
//! missing half its fields is a normal card, not a parse failure — the raw JSON
//! is stored verbatim alongside the distilled spec, so nothing is lost even
//! when a field is not understood.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::character::CharacterVoiceProfile;

// ============================================================
// Card
// ============================================================

/// A SillyTavern character card, V2 envelope (`chara_card_v2`).
///
/// V3 cards (`chara_card_v3`) use the same `{spec, spec_version, data}` shape
/// and deserialize into this type; anything V3-specific survives in
/// [`CardData::extensions`] or in the verbatim JSON kept on the phase row.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CharacterCardV2 {
    /// Spec marker, e.g. `"chara_card_v2"`. Empty for a V1 flat card.
    #[serde(default)]
    pub spec: String,
    /// Spec version, e.g. `"2.0"`.
    #[serde(default)]
    pub spec_version: String,
    /// The card payload.
    #[serde(default)]
    pub data: CardData,
}

/// The payload of a character card.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CardData {
    /// Character name.
    #[serde(default)]
    pub name: String,
    /// Long-form description of who the character is.
    #[serde(default)]
    pub description: String,
    /// Personality summary.
    #[serde(default)]
    pub personality: String,
    /// Scenario / setting.
    #[serde(default)]
    pub scenario: String,
    /// The character's opening line.
    #[serde(default)]
    pub first_mes: String,
    /// Example dialogue, conventionally `<START>` blocks of `{{user}}:` and
    /// `{{char}}:` lines.
    #[serde(default)]
    pub mes_example: String,
    /// Notes from the card's author.
    #[serde(default)]
    pub creator_notes: String,
    /// System prompt override.
    #[serde(default)]
    pub system_prompt: String,
    /// Post-history instructions (jailbreak slot).
    #[serde(default)]
    pub post_history_instructions: String,
    /// Alternative opening lines.
    #[serde(default)]
    pub alternate_greetings: Vec<String>,
    /// Lorebook, kept as opaque JSON.
    #[serde(default)]
    pub character_book: Option<serde_json::Value>,
    /// Free-form tags.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Card author.
    #[serde(default)]
    pub creator: String,
    /// Author-assigned version string.
    #[serde(default)]
    pub character_version: String,
    /// Vendor extensions, kept as opaque JSON.
    #[serde(default)]
    pub extensions: serde_json::Value,
}

impl CharacterCardV2 {
    /// Parse a card from JSON, accepting both the V2/V3 envelope and a V1 flat
    /// card (one with the fields at the top level and no `data` object).
    ///
    /// Ambiguity resolves to the envelope: if a `data` object is present it
    /// wins, and the top level is not consulted.
    pub fn from_json_str(json: &str) -> Result<Self, serde_json::Error> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        Ok(Self::from_json_value(value))
    }

    /// Same as [`Self::from_json_str`] but from an already-parsed value.
    pub fn from_json_value(value: serde_json::Value) -> Self {
        let has_data = value.get("data").map(|d| d.is_object()).unwrap_or(false);

        if has_data {
            serde_json::from_value(value).unwrap_or_default()
        } else {
            // V1 flat card: the payload fields sit at the top level.
            let data: CardData = serde_json::from_value(value.clone()).unwrap_or_default();
            let spec = value
                .get("spec")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let spec_version = value
                .get("spec_version")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            Self {
                spec,
                spec_version,
                data,
            }
        }
    }
}

// ============================================================
// Voice spec
// ============================================================

/// One line of example dialogue kept for prompting.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExampleLine {
    /// Who says it, as printed on the card.
    #[serde(default)]
    pub speaker: String,
    /// What they say.
    #[serde(default)]
    pub text: String,
}

/// The distilled description of a character phase's voice.
///
/// This is a **strict superset** of [`CharacterVoiceProfile`]: the first five
/// fields are exactly that type's fields, so a legacy `.housecat/characters`
/// file card converts in both directions without loss. Everything below them is
/// new.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceSpec {
    // --- superset of CharacterVoiceProfile (lossless legacy ingest) ---
    /// Register: how formal this character speaks.
    #[serde(default)]
    pub formality: String,
    /// Characteristic speech patterns.
    #[serde(default)]
    pub speech_patterns: String,
    /// Pronoun usage.
    #[serde(default)]
    pub pronouns: String,
    /// Characteristic sentence endings.
    #[serde(default)]
    pub sentence_endings: String,
    /// Free-form translator notes.
    #[serde(default)]
    pub notes: String,

    // --- new in Milestone B ---
    /// Terminology guidance; carries `CharacterCard::vocabulary_notes` across
    /// a legacy ingest.
    #[serde(default)]
    pub vocabulary_notes: String,
    /// Who the character is.
    #[serde(default)]
    pub summary: String,
    /// Personality summary.
    #[serde(default)]
    pub personality: String,
    /// Scenario / setting.
    #[serde(default)]
    pub scenario: String,
    /// Tags carried from the source card.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Example dialogue lines in this voice.
    #[serde(default)]
    pub example_lines: Vec<ExampleLine>,
    /// Anything else worth keeping, e.g. card creator and version.
    #[serde(default)]
    pub extra: HashMap<String, String>,
}

impl VoiceSpec {
    /// Project this spec back down to the legacy file-card voice profile.
    ///
    /// Only the five legacy fields survive, by construction — this is the lossy
    /// direction, and it is lossless for a spec that came from a legacy card.
    pub fn to_voice_profile(&self) -> CharacterVoiceProfile {
        CharacterVoiceProfile {
            formality: self.formality.clone(),
            speech_patterns: self.speech_patterns.clone(),
            pronouns: self.pronouns.clone(),
            sentence_endings: self.sentence_endings.clone(),
            notes: self.notes.clone(),
        }
    }

    /// True when the spec carries nothing at all.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl From<&CharacterVoiceProfile> for VoiceSpec {
    fn from(profile: &CharacterVoiceProfile) -> Self {
        Self {
            formality: profile.formality.clone(),
            speech_patterns: profile.speech_patterns.clone(),
            pronouns: profile.pronouns.clone(),
            sentence_endings: profile.sentence_endings.clone(),
            notes: profile.notes.clone(),
            ..Self::default()
        }
    }
}

impl From<CharacterVoiceProfile> for VoiceSpec {
    fn from(profile: CharacterVoiceProfile) -> Self {
        Self::from(&profile)
    }
}

// ============================================================
// Distillation
// ============================================================

/// Turn a character card into a [`VoiceSpec`], deterministically and without an
/// LLM.
///
/// This is a faithful projection, not an interpretation. In particular
/// `formality`, `speech_patterns`, `pronouns` and `sentence_endings` are left
/// empty: a card does not state them, and guessing them here would fabricate
/// exactly the kind of voice instruction this milestone exists to keep honest.
/// A human (or a later, explicitly-invoked step) fills them in.
///
/// The function is pure: the same card always distills to the same spec.
pub fn distill(card: &CharacterCardV2) -> VoiceSpec {
    let data = &card.data;

    let mut example_lines = Vec::new();

    // The opening line is the single most representative sample of the voice.
    let first_mes = data.first_mes.trim();
    if !first_mes.is_empty() {
        example_lines.push(ExampleLine {
            speaker: data.name.trim().to_string(),
            text: first_mes.to_string(),
        });
    }

    example_lines.extend(parse_example_dialogue(&data.mes_example, data.name.trim()));

    for greeting in &data.alternate_greetings {
        let greeting = greeting.trim();
        if !greeting.is_empty() {
            example_lines.push(ExampleLine {
                speaker: data.name.trim().to_string(),
                text: greeting.to_string(),
            });
        }
    }

    let mut extra = HashMap::new();
    if !data.creator.trim().is_empty() {
        extra.insert("creator".to_string(), data.creator.trim().to_string());
    }
    if !data.character_version.trim().is_empty() {
        extra.insert(
            "character_version".to_string(),
            data.character_version.trim().to_string(),
        );
    }
    if !card.spec.trim().is_empty() {
        extra.insert("spec".to_string(), card.spec.trim().to_string());
    }

    VoiceSpec {
        // Never inferred from a card.
        formality: String::new(),
        speech_patterns: String::new(),
        pronouns: String::new(),
        sentence_endings: String::new(),

        notes: data.creator_notes.trim().to_string(),
        vocabulary_notes: String::new(),
        summary: data.description.trim().to_string(),
        personality: data.personality.trim().to_string(),
        scenario: data.scenario.trim().to_string(),
        tags: data
            .tags
            .iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect(),
        example_lines,
        extra,
    }
}

/// Pull the character's own lines out of a `mes_example` block.
///
/// Recognises `{{char}}: text` and `<name>: text` where `<name>` is the card's
/// own name. `<START>` markers, `{{user}}:` lines and anything unrecognised are
/// skipped — an unparseable example block yields no examples rather than a
/// guess.
fn parse_example_dialogue(mes_example: &str, char_name: &str) -> Vec<ExampleLine> {
    let mut lines = Vec::new();
    let name_prefix = if char_name.is_empty() {
        None
    } else {
        Some(format!("{}:", char_name))
    };

    for raw in mes_example.lines() {
        let line = raw.trim();
        if line.is_empty() || line.eq_ignore_ascii_case("<start>") {
            continue;
        }

        let text = match strip_prefix_ci(line, "{{char}}:") {
            Some(rest) => rest,
            None => match name_prefix
                .as_deref()
                .and_then(|prefix| strip_prefix_ci(line, prefix))
            {
                Some(rest) => rest,
                None => continue,
            },
        };

        if !text.is_empty() {
            lines.push(ExampleLine {
                speaker: char_name.to_string(),
                text: text.to_string(),
            });
        }
    }

    lines
}

/// Case-insensitive, UTF-8-safe prefix strip.
fn strip_prefix_ci<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    if line.len() < prefix.len() || !line.is_char_boundary(prefix.len()) {
        return None;
    }
    if line[..prefix.len()].to_lowercase() == prefix.to_lowercase() {
        Some(line[prefix.len()..].trim())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_card() -> CharacterCardV2 {
        CharacterCardV2 {
            spec: "chara_card_v2".to_string(),
            spec_version: "2.0".to_string(),
            data: CardData {
                name: "Miyako".to_string(),
                description: "  A quiet transfer student.  ".to_string(),
                personality: "Reserved, watchful".to_string(),
                scenario: "Third year of high school".to_string(),
                first_mes: "...oh. You're here.".to_string(),
                mes_example: "<START>\n{{user}}: Hi.\n{{char}}: ...hi.\nMiyako: Don't stare.\nNarrator: She looks away."
                    .to_string(),
                creator_notes: "Do not soften her.".to_string(),
                tags: vec!["kuudere".to_string(), "  ".to_string()],
                creator: "someone".to_string(),
                character_version: "1.2".to_string(),
                ..CardData::default()
            },
        }
    }

    /// A card missing almost everything is a normal card, not an error. This is
    /// what makes partial and vendor-variant cards importable.
    #[test]
    fn a_card_with_only_a_name_deserializes_without_error() {
        let card: CharacterCardV2 =
            serde_json::from_str(r#"{"data": {"name": "Miyako"}}"#).unwrap();
        assert_eq!(card.data.name, "Miyako");
        assert_eq!(card.data.description, "");
        assert!(card.data.alternate_greetings.is_empty());
    }

    /// An entirely empty object must still deserialize.
    #[test]
    fn an_empty_object_deserializes_to_the_default_card() {
        let card: CharacterCardV2 = serde_json::from_str("{}").unwrap();
        assert_eq!(card, CharacterCardV2::default());
    }

    /// Unknown fields (V3 additions, vendor extensions) must not fail the
    /// import.
    #[test]
    fn unknown_fields_are_ignored_rather_than_rejected() {
        let json = r#"{
            "spec": "chara_card_v3",
            "spec_version": "3.0",
            "data": { "name": "Miyako", "nickname": "Miya", "group_only_greetings": [] }
        }"#;
        let card = CharacterCardV2::from_json_str(json).unwrap();
        assert_eq!(card.spec, "chara_card_v3");
        assert_eq!(card.data.name, "Miyako");
    }

    /// V1 cards put the payload at the top level with no `data` object.
    #[test]
    fn a_v1_flat_card_is_read_as_a_card() {
        let json = r#"{"name": "Miyako", "description": "A quiet transfer student."}"#;
        let card = CharacterCardV2::from_json_str(json).unwrap();
        assert_eq!(card.data.name, "Miyako");
        assert_eq!(card.data.description, "A quiet transfer student.");
    }

    /// When both shapes are present the envelope wins, so a V2 card is never
    /// misread from stray top-level keys.
    #[test]
    fn the_data_envelope_wins_over_top_level_fields() {
        let json = r#"{"name": "Wrong", "data": {"name": "Miyako"}}"#;
        let card = CharacterCardV2::from_json_str(json).unwrap();
        assert_eq!(card.data.name, "Miyako");
    }

    /// `distill` must be a pure function of the card.
    #[test]
    fn distill_is_deterministic() {
        let card = sample_card();
        assert_eq!(distill(&card), distill(&card));
    }

    /// Nothing in, nothing out — distillation never invents content.
    #[test]
    fn distill_of_an_empty_card_is_the_default_spec() {
        assert_eq!(distill(&CharacterCardV2::default()), VoiceSpec::default());
        assert!(distill(&CharacterCardV2::default()).is_empty());
    }

    /// The fields a card does not state are left empty rather than guessed.
    #[test]
    fn distill_never_infers_formality_or_speech_patterns() {
        let spec = distill(&sample_card());
        assert_eq!(spec.formality, "");
        assert_eq!(spec.speech_patterns, "");
        assert_eq!(spec.pronouns, "");
        assert_eq!(spec.sentence_endings, "");
    }

    #[test]
    fn distill_projects_card_prose_onto_the_spec() {
        let spec = distill(&sample_card());
        assert_eq!(spec.summary, "A quiet transfer student.");
        assert_eq!(spec.personality, "Reserved, watchful");
        assert_eq!(spec.scenario, "Third year of high school");
        assert_eq!(spec.notes, "Do not soften her.");
        assert_eq!(spec.tags, vec!["kuudere".to_string()]);
        assert_eq!(spec.extra.get("creator").map(String::as_str), Some("someone"));
        assert_eq!(
            spec.extra.get("character_version").map(String::as_str),
            Some("1.2")
        );
    }

    /// Example dialogue: the character's own lines are kept, the user's lines
    /// and unrecognised speakers are not.
    #[test]
    fn distill_keeps_only_the_characters_own_example_lines() {
        let spec = distill(&sample_card());
        let texts: Vec<&str> = spec.example_lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, vec!["...oh. You're here.", "...hi.", "Don't stare."]);
    }

    /// An example block in an unrecognised layout yields nothing rather than a
    /// guess.
    #[test]
    fn unrecognised_example_dialogue_yields_no_examples() {
        let mut card = CharacterCardV2::default();
        card.data.name = "Miyako".to_string();
        card.data.mes_example = "She said something. Then she left.".to_string();
        assert!(distill(&card).example_lines.is_empty());
    }

    /// The legacy file card must survive a trip through `VoiceSpec` unchanged,
    /// which is what makes the file-based cards ingestible without data loss.
    #[test]
    fn legacy_voice_profile_round_trips_through_voice_spec_losslessly() {
        let profile = CharacterVoiceProfile {
            formality: "formal".to_string(),
            speech_patterns: "Uses archaic language".to_string(),
            pronouns: "she/her".to_string(),
            sentence_endings: "Often ends with ...".to_string(),
            notes: "A noble character".to_string(),
        };
        let spec = VoiceSpec::from(&profile);
        let back = spec.to_voice_profile();

        assert_eq!(back.formality, profile.formality);
        assert_eq!(back.speech_patterns, profile.speech_patterns);
        assert_eq!(back.pronouns, profile.pronouns);
        assert_eq!(back.sentence_endings, profile.sentence_endings);
        assert_eq!(back.notes, profile.notes);
    }

    /// The default legacy profile also round-trips, including its "neutral"
    /// formality default.
    #[test]
    fn default_legacy_voice_profile_round_trips() {
        let profile = CharacterVoiceProfile::default();
        let back = VoiceSpec::from(&profile).to_voice_profile();
        assert_eq!(back.formality, "neutral");
        assert_eq!(back.notes, "");
    }

    /// A spec persisted before extra fields existed must still load.
    #[test]
    fn voice_spec_deserializes_from_a_partial_object() {
        let spec: VoiceSpec = serde_json::from_str(r#"{"formality": "casual"}"#).unwrap();
        assert_eq!(spec.formality, "casual");
        assert!(spec.example_lines.is_empty());
        assert!(spec.tags.is_empty());
    }
}
