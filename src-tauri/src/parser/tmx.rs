//! TMX (Translation Memory eXchange) parser

use std::path::Path;
use std::fs::File;

use quick_xml::events::{Event, BytesStart, BytesEnd, BytesText};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;

use super::{ParsedTm, ParsedTu, ParserError, ParserResult, TmMetadata, TmParser};

/// TMX 1.4b parser
pub struct TmxParser;

impl TmxParser {
    pub fn new() -> Self {
        Self
    }
}

impl TmParser for TmxParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedTm> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedTm> {
        let content = String::from_utf8_lossy(data);
        let mut reader = Reader::from_str(&content);
        reader.config_mut().trim_text(false);

        let mut units = Vec::new();
        let mut metadata = TmMetadata::default();
        
        let mut buf = Vec::new();
        let mut current_tu: Option<TempTu> = None;
        let mut current_lang: Option<String> = None;
        let mut in_seg = false;
        let mut current_text = String::new();

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    match e.name().as_ref() {
                        b"header" => {
                            for attr in e.attributes().flatten() {
                                match attr.key.as_ref() {
                                    b"creationtool" => {
                                        metadata.creation_tool = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"creationdate" => {
                                        metadata.creation_date = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"adminlang" => {
                                        metadata.admin_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"srclang" => {
                                        metadata.src_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    _ => {}
                                }
                            }
                        }
                        b"tu" => {
                            let mut creation_date = None;
                            let mut created_by = None;
                            let mut change_date = None;
                            
                            for attr in e.attributes().flatten() {
                                match attr.key.as_ref() {
                                    b"creationdate" => {
                                        creation_date = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"creationid" => {
                                        created_by = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"changedate" => {
                                        change_date = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    _ => {}
                                }
                            }
                            
                            current_tu = Some(TempTu {
                                segments: std::collections::HashMap::new(),
                                creation_date,
                                created_by,
                                change_date,
                                properties: std::collections::HashMap::new(),
                            });
                        }
                        b"tuv" => {
                            for attr in e.attributes().flatten() {
                                if attr.key.as_ref() == b"xml:lang" || attr.key.local_name().as_ref() == b"lang" {
                                    current_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                }
                            }
                        }
                        b"seg" => {
                            in_seg = true;
                            current_text.clear();
                        }
                        _ => {}
                    }
                }
                // <header .../> is typically self-closing, which arrives as
                // an Empty event rather than Start
                Ok(Event::Empty(ref e)) => {
                    if e.name().as_ref() == b"header" {
                        for attr in e.attributes().flatten() {
                            match attr.key.as_ref() {
                                b"creationtool" => {
                                    metadata.creation_tool = Some(String::from_utf8_lossy(&attr.value).to_string());
                                }
                                b"creationdate" => {
                                    metadata.creation_date = Some(String::from_utf8_lossy(&attr.value).to_string());
                                }
                                b"adminlang" => {
                                    metadata.admin_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                }
                                b"srclang" => {
                                    metadata.src_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                }
                                _ => {}
                            }
                        }
                    }
                }
                Ok(Event::End(ref e)) => {
                    match e.name().as_ref() {
                        b"tu" => {
                            if let Some(tu) = current_tu.take() {
                                // Resolve the source tuv: exact srclang match,
                                // else same base language (e.g. "en" vs "en-US")
                                let src_key = metadata.src_lang.as_ref().and_then(|src| {
                                    if tu.segments.contains_key(src) {
                                        Some(src.clone())
                                    } else {
                                        let base = base_lang(src);
                                        tu.segments.keys()
                                            .find(|k| base_lang(k) == base)
                                            .cloned()
                                    }
                                });

                                if let Some(src_key) = src_key {
                                    let source = tu.segments[&src_key].clone();
                                    // Sorted so multi-language TUs convert deterministically
                                    let mut targets: Vec<_> = tu.segments.iter()
                                        .filter(|(lang, _)| **lang != src_key)
                                        .collect();
                                    targets.sort_by(|a, b| a.0.cmp(b.0));
                                    if let Some((lang, text)) = targets.first() {
                                        units.push(ParsedTu {
                                            source,
                                            target: (*text).clone(),
                                            source_lang: src_key.clone(),
                                            target_lang: (*lang).clone(),
                                            creation_date: tu.creation_date.clone(),
                                            created_by: tu.created_by.clone(),
                                            change_date: tu.change_date.clone(),
                                            properties: tu.properties.clone(),
                                        });
                                    }
                                } else if metadata.src_lang.is_none() && tu.segments.len() >= 2 {
                                    // No source lang specified, take the first two
                                    // languages in sorted order for determinism
                                    let mut langs: Vec<_> = tu.segments.keys().collect();
                                    langs.sort();
                                    units.push(ParsedTu {
                                        source: tu.segments[langs[0]].clone(),
                                        target: tu.segments[langs[1]].clone(),
                                        source_lang: langs[0].clone(),
                                        target_lang: langs[1].clone(),
                                        creation_date: tu.creation_date.clone(),
                                        created_by: tu.created_by.clone(),
                                        change_date: tu.change_date.clone(),
                                        properties: tu.properties.clone(),
                                    });
                                }
                            }
                        }
                        b"tuv" => {
                            current_lang = None;
                        }
                        b"seg" => {
                            if let (Some(ref mut tu), Some(ref lang)) = (&mut current_tu, &current_lang) {
                                tu.segments.insert(lang.clone(), current_text.clone());
                            }
                            in_seg = false;
                        }
                        _ => {}
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if in_seg {
                        current_text.push_str(&e.unescape().unwrap_or_default());
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(ParserError::Xml(format!("XML error: {:?}", e))),
                _ => {}
            }
            buf.clear();
        }

        Ok(ParsedTm {
            units,
            source_lang: metadata.src_lang.clone(),
            target_lang: None, // TMX can have multiple target languages
            metadata,
        })
    }

    fn write_file(&self, path: &Path, tm: &ParsedTm) -> ParserResult<()> {
        let mut output = File::create(path)?;
        let mut writer = Writer::new_with_indent(&mut output, b' ', 2);

        // XML declaration
        writer.write_event(Event::Decl(quick_xml::events::BytesDecl::new("1.0", Some("UTF-8"), None)))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // TMX root
        let mut tmx_start = BytesStart::new("tmx");
        tmx_start.push_attribute(("version", "1.4"));
        writer.write_event(Event::Start(tmx_start))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Header
        let mut header_start = BytesStart::new("header");
        header_start.push_attribute(("creationtool", "HouseCat"));
        header_start.push_attribute(("creationtoolversion", "0.1.0"));
        header_start.push_attribute(("datatype", "plaintext"));
        header_start.push_attribute(("segtype", "sentence"));
        header_start.push_attribute(("adminlang", "en-US"));
        if let Some(ref src) = tm.source_lang {
            header_start.push_attribute(("srclang", src.as_str()));
        }
        writer.write_event(Event::Empty(header_start))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Body
        writer.write_event(Event::Start(BytesStart::new("body")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // TUs
        for tu in &tm.units {
            let mut tu_start = BytesStart::new("tu");
            if let Some(ref date) = tu.creation_date {
                tu_start.push_attribute(("creationdate", date.as_str()));
            }
            if let Some(ref by) = tu.created_by {
                tu_start.push_attribute(("creationid", by.as_str()));
            }
            writer.write_event(Event::Start(tu_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // Source TUV
            let mut tuv_start = BytesStart::new("tuv");
            tuv_start.push_attribute(("xml:lang", tu.source_lang.as_str()));
            writer.write_event(Event::Start(tuv_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            
            writer.write_event(Event::Start(BytesStart::new("seg")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::Text(BytesText::new(&tu.source)))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::End(BytesEnd::new("seg")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            
            writer.write_event(Event::End(BytesEnd::new("tuv")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // Target TUV
            let mut tuv_start = BytesStart::new("tuv");
            tuv_start.push_attribute(("xml:lang", tu.target_lang.as_str()));
            writer.write_event(Event::Start(tuv_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            
            writer.write_event(Event::Start(BytesStart::new("seg")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::Text(BytesText::new(&tu.target)))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::End(BytesEnd::new("seg")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            
            writer.write_event(Event::End(BytesEnd::new("tuv")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            writer.write_event(Event::End(BytesEnd::new("tu")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
        }

        // Close elements
        writer.write_event(Event::End(BytesEnd::new("body")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;
        writer.write_event(Event::End(BytesEnd::new("tmx")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        Ok(())
    }
}

/// Base language of a BCP-47 tag, lowercased ("en-US" -> "en")
fn base_lang(tag: &str) -> String {
    tag.split('-').next().unwrap_or(tag).to_lowercase()
}

/// Temporary TU for parsing
struct TempTu {
    segments: std::collections::HashMap<String, String>,
    creation_date: Option<String>,
    created_by: Option<String>,
    change_date: Option<String>,
    properties: std::collections::HashMap<String, String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const TMX_SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<tmx version="1.4">
  <header creationtool="Test" srclang="en" adminlang="en"/>
  <body>
    <tu>
      <tuv xml:lang="en"><seg>Hello</seg></tuv>
      <tuv xml:lang="ja"><seg>こんにちは</seg></tuv>
    </tu>
  </body>
</tmx>"#;

    #[test]
    fn test_parse_tmx() {
        let parser = TmxParser::new();
        let result = parser.parse_bytes(TMX_SAMPLE.as_bytes()).unwrap();
        
        assert_eq!(result.units.len(), 1);
        assert_eq!(result.units[0].source, "Hello");
        assert_eq!(result.units[0].target, "こんにちは");
    }
}
