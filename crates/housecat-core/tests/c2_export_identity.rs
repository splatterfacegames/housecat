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

fn one_segment_file(format: FileFormat) -> housecat_core::parser::ParsedFile {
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
    segments_to_parsed_file(&[model], format, "deliverable.xlf", &Default::default())
        .expect("the projection succeeds")
}

/// The projection drops the language pair for every format that does not
/// persist it in file properties. Recorded as an observation, not a
/// requirement: this test states what the code does today so that a fix has a
/// witness to flip.
#[test]
fn the_database_projection_reports_whether_it_carries_the_language_pair() {
    let file = one_segment_file(FileFormat::Xliff);
    // If this assertion ever fails, the defect below has been fixed and this
    // test should become the positive assertion instead.
    assert_eq!(
        (file.source_lang.clone(), file.target_lang.clone()),
        (None, None),
        "the projection now carries languages; flip this test to assert the pair",
    );
}

/// The consequence: an XLIFF written from that projection has no
/// `source-language` attribute at all.
#[test]
fn an_xliff_exported_from_the_database_declares_no_source_language() {
    use housecat_core::parser::{BilingualParser, XliffParser};

    let file = one_segment_file(FileFormat::Xliff);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("deliverable.xlf");
    XliffParser::new().write_file(&path, &file).expect("the export writes");
    let written = std::fs::read_to_string(&path).unwrap();

    assert!(written.contains("<file "), "a file element is written: {written}");
    assert!(
        !written.contains("source-language"),
        "XLIFF 1.2 requires source-language on <file>; if this now passes, the \
         export was fixed and this test should assert the attribute instead:\n{written}",
    );
    assert!(
        !written.contains("target-language"),
        "target-language is likewise absent today:\n{written}",
    );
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
