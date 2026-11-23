//! Target-presence invariants for the parser layer (packet L08-03).
//!
//! Three rules, each pinned here so a regression in any one parser or writer
//! is a test failure and not a silent lie:
//!
//! 1. **Import lift.** Every parser sets `ParsedSegment.target_present` to
//!    `!target.is_empty()`. Format metadata that proves an empty-target
//!    *syntax* (PO `msgstr ""`, XLIFF `<target/>`, SDLXLIFF `<mrk/>`, an empty
//!    CSV cell) is round-trip metadata and never sets presence.
//! 2. **Lossless projection.** `segments_to_parsed_file` carries the exact
//!    `(target, target_present)` pair; a present-empty segment projects as
//!    `("", true)`.
//! 3. **Writers choose on presence.** A writer with a source fallback writes
//!    the source for an absent target and `""` for a present-empty one. A
//!    writer without a fallback writes the target text and is unchanged.

use std::collections::HashMap;

use super::*;
use crate::models::{FileFormat, Segment, SegmentStatus};
use crate::models::operation_v2::TargetState;

fn temp_path(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("housecat-presence-{}-{}", uuid::Uuid::new_v4(), name))
}

fn write_to_string<P: BilingualParser>(parser: &P, name: &str, file: &ParsedFile) -> String {
    let path = temp_path(name);
    parser.write_file(&path, file).unwrap();
    let output = std::fs::read_to_string(&path).unwrap();
    let _ = std::fs::remove_file(path);
    output
}

fn assert_lifted(segment: &ParsedSegment) {
    assert_eq!(
        segment.target_present,
        !segment.target.is_empty(),
        "import lift violated for {:?}: target={:?} present={}",
        segment.id,
        segment.target,
        segment.target_present
    );
}

/// Present-empty, present-nonempty, and absent, in that order, applied to the
/// first three segments of a parsed file. Later segments stay as parsed.
fn stage_three(file: &mut ParsedFile, translation: &str) {
    assert!(file.segments.len() >= 3, "fixture needs three segments");
    file.segments[0].target = String::new();
    file.segments[0].target_present = true;
    file.segments[1].target = translation.to_string();
    file.segments[1].target_present = true;
    file.segments[2].target = String::new();
    file.segments[2].target_present = false;
}

// ---------------------------------------------------------------------------
// 1. Import lift, one test per format family
// ---------------------------------------------------------------------------

#[test]
fn po_msgstr_empty_lifts_absent_and_fuzzy_flag_stays_metadata() {
    let input = "msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n\
#, fuzzy\nmsgid \"Fuzzy\"\nmsgstr \"\"\n\n\
msgid \"Hello\"\nmsgstr \"\"\n\n\
msgid \"World\"\nmsgstr \"Monde\"\n\n\
msgid \"One\"\nmsgid_plural \"Many\"\nmsgstr[0] \"\"\nmsgstr[1] \"\"\n";
    let parsed = PoParser::new().parse_bytes(input.as_bytes()).unwrap();
    let by_source = |s: &str| parsed.segments.iter().find(|seg| seg.source == s).unwrap();

    let fuzzy = by_source("Fuzzy");
    assert!(!fuzzy.target_present, "msgstr \"\" is absent even under #, fuzzy");
    assert_eq!(fuzzy.state.as_deref(), Some("needs-translation"), "flag metadata survives");

    let hello = by_source("Hello");
    assert!(!hello.target_present, "msgstr \"\" is an empty-target syntax, not intent");
    assert_eq!(hello.state.as_deref(), Some("initial"));

    let world = by_source("World");
    assert!(world.target_present);
    assert_eq!(world.target, "Monde");

    let plural = by_source("One");
    assert!(!plural.target_present, "all-empty plural forms are absent");
    assert_eq!(plural.properties.get("msgstr_0").map(String::as_str), Some(""), "form metadata retained");

    parsed.segments.iter().for_each(assert_lifted);
}

