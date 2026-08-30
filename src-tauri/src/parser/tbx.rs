//! TBX (TermBase eXchange) parser

use std::path::Path;

use quick_xml::events::Event;
use quick_xml::reader::Reader;

use super::{ParsedTermEntry, ParsedTermbase, ParserError, ParserResult, TermbaseParser};

/// TBX parser (basic support)
pub struct TbxParser;

impl Default for TbxParser {
    fn default() -> Self {
        Self::new()
    }
}

impl TbxParser {
    pub fn new() -> Self {
        Self
    }
}

impl TermbaseParser for TbxParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedTermbase> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedTermbase> {
        let content = String::from_utf8_lossy(data);
        let mut reader = Reader::from_str(&content);
        reader.config_mut().trim_text(false);

        let mut entries = Vec::new();
        let mut source_lang = None;
        let mut target_lang = None;
        
        let mut buf = Vec::new();
        let mut current_entry: Option<TempEntry> = None;
        let mut current_lang: Option<String> = None;
        let mut in_term = false;
        let mut in_definition = false;
        let mut current_text = String::new();

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    match e.name().as_ref() {
                        b"termEntry" | b"conceptEntry" => {
                            current_entry = Some(TempEntry::default());
                        }
                        b"langSet" | b"langSec" => {
                            for attr in e.attributes().flatten() {
                                if attr.key.as_ref() == b"xml:lang" || attr.key.local_name().as_ref() == b"lang" {
                                    current_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                }
                            }
                        }
                        b"term" => {
                            in_term = true;
                            current_text.clear();
                        }
                        b"definition" | b"descrip" => {
                            // Check if this is a definition
                            let mut is_def = e.name().as_ref() == b"definition";
                            for attr in e.attributes().flatten() {
                                if attr.key.as_ref() == b"type" && attr.value.as_ref() == b"definition" {
                                    is_def = true;
                                }
                            }
                            if is_def {
                                in_definition = true;
                                current_text.clear();
                            }
                        }
                        _ => {}
                    }
                }
                Ok(Event::End(ref e)) => {
                    match e.name().as_ref() {
                        b"termEntry" | b"conceptEntry" => {
                            if let Some(entry) = current_entry.take() {
                                // Convert to ParsedTermEntry
                                if let (Some(_src_term), Some(_src_lang_str)) = (&entry.terms.iter().find(|(_, l)| source_lang.as_ref().map(|s| s == l).unwrap_or(true)), &entry.terms.first().map(|(_, l)| l)) {
                                    if source_lang.is_none() && entry.terms.len() >= 2 {
                                        source_lang = Some(entry.terms[0].1.clone());
                                        target_lang = Some(entry.terms[1].1.clone());
                                    }
                                }
                                
                                if entry.terms.len() >= 2 {
                                    entries.push(ParsedTermEntry {
                                        source_term: entry.terms[0].0.clone(),
                                        target_term: entry.terms[1].0.clone(),
                                        pos: None,
                                        definition: entry.definition,
                                        subject: None,
                                        notes: None,
                                    });
                                }
                            }
                        }
                        b"langSet" | b"langSec" => {
                            current_lang = None;
                        }
                        b"term" => {
                            if let (Some(ref mut entry), Some(ref lang)) = (&mut current_entry, &current_lang) {
                                entry.terms.push((current_text.clone(), lang.clone()));
                            }
                            in_term = false;
                        }
                        b"definition" | b"descrip" => {
                            if in_definition {
                                if let Some(ref mut entry) = current_entry {
                                    entry.definition = Some(current_text.clone());
                                }
                            }
                            in_definition = false;
                        }
                        _ => {}
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if in_term || in_definition {
                        current_text.push_str(&e.unescape().unwrap_or_default());
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(ParserError::Xml(format!("XML error: {:?}", e))),
                _ => {}
            }
            buf.clear();
        }

        Ok(ParsedTermbase {
            entries,
            source_lang,
            target_lang,
        })
    }

    fn write_file(&self, _path: &Path, _tb: &ParsedTermbase) -> ParserResult<()> {
        // TBX writing is complex, not implemented yet
        Err(ParserError::Unsupported("TBX writing not yet implemented".to_string()))
    }
}

#[derive(Default)]
struct TempEntry {
    terms: Vec<(String, String)>, // (term, lang)
    definition: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const TBX_SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<tbx type="TBX-Basic">
  <body>
    <termEntry>
      <langSet xml:lang="en">
        <tig><term>computer</term></tig>
      </langSet>
      <langSet xml:lang="ja">
        <tig><term>コンピュータ</term></tig>
      </langSet>
    </termEntry>
  </body>
</tbx>"#;

    #[test]
    fn test_parse_tbx() {
        let parser = TbxParser::new();
        let result = parser.parse_bytes(TBX_SAMPLE.as_bytes()).unwrap();
        
        assert_eq!(result.entries.len(), 1);
        assert_eq!(result.entries[0].source_term, "computer");
        assert_eq!(result.entries[0].target_term, "コンピュータ");
    }
}
