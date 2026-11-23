//! Round-trip byte-identity tests for template-based parsers.
//!
//! The desktop export path splices translated text back into the imported
//! file verbatim; these tests assert that writing an unedited parse produces
//! the input bytes exactly, and that a single edit changes only the value it
//! targets.

use housecat_core::parser::{
    AndroidXmlParser, CsvParser, JsonI18nParser, PoParser, PropertiesParser, SrtParser, VttParser,
    BilingualParser,
};

fn write_to_tmp(name: &str, file: &housecat_core::parser::ParsedFile, parser: &dyn BilingualParser) -> Vec<u8> {
    let out = std::env::temp_dir().join(format!("rt_{name}_{:?}", std::process::id()));
    parser.write_file(&out, file).unwrap();
    std::fs::read(&out).unwrap()
}

#[test]
fn vtt_roundtrip_preserves_unterminated_last_line() {
    let input = b"WEBVTT\n\n0\n00:00:00.000 --> 00:00:01.000\nFirst cue\n\n1\n00:00:02.000 --> 00:00:03.000\nlast no newline";
    let parser = VttParser::new();
    let parsed = parser.parse_bytes(input).unwrap();
    assert_eq!(write_to_tmp("vtt_no_eol.vtt", &parsed, &parser).as_slice(), input);
}

#[test]
fn vtt_roundtrip_preserves_utf8_bom() {
    let input = b"\xef\xbb\xbfWEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHi\n";
    let parser = VttParser::new();
    let parsed = parser.parse_bytes(input).unwrap();
    assert_eq!(write_to_tmp("vtt_bom.vtt", &parsed, &parser).as_slice(), input);
}

#[test]
fn srt_roundtrip_preserves_utf8_bom_and_crlf() {
    let input = b"\xef\xbb\xbf1\r\n00:00:01,000 --> 00:00:02,000\r\nHi\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\nBye\r\n";
    let parser = SrtParser::new();
    let parsed = parser.parse_bytes(input).unwrap();
    assert_eq!(parsed.segments.len(), 2);
    assert_eq!(write_to_tmp("srt_bom.srt", &parsed, &parser).as_slice(), input);
}

#[test]
fn po_roundtrip_preserves_utf8_bom() {
    let input = b"\xef\xbb\xbfmsgid \"\"\nmsgstr \"Project-Id-Version: x\\n\"\n\nmsgid \"hello\"\nmsgstr \"\"\n";
    let parser = PoParser::new();
    let parsed = parser.parse_bytes(input).unwrap();
    assert_eq!(write_to_tmp("po_bom.po", &parsed, &parser).as_slice(), input);
}

#[test]
fn properties_roundtrip_preserves_comments_and_layout() {
    let input = b"# License header\n# more license\n\nkey1 = value1\nkey2:value2\nkey3 value3\nkey.4 = line one \\\n        continues here\n\n# trailing comment\nlast = last\n";
    let parser = PropertiesParser::new();
    let parsed = parser.parse_bytes(input).unwrap();
    assert_eq!(parsed.segments.len(), 5);
    assert_eq!(
        write_to_tmp("props_rt.properties", &parsed, &parser).as_slice(),
        input
    );
}

#[test]
fn properties_roundtrip_splices_only_edited_value() {
    let input = b"# header\na = alpha\nb = beta\n";
    let parser = PropertiesParser::new();
    let mut parsed = parser.parse_bytes(input).unwrap();
    parsed.segments[0].target = "transl\u{e9}ated".to_string();
    parsed.segments[0].target_present = true;
    let out = write_to_tmp("props_edit.properties", &parsed, &parser);
    // UTF-8 source: non-ASCII stays literal.
    assert_eq!(out.as_slice(), b"# header\na = transl\xC3\xA9ated\nb = beta\n");
}

