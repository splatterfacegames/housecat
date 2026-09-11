//! TBX (TermBase eXchange) parser
//!
//! Reads and writes the TBX-Basic-shaped dialect this crate has always
//! consumed: `termEntry` elements holding one `langSet` per language with
//! `tig`/`term` children. Descriptive fields the writer emits — definitions,
//! subject field, part of speech and notes — are read back so a file written
//! by [`TbxParser::write_to`] re-parses into the same entries.

use std::path::Path;

use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;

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

    /// Serialize a termbase as TBX to an already-open writer.
    ///
    /// Keeping serialization separate from file creation lets callers choose
    /// their own atomic file replacement strategy while retaining the exact
    /// TBX representation used by [`TermbaseParser::write_file`].
    ///
    /// The pair-shaped [`ParsedTermEntry`] carries no per-term language, so
    /// `tb.source_lang` and `tb.target_lang` are required — a `langSet`
    /// without `xml:lang` is meaningless. The parser never guesses languages;
    /// the writer refuses to invent them.
    pub fn write_to<W: std::io::Write>(&self, output: W, tb: &ParsedTermbase) -> ParserResult<()> {
        let source_lang = tb.source_lang.as_deref().ok_or_else(|| {
            ParserError::InvalidFormat("TBX export requires a source language".to_string())
        })?;
        let target_lang = tb.target_lang.as_deref().ok_or_else(|| {
            ParserError::InvalidFormat("TBX export requires a target language".to_string())
        })?;

        let mut writer = Writer::new_with_indent(output, b' ', 2);
        writer
            .write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))
            .map_err(xml_error)?;

        let mut tbx_start = BytesStart::new("tbx");
        tbx_start.push_attribute(("type", "TBX-Basic"));
        tbx_start.push_attribute(("xml:lang", "en"));
        writer
            .write_event(Event::Start(tbx_start))
            .map_err(xml_error)?;
        writer
            .write_event(Event::Start(BytesStart::new("body")))
            .map_err(xml_error)?;

        for entry in &tb.entries {
            writer
                .write_event(Event::Start(BytesStart::new("termEntry")))
                .map_err(xml_error)?;

            if let Some(ref subject) = entry.subject {
                write_descrip(&mut writer, "subjectField", subject)?;
            }

            write_lang_set(
                &mut writer,
                source_lang,
                &entry.source_term,
                entry.pos.as_deref(),
                entry.notes.as_deref(),
                entry.definition.as_deref(),
            )?;
            write_lang_set(
                &mut writer,
                target_lang,
                &entry.target_term,
                None,
                None,
                entry.target_definition.as_deref(),
            )?;

            writer
                .write_event(Event::End(BytesEnd::new("termEntry")))
                .map_err(xml_error)?;
        }

        writer
            .write_event(Event::End(BytesEnd::new("body")))
            .map_err(xml_error)?;
        writer
            .write_event(Event::End(BytesEnd::new("tbx")))
            .map_err(xml_error)?;
        Ok(())
    }
}

fn xml_error(error: quick_xml::Error) -> ParserError {
    ParserError::Xml(format!("XML write error: {error}"))
}

fn write_descrip<W: std::io::Write>(
    writer: &mut Writer<W>,
    descrip_type: &str,
    text: &str,
) -> ParserResult<()> {
    let mut start = BytesStart::new("descrip");
    start.push_attribute(("type", descrip_type));
    writer.write_event(Event::Start(start)).map_err(xml_error)?;
    writer
        .write_event(Event::Text(BytesText::new(text)))
        .map_err(xml_error)?;
    writer
        .write_event(Event::End(BytesEnd::new("descrip")))
        .map_err(xml_error)
}

