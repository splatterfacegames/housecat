//! Round-trip byte-identity tests for template-based parsers.
//!
//! The desktop export path splices translated text back into the imported
//! file verbatim; these tests assert that writing an unedited parse produces
//! the input bytes exactly, and that a single edit changes only the value it
//! targets.

use housecat_core::parser::{
    PoParser, PropertiesParser, SrtParser, VttParser, BilingualParser,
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
