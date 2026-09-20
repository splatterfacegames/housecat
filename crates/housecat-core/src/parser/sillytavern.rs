//! SillyTavern character card import/export
//!
//! Cards ship either as JSON or as a PNG whose `tEXt` chunk holds the card JSON
//! in base64 under the keyword `chara` (V2) or `ccv3` (V3). Both directions are
//! supported so a card can go back to SillyTavern unchanged.

use base64::Engine;
use serde_json::{json, Map, Value};
use thiserror::Error;

use crate::models::CharacterCardData;

/// PNG keyword holding a V2 card
const CHARA_KEYWORD: &str = "chara";
/// PNG keyword holding a V3 card (written alongside `chara` by SillyTavern)
const CCV3_KEYWORD: &str = "ccv3";

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

#[derive(Error, Debug)]
pub enum CardError {
    #[error("Not a valid character card: {0}")]
    Invalid(String),

    #[error("Card has no name")]
    MissingName,

    #[error("This PNG does not contain a character card")]
    NoCardInPng,

    #[error("Not a PNG file")]
    NotPng,

    #[error("Malformed PNG: {0}")]
    MalformedPng(String),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Base64 error: {0}")]
    Base64(#[from] base64::DecodeError),

    #[error("UTF-8 error: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),
}

pub type CardResult<T> = Result<T, CardError>;

/// Card spec to write on export
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardSpec {
    V2,
    V3,
}

impl CardSpec {
    fn spec_name(&self) -> &'static str {
        match self {
            CardSpec::V2 => "chara_card_v2",
            CardSpec::V3 => "chara_card_v3",
        }
    }

    fn spec_version(&self) -> &'static str {
        match self {
            CardSpec::V2 => "2.0",
            CardSpec::V3 => "3.0",
        }
    }
}

/// Parse a card from JSON, accepting the flat V1 shape as well as the V2/V3
/// `{ spec, spec_version, data }` envelope.
pub fn parse_card_json(text: &str) -> CardResult<CharacterCardData> {
    let value: Value =
        serde_json::from_str(text).map_err(|e| CardError::Invalid(e.to_string()))?;

    let body = match value {
        Value::Object(mut map) => match map.remove("data") {
            // V2/V3 envelope. `spec` is advisory: some exporters omit it.
            Some(Value::Object(data)) => Value::Object(data),
            _ => Value::Object(map),
        },
        other => {
            return Err(CardError::Invalid(format!(
                "expected a JSON object, got {}",
                kind_of(&other)
            )))
        }
    };

    let data: CharacterCardData = serde_json::from_value(body)?;
    if data.name.trim().is_empty() {
        return Err(CardError::MissingName);
    }
    Ok(data)
}

/// Serialise a card as SillyTavern JSON.
///
/// V2/V3 readers use `data`; V1-only readers read the top level, so the payload
/// is written in both places the way SillyTavern itself exports it.
pub fn to_card_json(data: &CharacterCardData, spec: CardSpec) -> CardResult<String> {
    let mut payload = match serde_json::to_value(data)? {
        Value::Object(map) => map,
        _ => return Err(CardError::Invalid("card did not serialise to an object".into())),
    };
    payload.insert("spec".to_string(), json!(spec.spec_name()));
    payload.insert("spec_version".to_string(), json!(spec.spec_version()));

    let mut root = payload.clone();
    root.remove("spec");
    root.remove("spec_version");

    let mut envelope = Map::new();
    for (key, value) in root {
        envelope.insert(key, value);
    }
    envelope.insert("spec".to_string(), json!(spec.spec_name()));
    envelope.insert("spec_version".to_string(), json!(spec.spec_version()));
    envelope.insert("data".to_string(), Value::Object(payload));

    Ok(serde_json::to_string_pretty(&Value::Object(envelope))?)
}

/// Read the embedded card out of a SillyTavern card PNG
pub fn extract_card_from_png(bytes: &[u8]) -> CardResult<CharacterCardData> {
    let text = read_text_chunk(bytes, &[CCV3_KEYWORD, CHARA_KEYWORD])?;
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(text.trim())
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(text.trim()))?;
    parse_card_json(&String::from_utf8(decoded)?)
}