#[test]
fn xliff_empty_target_element_lifts_absent_and_state_stays_metadata() {
    let input = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="fr" datatype="plaintext" original="t.txt">
    <body>
      <trans-unit id="self-closing"><source>A</source><target/></trans-unit>
      <trans-unit id="empty-pair"><source>B</source><target state="new"></target></trans-unit>
      <trans-unit id="no-target"><source>C</source></trans-unit>
      <trans-unit id="filled"><source>D</source><target state="translated">Dé</target></trans-unit>
    </body>
  </file>
</xliff>"#;
    let parsed = XliffParser::new().parse_bytes(input.as_bytes()).unwrap();
    assert_eq!(parsed.segments.len(), 4);
    let by_id = |id: &str| parsed.segments.iter().find(|s| s.id.as_deref() == Some(id)).unwrap();
    assert!(!by_id("self-closing").target_present);
    let empty_pair = by_id("empty-pair");
    assert!(!empty_pair.target_present, "<target state=\"new\"></target> is syntax, not intent");
    assert_eq!(empty_pair.state.as_deref(), Some("new"), "state metadata retained");
    assert!(!by_id("no-target").target_present);
    let filled = by_id("filled");
    assert!(filled.target_present);
    assert_eq!(filled.state.as_deref(), Some("translated"));
    parsed.segments.iter().for_each(assert_lifted);

    let xliff2 = r#"<?xml version="1.0"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:2.0" version="2.0" srcLang="en" trgLang="fr">
  <file id="f1"><unit id="u1">
    <segment id="s1"><source>A</source><target></target></segment>
  </unit><unit id="u2">
    <segment id="s2"><source>B</source><target>Bé</target></segment>
  </unit></file>
</xliff>"#;
    let parsed = XliffParser::new().parse_bytes(xliff2.as_bytes()).unwrap();
    assert_eq!(parsed.segments.len(), 2);
    assert!(!parsed.segments[0].target_present);
    assert!(parsed.segments[1].target_present);
}

#[test]
fn sdlxliff_empty_marker_lifts_absent_and_binding_stays_metadata() {
    let input = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2">
<file original="empty.txt" source-language="en" target-language="ja"><body><trans-unit id="u">
<sdl:seg-defs><sdl:seg id="m" conf="Draft" locked="false"/><sdl:seg id="n" conf="Translated" locked="false"/></sdl:seg-defs>
<seg-source><mrk mtype="seg" mid="m">Hello</mrk><mrk mtype="seg" mid="n">Bye</mrk></seg-source>
<target><mrk mtype="seg" mid="m"></mrk><mrk mtype="seg" mid="n">さよなら</mrk></target>
</trans-unit></body></file></xliff>"#;
    let parsed = SdlXliffParser::new().parse_bytes(input.as_bytes()).unwrap();
    assert_eq!(parsed.segments.len(), 2);
    assert!(!parsed.segments[0].target_present, "an empty <mrk> target is absent");
    assert_eq!(parsed.segments[0].state.as_deref(), Some("Draft"));
    assert!(
        parsed.segments[0].properties.contains_key("sdl:locked"),
        "preservation binding metadata retained"
    );
    assert!(parsed.segments[1].target_present);
    parsed.segments.iter().for_each(assert_lifted);
}

#[test]
fn csv_empty_target_cell_lifts_absent_and_verbatim_field_stays_metadata() {
    let input = "source,target\nHello,\nWorld,Monde\n\"Quoted\",\"\"\n";
    let parsed = CsvParser::new().parse_bytes(input.as_bytes()).unwrap();
    assert_eq!(parsed.segments.len(), 3);
    assert!(!parsed.segments[0].target_present);
    assert!(parsed.segments[1].target_present);
    assert!(!parsed.segments[2].target_present, "a quoted empty cell is still empty");
    assert_eq!(
        parsed.segments[2].properties.get(csv::PROP_QUOTED_MASK).map(String::as_str),
        Some("1,1"),
        "quoting metadata retained for the round trip"
    );
    parsed.segments.iter().for_each(assert_lifted);

    let no_target_column = CsvParser::with_config(CsvParserConfig {
        source_column: 0,
        target_column: None,
        ..Default::default()
    });
    let parsed = no_target_column.parse_bytes(b"source\nHello\n").unwrap();
    assert!(!parsed.segments[0].target_present);
}

