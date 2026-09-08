//! SDL XLIFF (SDLXLIFF) parser
//!
//! Parses SDL Trados Studio XLIFF files with SDL-specific extensions.
//! SDLXLIFF extends XLIFF 1.2 with SDL namespace elements for:
//! - Segment confirmation status (sdl:conf)
//! - Translation origin (sdl:origin)
//! - Match percentage and metadata
//! - Revision tracking

use std::fs::File;
use std::path::Path;

use std::collections::HashMap;

use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;

use super::{
    source_metadata, BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError,
    ParserResult,
};
use crate::models::FileFormat;

/// SDL Namespace URI
const SDL_NS: &str = "http://sdl.com/FileTypes/SdlXliff/1.0";

/// Extended segment info for SDLXLIFF
#[derive(Debug, Clone, Default)]
pub struct SdlSegmentInfo {
    /// SDL confirmation status
    pub confirmation: Option<String>,
    /// Translation origin
    pub origin: Option<String>,
    /// Match percentage (0-100)
    pub match_percent: Option<u8>,
    /// Origin system (TM name, MT provider, etc.)
    pub origin_system: Option<String>,
    /// Whether segment is locked
    pub locked: bool,
    /// Previous source (for context match)
    pub previous_source: Option<String>,
    /// Next source (for context match)
    pub next_source: Option<String>,
}

/// SDL XLIFF parser
pub struct SdlXliffParser {
    /// Preserve inline tags
    pub preserve_tags: bool,
}

impl Default for SdlXliffParser {
    fn default() -> Self {
        Self {
            preserve_tags: true,
        }
    }
}

