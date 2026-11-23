//! XLIFF 1.2 and 2.0 parser

use std::path::Path;
use std::fs::File;

use quick_xml::events::{Event, BytesStart, BytesEnd, BytesText};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;

use crate::models::FileFormat;
use super::{
    source_metadata, BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError,
    ParserResult, SOURCE_LANGUAGE_KEY, TARGET_LANGUAGE_KEY,
};

#[path = "xliff_preserved.rs"]
mod preserved;

/// The XLIFF 1.2 inline elements the reader reconstructs into segment text
/// and the writer must therefore emit back as markup rather than as escaped
/// text. Any other `<` in a segment is content and is escaped.
const INLINE_ELEMENTS: [&str; 9] = ["g", "x", "bx", "ex", "bpt", "ept", "ph", "it", "mrk"];

fn is_inline_element(name: &str) -> bool {
    INLINE_ELEMENTS.contains(&name)
}

/// Append a start/empty/end tag for an inline element, with **escaped**
/// attribute values.
///
/// The reader used to re-emit attribute values exactly as it decoded them, so
/// a value containing `"` or `&` produced a segment string that is not
/// well-formed XML — and the writer then either escaped the whole tag into
/// visible text or emitted the malformed attribute.
fn push_inline_tag(out: &mut String, element: &BytesStart, self_closing: bool) {
    out.push('<');
    out.push_str(&String::from_utf8_lossy(element.name().as_ref()));
    for attr in element.attributes().flatten() {
        let value = attr
            .unescape_value()
            .map(|value| value.into_owned())
            .unwrap_or_else(|_| String::from_utf8_lossy(&attr.value).to_string());
        out.push(' ');
        out.push_str(&String::from_utf8_lossy(attr.key.as_ref()));
        out.push_str("=\"");
        out.push_str(&quick_xml::escape::escape(&value));
        out.push('"');
    }
    if self_closing {
        out.push_str("/>");
    } else {
        out.push('>');
    }
}

/// Length of the inline tag starting at `text[0] == '<'`, or `None` if what
/// starts there is not one of [`INLINE_ELEMENTS`].
fn inline_tag_len(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut index = 1;
    if bytes.get(index) == Some(&b'/') {
        index += 1;
    }
    let name_start = index;
    while bytes
        .get(index)
        .is_some_and(|byte| byte.is_ascii_alphanumeric())
    {
        index += 1;
    }
    if !is_inline_element(&text[name_start..index]) {
        return None;
    }
    // The name must end the tag or be followed by a separator, so `<gone>` is
    // not mistaken for a `<g>`.
    match bytes.get(index) {
        Some(b'>') | Some(b'/') => {}
        Some(byte) if byte.is_ascii_whitespace() => {}
        _ => return None,
    }
    let mut quote: Option<u8> = None;
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Some(index + 1),
            None => {}
        }
        index += 1;
    }
    None
}

/// Serialize a segment string for writing: inline markup stays markup,
/// everything else is escaped content.
///
/// The writer previously handed the whole string to `BytesText::new`, which
/// escapes it, so a reconstructed `<g id="1">` came back out of a round trip
/// as the visible text `&lt;g id="1"&gt;` — markup turned into words in the
/// client's deliverable. Escaping only the content keeps `parse → write →
/// parse` stable in both directions.
pub(crate) fn serialize_inline_fragment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(offset) = rest.find('<') {
        out.push_str(&quick_xml::escape::escape(&rest[..offset]));
        let tail = &rest[offset..];
        match inline_tag_len(tail) {
            Some(length) => {
                out.push_str(&tail[..length]);
                rest = &tail[length..];
            }
            None => {
                out.push_str("&lt;");
                rest = &tail[1..];
            }
        }
    }
    out.push_str(&quick_xml::escape::escape(rest));
    out
}

/// File-level property naming the XLIFF version a document declared.
///
/// It exists because `ProjectFile::format` cannot carry it: a 2.x document
/// named `.xlf` is detected from its extension as [`FileFormat::Xliff`], so
/// the stored format says 1.2 while the reader parsed 2.0. Without this the
/// export had no way to know it was about to downgrade a document.
pub const XLIFF_VERSION_KEY: &str = "housecat:xliff-version";

/// Record the language pair a document declared into the file-level property
/// map, so the import adapters persist it and the database projection can
/// hand it back to the writer. XLIFF 1.2 requires `source-language` on
/// `<file>`; without this the pair was read, shown to the caller and dropped.
fn persist_language_pair(
    metadata: &mut FileMetadata,
    source_lang: Option<&String>,
    target_lang: Option<&String>,
) {
    if let Some(lang) = source_lang {
        metadata.properties.insert(SOURCE_LANGUAGE_KEY.to_string(), lang.clone());
    }
    if let Some(lang) = target_lang {
        metadata.properties.insert(TARGET_LANGUAGE_KEY.to_string(), lang.clone());
    }
}

/// XLIFF parser supporting both 1.2 and 2.0
pub struct XliffParser {
    /// Preserve inline tags
    pub preserve_tags: bool,
}

impl Default for XliffParser {
    fn default() -> Self {
        Self { preserve_tags: true }
    }
}

impl XliffParser {
    pub fn new() -> Self {
        Self::default()
    }