/// Write a card into a PNG, replacing any card the image already carries.
///
/// Both `chara` and `ccv3` are written so V2-only and V3-aware readers agree.
/// Every other chunk — image data, unrelated `tEXt`, any ancillary metadata —
/// is copied through verbatim: only the card keywords are swapped out. That
/// keeps a card PNG round-tripping through SillyTavern byte-faithful to the
/// user's original file apart from the card itself.
pub fn embed_card_in_png(png: &[u8], data: &CharacterCardData) -> CardResult<Vec<u8>> {
    let v2 = base64::engine::general_purpose::STANDARD
        .encode(to_card_json(data, CardSpec::V2)?.as_bytes());
    let v3 = base64::engine::general_purpose::STANDARD
        .encode(to_card_json(data, CardSpec::V3)?.as_bytes());

    let mut out = Vec::with_capacity(png.len() + v2.len() + v3.len() + 64);
    out.extend_from_slice(&PNG_SIGNATURE);

    let mut wrote_card = false;
    for chunk in PngChunks::new(png)? {
        let chunk = chunk?;
        if chunk.chunk_type == *b"tEXt" && chunk_keyword(chunk.data).is_some_and(is_card_keyword) {
            continue;
        }
        if chunk.chunk_type == *b"IEND" && !wrote_card {
            write_text_chunk(&mut out, CHARA_KEYWORD, &v2);
            write_text_chunk(&mut out, CCV3_KEYWORD, &v3);
            wrote_card = true;
        }
        write_chunk(&mut out, &chunk.chunk_type, chunk.data);
    }

    if !wrote_card {
        return Err(CardError::MalformedPng("no IEND chunk".to_string()));
    }
    Ok(out)
}

/// Whether a file looks like a PNG, so callers can pick the right reader
pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(&PNG_SIGNATURE)
}

fn is_card_keyword(keyword: &str) -> bool {
    keyword == CHARA_KEYWORD || keyword == CCV3_KEYWORD
}

fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

fn read_text_chunk(bytes: &[u8], keywords: &[&str]) -> CardResult<String> {
    let mut found: Option<(usize, String)> = None;
    for chunk in PngChunks::new(bytes)? {
        let chunk = chunk?;
        if chunk.chunk_type != *b"tEXt" {
            continue;
        }
        let Some(keyword) = chunk_keyword(chunk.data) else {
            continue;
        };
        if let Some(rank) = keywords.iter().position(|k| *k == keyword) {
            let value = chunk.data[keyword.len() + 1..].to_vec();
            let value = String::from_utf8_lossy(&value).to_string();
            if found.as_ref().is_none_or(|(best, _)| rank < *best) {
                found = Some((rank, value));
            }
        }
    }
    found.map(|(_, value)| value).ok_or(CardError::NoCardInPng)
}

fn chunk_keyword(data: &[u8]) -> Option<&str> {
    let end = data.iter().position(|b| *b == 0)?;
    std::str::from_utf8(&data[..end]).ok()
}

struct PngChunk<'a> {
    chunk_type: [u8; 4],
    data: &'a [u8],
}

struct PngChunks<'a> {
    bytes: &'a [u8],
    offset: usize,
    done: bool,
}

impl<'a> PngChunks<'a> {
    fn new(bytes: &'a [u8]) -> CardResult<Self> {
        if !is_png(bytes) {
            return Err(CardError::NotPng);
        }
        Ok(Self {
            bytes,
            offset: PNG_SIGNATURE.len(),
            done: false,
        })
    }
}

