//! TBX (TermBase eXchange) parser
//!
//! Reads and writes the TBX-Basic-shaped dialect this crate has always
//! consumed: `termEntry` elements holding one `langSet` per language with
//! `tig`/`term` children. Descriptive fields the writer emits — definitions,
//! subject field, part of speech and notes — are read back so a file written
//! by [`TbxParser::write_to`] re-parses into the same entries.
//!
//! A `langSet` may carry several `tig`/`ntig` term forms. Each tig's
//! `termNote type="administrativeStatus"` decides where the form lands:
//! `preferredTerm`/`admittedTerm` forms on the target side become admitted
//! synonyms, while `forbiddenTerm`, `deprecatedTerm`, `supersededTerm` and
//! `obsoleteTerm` become forbidden terms that QA must flag rather than
//! suggest. Source-side secondary forms are all admitted source synonyms —
//! a deprecated source form still has to trigger the entry so the preferred
//! target can be enforced.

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

            let source_terms = std::iter::once((&entry.source_term, "preferredTerm-admn-sts"))
                .chain(
                    entry
                        .source_synonyms
                        .iter()
                        .map(|term| (term, "admittedTerm-admn-sts")),
                )
                .collect::<Vec<_>>();
            write_lang_set(
                &mut writer,
                source_lang,
                &source_terms,
                entry.pos.as_deref(),
                entry.notes.as_deref(),
                entry.definition.as_deref(),
            )?;

            let target_terms = std::iter::once((&entry.target_term, "preferredTerm-admn-sts"))
                .chain(
                    entry
                        .target_synonyms
                        .iter()
                        .map(|term| (term, "admittedTerm-admn-sts")),
                )
                .chain(
                    entry
                        .forbidden_terms
                        .iter()
                        .map(|term| (term, "forbiddenTerm-admn-sts")),
                )
                .collect::<Vec<_>>();
            write_lang_set(
                &mut writer,
                target_lang,
                &target_terms,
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

fn write_term_note<W: std::io::Write>(
    writer: &mut Writer<W>,
    note_type: &str,
    text: &str,
) -> ParserResult<()> {
    let mut term_note = BytesStart::new("termNote");
    term_note.push_attribute(("type", note_type));
    writer
        .write_event(Event::Start(term_note))
        .map_err(xml_error)?;
    writer
        .write_event(Event::Text(BytesText::new(text)))
        .map_err(xml_error)?;
    writer
        .write_event(Event::End(BytesEnd::new("termNote")))
        .map_err(xml_error)
}

fn write_tig<W: std::io::Write>(
    writer: &mut Writer<W>,
    term: &str,
    admin_status: &str,
    pos: Option<&str>,
    note: Option<&str>,
) -> ParserResult<()> {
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

    write_term_note(writer, "administrativeStatus", admin_status)?;

    if let Some(pos) = pos {
        write_term_note(writer, "partOfSpeech", pos)?;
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
        .map_err(xml_error)
}

fn write_lang_set<W: std::io::Write>(
    writer: &mut Writer<W>,
    lang: &str,
    terms: &[(&String, &str)],
    pos: Option<&str>,
    note: Option<&str>,
    definition: Option<&str>,
) -> ParserResult<()> {
    let mut lang_set = BytesStart::new("langSet");
    lang_set.push_attribute(("xml:lang", lang));
    writer
        .write_event(Event::Start(lang_set))
        .map_err(xml_error)?;

    for (index, (term, status)) in terms.iter().enumerate() {
        // partOfSpeech and the free-form note describe the entry's primary
        // form; repeating them on every tig would read as per-term metadata.
        write_tig(
            writer,
            term,
            status,
            pos.filter(|_| index == 0),
            note.filter(|_| index == 0),
        )?;
    }

    if let Some(definition) = definition {
        write_descrip(writer, "definition", definition)?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("langSet")))
        .map_err(xml_error)
}

/// Normalize a TBX `administrativeStatus` value to a comparable form.
/// Accepts both the ISO 30042 `…-admn-sts` spellings and the bare term names
/// producers like MultiTerm also emit.
fn normalize_admin_status(value: &str) -> String {
    let lowered = value.trim().to_lowercase();
    lowered
        .strip_suffix("-admn-sts")
        .unwrap_or(&lowered)
        .to_string()
}

/// Target-side forms that must be flagged rather than suggested.
fn is_disallowed_target_status(status: &str) -> bool {
    matches!(
        normalize_admin_status(status).as_str(),
        "forbiddenterm" | "deprecatedterm" | "supersededterm" | "obsoleteterm" | "forbidden"
            | "deprecated" | "obsolete" | "superseded"
    )
}

/// Which text node the reader is currently accumulating.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Capture {
    Term,
    Definition,
    Note,
    Pos,
    AdminStatus,
    Subject,
}

