//! Parser round-trip tests
//!
//! The contract a CAT tool lives on: what we write must re-parse to the
//! same translation content. Monolingual formats (JSON, YAML, properties)
//! store one text per key — writing puts `target` (falling back to
//! `source`) in the file, so re-parsing yields it as the new `source`.
//! Bilingual formats (PO, XLIFF) must preserve both sides.

use std::collections::HashMap;

use tempfile::tempdir;

use super::*;

fn seg(id: &str, source: &str, target: &str) -> ParsedSegment {
    ParsedSegment {
        speaker: None,
        id: Some(id.to_string()),
        source: source.to_string(),
        target: target.to_string(),
        state: None,
        notes: Vec::new(),
        context: None,
        max_length: None,
        properties: HashMap::new(),
    }
}

fn parsed_file(format: crate::models::FileFormat, segments: Vec<ParsedSegment>) -> ParsedFile {
    ParsedFile {
        segments,
        source_lang: Some("en".to_string()),
        target_lang: Some("ja".to_string()),
        format,
        metadata: FileMetadata::default(),
    }
}

/// Content that has bitten us before: quotes, separators, CJK, entities
const TRICKY: &[(&str, &str, &str)] = &[
    ("greeting", "Hello world", "こんにちは世界"),
    ("quoted", "Say \"hello\" to everyone", "「こんにちは」と言って"),
    ("separators", "key = value: test", "キー = 値: テスト"),
    ("entities", "Fish & chips <best>", "フィッシュ＆チップス"),
];

#[test]
fn roundtrip_po() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("test.po");

    let segments: Vec<_> = TRICKY.iter().map(|(id, s, t)| seg(id, s, t)).collect();
    let original = parsed_file(crate::models::FileFormat::Po, segments);

    PoParser::new().write_file(&path, &original).unwrap();
    let reparsed = PoParser::new().parse_file(&path).unwrap();

    // PO is bilingual: both sides must survive
    let non_header: Vec<_> = reparsed
        .segments
        .iter()
        .filter(|s| !s.source.is_empty())
        .collect();
    assert_eq!(non_header.len(), TRICKY.len(), "segment count");
    for ((_, src, tgt), parsed) in TRICKY.iter().zip(non_header.iter()) {
        assert_eq!(&parsed.source, src, "PO source survives");
        assert_eq!(&parsed.target, tgt, "PO target survives");
    }
}

#[test]
fn roundtrip_json() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("test.json");

    let segments: Vec<_> = TRICKY.iter().map(|(id, s, t)| seg(id, s, t)).collect();
    let original = parsed_file(crate::models::FileFormat::Json, segments);

    JsonI18nParser::new().write_file(&path, &original).unwrap();
    let reparsed = JsonI18nParser::new().parse_file(&path).unwrap();

    assert_eq!(reparsed.segments.len(), TRICKY.len(), "segment count");
    // Monolingual: the file holds the translated text, keyed by id
    for (id, _, tgt) in TRICKY {
        let found = reparsed
            .segments
            .iter()
            .find(|s| s.id.as_deref() == Some(*id) || s.context.as_deref() == Some(*id))
            .unwrap_or_else(|| panic!("key {} missing after round-trip", id));
        assert_eq!(&found.source, tgt, "JSON value survives for {}", id);
    }
}

#[test]
fn roundtrip_properties() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("test.properties");

    let segments: Vec<_> = TRICKY.iter().map(|(id, s, t)| seg(id, s, t)).collect();
    let original = parsed_file(crate::models::FileFormat::Properties, segments);

    PropertiesParser::new().write_file(&path, &original).unwrap();
    let reparsed = PropertiesParser::new().parse_file(&path).unwrap();

    assert_eq!(reparsed.segments.len(), TRICKY.len(), "segment count");
    for (id, _, tgt) in TRICKY {
        let found = reparsed
            .segments
            .iter()
            .find(|s| s.id.as_deref() == Some(*id) || s.context.as_deref() == Some(*id))
            .unwrap_or_else(|| panic!("key {} missing after round-trip", id));
        assert_eq!(&found.source, tgt, "properties value survives for {}", id);
    }
}

#[test]
fn roundtrip_properties_key_with_spaces() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("spaces.properties");

    let original = parsed_file(
        crate::models::FileFormat::Properties,
        vec![seg("key with spaces", "source", "translated")],
    );

    PropertiesParser::new().write_file(&path, &original).unwrap();
    let reparsed = PropertiesParser::new().parse_file(&path).unwrap();

    assert_eq!(reparsed.segments.len(), 1);
    let s = &reparsed.segments[0];
    let key = s.id.as_deref().or(s.context.as_deref()).unwrap_or_default();
    assert_eq!(key, "key with spaces", "escaped spaces survive in keys");
    assert_eq!(s.source, "translated");
}

#[test]
fn roundtrip_srt() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("test.srt");

    let mut segments: Vec<ParsedSegment> = Vec::new();
    for (i, (_, s, t)) in TRICKY.iter().enumerate() {
        let mut segment = seg(&(i + 1).to_string(), s, t);
        segment.properties.insert(
            "timecode_start".to_string(),
            format!("00:00:{:02},000", i * 5),
        );
        segment.properties.insert(
            "timecode_end".to_string(),
            format!("00:00:{:02},000", i * 5 + 4),
        );
        segments.push(segment);
    }
    let original = parsed_file(crate::models::FileFormat::Srt, segments);

    SrtParser::new().write_file(&path, &original).unwrap();
    let reparsed = SrtParser::new().parse_file(&path).unwrap();

    assert_eq!(reparsed.segments.len(), TRICKY.len(), "cue count");
    for ((_, _, tgt), parsed) in TRICKY.iter().zip(reparsed.segments.iter()) {
        assert_eq!(&parsed.source, tgt, "SRT cue text survives");
    }
}

