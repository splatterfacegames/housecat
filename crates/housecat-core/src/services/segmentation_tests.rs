//! Tests for `services::segmentation`.
//!
//! The invariants these hold, in the packet's words:
//!
//! * a project with no segmentation settings segments byte-identically to today;
//! * a project-specific abbreviation exception changes that project's
//!   boundaries and no other project's;
//! * preview returns the *same* boundaries the import produces — equality, not
//!   similarity;
//! * the per-format dispatch refuses to guess;
//! * source text is conserved end to end through import.

use std::fs;
use std::path::PathBuf;

use tempfile::TempDir;
use uuid::Uuid;

use super::*;
use crate::core::segmentation::SegmentationConfig;
use crate::db::{Database, ProjectRepository};
use crate::models::{FileFormat, LanguageCode, Project, SegmentationSettings};
use crate::parser::{write_file_by_format, ScriptParser};

// ------------------------------------------------------------------
// Fixtures
// ------------------------------------------------------------------

/// Two sentences on one line, a speaker marker, a second line, a blank line,
/// CRLF, and no trailing newline: every decoration `ScriptParser` preserves.
const SCRIPT: &str = "ミヤコ: Dr. Acme arrived.  He left.\r\n\r\nNarrator: One. Two.";

fn script_file(dir: &TempDir) -> PathBuf {
    let path = dir.path().join("scene.txt");
    fs::write(&path, SCRIPT).unwrap();
    path
}

fn enabled(settings: SegmentationSettings) -> SegmentationSettings {
    SegmentationSettings {
        enabled: true,
        ..settings
    }
}

fn sources(file: &ParsedFile) -> Vec<String> {
    file.segments.iter().map(|s| s.source.clone()).collect()
}

fn project_with(db: &Database, settings: SegmentationSettings, source_lang: &str) -> Uuid {
    let mut project = Project::new(
        "segmentation".to_string(),
        LanguageCode::new(source_lang).unwrap(),
        LanguageCode::new("en").unwrap(),
        PathBuf::from("."),
    );
    project.settings.segmentation = settings;
    ProjectRepository::new(db).create_project(&project).unwrap();
    project.id
}

// ------------------------------------------------------------------
// Item 1: settings
// ------------------------------------------------------------------

/// The defaults must *be* the engine's defaults, not merely resemble them —
/// otherwise "a project that sets nothing behaves as before" is a hope.
#[test]
fn default_settings_reproduce_engine_defaults_exactly() {
    assert_eq!(
        config_for(&SegmentationSettings::default(), ""),
        SegmentationConfig::default()
    );
}

#[test]
fn language_resolves_setting_then_project_then_engine_default() {
    let default = SegmentationSettings::default();
    assert_eq!(config_for(&default, "ja").language, "ja");
    assert_eq!(config_for(&default, "   ").language, "en");
    let explicit = SegmentationSettings {
        language: Some("de-DE".into()),
        ..SegmentationSettings::default()
    };
    assert_eq!(config_for(&explicit, "ja").language, "de-DE");
}

#[test]
fn abbreviations_amend_the_builtin_list_and_can_replace_it() {
    let amended = config_for(
        &SegmentationSettings {
            extra_abbreviations: vec!["Acme".into(), "Dr".into(), "  ".into()],
            removed_abbreviations: vec!["Mr".into()],
            ..SegmentationSettings::default()
        },
        "en",
    );
    assert!(amended.abbreviations.contains(&"Acme".to_string()));
    assert!(!amended.abbreviations.contains(&"Mr".to_string()));
    // Already present, so not duplicated; blank, so not added.
    assert_eq!(
        amended.abbreviations.iter().filter(|a| *a == "Dr").count(),
        1
    );
    assert!(!amended.abbreviations.iter().any(|a| a.trim().is_empty()));

    let replaced = config_for(
        &SegmentationSettings {
            replace_default_abbreviations: true,
            extra_abbreviations: vec!["Acme".into()],
            ..SegmentationSettings::default()
        },
        "en",
    );
    assert_eq!(replaced.abbreviations, vec!["Acme".to_string()]);
}