impl<'a> Iterator for PngChunks<'a> {
    type Item = CardResult<PngChunk<'a>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done || self.offset >= self.bytes.len() {
            return None;
        }
        if self.offset + 8 > self.bytes.len() {
            self.done = true;
            return Some(Err(CardError::MalformedPng(
                "truncated chunk header".to_string(),
            )));
        }
        let length = u32::from_be_bytes([
            self.bytes[self.offset],
            self.bytes[self.offset + 1],
            self.bytes[self.offset + 2],
            self.bytes[self.offset + 3],
        ]) as usize;
        let mut chunk_type = [0u8; 4];
        chunk_type.copy_from_slice(&self.bytes[self.offset + 4..self.offset + 8]);

        let data_start = self.offset + 8;
        let data_end = data_start + length;
        // 4 trailing CRC bytes
        if data_end + 4 > self.bytes.len() {
            self.done = true;
            return Some(Err(CardError::MalformedPng(format!(
                "chunk {} claims {} bytes but the file ends early",
                String::from_utf8_lossy(&chunk_type),
                length
            ))));
        }

        self.offset = data_end + 4;
        if chunk_type == *b"IEND" {
            self.done = true;
        }
        Some(Ok(PngChunk {
            chunk_type,
            data: &self.bytes[data_start..data_end],
        }))
    }
}

fn write_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(chunk_type);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

