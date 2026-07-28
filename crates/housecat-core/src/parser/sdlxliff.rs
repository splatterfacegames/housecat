//! SDL XLIFF (SDLXLIFF) parser
//! 
//! Parses SDL Trados Studio XLIFF files with SDL-specific extensions.
//! SDLXLIFF extends XLIFF 1.2 with SDL namespace elements for:
//! - Segment confirmation status (sdl:conf)
//! - Translation origin (sdl:origin)
//! - Match percentage and metadata
//! - Revision tracking

use std::path::Path;
use std::fs::File;

use std::collections::HashMap;

use quick_xml::events::{Event, BytesStart, BytesEnd, BytesText};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;

use crate::models::FileFormat;
use super::{
    BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError, ParserResult,
};

/// SDL Namespace URI
const SDL_NS: &str = "http://sdl.com/FileTypes/SdlXliff/1.0";

/// SDL confirmation status values
#[derive(Debug, Clone, PartialEq)]
pub enum SdlConfirmation {
    /// Not translated
    Unspecified,
    /// Draft translation
    Draft,
    /// Translated (not reviewed)
    Translated,
    /// Translation reviewed and approved
    ApprovedTranslation,
    /// Sign-off complete
    ApprovedSignOff,
    /// Rejected during review
    RejectedTranslation,
    /// Rejected during sign-off
    RejectedSignOff,
}

impl SdlConfirmation {
    fn from_str(s: &str) -> Self {
        match s {
            "Draft" => Self::Draft,
            "Translated" => Self::Translated,
            "ApprovedTranslation" => Self::ApprovedTranslation,
            "ApprovedSignOff" => Self::ApprovedSignOff,
            "RejectedTranslation" => Self::RejectedTranslation,
            "RejectedSignOff" => Self::RejectedSignOff,
            _ => Self::Unspecified,
        }
    }

    fn as_str(&self) -> &'static str {
        match self {
            Self::Unspecified => "Unspecified",
            Self::Draft => "Draft",
            Self::Translated => "Translated",
            Self::ApprovedTranslation => "ApprovedTranslation",
            Self::ApprovedSignOff => "ApprovedSignOff",
            Self::RejectedTranslation => "RejectedTranslation",
            Self::RejectedSignOff => "RejectedSignOff",
        }
    }
}

/// Translation origin types
#[derive(Debug, Clone, PartialEq)]
pub enum TranslationOrigin {
    /// Interactive (manual) translation
    Interactive,
    /// From Translation Memory
    TranslationMemory,
    /// From Machine Translation
    MachineTranslation,
    /// Copied from source
    Source,
    /// Auto-propagated
    AutoPropagated,
    /// Pre-translated
    DocumentMatch,
    /// Unknown origin
    Unknown,
}

impl TranslationOrigin {
    fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "interactive" | "manual" => Self::Interactive,
            "tm" | "translation-memory" | "translationmemory" => Self::TranslationMemory,
            "mt" | "machine-translation" | "machinetranslation" | "nmt" => Self::MachineTranslation,
            "source" | "source-copy" => Self::Source,
            "auto-propagated" | "autopropagated" | "repetition" => Self::AutoPropagated,
            "document-match" | "documentmatch" | "context-match" => Self::DocumentMatch,
            _ => Self::Unknown,
        }
    }

    fn as_str(&self) -> &'static str {
        match self {
            Self::Interactive => "interactive",
            Self::TranslationMemory => "tm",
            Self::MachineTranslation => "mt",
            Self::Source => "source",
            Self::AutoPropagated => "auto-propagated",
            Self::DocumentMatch => "document-match",
            Self::Unknown => "unknown",
        }
    }
}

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
    /// Store original XML for roundtrip
    store_original: bool,
}

impl Default for SdlXliffParser {
    fn default() -> Self {
        Self {
            preserve_tags: true,
            store_original: false,
        }
    }
}