fn write_lang_set<W: std::io::Write>(
    writer: &mut Writer<W>,
    lang: &str,
    term: &str,
    pos: Option<&str>,
    note: Option<&str>,
    definition: Option<&str>,
) -> ParserResult<()> {
    let mut lang_set = BytesStart::new("langSet");
    lang_set.push_attribute(("xml:lang", lang));
    writer
        .write_event(Event::Start(lang_set))
        .map_err(xml_error)?;

    writer
        .write_event(Event::Start(BytesStart::new("tig")))
        .map_err(xml_error)?;
    writer
        .write_event(Event::Start(BytesStart::new("term")))
        .map_err(xml_error)?;
    writer
        .write_event(Event::Text(BytesText::new(term)))
        .map_err(xml_error)?;
    writer
        .write_event(Event::End(BytesEnd::new("term")))
        .map_err(xml_error)?;

    if let Some(pos) = pos {
        let mut term_note = BytesStart::new("termNote");
        term_note.push_attribute(("type", "partOfSpeech"));
        writer
            .write_event(Event::Start(term_note))
            .map_err(xml_error)?;
        writer
            .write_event(Event::Text(BytesText::new(pos)))
            .map_err(xml_error)?;
        writer
            .write_event(Event::End(BytesEnd::new("termNote")))
            .map_err(xml_error)?;
    }
    if let Some(note) = note {
        writer
            .write_event(Event::Start(BytesStart::new("note")))
            .map_err(xml_error)?;
        writer
            .write_event(Event::Text(BytesText::new(note)))
            .map_err(xml_error)?;
        writer
            .write_event(Event::End(BytesEnd::new("note")))
            .map_err(xml_error)?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("tig")))
        .map_err(xml_error)?;

    if let Some(definition) = definition {
        write_descrip(writer, "definition", definition)?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("langSet")))
        .map_err(xml_error)
}

/// Which text node the reader is currently accumulating.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Capture {
    Term,
    Definition,
    Note,
    Pos,
    Subject,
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
        let mut capture: Option<Capture> = None;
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
                            capture = Some(Capture::Term);
                            current_text.clear();
                        }
                        b"termNote" => {
                            let is_pos = e.attributes().flatten().any(|attr| {
                                attr.key.as_ref() == b"type"
                                    && attr.value.as_ref() == b"partOfSpeech"
                            });
                            if is_pos {
                                capture = Some(Capture::Pos);
                                current_text.clear();
                            }
                        }
                        b"note" => {
                            capture = Some(Capture::Note);
                            current_text.clear();
                        }
                        b"definition" | b"descrip" => {
                            let mut is_def = e.name().as_ref() == b"definition";
                            let mut is_subject = false;
                            for attr in e.attributes().flatten() {
                                if attr.key.as_ref() == b"type" {
                                    match attr.value.as_ref() {
                                        b"definition" => is_def = true,
                                        b"subjectField" => is_subject = true,
                                        _ => {}
                                    }
                                }
                            }
                            if is_def {
                                capture = Some(Capture::Definition);
                                current_text.clear();
                            } else if is_subject {
                                capture = Some(Capture::Subject);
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
                                    let source = &entry.terms[0];
                                    let target = &entry.terms[1];
                                    let definition = entry.definition_for(&source.1);
                                    let target_definition = entry.definition_for(&target.1);
                                    entries.push(ParsedTermEntry {
                                        source_term: source.0.clone(),
                                        target_term: target.0.clone(),
                                        pos: entry.pos,
                                        definition,
                                        target_definition,
                                        subject: entry.subject,
                                        notes: entry.notes,
                                    });
                                }
                            }
                        }
                        b"langSet" | b"langSec" => {
                            current_lang = None;
                        }
                        b"term" => {
                            if capture == Some(Capture::Term) {
                                if let (Some(ref mut entry), Some(ref lang)) = (&mut current_entry, &current_lang) {
                                    entry.terms.push((current_text.clone(), lang.clone()));
                                }
                            }
                            capture = None;
                        }
                        b"termNote" => {
                            if capture == Some(Capture::Pos) {
                                if let Some(ref mut entry) = current_entry {
                                    entry.pos = Some(current_text.clone());
                                }
                            }
                            capture = None;
                        }
                        b"note" => {
                            if capture == Some(Capture::Note) {
                                if let Some(ref mut entry) = current_entry {
                                    entry.notes = Some(current_text.clone());
                                }
                            }
                            capture = None;
                        }
                        b"definition" | b"descrip" => {
                            match capture {
                                Some(Capture::Definition) => {
                                    if let Some(ref mut entry) = current_entry {
                                        entry.definitions.push((
                                            current_text.clone(),
                                            current_lang.clone(),
                                        ));
                                    }
                                }
                                Some(Capture::Subject) => {
                                    if let Some(ref mut entry) = current_entry {
                                        entry.subject = Some(current_text.clone());
                                    }
                                }
                                _ => {}
                            }
                            capture = None;
                        }
                        _ => {}
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if capture.is_some() {
                        current_text.push_str(&e.unescape().unwrap_or_default());
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(ParserError::Xml(format!("XML error: {e:?}"))),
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

    fn write_file(&self, path: &Path, tb: &ParsedTermbase) -> ParserResult<()> {
        self.write_to(std::fs::File::create(path)?, tb)
    }
}