fn write_text_chunk(out: &mut Vec<u8>, keyword: &str, value: &str) {
    let mut data = Vec::with_capacity(keyword.len() + 1 + value.len());
    data.extend_from_slice(keyword.as_bytes());
    data.push(0);
    data.extend_from_slice(value.as_bytes());
    write_chunk(out, b"tEXt", &data);
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in bytes {
        crc ^= *byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_card() -> CharacterCardData {
        CharacterCardData {
            name: "Ines".to_string(),
            description: "A tired detective.".to_string(),
            personality: "brusque".to_string(),
            mes_example: "<START>\n{{char}}: Not now.".to_string(),
            tags: vec!["locjam".to_string()],
            ..Default::default()
        }
    }

    /// Minimal valid PNG: signature + IHDR + IEND
    fn minimal_png() -> Vec<u8> {
        let mut png = PNG_SIGNATURE.to_vec();
        let ihdr = [
            0, 0, 0, 1, // width
            0, 0, 0, 1, // height
            8, 6, 0, 0, 0,
        ];
        write_chunk(&mut png, b"IHDR", &ihdr);
        write_chunk(&mut png, b"IEND", &[]);
        png
    }

    #[test]
    fn parses_a_v2_envelope() {
        let json = r#"{"spec":"chara_card_v2","spec_version":"2.0",
            "data":{"name":"Ines","description":"A tired detective.","tags":["locjam"]}}"#;

        let card = parse_card_json(json).unwrap();

        assert_eq!(card.name, "Ines");
        assert_eq!(card.description, "A tired detective.");
        assert_eq!(card.tags, vec!["locjam"]);
    }

    #[test]
    fn parses_a_flat_v1_card() {
        let json = r#"{"name":"Ines","personality":"brusque","first_mes":"Not now."}"#;

        let card = parse_card_json(json).unwrap();

        assert_eq!(card.personality, "brusque");
        assert_eq!(card.first_mes, "Not now.");
    }

    #[test]
    fn rejects_a_card_without_a_name() {
        let err = parse_card_json(r#"{"description":"nameless"}"#).unwrap_err();
        assert!(matches!(err, CardError::MissingName));
    }

    #[test]
    fn rejects_malformed_json_and_non_objects() {
        assert!(matches!(
            parse_card_json("{not json").unwrap_err(),
            CardError::Invalid(_)
        ));
        assert!(matches!(
            parse_card_json("[1,2,3]").unwrap_err(),
            CardError::Invalid(_)
        ));
    }

    #[test]
    fn json_export_round_trips_and_carries_both_layouts() {
        let json = to_card_json(&sample_card(), CardSpec::V2).unwrap();
        let value: Value = serde_json::from_str(&json).unwrap();

        assert_eq!(value["spec"], "chara_card_v2");
        assert_eq!(value["spec_version"], "2.0");
        // V1 readers read the top level, V2 readers read `data`
        assert_eq!(value["name"], "Ines");
        assert_eq!(value["data"]["name"], "Ines");
        assert_eq!(value["data"]["spec"], "chara_card_v2");

        let reparsed = parse_card_json(&json).unwrap();
        assert_eq!(reparsed.mes_example, sample_card().mes_example);
    }

    #[test]
    fn v3_export_is_labelled_v3() {
        let json = to_card_json(&sample_card(), CardSpec::V3).unwrap();
        let value: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["spec"], "chara_card_v3");
        assert_eq!(value["spec_version"], "3.0");
    }

    #[test]
    fn png_round_trip_keeps_the_image_chunks() {
        let png = minimal_png();

        let embedded = embed_card_in_png(&png, &sample_card()).unwrap();
        let card = extract_card_from_png(&embedded).unwrap();

        assert_eq!(card.name, "Ines");
        assert_eq!(card.description, "A tired detective.");
        let types: Vec<String> = PngChunks::new(&embedded)
            .unwrap()
            .map(|c| String::from_utf8_lossy(&c.unwrap().chunk_type).to_string())
            .collect();
        assert_eq!(types, vec!["IHDR", "tEXt", "tEXt", "IEND"]);
    }

    #[test]
    fn re_embedding_replaces_the_previous_card() {
        let png = minimal_png();
        let first = embed_card_in_png(&png, &sample_card()).unwrap();

        let renamed = CharacterCardData {
            name: "Ines Vela".to_string(),
            ..sample_card()
        };
        let second = embed_card_in_png(&first, &renamed).unwrap();

        assert_eq!(extract_card_from_png(&second).unwrap().name, "Ines Vela");
        let text_chunks = PngChunks::new(&second)
            .unwrap()
            .filter(|c| c.as_ref().unwrap().chunk_type == *b"tEXt")
            .count();
        assert_eq!(text_chunks, 2);
    }

    #[test]
    fn non_card_chunks_survive_re_embedding() {
        // A card PNG from another tool often carries extra metadata alongside
        // the card. Re-exporting must swap the card but keep the rest intact.
        let mut png = PNG_SIGNATURE.to_vec();
        let ihdr = [0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0];
        write_chunk(&mut png, b"IHDR", &ihdr);
        write_text_chunk(&mut png, "Comment", "painted in a hurry");
        write_chunk(&mut png, b"vpAg", &[1]);
        write_text_chunk(&mut png, CHARA_KEYWORD, "b3JpbmFz");
        write_chunk(&mut png, b"IEND", &[]);

        let embedded = embed_card_in_png(&png, &sample_card()).unwrap();

        assert_eq!(
            read_text_chunk(&embedded, &["Comment"]).unwrap(),
            "painted in a hurry"
        );
        assert!(PngChunks::new(&embedded)
            .unwrap()
            .any(|c| c.as_ref().unwrap().chunk_type == *b"vpAg"));

        let card_chunks = PngChunks::new(&embedded)
            .unwrap()
            .filter(|c| {
                let c = c.as_ref().unwrap();
                c.chunk_type == *b"tEXt" && chunk_keyword(c.data).is_some_and(is_card_keyword)
            })
            .count();
        assert_eq!(card_chunks, 2);
        assert_eq!(extract_card_from_png(&embedded).unwrap().name, "Ines");
    }

    #[test]
    fn png_without_a_card_is_reported_clearly() {
        let err = extract_card_from_png(&minimal_png()).unwrap_err();
        assert!(matches!(err, CardError::NoCardInPng));
    }

    #[test]
    fn non_png_input_is_rejected() {
        let err = extract_card_from_png(b"just some bytes").unwrap_err();
        assert!(matches!(err, CardError::NotPng));
        assert!(!is_png(b"just some bytes"));
    }

    #[test]
    fn truncated_png_is_reported_as_malformed() {
        let png = minimal_png();
        let truncated = &png[..png.len() - 6];
        let err = extract_card_from_png(truncated).unwrap_err();
        assert!(matches!(err, CardError::MalformedPng(_)));
    }

    #[test]
    fn unknown_fields_survive_the_png_round_trip() {
        let json = r#"{"name":"Ines","depth_prompt":{"depth":4,"prompt":"stay terse"}}"#;
        let card = parse_card_json(json).unwrap();

        let embedded = embed_card_in_png(&minimal_png(), &card).unwrap();
        let back = extract_card_from_png(&embedded).unwrap();

        assert_eq!(back.extra["depth_prompt"]["prompt"], "stay terse");
    }
}