impl SdlXliffParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create parser with roundtrip support (stores original for export)
    pub fn with_roundtrip() -> Self {
        Self {
            preserve_tags: true,
            store_original: true,
        }
    }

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
        let mut sdl_info = SdlSegmentInfo::default();
        
        let mut in_source = false;
        let mut in_target = false;
        let mut in_seg_source = false;  // SDL uses seg-source for source segments
        let mut in_mrk = false;
        let mut in_note = false;
        let mut current_text = String::new();
        let mut mrk_mid: Option<String> = None;
        
        // Track trans-unit ID for segment grouping
        let mut current_tu_id: Option<String> = None;

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    let local_name = e.local_name();
                    
                    match local_name.as_ref() {
                        b"file" => {
                            for attr in e.attributes().flatten() {
                                let key = attr.key.local_name();
                                match key.as_ref() {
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
                            // Reset SDL info for new trans-unit
                            sdl_info = SdlSegmentInfo::default();
                            
                            for attr in e.attributes().flatten() {
                                let key = attr.key.local_name();
                                if key.as_ref() == b"id" {
                                    current_tu_id = Some(String::from_utf8_lossy(&attr.value).to_string());
                                }
                            }
                        }
                        // SDL uses sdl:seg-defs for segment definitions
                        b"seg-defs" => {
                            // Container for segment definitions, parse children
                        }
                        b"seg" => {
                            // SDL segment definition with confirmation and origin
                            for attr in e.attributes().flatten() {
                                let key = attr.key.local_name();
                                match key.as_ref() {
                                    b"conf" => {
                                        sdl_info.confirmation = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"origin" => {
                                        sdl_info.origin = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"percent" => {
                                        sdl_info.match_percent = String::from_utf8_lossy(&attr.value).parse().ok();
                                    }
                                    b"origin-system" => {
                                        sdl_info.origin_system = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    _ => {}
                                }
                            }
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
                                        mrk_mid = Some(String::from_utf8_lossy(&attr.value).to_string());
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
                                if in_source && !in_mrk {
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
                                        current_text.push_str(&String::from_utf8_lossy(attr.key.as_ref()));
                                        current_text.push_str("=\"");
                                        current_text.push_str(&String::from_utf8_lossy(&attr.value));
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
                        b"g" | b"x" | b"bx" | b"ex" | b"bpt" | b"ept" | b"ph" | b"it" => {
                            if self.preserve_tags && (in_source || in_target) {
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
                            current_tu_id = None;
                        }
                        b"seg-source" => {
                            in_seg_source = false;
                        }
                        b"source" => {
                            // For non-mrk segments, capture the full source
                            if !in_mrk && current_segment.is_none() {
                                let source_text = current_text.trim().to_string();
                                if !source_text.is_empty() {
                                    let mut seg = ParsedSegment {
                                        speaker: None,
                                        id: current_tu_id.clone(),
                                        source: source_text,
                                        target: String::new(),
                                        state: sdl_info.confirmation.clone(),
                                        notes: Vec::new(),
                                        context: None,
                                        max_length: None,
                                        properties: HashMap::new(),
                                    };
                                    
                                    // Add SDL metadata as properties
                                    if let Some(ref origin) = sdl_info.origin {
                                        seg.properties.insert("sdl:origin".to_string(), origin.clone());
                                    }
                                    if let Some(pct) = sdl_info.match_percent {
                                        seg.properties.insert("sdl:percent".to_string(), pct.to_string());
                                    }
                                    if let Some(ref sys) = sdl_info.origin_system {
                                        seg.properties.insert("sdl:origin-system".to_string(), sys.clone());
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
                                    let mut seg = ParsedSegment {
                                        speaker: None,
                                        id: mrk_mid.clone().or_else(|| current_tu_id.clone()),
                                        source: text,
                                        target: String::new(),
                                        state: sdl_info.confirmation.clone(),
                                        notes: Vec::new(),
                                        context: None,
                                        max_length: None,
                                        properties: HashMap::new(),
                                    };
                                    
                                    // Add SDL metadata
                                    if let Some(ref origin) = sdl_info.origin {
                                        seg.properties.insert("sdl:origin".to_string(), origin.clone());
                                    }
                                    if let Some(pct) = sdl_info.match_percent {
                                        seg.properties.insert("sdl:percent".to_string(), pct.to_string());
                                    }
                                    
                                    current_segment = Some(seg);
                                } else if in_target {
                                    // Update target for matching segment
                                    if let Some(ref mut seg) = current_segment {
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
                        b"g" | b"x" | b"bx" | b"ex" | b"bpt" | b"ept" | b"ph" | b"it" => {
                            if self.preserve_tags && (in_source || in_target) {
                                current_text.push_str("</");
                                current_text.push_str(&String::from_utf8_lossy(local_name.as_ref()));
                                current_text.push('>');
                            }
                        }
                        _ => {}
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if in_source || in_target || in_note {
                        current_text.push_str(&e.unescape().unwrap_or_default());
                    }
                }
                Ok(Event::Empty(ref e)) => {
                    let local_name = e.local_name();
                    
                    // Self-closing inline tags
                    if self.preserve_tags && (in_source || in_target) {
                        match local_name.as_ref() {
                            b"x" | b"bx" | b"ex" | b"ph" => {
                                current_text.push('<');
                                current_text.push_str(&String::from_utf8_lossy(local_name.as_ref()));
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
                Err(e) => return Err(ParserError::Xml(format!("Error at position {}: {:?}", reader.buffer_position(), e))),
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
                "File does not appear to be an SDLXLIFF file (missing SDL namespace)".to_string()
            ));
        }
        
        self.parse_sdlxliff(&content)
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        let mut output = File::create(path)?;
        let mut writer = Writer::new_with_indent(&mut output, b' ', 2);

        // Write XML declaration
        writer.write_event(Event::Decl(quick_xml::events::BytesDecl::new("1.0", Some("UTF-8"), None)))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Start xliff element with SDL namespace
        let mut xliff_start = BytesStart::new("xliff");
        xliff_start.push_attribute(("version", "1.2"));
        xliff_start.push_attribute(("xmlns", "urn:oasis:names:tc:xliff:document:1.2"));
        xliff_start.push_attribute(("xmlns:sdl", SDL_NS));
        xliff_start.push_attribute(("xmlns:xsi", "http://www.w3.org/2001/XMLSchema-instance"));
        writer.write_event(Event::Start(xliff_start))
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
            writer.write_event(Event::Start(tu_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // SDL segment definitions (if we have SDL properties)
            if seg.properties.iter().any(|(k, _)| k.starts_with("sdl:")) {
                let seg_defs_start = BytesStart::new("sdl:seg-defs");
                writer.write_event(Event::Start(seg_defs_start))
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
                
                writer.write_event(Event::Empty(seg_elem))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
                
                writer.write_event(Event::End(BytesEnd::new("sdl:seg-defs")))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
            }

            // Source
            writer.write_event(Event::Start(BytesStart::new("source")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::Text(BytesText::new(&seg.source)))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::End(BytesEnd::new("source")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // Target
            let target_start = BytesStart::new("target");
            writer.write_event(Event::Start(target_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::Text(BytesText::new(&seg.target)))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::End(BytesEnd::new("target")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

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
        &["sdlxliff"]
    }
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
        assert!(result.segments.len() >= 1);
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
        assert!(result.segments.len() >= 1);
    }
}