#[derive(Default)]
struct TempEntry {
    terms: Vec<(String, String)>, // (term, lang)
    definitions: Vec<(String, Option<String>)>, // (text, lang the descrip sat under)
    pos: Option<String>,
    subject: Option<String>,
    notes: Option<String>,
}

impl TempEntry {
    /// The definition recorded under `lang`, or a language-less definition
    /// (one written at `termEntry` level) when no language-scoped one exists.
    fn definition_for(&self, lang: &str) -> Option<String> {
        self.definitions
            .iter()
            .find(|(_, l)| l.as_deref() == Some(lang))
            .or_else(|| self.definitions.iter().find(|(_, l)| l.is_none()))
            .map(|(text, _)| text.clone())
    }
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
        assert_eq!(result.source_lang.as_deref(), Some("en"));
        assert_eq!(result.target_lang.as_deref(), Some("ja"));
    }

    #[test]
    fn written_tbx_reparses_into_the_same_entries() {
        let termbase = ParsedTermbase {
            source_lang: Some("en".to_string()),
            target_lang: Some("ja".to_string()),
            entries: vec![
                ParsedTermEntry {
                    source_term: "sword & shield <fire>".to_string(),
                    target_term: "剣と盾".to_string(),
                    pos: Some("noun".to_string()),
                    definition: Some("A weapon \"pair\"".to_string()),
                    target_definition: Some("武器のペア".to_string()),
                    subject: Some("items".to_string()),
                    notes: Some("use the long form".to_string()),
                },
                ParsedTermEntry {
                    source_term: "potion".to_string(),
                    target_term: "ポーション".to_string(),
                    pos: None,
                    definition: None,
                    target_definition: None,
                    subject: None,
                    notes: None,
                },
            ],
        };

        let mut output = Vec::new();
        TbxParser::new().write_to(&mut output, &termbase).unwrap();
        let reparsed = TbxParser::new().parse_bytes(&output).unwrap();

        assert_eq!(reparsed.source_lang.as_deref(), Some("en"));
        assert_eq!(reparsed.target_lang.as_deref(), Some("ja"));
        assert_eq!(reparsed.entries.len(), 2);
        let first = &reparsed.entries[0];
        assert_eq!(first.source_term, "sword & shield <fire>");
        assert_eq!(first.target_term, "剣と盾");
        assert_eq!(first.pos.as_deref(), Some("noun"));
        assert_eq!(first.definition.as_deref(), Some("A weapon \"pair\""));
        assert_eq!(first.target_definition.as_deref(), Some("武器のペア"));
        assert_eq!(first.subject.as_deref(), Some("items"));
        assert_eq!(first.notes.as_deref(), Some("use the long form"));
        let second = &reparsed.entries[1];
        assert_eq!(second.source_term, "potion");
        assert_eq!(second.target_term, "ポーション");
        assert_eq!(second.pos, None);
        assert_eq!(second.definition, None);
        assert_eq!(second.subject, None);
        assert_eq!(second.notes, None);
    }

    #[test]
    fn write_to_propagates_writer_error() {
        struct FailingWriter;
        impl std::io::Write for FailingWriter {
            fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("disk full"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        let termbase = ParsedTermbase {
            source_lang: Some("en".to_string()),
            target_lang: Some("ja".to_string()),
            entries: vec![],
        };
        assert!(TbxParser::new().write_to(FailingWriter, &termbase).is_err());
    }

    #[test]
    fn write_to_requires_languages() {
        let termbase = ParsedTermbase {
            source_lang: None,
            target_lang: Some("ja".to_string()),
            entries: vec![],
        };
        let mut output = Vec::new();
        assert!(TbxParser::new().write_to(&mut output, &termbase).is_err());
    }
}