#[test]
fn properties_roundtrip_latin1_bytes() {
    // Raw 0xE9 is not valid UTF-8 -> Latin-1 decode path.
    let input = b"# c\nname = caf\xE9\nother = x\n";
    let parser = PropertiesParser::new();
    let mut parsed = parser.parse_bytes(input).unwrap();
    assert_eq!(parsed.segments[0].source, "caf\u{e9}");
    // Unedited: byte-identical Latin-1 re-encode.
    assert_eq!(
        write_to_tmp("props_l1.properties", &parsed, &parser).as_slice(),
        input
    );
    // Edited value escapes to ASCII-safe \uXXXX.
    parsed.segments[0].target = "tradu\u{e9}e".to_string();
    parsed.segments[0].target_present = true;
    let out = write_to_tmp("props_l1_edit.properties", &parsed, &parser);
    assert_eq!(
        out.as_slice(),
        b"# c\nname = tradu\\u00E9e\nother = x\n"
    );
}

#[test]
fn properties_roundtrip_bom() {
    let input = b"\xef\xbb\xbf# c\nk = v\n";
    let parser = PropertiesParser::new();
    let parsed = parser.parse_bytes(input).unwrap();
    assert_eq!(parsed.segments.len(), 1);
    assert_eq!(write_to_tmp("props_bom.properties", &parsed, &parser).as_slice(), input);
}

#[test]
fn json_roundtrip_preserves_layout_and_opaque_values() {
    // Nested objects, an array (opaque), a scalar, and non-4space indent.
    let input = b"{\n  \"a\": {\n    \"b\": \"hello\",\n    \"list\": [\"x\", \"y\"]\n  },\n  \"n\": 42,\n  \"c\": \"world\"\n}\n";
    let parser = JsonI18nParser::new();
    let parsed = parser.parse_bytes(input).unwrap();
    // Only object string values are segments: /a/b and /c.
    assert_eq!(parsed.segments.len(), 2);
    assert_eq!(write_to_tmp("json_rt.json", &parsed, &parser).as_slice(), input);
}

#[test]
fn json_roundtrip_splices_only_the_edited_token() {
    let input = b"{\"a\": \"hello\", \"b\": {\"c\": \"world\"}}";
    let parser = JsonI18nParser::new();
    let mut parsed = parser.parse_bytes(input).unwrap();
    let seg = parsed
        .segments
        .iter_mut()
        .find(|s| s.id.as_deref() == Some("/b/c"))
        .unwrap();
    seg.target = "monde".to_string();
    seg.target_present = true;
    let out = write_to_tmp("json_edit.json", &parsed, &parser);
    assert_eq!(out.as_slice(), b"{\"a\": \"hello\", \"b\": {\"c\": \"monde\"}}");
}

#[test]
fn android_xml_roundtrip_preserves_comments_and_escapes() {
    let input = concat!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n",
        "<resources>\r\n",
        "    <!-- a comment -->\r\n",
        "    <string name=\"brand\" translatable=\"false\">Brand</string>\r\n",
        "    <string name=\"q\">It\\'s \"quoted\"</string>\r\n",
        "    <plurals name=\"n\">\r\n",
        "        <item quantity=\"one\">%d day</item>\r\n",
        "        <item quantity=\"other\">%d days</item>\r\n",
        "    </plurals>\r\n",
        "</resources>\r\n",
    );
    let parser = AndroidXmlParser::new();
    let parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    // 3 segments: q + two plural items; brand is translatable="false".
    assert_eq!(parsed.segments.len(), 3);
    assert_eq!(
        write_to_tmp("android_rt.xml", &parsed, &parser).as_slice(),
        input.as_bytes()
    );
}

#[test]
fn android_xml_edit_escapes_apostrophes_and_quotes() {
    let input = "<resources><string name=\"t\">hi</string></resources>";
    let parser = AndroidXmlParser::new();
    let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    parsed.segments[0].target = "l'apostrophe \"guillemets\"".to_string();
    parsed.segments[0].target_present = true;
    let out = write_to_tmp("android_edit.xml", &parsed, &parser);
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "<resources><string name=\"t\">l\\'apostrophe \\\"guillemets\\\"</string></resources>"
    );
}

#[test]
fn csv_roundtrip_preserves_semicolon_bom_dialect() {
    let input = "\u{feff}#\n# banner\nname;code\nlatin1;1252\n";
    let parser = CsvParser::new();
    let parsed = parser.parse_bytes(input.as_bytes()).unwrap();
    assert_eq!(
        write_to_tmp("csv_rt.csv", &parsed, &parser).as_slice(),
        input.as_bytes()
    );
}