    fn parse_xliff_1_2(&self, reader: &mut Reader<&[u8]>) -> ParserResult<ParsedFile> {
        let mut segments = Vec::new();
        let mut source_lang = None;
        let mut target_lang = None;
        let mut metadata = FileMetadata::default();
        
        let mut buf = Vec::new();
        let mut current_segment: Option<ParsedSegment> = None;
        let mut in_source = false;
        let mut in_target = false;
        let mut in_note = false;
        // <alttran> match candidates carry their own source/target text; it is
        // not the segment's content.
        let mut in_alttran = false;
        let mut current_text = String::new();

        let mut version = None;

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    match e.name().as_ref() {
                        b"xliff" => {
                            for attr in e.attributes().flatten() {
                                if attr.key.as_ref() == b"version" {
                                    version =
                                        Some(String::from_utf8_lossy(&attr.value).to_string());
                                }
                            }
                        }
                        b"file" => {
                            // Extract source-language and target-language
                            for attr in e.attributes().flatten() {
                                match attr.key.as_ref() {
                                    b"source-language" => {
                                        source_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"target-language" => {
                                        target_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"original" => {
                                        metadata.original_file = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    _ => {}
                                }
                            }
                        }
                        b"trans-unit" => {
                            let mut id = None;
                            let mut resname = None;
                            let mut max_width = None;
                            
                            for attr in e.attributes().flatten() {
                                match attr.key.as_ref() {
                                    b"id" => {
                                        id = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"resname" => {
                                        resname = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"maxwidth" => {
                                        max_width = String::from_utf8_lossy(&attr.value).parse().ok();
                                    }
                                    _ => {}
                                }
                            }
                            
                            current_segment = Some(ParsedSegment {
                                id,
                                source: String::new(),
                                target: String::new(),
                                target_present: false,
                                state: None,
                                notes: Vec::new(),
                                context: resname,
                                max_length: max_width,
                                speaker: None,
                                properties: std::collections::HashMap::new(),
                            });
                        }
                        b"alttran" => {
                            in_alttran = true;
                        }
                        b"source" if !in_alttran => {
                            in_source = true;
                            current_text.clear();
                        }
                        b"target" if !in_alttran => {
                            in_target = true;
                            current_text.clear();
                            
                            // Get state attribute
                            if let Some(ref mut seg) = current_segment {
                                for attr in e.attributes().flatten() {
                                    if attr.key.as_ref() == b"state" {
                                        seg.state = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                }
                            }
                        }
                        b"note" if !in_alttran => {
                            in_note = true;
                            current_text.clear();
                        }
                        // Handle inline tags
                        b"g" | b"x" | b"bx" | b"ex" | b"bpt" | b"ept" | b"ph" | b"it" | b"mrk"
                            if self.preserve_tags && (in_source || in_target) => {
                                push_inline_tag(&mut current_text, e, false);
                            }
                        _ => {}
                    }
                }
                Ok(Event::End(ref e)) => {
                    match e.name().as_ref() {
                        b"trans-unit" => {
                            if let Some(mut seg) = current_segment.take() {
                                if !seg.source.is_empty() {
                                    // Import lift: `<target/>`, `<target></target>`
                                    // and a missing target are all absent; the
                                    // `state` attribute stays metadata.
                                    seg.target_present = !seg.target.is_empty();
                                    segments.push(seg);
                                }
                            }
                        }
                        b"alttran" => {
                            in_alttran = false;
                        }
                        b"source" if !in_alttran => {
                            if let Some(ref mut seg) = current_segment {
                                seg.source = current_text.clone();
                            }
                            in_source = false;
                        }
                        b"target" if !in_alttran => {
                            if let Some(ref mut seg) = current_segment {
                                seg.target = current_text.clone();
                            }
                            in_target = false;
                        }
                        b"note" if !in_alttran => {
                            if let Some(ref mut seg) = current_segment {
                                if !current_text.is_empty() {
                                    seg.notes.push(current_text.clone());
                                }
                            }
                            in_note = false;
                        }
                        b"g" | b"x" | b"bx" | b"ex" | b"bpt" | b"ept" | b"ph" | b"it" | b"mrk"
                            if self.preserve_tags && (in_source || in_target) => {
                                current_text.push_str("</");
                                current_text.push_str(&String::from_utf8_lossy(e.name().as_ref()));
                                current_text.push('>');
                            }
                        _ => {}
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if in_source || in_target || in_note {
                        current_text.push_str(&e.unescape().unwrap_or_default());
                    }
                }
                Ok(Event::CData(ref e)) => {
                    if in_source || in_target || in_note {
                        current_text.push_str(&String::from_utf8_lossy(e.as_ref()));
                    }
                }
                Ok(Event::Empty(ref e)) => {
                    // Self-closing tags like <x/>
                    // `<it/>`, `<g/>` and `<mrk/>` were dropped here entirely:
                    // only four of the nine inline elements had an arm, so a
                    // self-closing isolated tag vanished from the segment.
                    if self.preserve_tags
                        && (in_source || in_target)
                        && is_inline_element(&String::from_utf8_lossy(e.name().as_ref()))
                    {
                        push_inline_tag(&mut current_text, e, true);
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(ParserError::Xml(format!("Error at position {}: {:?}", reader.buffer_position(), e))),
                _ => {}
            }
            buf.clear();
        }

        persist_language_pair(&mut metadata, source_lang.as_ref(), target_lang.as_ref());
        metadata.properties.insert(
            XLIFF_VERSION_KEY.to_string(),
            version.unwrap_or_else(|| "1.2".to_string()),
        );
        Ok(ParsedFile {
            segments,
            source_lang,
            target_lang,
            format: FileFormat::Xliff,
            metadata,
        })
    }

    fn parse_xliff_2_0(&self, reader: &mut Reader<&[u8]>) -> ParserResult<ParsedFile> {
        let mut segments = Vec::new();
        let mut source_lang = None;
        let mut target_lang = None;
        let mut metadata = FileMetadata::default();
        
        let mut buf = Vec::new();
        let mut current_segment: Option<ParsedSegment> = None;
        let mut current_unit_id: Option<String> = None;
        let mut current_unit_name: Option<String> = None;
        // Segments finished inside the current unit; unit-level <notes> are
        // attached to all of them when the unit closes.
        let mut pending_segments: Vec<ParsedSegment> = Vec::new();
        let mut unit_notes: Vec<String> = Vec::new();
        let mut in_notes = false;
        let mut in_note = false;
        let mut version = None;
        let mut in_source = false;
        let mut in_target = false;
        let mut current_text = String::new();

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    match e.name().as_ref() {
                        b"xliff" => {
                            for attr in e.attributes().flatten() {
                                match attr.key.as_ref() {
                                    b"version" => {
                                        version =
                                            Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"srcLang" => {
                                        source_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"trgLang" => {
                                        target_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    _ => {}
                                }
                            }
                        }
                        b"unit" => {
                            // Store the unit ID for use in child segments
                            for attr in e.attributes().flatten() {
                                match attr.key.as_ref() {
                                    b"id" => {
                                        current_unit_id = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"name" => {
                                        current_unit_name = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    _ => {}
                                }
                            }
                        }
                        b"segment" => {
                            // Get segment ID, falling back to unit ID
                            let mut segment_id = current_unit_id.clone();
                            let mut state = None;
                            for attr in e.attributes().flatten() {
                                match attr.key.as_ref() {
                                    b"id" => {
                                        segment_id = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"state" => {
                                        state = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    _ => {}
                                }
                            }

                            if current_segment.is_none() {
                                current_segment = Some(ParsedSegment {
                                    id: segment_id,
                                    source: String::new(),
                                    target: String::new(),
                                    target_present: false,
                                    state,
                                    notes: Vec::new(),
                                    context: current_unit_name.clone(),
                                    max_length: None,
                                    speaker: None,
                                    properties: std::collections::HashMap::new(),
                                });
                            }
                        }
                        b"notes" if current_unit_id.is_some() => {
                            in_notes = true;
                        }
                        b"note" if in_notes => {
                            in_note = true;
                            current_text.clear();
                        }
                        b"source" => {
                            in_source = true;
                            current_text.clear();
                        }
                        b"target" => {
                            in_target = true;
                            current_text.clear();
                        }
                        // XLIFF 2.x inline codes stay markup in the segment
                        // text so placeholders survive the round trip.
                        b"pc" | b"cp" | b"ph" | b"sc" | b"ec" | b"mrk" | b"sm" | b"em"
                            if self.preserve_tags && (in_source || in_target) =>
                        {
                            current_text.push('<');
                            current_text.push_str(&String::from_utf8_lossy(e.name().as_ref()));
                            for attr in e.attributes().flatten() {
                                current_text.push(' ');
                                current_text.push_str(&String::from_utf8_lossy(attr.key.as_ref()));
                                current_text.push_str("=\"");
                                current_text.push_str(&String::from_utf8_lossy(&attr.value));
                                current_text.push('"');
                            }
                            current_text.push('>');
                        }
                        _ => {}
                    }
                }
                Ok(Event::End(ref e)) => {
                    match e.name().as_ref() {
                        b"unit" => {
                            for mut seg in pending_segments.drain(..) {
                                seg.notes.extend(unit_notes.iter().cloned());
                                if !seg.source.is_empty() {
                                    segments.push(seg);
                                }
                            }
                            unit_notes.clear();
                            current_unit_id = None;
                            current_unit_name = None;
                            in_notes = false;
                            in_note = false;
                        }
                        b"segment" => {
                            if let Some(mut seg) = current_segment.take() {
                                // Import lift, as for 1.2.
                                seg.target_present = !seg.target.is_empty();
                                pending_segments.push(seg);
                            }
                        }
                        b"notes" => {
                            in_notes = false;
                        }
                        b"note" => {
                            if in_note && !current_text.is_empty() {
                                unit_notes.push(current_text.clone());
                            }
                            in_note = false;
                        }
                        b"source" => {
                            if let Some(ref mut seg) = current_segment {
                                seg.source = current_text.clone();
                            }
                            in_source = false;
                        }
                        b"target" => {
                            if let Some(ref mut seg) = current_segment {
                                seg.target = current_text.clone();
                            }
                            in_target = false;
                        }
                        b"pc" | b"cp" | b"ph" | b"sc" | b"ec" | b"mrk" | b"sm" | b"em"
                            if self.preserve_tags && (in_source || in_target) =>
                        {
                            current_text.push_str("</");
                            current_text.push_str(&String::from_utf8_lossy(e.name().as_ref()));
                            current_text.push('>');
                        }
                        _ => {}
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if in_source || in_target || in_note {
                        current_text.push_str(&e.unescape().unwrap_or_default());
                    }
                }
                Ok(Event::CData(ref e)) => {
                    if in_source || in_target || in_note {
                        current_text.push_str(&String::from_utf8_lossy(e.as_ref()));
                    }
                }
                Ok(Event::Empty(ref e)) => {
                    if self.preserve_tags && (in_source || in_target) {
                        match e.name().as_ref() {
                            b"pc" | b"cp" | b"ph" | b"sc" | b"ec" | b"mrk" | b"sm" | b"em" => {
                                current_text.push('<');
                                current_text.push_str(&String::from_utf8_lossy(e.name().as_ref()));
                                for attr in e.attributes().flatten() {
                                    current_text.push(' ');
                                    current_text.push_str(&String::from_utf8_lossy(attr.key.as_ref()));
                                    current_text.push_str("=\"");
                                    current_text.push_str(&String::from_utf8_lossy(&attr.value));
                                    current_text.push('"');
                                }
                                current_text.push_str("/>");
                            }
                            _ => {}
                        }
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(ParserError::Xml(format!("XML error: {e:?}"))),
                _ => {}
            }
            buf.clear();
        }

        persist_language_pair(&mut metadata, source_lang.as_ref(), target_lang.as_ref());
        metadata.properties.insert(
            XLIFF_VERSION_KEY.to_string(),
            version.unwrap_or_else(|| "2.0".to_string()),
        );
        Ok(ParsedFile {
            segments,
            source_lang,
            target_lang,
            format: FileFormat::Xliff2,
            metadata,
        })
    }
}

impl BilingualParser for XliffParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let content = String::from_utf8_lossy(data);
        let mut reader = Reader::from_str(&content);
        reader.config_mut().trim_text(false);

        // Detect XLIFF version
        let is_xliff_2 = content.contains("urn:oasis:names:tc:xliff:document:2");
        
        let mut parsed = if is_xliff_2 {
            self.parse_xliff_2_0(&mut reader)
        } else {
            self.parse_xliff_1_2(&mut reader)
        }?;
        parsed.metadata = source_metadata(&content, parsed.metadata);
        Ok(parsed)
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        // An import-time template means the export rewrites target text in
        // place and every other byte of the client's file survives verbatim.
        if let Some(template) = file
            .metadata
            .properties
            .get(super::SOURCE_TEMPLATE_KEY)
            .filter(|template| !template.is_empty())
        {
            if preserved::is_xliff_document(template) {
                return preserved::write_file(path, file, template);
            }
        }
        // This writer emits XLIFF 1.2 and only 1.2. A 2.x document must not
        // leave under its own filename as a 1.2 file as though nothing had
        // happened — refusing by name is honest; downgrading in silence is
        // not. The stored format cannot be trusted for this (a 2.x file named
        // `.xlf` is detected as `Xliff`), so the version the reader recorded
        // decides.
        let declared_version = file
            .metadata
            .properties
            .get(XLIFF_VERSION_KEY)
            .map(String::as_str);
        if file.format == FileFormat::Xliff2
            || declared_version.is_some_and(|version| version.starts_with('2'))
        {
            return Err(ParserError::Unsupported(format!(
                "this XLIFF was read as version {} and HouseCat can only write XLIFF 1.2; \
                 writing it would silently downgrade the client's document. Export it to a \
                 different format, or re-import it as 1.2.",
                declared_version.unwrap_or("2.0"),
            )));
        }

        // XLIFF 1.2 makes `source-language` required on `<file>`. Emitting the
        // document without it produces a deliverable a client's tool is
        // entitled to refuse, and silence is the defect: fail by name, before
        // anything is created, so no invalid artifact is left behind.
        let source_lang = file.source_lang.as_deref().filter(|lang| !lang.is_empty()).ok_or_else(|| {
            ParserError::InvalidFormat(
                "XLIFF export requires a source language: XLIFF 1.2 makes source-language a \
                 required attribute of <file>. The file declared none at import and the \
                 project has none to fall back on."
                    .to_string(),
            )
        })?;

        let mut output = File::create(path)?;
        let mut writer = Writer::new_with_indent(&mut output, b' ', 2);

        // Write XLIFF 1.2
        writer.write_event(Event::Decl(quick_xml::events::BytesDecl::new("1.0", Some("UTF-8"), None)))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Start xliff element
        let mut xliff_start = BytesStart::new("xliff");
        xliff_start.push_attribute(("version", "1.2"));
        xliff_start.push_attribute(("xmlns", "urn:oasis:names:tc:xliff:document:1.2"));
        writer.write_event(Event::Start(xliff_start))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // File element
        let mut file_start = BytesStart::new("file");
        file_start.push_attribute(("source-language", source_lang));
        if let Some(ref lang) = file.target_lang {
            file_start.push_attribute(("target-language", lang.as_str()));
        }
        file_start.push_attribute(("datatype", "plaintext"));
        file_start.push_attribute(("original", file.metadata.original_file.as_deref().unwrap_or("unknown")));
        writer.write_event(Event::Start(file_start))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Body
        writer.write_event(Event::Start(BytesStart::new("body")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Trans-units
        for (i, seg) in file.segments.iter().enumerate() {
            let mut tu_start = BytesStart::new("trans-unit");
            let id = seg.id.clone().unwrap_or_else(|| format!("{}", i + 1));
            tu_start.push_attribute(("id", id.as_str()));
            if let Some(ref ctx) = seg.context {
                tu_start.push_attribute(("resname", ctx.as_str()));
            }
            // `maxwidth` is read at import and was never written back, so a
            // length limit the client set survived exactly one direction.
            if let Some(max_width) = seg.max_length {
                tu_start.push_attribute(("maxwidth", max_width.to_string().as_str()));
            }
            writer.write_event(Event::Start(tu_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // Source
            writer.write_event(Event::Start(BytesStart::new("source")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::Text(BytesText::from_escaped(
                serialize_inline_fragment(&seg.source),
            )))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::End(BytesEnd::new("source")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // Target. An *absent* target is written as no element at all:
            // emitting `<target></target>` puts an empty translation into the
            // client's document where the source file had none. A target the
            // translator deliberately left empty (`("", true)`) still writes
            // the element, as does one carrying a client state.
            if seg.target_present || !seg.target.is_empty() || seg.state.is_some() {
                let mut target_start = BytesStart::new("target");
                if let Some(ref state) = seg.state {
                    target_start.push_attribute(("state", state.as_str()));
                }
                writer.write_event(Event::Start(target_start))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
                writer.write_event(Event::Text(BytesText::from_escaped(
                    serialize_inline_fragment(&seg.target),
                )))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
                writer.write_event(Event::End(BytesEnd::new("target")))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
            }

            // Notes
            for note in &seg.notes {
                writer.write_event(Event::Start(BytesStart::new("note")))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
                writer.write_event(Event::Text(BytesText::new(note)))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
                writer.write_event(Event::End(BytesEnd::new("note")))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
            }

            writer.write_event(Event::End(BytesEnd::new("trans-unit")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
        }

        // Close elements
        writer.write_event(Event::End(BytesEnd::new("body")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;
        writer.write_event(Event::End(BytesEnd::new("file")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;
        writer.write_event(Event::End(BytesEnd::new("xliff")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["xlf", "xliff"]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XLIFF_12_SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="ja" datatype="plaintext" original="test.txt">
    <body>
      <trans-unit id="1">
        <source>Hello World</source>
        <target>こんにちは世界</target>
      </trans-unit>
    </body>
  </file>
</xliff>"#;

    /// Every inline element the reader claims to support, in both container
    /// forms, plus an attribute value carrying the two characters that made
    /// the old reconstruction malformed.
    const XLIFF_12_INLINE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="ja" datatype="plaintext" original="inline.txt">
    <body>
      <trans-unit id="1">
        <source>A <g id="1">bold</g> and <bpt id="2">[b]</bpt>paired<ept id="2">[/b]</ept> and <ph id="3">&amp;nbsp;</ph> and <x id="4"/> and <mrk mtype="protected">kept</mrk> and <it id="5" pos="open">[i]</it></source>
        <target>Z <g id="1">太字</g> と <bpt id="2">[b]</bpt>対<ept id="2">[/b]</ept> と <ph id="3">&amp;nbsp;</ph> と <x id="4"/> と <mrk mtype="protected">kept</mrk> と <it id="5" pos="open">[i]</it></target>
      </trans-unit>
      <trans-unit id="2">
        <source>Ampersand &amp; angle &lt; in content, and <ph id="6" ctype="x-a&quot;b&amp;c">code</ph></source>
        <target>AT&amp;T &lt; 1, and <ph id="6" ctype="x-a&quot;b&amp;c">code</ph></target>
      </trans-unit>
      <trans-unit id="3">
        <source>Isolated <g id="7"/> and <mrk id="8"/> and <it id="9" pos="close"/></source>
        <target>孤立 <g id="7"/> と <mrk id="8"/> と <it id="9" pos="close"/></target>
      </trans-unit>
    </body>
  </file>
</xliff>"#;

    fn write_to_string(file: &ParsedFile) -> String {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("out.xlf");
        XliffParser::new().write_file(&path, file).expect("the export writes");
        std::fs::read_to_string(&path).unwrap()
    }

    /// The invariant of item 2: markup stays markup, and a second trip
    /// changes nothing.
    #[test]
    fn inline_codes_survive_a_round_trip_as_markup() {
        let parser = XliffParser::new();
        let first = parser.parse_bytes(XLIFF_12_INLINE.as_bytes()).unwrap();
        let written = write_to_string(&first);

        assert!(
            written.contains(r#"<g id="1">bold</g>"#),
            "inline markup must not be escaped into visible text:\n{written}",
        );
        assert!(
            !written.contains("&lt;g id"),
            "the deliverable still shows escaped markup:\n{written}",
        );
        assert!(written.contains(r#"<x id="4"/>"#), "{written}");
        assert!(written.contains(r#"<mrk mtype="protected">kept</mrk>"#), "{written}");
        assert!(written.contains(r#"<it id="5" pos="open">[i]</it>"#), "{written}");
        // Self-closing `<g/>`, `<mrk/>` and `<it/>` used to be dropped.
        assert!(written.contains(r#"<g id="7"/>"#), "{written}");
        assert!(written.contains(r#"<mrk id="8"/>"#), "{written}");
        assert!(written.contains(r#"<it id="9" pos="close"/>"#), "{written}");

        let second = parser.parse_bytes(written.as_bytes()).unwrap();
        assert_eq!(second.segments.len(), first.segments.len());
        for (before, after) in first.segments.iter().zip(&second.segments) {
            assert_eq!(after.source, before.source, "source drifted");
            assert_eq!(after.target, before.target, "target drifted");
        }
        // And a third pass is byte-identical to the second: stable, not merely
        // convergent.
        assert_eq!(write_to_string(&second), written);
    }

    /// An attribute value containing `"` and `&` used to be re-emitted raw,
    /// producing a segment string that is not well-formed XML at all.
    #[test]
    fn inline_attribute_values_are_escaped_on_the_way_out() {
        let parser = XliffParser::new();
        let parsed = parser.parse_bytes(XLIFF_12_INLINE.as_bytes()).unwrap();
        let segment = &parsed.segments[1];
        assert!(
            segment.source.contains(r#"ctype="x-a&quot;b&amp;c""#),
            "the reconstruction must escape the value: {}",
            segment.source,
        );
        let written = write_to_string(&parsed);
        assert!(written.contains(r#"ctype="x-a&quot;b&amp;c""#), "{written}");
        // Content characters stay content: `AT&T` is escaped, not markup.
        assert!(written.contains("AT&amp;T &lt; 1"), "{written}");
        let again = parser.parse_bytes(written.as_bytes()).unwrap();
        assert_eq!(again.segments[1].target, parsed.segments[1].target);
    }

    /// A `<` that does not open a known inline element is content.
    #[test]
    fn unknown_markup_in_a_segment_is_escaped_as_content() {
        assert_eq!(serialize_inline_fragment("a < b"), "a &lt; b");
        assert_eq!(serialize_inline_fragment("<b>bold</b>"), "&lt;b&gt;bold&lt;/b&gt;");
        assert_eq!(serialize_inline_fragment("<gone>"), "&lt;gone&gt;");
        assert_eq!(serialize_inline_fragment(r#"<g id="1">x</g>"#), r#"<g id="1">x</g>"#);
    }

    const XLIFF_20_SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:2.0" version="2.0" srcLang="en" trgLang="ja">
  <file id="f1" original="test.txt">
    <unit id="u1">
      <segment>
        <source>Hello World</source>
        <target>こんにちは世界</target>
      </segment>
    </unit>
  </file>
</xliff>"#;

    /// Item 3: a 2.x document does not leave as a 1.2 document in silence.
    #[test]
    fn an_xliff_2_0_document_is_refused_rather_than_downgraded() {
        let parser = XliffParser::new();
        let parsed = parser.parse_bytes(XLIFF_20_SAMPLE.as_bytes()).unwrap();
        assert_eq!(parsed.format, FileFormat::Xliff2);
        assert_eq!(parsed.source_lang.as_deref(), Some("en"));
        assert_eq!(
            parsed.metadata.properties.get(XLIFF_VERSION_KEY).map(String::as_str),
            Some("2.0"),
        );

        let directory = tempfile::tempdir().unwrap();

        // With the import template the export patches the client's own 2.0
        // document, so there is nothing to downgrade: it leaves as 2.0.
        let kept = directory.path().join("kept.xlf");
        parser.write_file(&kept, &parsed).expect("a 2.0 document exports as itself");
        assert_eq!(std::fs::read(&kept).unwrap(), XLIFF_20_SAMPLE.as_bytes());

        // Without it (a file imported before templates were stored) the only
        // writer left is the 1.2 generator, and that is refused.
        let mut parsed = parsed;
        parsed.metadata.properties.remove(crate::parser::SOURCE_TEMPLATE_KEY);
        let path = directory.path().join("downgraded.xlf");
        let error = parser
            .write_file(&path, &parsed)
            .expect_err("a 2.0 document must not be written as 1.2");
        assert!(error.to_string().contains("downgrade"), "{error}");
        assert!(!path.exists(), "a refused export left an artifact behind");

        // And the version the reader recorded survives the database
        // projection, which is the path that actually loses the format: a 2.x
        // file named `.xlf` is stored as `FileFormat::Xliff`.
        let projected = crate::parser::parsed_file_with_preserved_metadata(
            parsed.segments.clone(),
            FileFormat::Xliff,
            "downgraded.xlf",
            &parsed.metadata.properties,
        )
        .unwrap();
        assert_eq!(projected.format, FileFormat::Xliff);
        let error = parser.write_file(&path, &projected).expect_err(
            "the stored format says 1.2; only the recorded version prevents the downgrade",
        );
        assert!(error.to_string().contains("downgrade"), "{error}");
        assert!(!path.exists());
    }

    fn bilingual_fixture(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("tests/acceptance/competitive/bilingual")
            .join(name)
    }

    fn run_oracle(args: &[&std::path::Path], mode: &str) -> std::process::Output {
        let mut command = std::process::Command::new("python");
        command.arg(bilingual_fixture("xliff12_oracle.py")).arg(mode);
        for arg in args {
            command.arg(arg);
        }
        command
            .output()
            .expect("Python standard-library oracle is available")
    }

    /// Item 4: an oracle that never imports HouseCat code accepts the
    /// product's output — **and rejects mutations of it**. An oracle that has
    /// not been shown to reject anything has not been shown to check anything;
    /// the programme has a recorded incident where a DOCX oracle accepted a
    /// wrong-namespace mutation.
    #[test]
    fn python_oracle_accepts_the_export_and_rejects_mutations_of_it() {
        let fixture = bilingual_fixture("xliff12-inline-v1.xlf");
        let parser = XliffParser::new();
        let parsed = parser.parse_file(&fixture).expect("the fixture parses");

        let directory = tempfile::tempdir().unwrap();
        let candidate = directory.path().join("housecat-export.xlf");
        parser.write_file(&candidate, &parsed).expect("the export writes");

        let schema = run_oracle(&[candidate.as_path()], "schema");
        assert!(
            schema.status.success(),
            "oracle rejected the product's own output:\n{}",
            String::from_utf8_lossy(&schema.stderr),
        );
        let noop = run_oracle(&[fixture.as_path(), candidate.as_path()], "noop");
        assert!(
            noop.status.success(),
            "oracle found the no-op lossy:\n{}",
            String::from_utf8_lossy(&noop.stderr),
        );

        // Negative mutations. Each is well-formed XML, so only the oracle's
        // own rules can catch it.
        let written = std::fs::read_to_string(&candidate).unwrap();
        let mutations: [(&str, String, &str); 5] = [
            (
                "the required source-language is dropped",
                written.replace(r#" source-language="en-US""#, ""),
                "schema",
            ),
            (
                "the root namespace is wrong (the recorded DOCX incident)",
                written.replace(
                    "urn:oasis:names:tc:xliff:document:1.2",
                    "urn:oasis:names:tc:xliff:document:2.0",
                ),
                "schema",
            ),
            (
                "an inline code is delivered as escaped text",
                written.replace(
                    r#"<g id="1">Save</g>"#,
                    r#"&lt;g id="1"&gt;Save&lt;/g&gt;"#,
                ),
                "schema",
            ),
            (
                "an inline attribute value is changed",
                written.replace("x-name-a&quot;b&amp;c", "x-name-abc"),
                "noop",
            ),
            (
                "a target's text is silently altered",
                written.replace("保存を押すと", "保存を押したら"),
                "noop",
            ),
        ];
        for (what, mutated, mode) in mutations {
            assert_ne!(mutated, written, "the mutation `{what}` did not apply");
            let path = directory.path().join("mutated.xlf");
            std::fs::write(&path, &mutated).unwrap();
            let output = match mode {
                "schema" => run_oracle(&[path.as_path()], "schema"),
                _ => run_oracle(&[fixture.as_path(), path.as_path()], "noop"),
            };
            assert!(
                !output.status.success(),
                "the oracle ACCEPTED a mutation it must reject — {what}:\n{}",
                String::from_utf8_lossy(&output.stdout),
            );
            assert!(
                String::from_utf8_lossy(&output.stderr).starts_with("FAIL:"),
                "the oracle failed for the wrong reason — {what}:\n{}",
                String::from_utf8_lossy(&output.stderr),
            );
        }
    }

    /// Item 5: the unit-level metadata the reader collects must come back
    /// out. `maxwidth` was read at `trans-unit` and never written, so a
    /// client's length limit survived import and died at export.
    #[test]
    fn resname_maxwidth_state_and_notes_survive_a_round_trip() {
        let input = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="ja" datatype="plaintext" original="ui.resx">
    <body>
      <trans-unit id="tu-1" resname="button.save" maxwidth="24">
        <source>Save</source>
        <target state="needs-review-translation">保存</target>
        <note>Fits the button.</note>
        <note>Second note.</note>
      </trans-unit>
    </body>
  </file>
</xliff>"#;
        let parser = XliffParser::new();
        let parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        let segment = &parsed.segments[0];
        assert_eq!(segment.context.as_deref(), Some("button.save"));
        assert_eq!(segment.max_length, Some(24));
        assert_eq!(segment.state.as_deref(), Some("needs-review-translation"));
        assert_eq!(segment.notes.len(), 2);

        let written = write_to_string(&parsed);
        assert!(written.contains(r#"resname="button.save""#), "{written}");
        assert!(written.contains(r#"maxwidth="24""#), "{written}");
        assert!(written.contains(r#"state="needs-review-translation""#), "{written}");

        let again = parser.parse_bytes(written.as_bytes()).unwrap();
        let round_tripped = &again.segments[0];
        assert_eq!(round_tripped.context, segment.context);
        assert_eq!(round_tripped.max_length, segment.max_length);
        assert_eq!(round_tripped.state, segment.state);
        assert_eq!(round_tripped.notes, segment.notes);
    }

    /// Item 5: the presence populations through XLIFF, and the finding.
    ///
    /// **Reported, not fixed:** the reader cannot distinguish `<target/>` and
    /// `<target></target>` from a missing `<target>`. All three lift to
    /// absent, deliberately (`presence_tests::
    /// xliff_empty_target_element_lifts_absent_and_state_stays_metadata`
    /// pins that), so a target the translator deliberately left empty —
    /// `("", true)` — reimports as `("", false)`. Changing the lift is a
    /// contract question for the presence work, not this packet's.
    ///
    /// What is fixed here is the export direction: an absent target no longer
    /// becomes an empty `<target>` element in the client's document.
    #[test]
    fn presence_populations_through_xliff() {
        let segment = |id: &str, target: &str, present: bool, state: Option<&str>| ParsedSegment {
            id: Some(id.into()),
            source: "S".into(),
            target: target.into(),
            target_present: present,
            state: state.map(str::to_string),
            notes: Vec::new(),
            context: None,
            max_length: None,
            speaker: None,
            properties: std::collections::HashMap::new(),
        };
        let file = ParsedFile {
            segments: vec![
                segment("absent", "", false, None),
                segment("absent-with-state", "", false, Some("new")),
                segment("present-empty", "", true, None),
                segment("present-text", "T", true, Some("translated")),
            ],
            source_lang: Some("en".into()),
            target_lang: Some("ja".into()),
            format: FileFormat::Xliff,
            metadata: FileMetadata::default(),
        };
        let written = write_to_string(&file);
        assert!(
            written.contains(r#"<trans-unit id="absent">"#)
                && !written.contains("<target></target>\n        <note"),
            "{written}",
        );
        // Absent: no target element at all.
        let absent_unit = written
            .split(r#"<trans-unit id="absent">"#)
            .nth(1)
            .unwrap()
            .split("</trans-unit>")
            .next()
            .unwrap();
        assert!(!absent_unit.contains("<target"), "absent wrote a target: {absent_unit}");
        // Absent but carrying a client state: the state is not thrown away.
        assert!(written.contains(r#"<target state="new"></target>"#), "{written}");
        // Present-empty: the element is there.
        let present_empty = written
            .split(r#"<trans-unit id="present-empty">"#)
            .nth(1)
            .unwrap();
        assert!(present_empty.contains("<target></target>"), "{written}");

        let reread = XliffParser::new().parse_bytes(written.as_bytes()).unwrap();
        let pairs: Vec<(&str, bool)> = reread
            .segments
            .iter()
            .map(|s| (s.target.as_str(), s.target_present))
            .collect();
        assert_eq!(
            pairs,
            vec![("", false), ("", false), ("", false), ("T", true)],
            "FINDING: a deliberately-empty target reimports as absent — the \
             XLIFF lift cannot tell `<target></target>` from a missing one",
        );
    }

    /// Item 1, at the level a file actually travels: the pair a document
    /// declares is persisted as a file-level property, which is what the
    /// import adapters store and the database projection restores.
    #[test]
    fn the_declared_language_pair_is_persisted_for_the_projection() {
        let parsed = XliffParser::new()
            .parse_bytes(XLIFF_12_SAMPLE.as_bytes())
            .unwrap();
        assert_eq!(
            parsed.metadata.properties.get(SOURCE_LANGUAGE_KEY).map(String::as_str),
            Some("en"),
        );
        assert_eq!(
            parsed.metadata.properties.get(TARGET_LANGUAGE_KEY).map(String::as_str),
            Some("ja"),
        );
        let projected = crate::parser::parsed_file_with_preserved_metadata(
            parsed.segments.clone(),
            FileFormat::Xliff,
            "sample.xlf",
            &parsed.metadata.properties,
        )
        .unwrap();
        assert_eq!(projected.source_lang.as_deref(), Some("en"));
        assert_eq!(projected.target_lang.as_deref(), Some("ja"));
    }

    /// The project fallback covers what the file could not declare, and
    /// leaves SDLXLIFF alone — its writer refuses a pair that differs from
    /// the document it scanned.
    #[test]
    fn the_project_fallback_fills_only_the_gap_and_skips_sdlxliff() {
        use crate::parser::apply_project_language_fallback;
        let mut file = ParsedFile {
            segments: Vec::new(),
            source_lang: None,
            target_lang: Some("ja".into()),
            format: FileFormat::Xliff,
            metadata: FileMetadata::default(),
        };
        apply_project_language_fallback(&mut file, "en-GB", "de-DE");
        assert_eq!(file.source_lang.as_deref(), Some("en-GB"));
        assert_eq!(file.target_lang.as_deref(), Some("ja"), "the file's own pair wins");

        let mut sdl = ParsedFile { format: FileFormat::SdlXliff, source_lang: None, ..file.clone() };
        sdl.target_lang = None;
        apply_project_language_fallback(&mut sdl, "en-GB", "de-DE");
        assert_eq!((sdl.source_lang, sdl.target_lang), (None, None));
    }

    #[test]
    fn test_parse_xliff_12() {
        let parser = XliffParser::new();
        let result = parser.parse_bytes(XLIFF_12_SAMPLE.as_bytes()).unwrap();
        
        assert_eq!(result.source_lang, Some("en".to_string()));
        assert_eq!(result.target_lang, Some("ja".to_string()));
        assert_eq!(result.segments.len(), 1);
        assert_eq!(result.segments[0].source, "Hello World");
        assert_eq!(result.segments[0].target, "こんにちは世界");
    }

    const XLIFF_20_ANNOTATED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:2.0" version="2.0" srcLang="en" trgLang="ja">
  <file id="f1">
    <unit id="u1" name="greeting">
      <notes><note>Shown on the home screen</note></notes>
      <segment>
        <source>Hello <pc id="1">World</pc></source>
      </segment>
    </unit>
  </file>
</xliff>"#;

    #[test]
    fn test_xliff_12_noop_roundtrip_is_byte_identical() {
        let parser = XliffParser::new();
        let parsed = parser.parse_bytes(XLIFF_12_SAMPLE.as_bytes()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let tmp = dir.path().join("out.xml");
        parser.write_file(tmp.as_path(), &parsed).unwrap();
        assert_eq!(std::fs::read(tmp.as_path()).unwrap(), XLIFF_12_SAMPLE.as_bytes());
    }

    #[test]
    fn test_xliff_12_edit_only_replaces_target_inner() {
        let parser = XliffParser::new();
        let mut parsed = parser.parse_bytes(XLIFF_12_SAMPLE.as_bytes()).unwrap();
        parsed.segments[0].target = "Bonjour".to_string();
        let dir = tempfile::tempdir().unwrap();
        let tmp = dir.path().join("out.xml");
        parser.write_file(tmp.as_path(), &parsed).unwrap();
        let output = String::from_utf8(std::fs::read(tmp.as_path()).unwrap()).unwrap();
        assert!(output.contains("<source>Hello World</source>\n        <target>Bonjour</target>"));
        assert!(output.contains("<trans-unit id=\"1\">"));
    }

    #[test]
    fn test_xliff_20_noop_roundtrip_is_byte_identical() {
        let parser = XliffParser::new();
        let parsed = parser.parse_bytes(XLIFF_20_ANNOTATED.as_bytes()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let tmp = dir.path().join("out.xml");
        parser.write_file(tmp.as_path(), &parsed).unwrap();
        assert_eq!(std::fs::read(tmp.as_path()).unwrap(), XLIFF_20_ANNOTATED.as_bytes());
    }

    #[test]
    fn test_xliff_20_edit_inserts_missing_target() {
        let parser = XliffParser::new();
        let mut parsed = parser.parse_bytes(XLIFF_20_ANNOTATED.as_bytes()).unwrap();
        parsed.segments[0].target = "Bonjour Monde".to_string();
        let dir = tempfile::tempdir().unwrap();
        let tmp = dir.path().join("out.xml");
        parser.write_file(tmp.as_path(), &parsed).unwrap();
        let output = String::from_utf8(std::fs::read(tmp.as_path()).unwrap()).unwrap();
        assert!(output.contains("<target>Bonjour Monde</target>"));
        assert!(output.contains("<notes><note>Shown on the home screen</note></notes>"));
    }
}