#[test]
fn roundtrip_vtt() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("test.vtt");

    let mut segments: Vec<ParsedSegment> = Vec::new();
    for (i, (_, s, t)) in TRICKY.iter().enumerate() {
        let mut segment = seg(&(i + 1).to_string(), s, t);
        segment.properties.insert(
            "timecode_start".to_string(),
            format!("00:00:{:02}.000", i * 5),
        );
        segment.properties.insert(
            "timecode_end".to_string(),
            format!("00:00:{:02}.000", i * 5 + 4),
        );
        segments.push(segment);
    }
    let original = parsed_file(crate::models::FileFormat::Vtt, segments);

    VttParser::new().write_file(&path, &original).unwrap();
    let reparsed = VttParser::new().parse_file(&path).unwrap();

    assert_eq!(reparsed.segments.len(), TRICKY.len(), "cue count");
    for ((_, _, tgt), parsed) in TRICKY.iter().zip(reparsed.segments.iter()) {
        assert_eq!(&parsed.source, tgt, "VTT cue text survives");
    }
}

/// Voice spans (`<v Miyako>`) must not perturb write-back. WebVTT keeps the
/// tag inside the cue text, so speaker extraction is observational only: what
/// we write is exactly what we read, with or without a speaker present.
#[test]
fn roundtrip_vtt_voice_spans() {
    let dir = tempdir().unwrap();

    // (cue text as it appears in the file, expected extracted speaker)
    let cues: &[(&str, Option<&str>)] = &[
        ("<v Miyako>Good morning.", Some("Miyako")),
        ("A bare cue with nobody attached.", None),
        ("<v.loud 宮子>いってきます！", Some("宮子")),
        ("<v>Malformed: nobody at all.", None),
        ("<v Miyako>Hello.\nStill Miyako, second line.", Some("Miyako")),
    ];

    let mut segments: Vec<ParsedSegment> = Vec::new();
    for (i, (text, _)) in cues.iter().enumerate() {
        let mut segment = seg(&(i + 1).to_string(), text, "");
        segment.properties.insert(
            "timecode_start".to_string(),
            format!("00:00:{:02}.000", i * 5),
        );
        segment.properties.insert(
            "timecode_end".to_string(),
            format!("00:00:{:02}.000", i * 5 + 4),
        );
        segments.push(segment);
    }
    let original = parsed_file(crate::models::FileFormat::Vtt, segments);

    let first = dir.path().join("voices.vtt");
    VttParser::new().write_file(&first, &original).unwrap();
    let reparsed = VttParser::new().parse_file(&first).unwrap();

    assert_eq!(reparsed.segments.len(), cues.len(), "cue count");
    for ((text, speaker), parsed) in cues.iter().zip(reparsed.segments.iter()) {
        assert_eq!(
            &parsed.source, text,
            "VTT cue text survives verbatim, voice tag included"
        );
        assert_eq!(
            parsed.speaker.as_deref(),
            *speaker,
            "speaker extracted for cue {text:?}"
        );
    }

    // The fidelity gate: a second trip through the writer is byte-identical.
    let second = dir.path().join("voices-again.vtt");
    VttParser::new().write_file(&second, &reparsed).unwrap();
    assert_eq!(
        std::fs::read(&first).unwrap(),
        std::fs::read(&second).unwrap(),
        "VTT write-back stays byte-identical with voice spans present"
    );
}

#[test]
fn roundtrip_yaml() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("test.yaml");

    // YamlParser keys segments via the "key" property
    let mut segments: Vec<ParsedSegment> = Vec::new();
    for (id, s, t) in TRICKY {
        let mut segment = seg(id, s, t);
        segment.properties.insert("key".to_string(), id.to_string());
        segments.push(segment);
    }
    let original = parsed_file(crate::models::FileFormat::Yaml, segments);

    YamlParser::new().write_file(&path, &original).unwrap();
    let reparsed = YamlParser::new().parse_file(&path).unwrap();

    assert_eq!(reparsed.segments.len(), TRICKY.len(), "entry count");
    for (id, _, tgt) in TRICKY {
        let found = reparsed
            .segments
            .iter()
            .find(|s| {
                s.id.as_deref() == Some(*id)
                    || s.context.as_deref() == Some(*id)
                    || s.properties.get("key").map(String::as_str) == Some(*id)
            })
            .unwrap_or_else(|| panic!("key {} missing after round-trip", id));
        assert_eq!(&found.source, tgt, "YAML value survives for {}", id);
    }
}

#[test]
fn roundtrip_xliff() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("test.xlf");

    let segments: Vec<_> = TRICKY.iter().map(|(id, s, t)| seg(id, s, t)).collect();
    let original = parsed_file(crate::models::FileFormat::Xliff, segments);

    XliffParser::new().write_file(&path, &original).unwrap();
    let reparsed = XliffParser::new().parse_file(&path).unwrap();

    assert_eq!(reparsed.segments.len(), TRICKY.len(), "unit count");
    for ((id, src, tgt), parsed) in TRICKY.iter().zip(reparsed.segments.iter()) {
        assert_eq!(parsed.id.as_deref(), Some(*id), "XLIFF unit id survives");
        assert_eq!(&parsed.source, src, "XLIFF source survives");
        assert_eq!(&parsed.target, tgt, "XLIFF target survives");
    }
}