/// The omegat scenario, stated exactly: one project's exception is one
/// project's. Two projects, one text, two different boundary sets, and neither
/// project's rules leak into the other.
#[test]
fn a_project_abbreviation_exception_changes_only_that_project() {
    let db = Database::in_memory().unwrap();
    let text = "Acme. ships today. Next.";
    let plain = project_with(&db, SegmentationSettings::default(), "en");
    let custom = project_with(
        &db,
        SegmentationSettings {
            extra_abbreviations: vec!["Acme".into()],
            ..SegmentationSettings::default()
        },
        "en",
    );

    let plain_units: Vec<String> = preview_for_project(&db, plain, text)
        .unwrap()
        .boundaries
        .into_iter()
        .map(|b| b.text)
        .collect();
    let custom_units: Vec<String> = preview_for_project(&db, custom, text)
        .unwrap()
        .boundaries
        .into_iter()
        .map(|b| b.text)
        .collect();

    assert_eq!(plain_units, ["Acme.", "ships today.", "Next."]);
    assert_eq!(custom_units, ["Acme. ships today.", "Next."]);
    // And asking again in the other order gets the same answers: nothing is
    // cached across projects.
    assert_eq!(
        preview_for_project(&db, plain, text).unwrap().boundaries.len(),
        3
    );
}

#[test]
fn a_missing_project_is_named_not_defaulted() {
    let db = Database::in_memory().unwrap();
    let error = preview_for_project(&db, Uuid::new_v4(), "One.").unwrap_err();
    assert_eq!(error.code(), "project_not_found");
}

// ------------------------------------------------------------------
// Item 2: the dispatch
// ------------------------------------------------------------------

#[test]
fn segmentation_is_inert_until_a_project_asks_for_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = script_file(&dir);
    let untouched = parse_file_by_format(&path, FileFormat::Txt).unwrap();
    let defaulted = parse_and_segment(
        &path,
        FileFormat::Txt,
        &SegmentationSettings::default(),
        "en",
    )
    .unwrap();
    assert_eq!(sources(&defaulted), sources(&untouched));
    assert!(!defaulted
        .metadata
        .properties
        .contains_key(SEGMENTED_PROFILE_KEY));
}

/// Every format the dispatch calls parser-owned stays parser-owned even with
/// segmentation switched on, and the refusal names the format's own reason
/// rather than a category.
#[test]
fn an_ineligible_format_is_refused_by_name_with_settings_enabled() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("messages.po");
    fs::write(
        &path,
        "msgid \"\"\nmsgstr \"\"\n\nmsgid \"One. Two. Three.\"\nmsgstr \"\"\n",
    )
    .unwrap();
    let mut parsed = parse_file_by_format(&path, FileFormat::Po).unwrap();
    let before = sources(&parsed);
    let outcome = segment_parsed_file(&mut parsed, &enabled(SegmentationSettings::default()), "en")
        .unwrap();
    assert!(!outcome.applied);
    assert!(outcome.reason.contains("msgid"), "{}", outcome.reason);
    assert_eq!(sources(&parsed), before);
    assert_eq!(outcome.units_before, outcome.units_after);
}

// ------------------------------------------------------------------
// Item 2 + 5: the eligible format, end to end
// ------------------------------------------------------------------

#[test]
fn an_enabled_project_splits_a_script_line_into_sentences() {
    let dir = tempfile::tempdir().unwrap();
    let path = script_file(&dir);
    let plain = parse_file_by_format(&path, FileFormat::Txt).unwrap();
    assert_eq!(
        sources(&plain),
        ["Dr. Acme arrived.  He left.", "One. Two."],
        "the parser's own units are one per line"
    );

    let segmented = parse_and_segment(
        &path,
        FileFormat::Txt,
        &enabled(SegmentationSettings::default()),
        "ja",
    )
    .unwrap();
    assert_eq!(
        sources(&segmented),
        ["Dr. Acme arrived.", "He left.", "One.", "Two."]
    );
    // `Dr.` is a built-in abbreviation and did not become a boundary.
    assert_eq!(
        segmented.metadata.properties.get(SEGMENTED_PROFILE_KEY),
        Some(&SENTENCE_PROFILE_V1.to_string())
    );
    // The speaker of the line is the speaker of each of its sentences.
    assert_eq!(
        segmented.segments[0].speaker,
        segmented.segments[1].speaker
    );
    assert!(segmented.segments[0].speaker.is_some());
}