#[derive(Default)]
struct TempTig {
    term: String,
    admin_status: Option<String>,
}

#[derive(Default)]
struct TempLangSet {
    lang: String,
    tigs: Vec<TempTig>,
}

impl TempLangSet {
    /// The tig currently accumulating term text or term notes.
    fn current_tig(&mut self) -> &mut TempTig {
        if self.tigs.is_empty() {
            // Tolerate TBX-v1-style `<term>` directly under a langSet.
            self.tigs.push(TempTig::default());
        }
        self.tigs.last_mut().expect("tig just ensured")
    }

    fn terms(&self) -> impl Iterator<Item = &TempTig> {
        self.tigs.iter().filter(|tig| !tig.term.trim().is_empty())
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
                            let mut lang = String::new();
                            for attr in e.attributes().flatten() {
                                if attr.key.as_ref() == b"xml:lang" || attr.key.local_name().as_ref() == b"lang" {
                                    lang = String::from_utf8_lossy(&attr.value).to_string();
                                }
                            }
                            current_lang = Some(lang.clone());
                            if let Some(ref mut entry) = current_entry {
                                entry.lang_sets.push(TempLangSet {
                                    lang,
                                    tigs: Vec::new(),
                                });
                            }
                        }
                        b"tig" | b"ntig" => {
                            if let Some(ref mut entry) = current_entry {
                                if let Some(lang_set) = entry.lang_sets.last_mut() {
                                    lang_set.tigs.push(TempTig::default());
                                }
                            }
                        }
                        b"term" => {
                            capture = Some(Capture::Term);
                            current_text.clear();
                        }
                        b"termNote" => {
                            let note_type = e.attributes().flatten().find_map(|attr| {
                                (attr.key.as_ref() == b"type")
                                    .then(|| String::from_utf8_lossy(&attr.value).to_string())
                            });
                            match note_type.as_deref() {
                                Some("partOfSpeech") => {
                                    capture = Some(Capture::Pos);
                                    current_text.clear();
                                }
                                Some("administrativeStatus") => {
                                    capture = Some(Capture::AdminStatus);
                                    current_text.clear();
                                }
                                _ => {}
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
                            if let Some(mut entry) = current_entry.take() {
                                // A termEntry with one langSet is a
                                // monolingual termbase row (a source-language
                                // glossary with nothing translated yet, which
                                // is what a Byron kit delivers). It is pending
                                // work, not absent data: keep it with an empty
                                // target instead of dropping it.
                                let monolingual = entry.lang_sets.len() == 1;
                                if monolingual {
                                    entry.lang_sets.push(TempLangSet::default());
                                }
                                if entry.lang_sets.len() >= 2
                                    && entry.lang_sets[0].terms().next().is_some()
                                {
                                    let src = entry.lang_sets[0].lang.clone();
                                    let tgt = entry.lang_sets[1].lang.clone();
                                    if source_lang.is_none() {
                                        source_lang = Some(src.clone());
                                    }
                                    if target_lang.is_none() && !monolingual {
                                        target_lang = Some(tgt.clone());
                                    }
                                    let mut parsed = entry.into_parsed(&src, &tgt);
                                    if monolingual {
                                        // There is no target language for an
                                        // entry-level definition to describe.
                                        parsed.target_definition = None;
                                    }
                                    entries.push(parsed);
                                }
                            }
                        }
                        b"langSet" | b"langSec" => {
                            current_lang = None;
                        }
                        b"term" => {
                            if capture == Some(Capture::Term) {
                                if let Some(ref mut entry) = current_entry {
                                    if let Some(lang_set) = entry.lang_sets.last_mut() {
                                        lang_set.current_tig().term = current_text.clone();
                                    }
                                }
                            }
                            capture = None;
                        }
                        b"termNote" => {
                            match capture {
                                Some(Capture::Pos) => {
                                    if let Some(ref mut entry) = current_entry {
                                        entry.pos = Some(current_text.clone());
                                    }
                                }
                                Some(Capture::AdminStatus) => {
                                    if let Some(ref mut entry) = current_entry {
                                        if let Some(lang_set) = entry.lang_sets.last_mut() {
                                            if let Some(tig) = lang_set.tigs.last_mut() {
                                                tig.admin_status = Some(current_text.clone());
                                            }
                                        }
                                    }
                                }
                                _ => {}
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
    lang_sets: Vec<TempLangSet>,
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

    /// Fold the captured langSets into the pair-shaped parsed entry.
    ///
    /// `source_lang`/`target_lang` are the langSet languages of this entry —
    /// the caller only invokes this for entries with at least two langSets
    /// where the source holds a non-empty term. A target langSet with no
    /// usable term still folds — the entry is untranslated, not absent.
    fn into_parsed(self, source_lang: &str, target_lang: &str) -> ParsedTermEntry {
        let source_set = &self.lang_sets[0];
        let target_set = &self.lang_sets[1];

        let source_terms: Vec<&TempTig> = source_set.terms().collect();
        let target_terms: Vec<&TempTig> = target_set.terms().collect();

        let source_term = source_terms[0].term.clone();
        let source_synonyms = source_terms[1..]
            .iter()
            .map(|tig| tig.term.clone())
            .collect();

        // The preferred target is the first admitted form; when every target
        // tig is disallowed the first still fills the slot so the entry keeps
        // a displayable target, and it stays listed as forbidden.
        let mut target_term = None;
        let mut target_synonyms = Vec::new();
        let mut forbidden_terms = Vec::new();
        for tig in &target_terms {
            let disallowed = tig
                .admin_status
                .as_deref()
                .map(is_disallowed_target_status)
                .unwrap_or(false);
            if disallowed {
                forbidden_terms.push(tig.term.clone());
            } else if target_term.is_none() {
                target_term = Some(tig.term.clone());
            } else {
                target_synonyms.push(tig.term.clone());
            }
        }
        // Every target tig disallowed keeps the first in the slot so the
        // entry keeps a displayable target; no usable tig at all leaves the
        // entry pending a translation rather than dropping it.
        let target_term = target_term
            .or_else(|| target_terms.first().map(|tig| tig.term.clone()))
            .unwrap_or_default();

        let definition = self.definition_for(source_lang);
        let target_definition = self.definition_for(target_lang);

        ParsedTermEntry {
            source_term,
            source_synonyms,
            target_term,
            target_synonyms,
            forbidden_terms,
            pos: self.pos,
            definition,
            target_definition,
            subject: self.subject,
            notes: self.notes,
        }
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
        assert!(result.entries[0].source_synonyms.is_empty());
        assert!(result.entries[0].target_synonyms.is_empty());
        assert!(result.entries[0].forbidden_terms.is_empty());
        assert_eq!(result.source_lang.as_deref(), Some("en"));
        assert_eq!(result.target_lang.as_deref(), Some("ja"));
    }

    #[test]
    fn parses_multi_tig_synonyms_and_forbidden_status() {
        let tbx = r#"<?xml version="1.0" encoding="UTF-8"?>
<tbx type="TBX-Basic">
  <body>
    <termEntry>
      <langSet xml:lang="en">
        <tig>
          <term>server</term>
          <termNote type="administrativeStatus">preferredTerm-admn-sts</termNote>
        </tig>
        <tig>
          <term>host</term>
          <termNote type="administrativeStatus">admittedTerm-admn-sts</termNote>
        </tig>
      </langSet>
      <langSet xml:lang="ja">
        <tig>
          <term>サーバー</term>
          <termNote type="administrativeStatus">preferredTerm-admn-sts</termNote>
        </tig>
        <tig>
          <term>ホスト</term>
          <termNote type="administrativeStatus">admittedTerm-admn-sts</termNote>
        </tig>
        <tig>
          <term>サーバ</term>
          <termNote type="administrativeStatus">forbiddenTerm-admn-sts</termNote>
        </tig>
        <tig>
          <term>役サーバ</term>
          <termNote type="administrativeStatus">deprecatedTerm</termNote>
        </tig>
      </langSet>
    </termEntry>
  </body>
</tbx>"#;

        let result = TbxParser::new().parse_bytes(tbx.as_bytes()).unwrap();
        assert_eq!(result.entries.len(), 1);
        let entry = &result.entries[0];
        assert_eq!(entry.source_term, "server");
        assert_eq!(entry.source_synonyms, ["host"]);
        assert_eq!(entry.target_term, "サーバー");
        assert_eq!(entry.target_synonyms, ["ホスト"]);
        assert_eq!(entry.forbidden_terms, ["サーバ", "役サーバ"]);
    }

    #[test]
    fn first_disallowed_target_tig_stays_forbidden_and_displayable() {
        let tbx = r#"<?xml version="1.0" encoding="UTF-8"?>
<tbx type="TBX-Basic">
  <body>
    <termEntry>
      <langSet xml:lang="en"><tig><term>root</term></tig></langSet>
      <langSet xml:lang="ja">
        <tig>
          <term>ルート権限</term>
          <termNote type="administrativeStatus">supersededTerm-admn-sts</termNote>
        </tig>
        <tig>
          <term>root権限</term>
          <termNote type="administrativeStatus">preferredTerm-admn-sts</termNote>
        </tig>
      </langSet>
    </termEntry>
  </body>
</tbx>"#;

        let entry = &TbxParser::new()
            .parse_bytes(tbx.as_bytes())
            .unwrap()
            .entries[0];
        assert_eq!(entry.target_term, "root権限");
        assert!(entry.target_synonyms.is_empty());
        assert_eq!(entry.forbidden_terms, ["ルート権限"]);
    }

    #[test]
    fn written_tbx_reparses_into_the_same_entries() {
        let termbase = ParsedTermbase {
            source_lang: Some("en".to_string()),
            target_lang: Some("ja".to_string()),
            entries: vec![
                ParsedTermEntry {
                    source_term: "sword & shield <fire>".to_string(),
                    source_synonyms: vec!["blade & board".to_string()],
                    target_term: "剣と盾".to_string(),
                    target_synonyms: vec!["剣と盾セット".to_string()],
                    forbidden_terms: vec!["ソード".to_string()],
                    pos: Some("noun".to_string()),
                    definition: Some("A weapon \"pair\"".to_string()),
                    target_definition: Some("武器のペア".to_string()),
                    subject: Some("items".to_string()),
                    notes: Some("use the long form".to_string()),
                },
                ParsedTermEntry {
                    source_term: "potion".to_string(),
                    target_term: "ポーション".to_string(),
                    ..Default::default()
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
        assert_eq!(first.source_synonyms, ["blade & board"]);
        assert_eq!(first.target_term, "剣と盾");
        assert_eq!(first.target_synonyms, ["剣と盾セット"]);
        assert_eq!(first.forbidden_terms, ["ソード"]);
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

    #[test]
    fn a_monolingual_entry_is_kept_as_untranslated() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<martif type="TBX" xml:lang="en">
<text><body>
    <termEntry id="ent_mira">
      <descrip type="definition">character</descrip>
      <langSet xml:lang="en">
        <tig><term>Mira</term></tig>
        <tig><term>ミラ</term></tig>
      </langSet>
    </termEntry>
    <termEntry id="pair">
      <langSet xml:lang="en"><tig><term>ship</term></tig></langSet>
      <langSet xml:lang="ja"><tig><term>船</term></tig></langSet>
    </termEntry>
</body></text>
</martif>"#;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mono.tbx");
        std::fs::write(&path, xml).unwrap();
        let result = TbxParser::new().parse_file(&path).unwrap();
        assert_eq!(result.entries.len(), 2);
        let mono = &result.entries[0];
        assert_eq!(mono.source_term, "Mira");
        assert_eq!(mono.source_synonyms, vec!["ミラ".to_string()]);
        assert_eq!(mono.target_term, "");
        assert!(mono.target_synonyms.is_empty());
        assert_eq!(mono.definition.as_deref(), Some("character"));
        assert_eq!(mono.target_definition, None);
        // The file's languages come from the entries that have them.
        assert_eq!(result.source_lang.as_deref(), Some("en"));
        assert_eq!(result.target_lang.as_deref(), Some("ja"));
        assert_eq!(result.entries[1].target_term, "船");
    }
}
