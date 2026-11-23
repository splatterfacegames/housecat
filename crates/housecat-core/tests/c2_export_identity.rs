//! Wave C2 probe: does a file exported from the database still declare its
//! languages?
//!
//! A translator's deliverable is the artifact a client opens in their own tool.
//! XLIFF 1.2 makes `source-language` a required attribute of `<file>`, so an
//! export that omits it is not merely lossy — it is schema-invalid, and a
//! client's tool is entitled to refuse it.
//!
//! The database knows the languages: they are columns on `projects`. The
//! question this file answers is whether the projection that rebuilds a
//! `ParsedFile` from stored segments carries them.

use housecat_core::models::FileFormat;
use housecat_core::parser::{parsed_segment_to_model, segments_to_parsed_file, ParsedSegment};
use uuid::Uuid;

/// The file-level properties an XLIFF import now persists: the pair the
/// document declared on `<file>`, carried on `ProjectFile::metadata`.
fn persisted_language_pair() -> std::collections::HashMap<String, String> {
    use housecat_core::parser::{SOURCE_LANGUAGE_KEY, TARGET_LANGUAGE_KEY};
    [
        (SOURCE_LANGUAGE_KEY.to_string(), "ja".to_string()),
        (TARGET_LANGUAGE_KEY.to_string(), "en".to_string()),
    ]
    .into_iter()
    .collect()
}

fn one_segment_file(format: FileFormat) -> housecat_core::parser::ParsedFile {
    one_segment_file_with_properties(format, &persisted_language_pair())
}

fn one_segment_file_with_properties(
    format: FileFormat,
    file_properties: &std::collections::HashMap<String, String>,
) -> housecat_core::parser::ParsedFile {
    let parsed = ParsedSegment {
        id: Some("unit-1".into()),
        source: "猫".into(),
        target: "cat".into(),
        target_present: true,
        state: None,
        notes: Vec::new(),
        context: None,
        max_length: None,
        speaker: None,
        properties: Default::default(),
    };
    let model = parsed_segment_to_model(Uuid::new_v4(), Uuid::new_v4(), 0, &parsed);
    segments_to_parsed_file(&[model], format, "deliverable.xlf", file_properties)
        .expect("the projection succeeds")
}

/// The projection carries the language pair the import persisted.
///
/// Flipped from its witness form (L06-05 item 1): it asserted `(None, None)`
/// for every non-SDLXLIFF format, which is what the code did before the pair
/// was persisted at import.
#[test]
fn the_database_projection_carries_the_language_pair() {
    let file = one_segment_file(FileFormat::Xliff);
    assert_eq!(
        (file.source_lang.clone(), file.target_lang.clone()),
        (Some("ja".to_string()), Some("en".to_string())),
    );

    // A file that persisted nothing still projects as it always did — the
    // export adapters fill that gap from the project, and the writer refuses
    // rather than emitting an invalid document if even that is empty.
    let bare = one_segment_file_with_properties(FileFormat::Xliff, &Default::default());
    assert_eq!((bare.source_lang, bare.target_lang), (None, None));
}

/// The consequence: an XLIFF written from that projection declares both
/// languages, and one written from a pair-less projection writes nothing at
/// all rather than a schema-invalid `<file>`.
///
/// Flipped from its witness form (L06-05 item 1), which asserted the absence
/// of both attributes.
#[test]
fn an_xliff_exported_from_the_database_declares_its_source_language() {
    use housecat_core::parser::{BilingualParser, XliffParser};

    let file = one_segment_file(FileFormat::Xliff);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("deliverable.xlf");
    XliffParser::new().write_file(&path, &file).expect("the export writes");
    let written = std::fs::read_to_string(&path).unwrap();

    assert!(written.contains("<file "), "a file element is written: {written}");
    assert!(
        written.contains(r#"source-language="ja""#),
        "XLIFF 1.2 requires source-language on <file>:\n{written}",
    );
    assert!(
        written.contains(r#"target-language="en""#),
        "the target language is declared too:\n{written}",
    );

    // No language anywhere: fail by name, leave no artifact.
    let bare = one_segment_file_with_properties(FileFormat::Xliff, &Default::default());
    let refused = directory.path().join("invalid.xlf");
    let error = XliffParser::new()
        .write_file(&refused, &bare)
        .expect_err("an XLIFF with no source language must not be written");
    assert!(
        error.to_string().contains("source language"),
        "the refusal must name the missing attribute: {error}",
    );
    assert!(!refused.exists(), "a refused export left an artifact behind");
}

/// The canonical writer dispatch has no arm for the office and publishing
/// formats, which is the recorded blocker for the Wave C2 delivery scenario
/// ("Produce usable documents, not just extracted text").
///
/// Reading and writing are separate dispatch tables (`parser/mod.rs:72` and
/// `:150`), and they disagree. This test states which formats can be imported
/// but never exported, so the asymmetry is visible rather than discovered by a
/// translator at delivery time.
#[test]
fn the_writer_dispatch_refuses_every_office_and_publishing_format() {
    use housecat_core::parser::{write_file_by_format, ParsedFile};

    let directory = tempfile::tempdir().unwrap();
    // Formats a project can hold that the canonical writer cannot emit. A
    // *legacy* DOCX — one with no preserved epoch — is included deliberately:
    // it reaches this dispatch and finds no arm, so it cannot be exported at
    // all. XLSX has a `write_file` in `xlsx.rs` that nothing dispatches to.
    for format in [FileFormat::Docx, FileFormat::Xlsx, FileFormat::Pptx] {
        let file = ParsedFile {
            segments: Vec::new(),
            source_lang: None,
            target_lang: None,
            format,
            metadata: Default::default(),
        };
        let path = directory.path().join(format!("out-{format:?}"));
        let error = write_file_by_format(&path, &file)
            .expect_err("the canonical writer must refuse this format today");
        assert!(
            format!("{error}").contains("not supported"),
            "{format:?} failed for an unexpected reason: {error}",
        );
        assert!(!path.exists(), "{format:?} left an artifact behind");
    }
}