#[test]
fn xlsx_round_trip_lifts_by_emptiness() {
    let parser = XlsxParser::new();
    let mut properties = HashMap::new();
    properties.insert("k".to_string(), "v".to_string());
    let file = ParsedFile {
        segments: vec![
            ParsedSegment {
                id: Some("1".into()),
                source: "Hello".into(),
                target: "Bonjour".into(),
                target_present: true,
                state: None,
                notes: vec![],
                context: None,
                max_length: None,
                speaker: None,
                properties: properties.clone(),
            },
            ParsedSegment {
                id: Some("2".into()),
                source: "World".into(),
                target: String::new(),
                target_present: true,
                state: None,
                notes: vec![],
                context: None,
                max_length: None,
                speaker: None,
                properties,
            },
        ],
        source_lang: None,
        target_lang: None,
        format: FileFormat::Xlsx,
        metadata: FileMetadata::default(),
    };
    let path = temp_path("lift.xlsx");
    parser.write_file(&path, &file).unwrap();
    let parsed = parser.parse_file(&path).unwrap();
    let _ = std::fs::remove_file(path);
    assert_eq!(parsed.segments.len(), 2);
    assert!(parsed.segments[0].target_present);
    assert!(
        !parsed.segments[1].target_present,
        "a bilingual sheet has no empty-target syntax; an empty cell lifts absent"
    );
    parsed.segments.iter().for_each(assert_lifted);
}