impl SdlXliffParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create parser with roundtrip support (stores original for export)
    /// Parse SDLXLIFF content
    fn parse_sdlxliff(&self, content: &str) -> ParserResult<ParsedFile> {
        let mut reader = Reader::from_str(content);
        reader.config_mut().trim_text(false);

        let mut segments = Vec::new();
        let mut source_lang = None;
        let mut target_lang = None;
        let mut metadata = FileMetadata::default();

        let mut buf = Vec::new();
        let mut current_segment: Option<ParsedSegment> = None;
        let mut pending_segments: Vec<ParsedSegment> = Vec::new();
        let mut sdl_info = SdlSegmentInfo::default();
        let mut sdl_info_by_mid: HashMap<String, SdlSegmentInfo> = HashMap::new();

        let mut in_source = false;
        let mut in_target = false;
        let mut in_seg_source = false; // SDL uses seg-source for source segments
        let mut in_mrk = false;
        let mut in_note = false;
        let mut current_text = String::new();
        let mut mrk_mid: Option<String> = None;

        // Track trans-unit ID for segment grouping
        let mut current_tu_id: Option<String> = None;

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    validate_attributes(e)?;
                    let local_name = e.local_name();

                    match local_name.as_ref() {
                        b"file" => {
                            for attr in e.attributes().flatten() {
                                let key = attr.key.local_name();
                                match key.as_ref() {
                                    b"source-language" => {
                                        source_lang =
                                            Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"target-language" => {
                                        target_lang =
                                            Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"original" => {
                                        metadata.original_file =
                                            Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    _ => {}
                                }
                            }
                        }
                        b"trans-unit" => {
                            // Reset SDL info for new trans-unit
                            sdl_info = SdlSegmentInfo::default();
                            sdl_info_by_mid.clear();
                            pending_segments.clear();

                            for attr in e.attributes().flatten() {
                                let key = attr.key.local_name();
                                if key.as_ref() == b"id" {
                                    current_tu_id =
                                        Some(String::from_utf8_lossy(&attr.value).to_string());
                                }
                            }
                        }
                        // SDL uses sdl:seg-defs for segment definitions
                        b"seg-defs" => {
                            // Container for segment definitions, parse children
                        }
                        b"seg" => {
                            // SDL segment definition with confirmation and origin
                            let mut info = SdlSegmentInfo::default();
                            let mut id = None;
                            for attr in e.attributes().flatten() {
                                let key = attr.key.local_name();
                                match key.as_ref() {
                                    b"id" => {
                                        id = Some(String::from_utf8_lossy(&attr.value).to_string())
                                    }
                                    b"conf" => {
                                        info.confirmation =
                                            Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"origin" => {
                                        info.origin =
                                            Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"percent" => {
                                        info.match_percent =
                                            String::from_utf8_lossy(&attr.value).parse().ok();
                                    }
                                    b"origin-system" => {
                                        info.origin_system =
                                            Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    _ => {}
                                }
                            }
                            if let Some(id) = id {
                                sdl_info_by_mid.insert(id, info.clone());
                            }
                            sdl_info = info;
                        }
                        b"seg-source" => {
                            in_seg_source = true;
                        }
                        b"source" => {
                            in_source = true;
                            current_text.clear();
                        }
                        b"target" => {
                            in_target = true;
                            current_text.clear();
                        }
                        b"mrk" => {
                            // SDL uses mrk elements for segment markers within source/target
                            if in_source || in_target || in_seg_source {
                                for attr in e.attributes().flatten() {
                                    let key = attr.key.local_name();
                                    if key.as_ref() == b"mid" {
                                        mrk_mid =
                                            Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                }

                                // Start new segment content
                                if in_target && !in_mrk {
                                    // This is a segment marker, not inline
                                    for attr in e.attributes().flatten() {
                                        let key = attr.key.local_name();
                                        if key.as_ref() == b"mtype" {
                                            let mtype = String::from_utf8_lossy(&attr.value);
                                            if mtype == "seg" {
                                                in_mrk = true;
                                                current_text.clear();
                                            }
                                        }
                                    }
                                }

                                // Also check for seg marker in source
                                if (in_source || in_seg_source) && !in_mrk {
                                    for attr in e.attributes().flatten() {
                                        let key = attr.key.local_name();
                                        if key.as_ref() == b"mtype" {
                                            let mtype = String::from_utf8_lossy(&attr.value);
                                            if mtype == "seg" {
                                                in_mrk = true;
                                                current_text.clear();
                                            }
                                        }
                                    }
                                }

                                // Preserve other mrk tags as inline
                                if self.preserve_tags && !in_mrk {
                                    current_text.push('<');
                                    current_text.push_str("mrk");
                                    for attr in e.attributes().flatten() {
                                        current_text.push(' ');
                                        current_text
                                            .push_str(&String::from_utf8_lossy(attr.key.as_ref()));
                                        current_text.push_str("=\"");
                                        current_text
                                            .push_str(&String::from_utf8_lossy(&attr.value));
                                        current_text.push('"');
                                    }
                                    current_text.push('>');
                                }
                            }
                        }
                        b"note" => {
                            in_note = true;
                            current_text.clear();
                        }
                        // Inline tags
                        b"g" | b"x" | b"bx" | b"ex" | b"bpt" | b"ept" | b"ph" | b"it"
                            if self.preserve_tags && (in_source || in_target) =>
                        {
                            current_text.push('<');
                            current_text.push_str(&String::from_utf8_lossy(local_name.as_ref()));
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
                    let local_name = e.local_name();

                    match local_name.as_ref() {
                        b"trans-unit" => {
                            // Finalize any pending segment
                            if let Some(seg) = current_segment.take() {
                                if !seg.source.is_empty() {
                                    segments.push(seg);
                                }
                            }
                            segments.append(&mut pending_segments);
                            current_tu_id = None;
                        }
                        b"seg-source" => {
                            in_seg_source = false;
                        }
                        b"source" => {
                            // For non-mrk segments, capture the full source
                            if !in_mrk && current_segment.is_none() && pending_segments.is_empty() {
                                let source_text = current_text.trim().to_string();
                                if !source_text.is_empty() {
                                    let mut seg = ParsedSegment {
                                        id: current_tu_id.clone(),
                                        source: source_text,
                                        target: String::new(),
                                        state: sdl_info.confirmation.clone(),
                                        notes: Vec::new(),
                                        context: None,
                                        max_length: None,
                                        speaker: None,
                                        properties: HashMap::new(),
                                    };

                                    // Add SDL metadata as properties
                                    if let Some(ref origin) = sdl_info.origin {
                                        seg.properties
                                            .insert("sdl:origin".to_string(), origin.clone());
                                    }
                                    if let Some(pct) = sdl_info.match_percent {
                                        seg.properties
                                            .insert("sdl:percent".to_string(), pct.to_string());
                                    }
                                    if let Some(ref sys) = sdl_info.origin_system {
                                        seg.properties
                                            .insert("sdl:origin-system".to_string(), sys.clone());
                                    }

                                    current_segment = Some(seg);
                                }
                            }
                            in_source = false;
                        }
                        b"target" => {
                            // Capture target for non-mrk segments
                            if !in_mrk {
                                if let Some(ref mut seg) = current_segment {
                                    seg.target = current_text.trim().to_string();
                                }
                            }
                            in_target = false;
                        }
                        b"mrk" => {
                            if in_mrk {
                                // End of segment marker
                                let text = current_text.trim().to_string();

                                if in_source || in_seg_source {
                                    // Create segment from source mrk
                                    let marker_info = mrk_mid
                                        .as_ref()
                                        .and_then(|mid| sdl_info_by_mid.get(mid))
                                        .unwrap_or(&sdl_info);
                                    let mut seg = ParsedSegment {
                                        id: mrk_mid.clone().or_else(|| current_tu_id.clone()),
                                        source: text,
                                        target: String::new(),
                                        state: marker_info.confirmation.clone(),
                                        notes: Vec::new(),
                                        context: None,
                                        max_length: None,
                                        speaker: None,
                                        properties: HashMap::new(),
                                    };

                                    // Add SDL metadata
                                    if let Some(ref origin) = marker_info.origin {
                                        seg.properties
                                            .insert("sdl:origin".to_string(), origin.clone());
                                    }
                                    if let Some(pct) = marker_info.match_percent {
                                        seg.properties
                                            .insert("sdl:percent".to_string(), pct.to_string());
                                    }

                                    pending_segments.push(seg);
                                } else if in_target {
                                    // Update target for matching segment
                                    let mid = mrk_mid.as_deref();
                                    if let Some(seg) = pending_segments
                                        .iter_mut()
                                        .find(|seg| seg.id.as_deref() == mid)
                                    {
                                        seg.target = text;
                                    } else if let Some(seg) = pending_segments.last_mut() {
                                        seg.target = text;
                                    }
                                }

                                in_mrk = false;
                                mrk_mid = None;
                            } else if self.preserve_tags && (in_source || in_target) {
                                current_text.push_str("</mrk>");
                            }
                        }
                        b"note" => {
                            if let Some(ref mut seg) = current_segment {
                                if !current_text.is_empty() {
                                    seg.notes.push(current_text.trim().to_string());
                                }
                            }
                            in_note = false;
                        }
                        b"g" | b"x" | b"bx" | b"ex" | b"bpt" | b"ept" | b"ph" | b"it"
                            if self.preserve_tags && (in_source || in_target) =>
                        {
                            current_text.push_str("</");
                            current_text.push_str(&String::from_utf8_lossy(local_name.as_ref()));
                            current_text.push('>');
                        }
                        _ => {}
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if in_source || in_target || in_seg_source || in_note {
                        let text = e.unescape().map_err(|error| {
                            ParserError::Xml(format!("SDLXLIFF text decode error: {error}"))
                        })?;
                        current_text.push_str(&text);
                    }
                }
                Ok(Event::Empty(ref e)) => {
                    validate_attributes(e)?;
                    let local_name = e.local_name();

                    if local_name.as_ref() == b"seg" {
                        let mut info = SdlSegmentInfo::default();
                        let mut id = None;
                        for attr in e.attributes() {
                            let attr = attr.map_err(|error| {
                                ParserError::Xml(format!("SDLXLIFF attribute error: {error}"))
                            })?;
                            let key = attr.key.local_name();
                            let value = attr
                                .unescape_value()
                                .map_err(|error| {
                                    ParserError::Xml(format!(
                                        "SDLXLIFF attribute decode error: {error}"
                                    ))
                                })?
                                .into_owned();
                            match key.as_ref() {
                                b"id" => id = Some(value),
                                b"conf" => info.confirmation = Some(value),
                                b"origin" => info.origin = Some(value),
                                b"percent" => {
                                    info.match_percent = Some(value.parse().map_err(|_| {
                                        ParserError::InvalidFormat(
                                            "Invalid SDLXLIFF match percentage".to_string(),
                                        )
                                    })?)
                                }
                                b"origin-system" => info.origin_system = Some(value),
                                _ => {}
                            }
                        }
                        if let Some(id) = id {
                            sdl_info_by_mid.insert(id, info.clone());
                        }
                        sdl_info = info;
                        for segment in pending_segments
                            .iter_mut()
                            .chain(current_segment.iter_mut())
                        {
                            segment.state = sdl_info.confirmation.clone();
                            if let Some(origin) = &sdl_info.origin {
                                segment
                                    .properties
                                    .insert("sdl:origin".into(), origin.clone());
                            }
                            if let Some(percent) = sdl_info.match_percent {
                                segment
                                    .properties
                                    .insert("sdl:percent".into(), percent.to_string());
                            }
                            if let Some(system) = &sdl_info.origin_system {
                                segment
                                    .properties
                                    .insert("sdl:origin-system".into(), system.clone());
                            }
                        }
                        continue;
                    }

                    // Self-closing inline tags
                    if self.preserve_tags && (in_source || in_target) {
                        match local_name.as_ref() {
                            b"x" | b"bx" | b"ex" | b"ph" => {
                                current_text.push('<');
                                current_text
                                    .push_str(&String::from_utf8_lossy(local_name.as_ref()));
                                for attr in e.attributes().flatten() {
                                    current_text.push(' ');
                                    current_text
                                        .push_str(&String::from_utf8_lossy(attr.key.as_ref()));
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
                Err(e) => {
                    return Err(ParserError::Xml(format!(
                        "Error at position {}: {:?}",
                        reader.buffer_position(),
                        e
                    )))
                }
                _ => {}
            }
            buf.clear();
        }

        // Handle any remaining segment
        if let Some(seg) = current_segment {
            if !seg.source.is_empty() {
                segments.push(seg);
            }
        }

        Ok(ParsedFile {
            segments,
            source_lang,
            target_lang,
            format: FileFormat::SdlXliff,
            metadata,
        })
    }
}

fn validate_attributes(element: &BytesStart<'_>) -> ParserResult<()> {
    let mut seen = std::collections::HashSet::new();
    for attr in element.attributes() {
        let attr =
            attr.map_err(|error| ParserError::Xml(format!("SDLXLIFF attribute error: {error}")))?;
        let key = String::from_utf8_lossy(attr.key.as_ref()).to_string();
        if !seen.insert(key.clone()) {
            return Err(ParserError::InvalidFormat(format!(
                "Duplicate SDLXLIFF attribute: {key}"
            )));
        }
        attr.unescape_value().map_err(|error| {
            ParserError::Xml(format!("SDLXLIFF attribute decode error: {error}"))
        })?;
    }
    Ok(())
}

impl BilingualParser for SdlXliffParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let content = String::from_utf8_lossy(data);

        // Verify it's an SDLXLIFF file
        if !content.contains(SDL_NS) && !content.contains("sdlxliff") {
            return Err(ParserError::InvalidFormat(
                "File does not appear to be an SDLXLIFF file (missing SDL namespace)".to_string(),
            ));
        }

        let mut parsed = self.parse_sdlxliff(&content)?;
        parsed.metadata = source_metadata(&content, parsed.metadata);
        Ok(parsed)
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        if !file
            .metadata
            .properties
            .contains_key(super::SOURCE_TEMPLATE_KEY)
        {
            return Err(ParserError::InvalidFormat(
                "SDLXLIFF export requires the imported source template".to_string(),
            ));
        }
        if let Some(template) = file.metadata.properties.get(super::SOURCE_TEMPLATE_KEY) {
            let mut output = template.clone();
            let mrk_re = regex::Regex::new(
                r#"(?s)<mrk\b[^>]*\bmtype\s*=\s*["']seg["'][^>]*>(.*?)</mrk\s*>"#,
            )
            .unwrap();
            let source_re = regex::Regex::new(r#"(?s)<source\b[^>]*>(.*?)</source\s*>"#).unwrap();
            let target_re = regex::Regex::new(r#"(?s)<target\b[^>]*>(.*?)</target\s*>"#).unwrap();
            let mid_re = regex::Regex::new(r#"\bmid\s*=\s*[\"']([^\"']+)[\"']"#).unwrap();
            let mut source_spans = Vec::new();
            let mut target_spans = Vec::new();
            for capture in mrk_re.captures_iter(template) {
                let whole = capture.get(0).unwrap();
                let inner = capture.get(1).unwrap();
                let before = &template[..whole.start()];
                let source_open = before.rfind("<source");
                let seg_source_open = before.rfind("<seg-source");
                let target_open = before.rfind("<target");
                let source_close = before.rfind("</source");
                let target_close = before.rfind("</target");
                let mid = mid_re
                    .captures(whole.as_str())
                    .and_then(|captures| captures.get(1).map(|value| value.as_str().to_string()));
                let in_source = source_open
                    .into_iter()
                    .chain(seg_source_open)
                    .max()
                    .is_some_and(|open| {
                        source_close.is_none_or(|close| open > close)
                            && target_open.is_none_or(|target| open > target)
                    });
                if in_source {
                    source_spans.push((mid, inner.start(), inner.end()));
                } else if target_open > target_close {
                    target_spans.push((mid, inner.start(), inner.end()));
                }
            }
            if source_spans.len() == file.segments.len()
                && target_spans.len() == file.segments.len()
            {
                let mut replacements = Vec::new();
                for (index, segment) in file.segments.iter().enumerate() {
                    let source = source_spans
                        .iter()
                        .find(|(mid, _, _)| mid.as_deref() == segment.id.as_deref())
                        .or_else(|| source_spans.get(index));
                    let target = target_spans
                        .iter()
                        .find(|(mid, _, _)| mid.as_deref() == segment.id.as_deref())
                        .or_else(|| target_spans.get(index));
                    let (Some((_, source_start, source_end)), Some((_, target_start, target_end))) =
                        (source, target)
                    else {
                        return Err(ParserError::InvalidFormat(
                            "SDLXLIFF template segment structure does not match imported segments"
                                .to_string(),
                        ));
                    };
                    let target_text = escape_xml_fragment(if segment.target.is_empty() {
                        &segment.source
                    } else {
                        &segment.target
                    });
                    replacements.push((*target_start, *target_end, target_text));
                    let source_text = escape_xml_fragment(&segment.source);
                    replacements.push((*source_start, *source_end, source_text));
                }
                replacements.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
                for (start, end, replacement) in replacements {
                    output.replace_range(start..end, &replacement);
                }
            } else {
                let sources: Vec<_> = source_re
                    .captures_iter(template)
                    .filter_map(|c| c.get(1))
                    .collect();
                let targets: Vec<_> = target_re
                    .captures_iter(template)
                    .filter_map(|c| c.get(1))
                    .collect();
                if sources.len() != file.segments.len() || targets.len() != file.segments.len() {
                    return Err(ParserError::InvalidFormat(
                        "SDLXLIFF template segment structure does not match imported segments"
                            .to_string(),
                    ));
                }
                let mut spans = Vec::new();
                for (segment, (source, target)) in file
                    .segments
                    .iter()
                    .zip(sources.iter().zip(targets.iter()))
                    .rev()
                {
                    spans.push((
                        source.start(),
                        source.end(),
                        escape_xml_fragment(&segment.source),
                    ));
                    spans.push((
                        target.start(),
                        target.end(),
                        escape_xml_fragment(if segment.target.is_empty() {
                            &segment.source
                        } else {
                            &segment.target
                        }),
                    ));
                }
                spans.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
                for (start, end, replacement) in spans {
                    output.replace_range(start..end, &replacement);
                }
            }
            let mut attribute_cursor = 0usize;
            for segment in &file.segments {
                for (attribute, key) in [
                    ("origin", "sdl:origin"),
                    ("percent", "sdl:percent"),
                    ("conf", "sdl:confirmation"),
                ] {
                    let state_value = if key == "sdl:confirmation" {
                        segment.state.as_ref()
                    } else {
                        None
                    };
                    if let Some(value) = segment.properties.get(key).or(state_value) {
                        let marker = format!("{attribute}=\"");
                        if let Some(relative) = output[attribute_cursor..].find(&marker) {
                            let start = attribute_cursor + relative + marker.len();
                            if let Some(end_rel) = output[start..].find('"') {
                                let escaped = escape_xml_text(value);
                                output.replace_range(start..start + end_rel, &escaped);
                                attribute_cursor = start + escaped.len();
                            }
                        }
                    }
                }
            }
            std::fs::write(path, output)?;
            return Ok(());
        }
        let mut output = File::create(path)?;
        let mut writer = Writer::new_with_indent(&mut output, b' ', 2);

        // Write XML declaration
        writer
            .write_event(Event::Decl(quick_xml::events::BytesDecl::new(
                "1.0",
                Some("UTF-8"),
                None,
            )))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Start xliff element with SDL namespace
        let mut xliff_start = BytesStart::new("xliff");
        xliff_start.push_attribute(("version", "1.2"));
        xliff_start.push_attribute(("xmlns", "urn:oasis:names:tc:xliff:document:1.2"));
        xliff_start.push_attribute(("xmlns:sdl", SDL_NS));
        xliff_start.push_attribute(("xmlns:xsi", "http://www.w3.org/2001/XMLSchema-instance"));
        writer
            .write_event(Event::Start(xliff_start))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // File element
        let mut file_start = BytesStart::new("file");
        if let Some(ref lang) = file.source_lang {
            file_start.push_attribute(("source-language", lang.as_str()));
        }
        if let Some(ref lang) = file.target_lang {
            file_start.push_attribute(("target-language", lang.as_str()));
        }
        file_start.push_attribute(("datatype", "x-application/x-tmx+xml"));
        file_start.push_attribute((
            "original",
            file.metadata.original_file.as_deref().unwrap_or("unknown"),
        ));
        writer
            .write_event(Event::Start(file_start))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Body
        writer
            .write_event(Event::Start(BytesStart::new("body")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Trans-units
        for (i, seg) in file.segments.iter().enumerate() {
            let mut tu_start = BytesStart::new("trans-unit");
            let id = seg.id.clone().unwrap_or_else(|| format!("{}", i + 1));
            tu_start.push_attribute(("id", id.as_str()));
            writer
                .write_event(Event::Start(tu_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // SDL segment definitions (if we have SDL properties)
            if seg.properties.iter().any(|(k, _)| k.starts_with("sdl:")) {
                let seg_defs_start = BytesStart::new("sdl:seg-defs");
                writer
                    .write_event(Event::Start(seg_defs_start))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;

                let mut seg_elem = BytesStart::new("sdl:seg");
                seg_elem.push_attribute(("id", id.as_str()));

                if let Some(conf) = &seg.state {
                    seg_elem.push_attribute(("conf", conf.as_str()));
                }
                if let Some(origin) = seg.properties.get("sdl:origin") {
                    seg_elem.push_attribute(("origin", origin.as_str()));
                }
                if let Some(pct) = seg.properties.get("sdl:percent") {
                    seg_elem.push_attribute(("percent", pct.as_str()));
                }

                writer
                    .write_event(Event::Empty(seg_elem))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;

                writer
                    .write_event(Event::End(BytesEnd::new("sdl:seg-defs")))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
            }

            // Source
            writer
                .write_event(Event::Start(BytesStart::new("source")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer
                .write_event(Event::Text(BytesText::new(&seg.source)))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer
                .write_event(Event::End(BytesEnd::new("source")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // Target
            let target_start = BytesStart::new("target");
            writer
                .write_event(Event::Start(target_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer
                .write_event(Event::Text(BytesText::new(&seg.target)))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer
                .write_event(Event::End(BytesEnd::new("target")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // Notes
            for note in &seg.notes {
                writer
                    .write_event(Event::Start(BytesStart::new("note")))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
                writer
                    .write_event(Event::Text(BytesText::new(note)))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
                writer
                    .write_event(Event::End(BytesEnd::new("note")))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
            }

            writer
                .write_event(Event::End(BytesEnd::new("trans-unit")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
        }

        // Close elements
        writer
            .write_event(Event::End(BytesEnd::new("body")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;
        writer
            .write_event(Event::End(BytesEnd::new("file")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;
        writer
            .write_event(Event::End(BytesEnd::new("xliff")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["sdlxliff"]
    }
}

fn escape_xml_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn escape_xml_fragment(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(open) = rest.find('<') {
        output.push_str(&escape_xml_text(&rest[..open]));
        let Some(close) = rest[open..].find('>') else {
            output.push_str(&escape_xml_text(&rest[open..]));
            return output;
        };
        let close = open + close + 1;
        output.push_str(&rest[open..close]);
        rest = &rest[close..];
    }
    output.push_str(&escape_xml_text(rest));
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    const SDLXLIFF_SAMPLE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2" 
       xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0">
  <file source-language="en-US" target-language="ja-JP" datatype="plaintext" original="test.docx">
    <body>
      <trans-unit id="1">
        <source>Hello World</source>
        <target>こんにちは世界</target>
        <sdl:seg-defs>
          <sdl:seg id="1" conf="Translated" origin="tm" percent="100"/>
        </sdl:seg-defs>
      </trans-unit>
      <trans-unit id="2">
        <source>Goodbye</source>
        <target>さようなら</target>
        <sdl:seg-defs>
          <sdl:seg id="2" conf="Draft" origin="interactive"/>
        </sdl:seg-defs>
      </trans-unit>
    </body>
  </file>
</xliff>"#;

    #[test]
    fn test_parse_sdlxliff() {
        let parser = SdlXliffParser::new();
        let result = parser.parse_bytes(SDLXLIFF_SAMPLE.as_bytes()).unwrap();

        assert_eq!(result.source_lang, Some("en-US".to_string()));
        assert_eq!(result.target_lang, Some("ja-JP".to_string()));
        assert_eq!(result.format, FileFormat::SdlXliff);
        assert!(!result.segments.is_empty());
    }

    const SDLXLIFF_WITH_MRK: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2" 
       xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0">
  <file source-language="en" target-language="de" datatype="plaintext" original="test.txt">
    <body>
      <trans-unit id="tu1">
        <source><mrk mtype="seg" mid="1">First sentence.</mrk> <mrk mtype="seg" mid="2">Second sentence.</mrk></source>
        <target><mrk mtype="seg" mid="1">Erster Satz.</mrk> <mrk mtype="seg" mid="2">Zweiter Satz.</mrk></target>
      </trans-unit>
    </body>
  </file>
</xliff>"#;

    #[test]
    fn test_parse_sdlxliff_with_mrk() {
        let parser = SdlXliffParser::new();
        let result = parser.parse_bytes(SDLXLIFF_WITH_MRK.as_bytes()).unwrap();

        assert_eq!(result.source_lang, Some("en".to_string()));
        assert_eq!(result.target_lang, Some("de".to_string()));
        // Should extract segments from mrk elements
        assert_eq!(result.segments.len(), 2);
        assert_eq!(result.segments[0].source, "First sentence.");
        assert_eq!(result.segments[0].target, "Erster Satz.");
        assert_eq!(result.segments[1].source, "Second sentence.");
    }

    #[test]
    fn export_preserves_sdl_origin_alias() {
        let parser = SdlXliffParser::new();
        let mut parsed = parser.parse_bytes(SDLXLIFF_SAMPLE.as_bytes()).unwrap();
        parsed.segments[0]
            .properties
            .insert("sdl:origin".to_string(), "manual".to_string());
        let path =
            std::env::temp_dir().join(format!("housecat-sdlxliff-{}.xlf", uuid::Uuid::new_v4()));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(output.contains("origin=\"manual\""));
    }

    #[test]
    fn parses_multiple_mrk_segments_with_distinct_status_and_matching_targets() {
        let input = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0">
 <file source-language="en" target-language="ja"><body><trans-unit id="tu1">
  <sdl:seg-defs><sdl:seg id="1" conf="Translated"/><sdl:seg id="2" conf="Draft"/></sdl:seg-defs>
  <seg-source><mrk mtype="seg" mid="1">First</mrk><mrk mtype="seg" mid="2">Second</mrk></seg-source>
  <target><mrk mtype="seg" mid="2">二番</mrk><mrk mtype="seg" mid="1">一番</mrk></target>
 </trans-unit></body></file></xliff>"#;
        let parsed = SdlXliffParser::new().parse_bytes(input.as_bytes()).unwrap();
        assert_eq!(parsed.segments.len(), 2);
        assert_eq!(parsed.segments[0].source, "First");
        assert_eq!(parsed.segments[0].target, "一番");
        assert_eq!(parsed.segments[0].state.as_deref(), Some("Translated"));
        assert_eq!(parsed.segments[1].source, "Second");
        assert_eq!(parsed.segments[1].target, "二番");
        assert_eq!(parsed.segments[1].state.as_deref(), Some("Draft"));
    }

    #[test]
    fn exports_multiple_mrk_targets_by_mid_when_target_order_differs() {
        let input = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0">
 <file source-language="en" target-language="ja"><body><trans-unit id="tu1">
  <sdl:seg-defs><sdl:seg id="1" conf="Translated"/><sdl:seg id="2" conf="Draft"/></sdl:seg-defs>
  <seg-source><mrk mtype="seg" mid="1">First</mrk><mrk mtype="seg" mid="2">Second</mrk></seg-source>
  <target><mrk mtype="seg" mid="2">二番</mrk><mrk mtype="seg" mid="1">一番</mrk></target>
 </trans-unit></body></file></xliff>"#;
        let parser = SdlXliffParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        parsed.segments[0].target = "FIRST EDIT".into();
        parsed.segments[1].target = "SECOND EDIT".into();
        let path = std::env::temp_dir().join(format!(
            "housecat-sdl-mrk-{}.sdlxliff",
            uuid::Uuid::new_v4()
        ));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        let second = output.find("mid=\"2\"").unwrap();
        let first = output.find("mid=\"1\"").unwrap();
        assert!(output[second..].contains("SECOND EDIT"));
        assert!(output[first..].contains("FIRST EDIT"));
    }
}