/// The whole point of `segment_spans`: a split `Txt` file still exports byte
/// for byte, speaker markers and terminators included. A naive split emits the
/// prefix and the newline once per sentence.
#[test]
fn a_segmented_script_still_exports_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let path = script_file(&dir);
    let segmented = parse_and_segment(
        &path,
        FileFormat::Txt,
        &enabled(SegmentationSettings::default()),
        "ja",
    )
    .unwrap();
    assert_eq!(ScriptParser::new().render(&segmented), SCRIPT);

    let out = dir.path().join("round-trip.txt");
    write_file_by_format(&out, &segmented).unwrap();
    assert_eq!(fs::read_to_string(&out).unwrap(), SCRIPT);
}

/// Conservation asserted through the import path, over every fixture the
/// eligible format has, in both locales.
#[test]
fn source_text_is_conserved_end_to_end_through_import() {
    let dir = tempfile::tempdir().unwrap();
    let fixtures = [
        SCRIPT,
        "Plain prose. With sentences.\nAnd a second line.\n",
        "「準備はいい？」「はい。」\n次です。もう一つ。\n",
        "   \r\n\r\n   \r\n",
        "No terminator at all",
        "Mixed. 日本語です。Back to English.\n",
        "\u{feff}BOM: One. Two.\n",
    ];
    for (index, fixture) in fixtures.iter().enumerate() {
        for language in ["en", "ja"] {
            let path = dir.path().join(format!("fixture-{index}-{language}.txt"));
            fs::write(&path, fixture).unwrap();
            let plain = parse_file_by_format(&path, FileFormat::Txt).unwrap();
            let segmented = parse_and_segment(
                &path,
                FileFormat::Txt,
                &enabled(SegmentationSettings::default()),
                language,
            )
            .unwrap();
            let material = |file: &ParsedFile| -> String {
                file.segments
                    .iter()
                    .flat_map(|unit| unit.source.chars())
                    .filter(|c| !c.is_whitespace())
                    .collect()
            };
            assert_eq!(
                material(&segmented),
                material(&plain),
                "fixture {index} in {language}"
            );
            // And the file still reconstructs, which is conservation
            // including the whitespace.
            assert_eq!(
                ScriptParser::new().render(&segmented),
                *fixture,
                "fixture {index} in {language} does not round trip"
            );
        }
    }
}

/// A unit that already carries a translation is never split: nothing may
/// apportion a human's target across two new units.
#[test]
fn a_translated_unit_is_never_split() {
    let segmenter = Segmenter::new(SegmentationConfig::default());
    let unit = ParsedSegment {
        id: Some("u1".into()),
        source: "One. Two.".into(),
        target: "Eins. Zwei.".into(),
        target_present: true,
        state: None,
        notes: Vec::new(),
        context: None,
        max_length: None,
        speaker: None,
        properties: Default::default(),
    };
    let mut out = Vec::new();
    split_unit(&segmenter, &unit, &mut out).unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].target, "Eins. Zwei.");
}

// ------------------------------------------------------------------
// Item 3: preview equals import
// ------------------------------------------------------------------

/// Equality, not similarity: the boundaries the preview shows are the unit
/// sources the import writes, for the same config and the same text.
#[test]
fn preview_returns_the_boundaries_the_import_produces() {
    let dir = tempfile::tempdir().unwrap();
    let settings = enabled(SegmentationSettings {
        extra_abbreviations: vec!["Acme".into()],
        ..SegmentationSettings::default()
    });
    let bodies = [
        "Acme. ships today. Next. Dr. Smith left.",
        "One. Two. Three.",
        "「準備はいい？」「はい。」",
        "Nothing to split",
    ];
    for (index, body) in bodies.iter().enumerate() {
        let path = dir.path().join(format!("preview-{index}.txt"));
        fs::write(&path, body).unwrap();
        let imported = parse_and_segment(&path, FileFormat::Txt, &settings, "en").unwrap();
        let previewed = preview(&config_for(&settings, "en"), body).unwrap();
        assert_eq!(
            previewed
                .boundaries
                .iter()
                .map(|b| b.text.clone())
                .collect::<Vec<_>>(),
            sources(&imported),
            "body {index}"
        );
        // The offsets address the text they came from.
        for boundary in &previewed.boundaries {
            assert_eq!(&body[boundary.start..boundary.end], boundary.text);
        }
    }
}