#[test]
fn monolingual_formats_lift_every_segment_absent() {
    let json = JsonI18nParser::new().parse_bytes(br#"{"a":"A","b":{"c":"C"}}"#).unwrap();
    let yaml = YamlParser::new().parse_bytes(b"a: A\nb: B\n").unwrap();
    let properties = PropertiesParser::new().parse_bytes(b"a=A\nb=B\n").unwrap();
    let srt = SrtParser::new()
        .parse_bytes(b"1\n00:00:01,000 --> 00:00:02,000\nHello\n\n")
        .unwrap();
    let vtt = VttParser::new()
        .parse_bytes(b"WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\n")
        .unwrap();
    let markdown = MarkdownParser::new().parse_bytes(b"# Hello\n\nWorld\n").unwrap();
    let script = ScriptParser::new().parse_bytes("A: Hello\nB: Bye\n".as_bytes()).unwrap();
    let lua = LuaTableParser::new()
        .parse_bytes(b"local t = {}\nt[1] = \"Hello\"\nreturn t\n")
        .unwrap();
    let resx = ResxParser::new()
        .parse_bytes(
            br#"<?xml version="1.0" encoding="utf-8"?><root><data name="a"><value>A</value></data></root>"#,
        )
        .unwrap();
    let android = AndroidXmlParser::new()
        .parse_bytes(br#"<?xml version="1.0" encoding="utf-8"?><resources><string name="a">A</string></resources>"#)
        .unwrap();

    for (name, file) in [
        ("json", &json),
        ("yaml", &yaml),
        ("properties", &properties),
        ("srt", &srt),
        ("vtt", &vtt),
        ("markdown", &markdown),
        ("script", &script),
        ("lua", &lua),
        ("resx", &resx),
        ("android", &android),
    ] {
        assert!(!file.segments.is_empty(), "{name} fixture parsed no segments");
        for segment in &file.segments {
            assert!(segment.target.is_empty(), "{name}: monolingual import has no target text");
            assert!(!segment.target_present, "{name}: monolingual import lifts absent");
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Lossless projection
// ---------------------------------------------------------------------------

#[test]
fn projection_carries_the_exact_pair_in_both_directions() {
    let file_id = uuid::Uuid::new_v4();
    let project_id = uuid::Uuid::new_v4();
    let mut present_empty = Segment::new(file_id, project_id, 0, "a".into());
    present_empty.set_target_state(TargetState::present(String::new()));
    let mut absent = Segment::new(file_id, project_id, 1, "b".into());
    absent.set_target_state(TargetState::absent());
    let mut filled = Segment::new(file_id, project_id, 2, "c".into());
    filled.set_target_state(TargetState::present("C".into()));

    let file = segments_to_parsed_file(
        &[present_empty, absent, filled],
        FileFormat::Json,
        "fixture.json",
        &Default::default(),
    )
    .unwrap();
    let pairs: Vec<(&str, bool)> = file
        .segments
        .iter()
        .map(|s| (s.target.as_str(), s.target_present))
        .collect();
    assert_eq!(pairs, vec![("", true), ("", false), ("C", true)]);

    // And back: the import projection trusts the parser's lift, it does not
    // re-derive presence from the text.
    for (index, parsed) in file.segments.iter().enumerate() {
        let model = parsed_segment_to_model(file_id, project_id, index as u32, parsed);
        assert_eq!(model.target, parsed.target);
        assert_eq!(model.target_present, parsed.target_present);
        model.target_state().expect("projection produced a valid pair");
        assert_eq!(
            model.status,
            if parsed.target_present { SegmentStatus::Translated } else { SegmentStatus::Draft },
            "translated state follows presence"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Writers choose on presence
// ---------------------------------------------------------------------------

#[test]
fn export_text_is_the_single_writer_rule() {
    let mut segment = ParsedSegment {
        id: None,
        source: "src".into(),
        target: String::new(),
        target_present: false,
        state: None,
        notes: vec![],
        context: None,
        max_length: None,
        speaker: None,
        properties: HashMap::new(),
    };
    assert_eq!(segment.export_text(), "src");
    segment.target_present = true;
    assert_eq!(segment.export_text(), "", "present-empty is written empty");
    segment.target = "tgt".into();
    assert_eq!(segment.export_text(), "tgt");
}

#[test]
fn json_writes_source_for_absent_and_empty_string_for_present_empty() {
    let parser = JsonI18nParser::new();
    let mut parsed = parser
        .parse_bytes(br#"{"cleared":"Cleared","filled":"Filled","untouched":"Untouched"}"#)
        .unwrap();
    parsed.segments.sort_by(|a, b| a.id.cmp(&b.id));
    stage_three(&mut parsed, "Rempli");
    let output = write_to_string(&parser, "presence.json", &parsed);
    let value: serde_json::Value = serde_json::from_str(&output).unwrap();
    assert_eq!(value["cleared"], "", "present-empty writes \"\"");
    assert_eq!(value["filled"], "Rempli");
    assert_eq!(value["untouched"], "Untouched", "absent writes the source value");
}

#[test]
fn po_import_of_msgstr_empty_re_exports_to_json_as_source_value() {
    // The user outcome from the packet: a PO `msgstr ""` is absent, so a JSON
    // export of that segment writes the source, never "".
    let po = "msgid \"Hello\"\nmsgstr \"\"\n";
    let parsed = PoParser::new().parse_bytes(po.as_bytes()).unwrap();
    assert!(!parsed.segments[0].target_present);
    let file_id = uuid::Uuid::new_v4();
    let project_id = uuid::Uuid::new_v4();
    let model = parsed_segment_to_model(file_id, project_id, 0, &parsed.segments[0]);
    let mut json_file =
        segments_to_parsed_file(&[model], FileFormat::Json, "f.json", &Default::default()).unwrap();
    json_file.segments[0].id = Some("hello".into());
    let output = write_to_string(&JsonI18nParser::new(), "po-to-json.json", &json_file);
    let value: serde_json::Value = serde_json::from_str(&output).unwrap();
    assert_eq!(value["hello"], "Hello");
}

#[test]
fn yaml_template_and_standalone_writers_choose_on_presence() {
    let parser = YamlParser::new();
    let input = "# keep\ncleared: Cleared\nfilled: Filled\nuntouched: Untouched\n";
    let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    stage_three(&mut parsed, "Rempli");
    let output = write_to_string(&parser, "presence.yaml", &parsed);
    assert!(output.contains("# keep"));
    assert!(output.contains("cleared: \"\""), "present-empty is an explicit empty scalar: {output}");
    assert!(output.contains("filled: Rempli"));
    assert!(output.contains("untouched: Untouched"), "absent keeps the source: {output}");

    // The template-less paths (`rebuild_yaml`, the flat key/value writer) are
    // unreachable: `write_file` refuses a file without its imported template.
    // They were converted to the same rule for consistency, and `rebuild_yaml`
    // is exercised directly here.
    let rebuilt = parser.rebuild_yaml(
        &serde_yaml::from_str::<serde_yaml::Value>(input).unwrap(),
        &parsed.segments,
    );
    assert_eq!(rebuilt["cleared"], serde_yaml::Value::String(String::new()));
    assert_eq!(rebuilt["filled"], serde_yaml::Value::String("Rempli".into()));
    assert_eq!(rebuilt["untouched"], serde_yaml::Value::String("Untouched".into()));
}

#[test]
fn lua_template_and_standalone_writers_choose_on_presence() {
    let parser = LuaTableParser::new();
    let input = "local t = {}\nt[1] = \"Cleared\"\nt[2] = \"Filled\"\nt[3] = \"Untouched\"\nreturn t\n";
    let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    stage_three(&mut parsed, "Rempli");
    let output = write_to_string(&parser, "presence.lua", &parsed);
    assert!(output.contains("t[1] = \"\""), "present-empty writes an empty string: {output}");
    assert!(output.contains("t[2] = \"Rempli\""));
    assert!(output.contains("t[3] = \"Untouched\""), "absent keeps the source bytes: {output}");

    parsed.metadata.properties.remove(lua_table::TEMPLATE_KEY);
    let output = write_to_string(&parser, "presence-standalone.lua", &parsed);
    assert!(output.contains("= \"\""), "{output}");
    assert!(output.contains("\"Rempli\""));
    assert!(output.contains("\"Untouched\""));
}

#[test]
fn properties_writer_chooses_on_presence() {
    let parser = PropertiesParser::new();
    let mut parsed = parser
        .parse_bytes(b"cleared=Cleared\nfilled=Filled\nuntouched=Untouched\n")
        .unwrap();
    stage_three(&mut parsed, "Rempli");
    // The template writer adds no header line, so the first key starts the
    // file; a leading newline lets one pattern cover every line.
    let output = format!("
{}", write_to_string(&parser, "presence.properties", &parsed));
    assert!(output.contains("\ncleared=\n"), "{output}");
    assert!(output.contains("\nfilled=Rempli\n"), "{output}");
    assert!(output.contains("\nuntouched=Untouched\n"), "{output}");
}

#[test]
fn resx_writer_chooses_on_presence() {
    let parser = ResxParser::new();
    let input = r#"<?xml version="1.0" encoding="utf-8"?>
<root>
  <data name="cleared" xml:space="preserve"><value>Cleared</value></data>
  <data name="filled" xml:space="preserve"><value>Filled</value></data>
  <data name="untouched" xml:space="preserve"><value>Untouched</value></data>
</root>"#;
    let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    stage_three(&mut parsed, "Rempli");
    let output = write_to_string(&parser, "presence.resx", &parsed);
    let reparsed_values: Vec<(String, String)> = {
        // The RESX parser skips empty values, so inspect the bytes directly.
        let mut out = Vec::new();
        for name in ["cleared", "filled", "untouched"] {
            let start = output.find(&format!("name=\"{name}\"")).unwrap();
            let rest = &output[start..];
            let v0 = rest.find("<value>").unwrap() + "<value>".len();
            let v1 = rest.find("</value>").unwrap();
            out.push((name.to_string(), rest[v0..v1].to_string()));
        }
        out
    };
    assert_eq!(reparsed_values[0].1, "", "present-empty writes <value></value>");
    assert_eq!(reparsed_values[1].1, "Rempli");
    assert_eq!(reparsed_values[2].1, "Untouched", "absent writes the source");
}

#[test]
fn android_writer_chooses_on_presence_for_strings_arrays_and_plurals() {
    let parser = AndroidXmlParser::new();
    let input = r#"<?xml version="1.0" encoding="utf-8"?>
<resources>
    <string name="cleared">Cleared</string>
    <string name="filled">Filled</string>
    <string name="untouched">Untouched</string>
    <string-array name="arr"><item>Arr0</item><item>Arr1</item></string-array>
    <plurals name="pl"><item quantity="one">One</item><item quantity="other">Other</item></plurals>
</resources>"#;
    let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    stage_three(&mut parsed, "Rempli");
    let arr0 = parsed.segments.iter_mut().find(|s| s.source == "Arr0").unwrap();
    arr0.target_present = true; // present-empty array item
    let one = parsed.segments.iter_mut().find(|s| s.source == "One").unwrap();
    one.target = "Un".into();
    one.target_present = true;
    let output = write_to_string(&parser, "presence-strings.xml", &parsed);
    assert!(output.contains("<string name=\"cleared\"></string>"), "{output}");
    assert!(output.contains("<string name=\"filled\">Rempli</string>"), "{output}");
    assert!(output.contains("<string name=\"untouched\">Untouched</string>"), "{output}");
    assert!(output.contains("<item></item>"), "present-empty array item: {output}");
    assert!(output.contains("<item>Arr1</item>"), "absent array item keeps source: {output}");
    assert!(output.contains("<item quantity=\"one\">Un</item>"), "{output}");
    assert!(output.contains("<item quantity=\"other\">Other</item>"), "{output}");
}

#[test]
fn srt_template_and_standalone_writers_choose_on_presence() {
    let parser = SrtParser::new();
    let input = "1\n00:00:01,000 --> 00:00:02,000\nCleared\n\n2\n00:00:03,000 --> 00:00:04,000\nFilled\n\n3\n00:00:05,000 --> 00:00:06,000\nUntouched\n\n";
    let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    stage_three(&mut parsed, "Rempli");
    let output = write_to_string(&parser, "presence.srt", &parsed);
    assert_eq!(
        output,
        "1\n00:00:01,000 --> 00:00:02,000\n\n\n2\n00:00:03,000 --> 00:00:04,000\nRempli\n\n3\n00:00:05,000 --> 00:00:06,000\nUntouched\n\n"
    );

    parsed.metadata.properties.remove(SOURCE_TEMPLATE_KEY);
    let output = write_to_string(&parser, "presence-standalone.srt", &parsed);
    assert!(output.contains("00:00:01,000 --> 00:00:02,000\n\n\n"), "{output}");
    assert!(output.contains("00:00:03,000 --> 00:00:04,000\nRempli\n"), "{output}");
    assert!(output.contains("00:00:05,000 --> 00:00:06,000\nUntouched\n"), "{output}");
}

/// Root ruling on the SRT caveat: a present-empty cue exports as an empty
/// cue block, and re-import must not drop it. The lift makes its target
/// absent, but its index and timing survive as a segment.
#[test]
fn srt_silent_cue_survives_export_and_reimport_at_the_same_index_and_timing() {
    let parser = SrtParser::new();
    let input = "1\n00:00:01,000 --> 00:00:02,000\nCleared\n\n2\n00:00:03,000 --> 00:00:04,000\nFilled\n\n3\n00:00:05,000 --> 00:00:06,000\nUntouched\n\n";
    let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    stage_three(&mut parsed, "Rempli");
    let exported = write_to_string(&parser, "silent.srt", &parsed);
    let reimported = parser.parse_bytes(exported.as_bytes()).unwrap();
    assert_eq!(reimported.segments.len(), 3, "the silent cue is not dropped: {exported:?}");
    let silent = &reimported.segments[0];
    assert_eq!(silent.id.as_deref(), Some("1"));
    assert_eq!(silent.properties.get("timecode_start").map(String::as_str), Some("00:00:01,000"));
    assert_eq!(silent.properties.get("timecode_end").map(String::as_str), Some("00:00:02,000"));
    assert_eq!(silent.source, "");
    assert_eq!((silent.target.as_str(), silent.target_present), ("", false), "import lifts by emptiness");
    assert_eq!(reimported.segments[1].source, "Rempli");
    assert_eq!(reimported.segments[1].id.as_deref(), Some("2"));
    assert_eq!(reimported.segments[2].source, "Untouched");
    assert_eq!(reimported.segments[2].id.as_deref(), Some("3"));

    // The re-imported file's template writer still addresses all three cues:
    // filling the silent one again, or leaving it silent, both round-trip.
    let mut again = reimported;
    again.segments[0].target = "Voix".into();
    again.segments[0].target_present = true;
    let refilled = write_to_string(&parser, "refilled.srt", &again);
    assert_eq!(
        refilled,
        "1\n00:00:01,000 --> 00:00:02,000\nVoix\n\n2\n00:00:03,000 --> 00:00:04,000\nRempli\n\n3\n00:00:05,000 --> 00:00:06,000\nUntouched\n\n"
    );
    again.segments[0].target = String::new();
    let untouched = write_to_string(&parser, "still-silent.srt", &again);
    assert_eq!(untouched, exported);
}

#[test]
fn srt_all_silent_file_reimports_every_cue() {
    let parser = SrtParser::new();
    let input = "1\n00:00:01,000 --> 00:00:02,000\nA\n\n2\n00:00:03,000 --> 00:00:04,000\nB\n\n3\n00:00:05,000 --> 00:00:06,000\nC\n\n";
    let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    for segment in &mut parsed.segments {
        segment.target = String::new();
        segment.target_present = true;
    }
    let exported = write_to_string(&parser, "all-silent.srt", &parsed);
    let reimported = parser.parse_bytes(exported.as_bytes()).unwrap();
    let ids: Vec<Option<&str>> = reimported.segments.iter().map(|s| s.id.as_deref()).collect();
    assert_eq!(ids, vec![Some("1"), Some("2"), Some("3")]);
    assert!(reimported.segments.iter().all(|s| s.source.is_empty() && !s.target_present));
    assert_eq!(
        reimported.segments[2].properties.get("timecode_end").map(String::as_str),
        Some("00:00:06,000")
    );

    // CRLF, and a silent cue at end of file without a trailing separator.
    let crlf = b"1\r\n00:00:01,000 --> 00:00:02,000\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\n";
    let parsed = parser.parse_bytes(crlf).unwrap();
    assert_eq!(parsed.segments.len(), 2);
    assert!(parsed.segments.iter().all(|s| !s.target_present));
}

#[test]
fn vtt_template_writer_chooses_on_presence() {
    let parser = VttParser::new();
    let input = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nCleared\n\n00:00:03.000 --> 00:00:04.000\nFilled\n\n00:00:05.000 --> 00:00:06.000\nUntouched\n";
    let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    stage_three(&mut parsed, "Rempli");
    let output = write_to_string(&parser, "presence.vtt", &parsed);
    assert_eq!(
        output,
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n\n\n00:00:03.000 --> 00:00:04.000\nRempli\n\n00:00:05.000 --> 00:00:06.000\nUntouched\n"
    );
}

#[test]
fn markdown_template_writer_chooses_on_presence() {
    let parser = MarkdownParser::new();
    let input = "# Cleared\n\nFilled\n\nUntouched\n";
    let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    assert_eq!(parsed.segments.len(), 3);
    stage_three(&mut parsed, "Rempli");
    let output = write_to_string(&parser, "presence.md", &parsed);
    assert_eq!(output, "# \n\nRempli\n\nUntouched\n");

    // The template-less Markdown writer is unreachable (`write_file` refuses a
    // file without its imported template); it uses the same rule regardless.
}

#[test]
fn script_writer_chooses_on_presence() {
    let parser = ScriptParser::new();
    let input = "A: Cleared\nB: Filled\nC: Untouched\n";
    let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    stage_three(&mut parsed, "Rempli");
    assert_eq!(parser.render(&parsed), "A: \nB: Rempli\nC: Untouched\n");
}

#[test]
fn po_writer_has_no_fallback_and_writes_present_empty_as_msgstr_empty() {
    let parser = PoParser::new();
    let input = "msgid \"Cleared\"\nmsgstr \"Effacé\"\n\nmsgid \"Filled\"\nmsgstr \"\"\n\nmsgid \"Untouched\"\nmsgstr \"\"\n";
    let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    stage_three(&mut parsed, "Rempli");
    let output = write_to_string(&parser, "presence.po", &parsed);
    assert!(output.contains("msgid \"Cleared\"\nmsgstr \"\"\n"), "{output}");
    assert!(output.contains("msgid \"Filled\"\nmsgstr \"Rempli\"\n"), "{output}");
    assert!(output.contains("msgid \"Untouched\"\nmsgstr \"\"\n"), "{output}");

    parsed.metadata.properties.remove(SOURCE_TEMPLATE_KEY);
    let output = write_to_string(&parser, "presence-standalone.po", &parsed);
    assert!(output.contains("msgid \"Cleared\"\nmsgstr \"\"\n"), "{output}");
    assert!(output.contains("msgid \"Untouched\"\nmsgstr \"\"\n"), "{output}");
}

#[test]
fn xliff_writer_has_no_fallback_and_writes_present_empty_as_empty_target() {
    let parser = XliffParser::new();
    let input = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="fr" datatype="plaintext" original="t.txt"><body>
    <trans-unit id="1"><source>Cleared</source><target state="translated">Effacé</target></trans-unit>
    <trans-unit id="2"><source>Filled</source><target state="new"></target></trans-unit>
    <trans-unit id="3"><source>Untouched</source><target state="new"></target></trans-unit>
  </body></file>
</xliff>"#;
    let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    stage_three(&mut parsed, "Rempli");
    let output = write_to_string(&parser, "presence.xlf", &parsed);
    // The export patches the imported document, so the whitespace between
    // elements is the document's own; compare with it removed.
    let flat = output.split_whitespace().collect::<Vec<_>>().join(" ").replace("> <", "><");
    assert!(
        flat.contains("<source>Cleared</source><target state=\"translated\"></target>"),
        "present-empty keeps the state metadata the format already carried: {output}"
    );
    assert!(flat.contains("<target state=\"new\">Rempli</target>"), "{output}");
    assert!(
        flat.contains("<source>Untouched</source><target state=\"new\"></target>"),
        "absent writes an empty target, never the source: {output}"
    );
}

#[test]
fn csv_writer_has_no_fallback_and_writes_present_empty_as_empty_cell() {
    let parser = CsvParser::new();
    let input = "source,target\nCleared,Effacé\nFilled,\nUntouched,\n";
    let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    stage_three(&mut parsed, "Rempli");
    assert_eq!(parser.render(&parsed), "source,target\nCleared,\nFilled,Rempli\nUntouched,\n");
}

#[test]
fn sdlxliff_writer_has_no_fallback_and_writes_present_empty_as_empty_marker() {
    let parser = SdlXliffParser::new();
    let input = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2">
<file original="p.txt" source-language="en" target-language="ja"><body><trans-unit id="u">
<sdl:seg-defs><sdl:seg id="a" conf="Translated"/><sdl:seg id="b" conf="Draft"/><sdl:seg id="c" conf="Draft"/></sdl:seg-defs>
<seg-source><mrk mtype="seg" mid="a">Cleared</mrk><mrk mtype="seg" mid="b">Filled</mrk><mrk mtype="seg" mid="c">Untouched</mrk></seg-source>
<target><mrk mtype="seg" mid="a">消去</mrk><mrk mtype="seg" mid="b"></mrk><mrk mtype="seg" mid="c"></mrk></target>
</trans-unit></body></file></xliff>"#;
    let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    stage_three(&mut parsed, "記入");
    let path = temp_path("presence.sdlxliff");
    parser.write_file(&path, &parsed).unwrap();
    let output = std::fs::read_to_string(&path).unwrap();
    let _ = std::fs::remove_file(path);
    assert!(output.contains("<mrk mtype=\"seg\" mid=\"a\"></mrk>"), "{output}");
    assert!(output.contains("<mrk mtype=\"seg\" mid=\"b\">記入</mrk>"), "{output}");
    assert!(output.contains("<mrk mtype=\"seg\" mid=\"c\"></mrk>"), "{output}");
}

#[test]
fn xlsx_writer_has_no_fallback() {
    let parser = XlsxParser::new();
    let mut file = ParsedFile {
        segments: (0..3)
            .map(|i| ParsedSegment {
                id: Some(i.to_string()),
                source: format!("S{i}"),
                target: String::new(),
                target_present: false,
                state: None,
                notes: vec![],
                context: None,
                max_length: None,
                speaker: None,
                properties: HashMap::new(),
            })
            .collect(),
        source_lang: None,
        target_lang: None,
        format: FileFormat::Xlsx,
        metadata: FileMetadata::default(),
    };
    stage_three(&mut file, "T1");
    let path = temp_path("presence.xlsx");
    parser.write_file(&path, &file).unwrap();
    let parsed = parser.parse_file(&path).unwrap();
    let _ = std::fs::remove_file(path);
    let targets: Vec<&str> = parsed.segments.iter().map(|s| s.target.as_str()).collect();
    assert_eq!(targets, vec!["", "T1", ""], "the sheet never receives a source fallback");
}

// ---------------------------------------------------------------------------
// Counts stay text-based
// ---------------------------------------------------------------------------

#[test]
fn word_and_char_counts_ignore_presence() {
    let mut segment = Segment::new(uuid::Uuid::new_v4(), uuid::Uuid::new_v4(), 0, "a b c".into());
    segment.set_target_state(TargetState::absent());
    assert_eq!((segment.target_word_count(), segment.target_char_count()), (0, 0));
    segment.set_target_state(TargetState::present(String::new()));
    assert_eq!((segment.target_word_count(), segment.target_char_count()), (0, 0));
    segment.set_target_state(TargetState::present("un deux".into()));
    assert_eq!((segment.target_word_count(), segment.target_char_count()), (2, 6));
}