#[test]
fn preview_reports_the_rules_in_force() {
    let previewed = preview(
        &config_for(
            &SegmentationSettings {
                extra_abbreviations: vec!["Acme".into()],
                ..SegmentationSettings::default()
            },
            "ja",
        ),
        "One. Two.",
    )
    .unwrap();
    assert_eq!(previewed.language, "ja");
    assert!(previewed.segment_at_sentences);
    assert_eq!(previewed.extra_abbreviations, vec!["Acme".to_string()]);
    assert_eq!(
        previewed.abbreviation_count,
        crate::core::segmentation::default_abbreviations().len() + 1
    );
}

#[test]
fn paragraph_mode_returns_one_unit_per_paragraph() {
    let settings = SegmentationSettings {
        segment_at_sentences: false,
        ..SegmentationSettings::default()
    };
    let previewed = preview(&config_for(&settings, "en"), "One. Two.\n\nThree.").unwrap();
    assert_eq!(previewed.boundaries.len(), 1);
    assert!(!previewed.segment_at_sentences);
}

// ------------------------------------------------------------------
// Item 4: SRX, refused with the constructs named
// ------------------------------------------------------------------

/// The evidence behind the SRX refusal in this module's docs.
///
/// It reads the checked-in loomchild fixture, pins the three constructs that
/// defeat this engine, and demonstrates the resulting divergence on the
/// fixture's own `Default` rules. It is deliberately an *observation*, not a
/// wish: nothing here asserts what a future SRX implementation should do.
///
/// It also pins the trap. The fixture's documented oracle is
/// `Mr. Smith arrived.` / `He left.`, and this engine already produces that —
/// by coincidence, because `Mr` is in the built-in abbreviation list. An SRX
/// importer that ignored the rules it could not express would pass the
/// fixture's headline case and be wrong about everything else.
#[test]
fn srx_rule_constructs_this_engine_cannot_express() {
    const FIXTURE: &str = include_str!(
        "../../../../tests/acceptance/competitive/segmentation/external/loomchild-simple.srx"
    );
    // 1. A *breaking* rule with an afterbreak predicate.
    assert!(FIXTURE.contains(r"<afterbreak>\s+\p{Lu}</afterbreak>"));
    // 2. A breaking rule with no beforebreak at all.
    assert!(FIXTURE.contains(r"<afterbreak>\n</afterbreak>"));
    // 3. A no-break rule as an arbitrary anchored regex.
    assert!(FIXTURE.contains(r"<beforebreak>\bp\.</beforebreak>"));
    // 4. Subflows, for which no inline-code model exists.
    assert!(FIXTURE.contains(r#"segmentsubflows="yes""#));

    let engine = |text: &str| -> Vec<String> {
        preview(&config_for(&SegmentationSettings::default(), "en"), text)
            .unwrap()
            .boundaries
            .into_iter()
            .map(|b| b.text)
            .collect()
    };

    // The coincidence: the fixture's own oracle already matches, because `Mr`
    // is a built-in abbreviation and nothing about the SRX document was read.
    assert_eq!(
        engine("Mr. Smith arrived. He left."),
        ["Mr. Smith arrived.", "He left."]
    );

    // Construct 1. `[\.\?!]+` followed by `\s+\p{Lu}` is the only break the
    // Default rule allows, so a stop before a lowercase word is not one.
    assert_eq!(
        engine("He left. and then he returned."),
        ["He left.", "and then he returned."],
        "the engine breaks on terminal+whitespace regardless of what follows; \
         the fixture's rule requires an uppercase letter"
    );

    // Construct 2. The Default rule breaks at every newline; this engine
    // breaks only on a blank line.
    assert_eq!(
        engine("line one\nline two"),
        ["line one\nline two"],
        "the engine's paragraph separator is a blank line, not a newline"
    );
}
