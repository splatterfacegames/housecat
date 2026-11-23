//! HTML parser
//!
//! Segments translatable block-level elements (`p`, `h1`–`h6`, `li`, `td`,
//! `title`, `option`, …) and translatable attributes (`alt`, `title`,
//! `placeholder`, `aria-label`, `aria-describedby`) out of an HTML document.
//!
//! Segment sources keep their raw inner markup: inline tags (`<b>`, `<em>`,
//! `<a>`, `<br>`, …) appear literally so the editor's tag-balance tooling can
//! see them, and entities are never decoded or re-encoded — what the file
//! carries is what the translator sees, and what the translator writes is
//! spliced back verbatim. Each segment records the exact byte span it came
//! from (`span_start`/`span_end` in `properties`), so export rewrites the
//! imported template in place instead of rebuilding HTML.
//!
//! Deliberate limits of this scanner: `>` inside an attribute value ends the
//! tag early (regex-level scanning, not a full HTML5 tree builder), and
//! whitespace inside a segment is collapsed for display — both are safe
//! because the template splice only ever touches the segment's own span.

use std::collections::HashMap;
use std::path::Path;

use regex::Regex;

use super::{
    BilingualParser, ParsedFile, ParsedSegment, ParserError, ParserResult, SOURCE_TEMPLATE_KEY,
};
use crate::models::FileFormat;

/// Elements whose content is never translatable text — code, embedded
/// documents, and raw-text islands. Their whole subtree is skipped.
const SKIP_TAGS: &[&str] = &[
    "script", "style", "noscript", "template", "iframe", "object", "svg", "canvas", "math",
];

/// Block-level containers whose inner content becomes one segment.
const BLOCK_TAGS: &[&str] = &[
    "p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "td", "th", "caption", "label", "legend",
    "figcaption", "summary", "dt", "dd", "blockquote", "address", "option", "button", "title",
    "div", "section", "article", "aside", "header", "footer", "main", "nav", "pre", "textarea",
];

/// Inline-level elements kept literal inside a segment's source so the
/// editor's tag machinery can balance and reinsert them.
const INLINE_TAGS: &[&str] = &[
    "a", "abbr", "b", "bdi", "bdo", "br", "cite", "code", "data", "del", "dfn", "em", "font",
    "i", "img", "ins", "kbd", "mark", "q", "rp", "rt", "ruby", "s", "samp", "small", "span",
    "strong", "sub", "sup", "time", "u", "var", "wbr",
];

/// Attributes whose values are presented as their own segments.
const TRANSLATABLE_ATTRS: &[&str] =
    &["alt", "title", "placeholder", "aria-label", "aria-describedby"];

/// Elements that never have a closing tag.
const VOID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
    "source", "track", "wbr",
];

fn is_skip_tag(tag: &str) -> bool {
    SKIP_TAGS.contains(&tag)
}
fn is_block_tag(tag: &str) -> bool {
    BLOCK_TAGS.contains(&tag)
}
fn is_inline_tag(tag: &str) -> bool {
    INLINE_TAGS.contains(&tag)
}
fn is_void_tag(tag: &str) -> bool {
    VOID_TAGS.contains(&tag)
}

/// HTML file parser.
pub struct HtmlParser {
    /// `<`, optional `/`, tag name (incl. custom-element `-` and `ns:`), then
    /// attributes as quoted-or-unquoted runs. Quoted runs let `>` inside an
    /// attribute value pass; an unclosed quote fails the whole tag rather
    /// than misparsing it.
    tag_re: Regex,
    /// `name="value"` / `name='value'` inside a tag's attribute text.
    attr_re: Regex,
    /// Whitespace runs collapsed for display.
    ws_re: Regex,
}

impl Default for HtmlParser {
    fn default() -> Self {
        Self::new()
    }
}

/// A translatable block element currently accumulating source text.
struct OpenSegment {
    /// Tag that opened the segment (`p`, `li`, `title`, …).
    tag: String,
    /// Byte offset where the element's inner content starts.
    inner_start: usize,
}

impl HtmlParser {
    pub fn new() -> Self {
        Self {
            tag_re: Regex::new(r#"<(/?)([\w:.-]+)((?:"[^"]*"|'[^']*'|[^>"'])*)>"#).unwrap(),
            attr_re: Regex::new(r#"([\w:.-]+)\s*=\s*("[^"]*"|'[^']*')"#).unwrap(),
            ws_re: Regex::new(r"\s+").unwrap(),
        }
    }

    /// Collapse whitespace runs and trim — the display form of a text run.
    fn normalize(&self, text: &str) -> String {
        self.ws_re.replace_all(text.trim(), " ").to_string()
    }

    /// Emit a segment for each translatable attribute on a tag.
    /// `attrs` is the raw attribute text and `attrs_start` its byte offset in
    /// the document, so value spans address the template exactly.
    fn extract_attributes(
        &self,
        tag: &str,
        attrs: &str,
        attrs_start: usize,
        segments: &mut Vec<ParsedSegment>,
    ) {
        for cap in self.attr_re.captures_iter(attrs) {
            let name = cap.get(1).map_or("", |m| m.as_str()).to_lowercase();
            if !TRANSLATABLE_ATTRS.contains(&name.as_str()) {
                continue;
            }
            let quoted = cap.get(2).expect("attr value group");
            if quoted.len() < 2 {
                continue;
            }
            let value = &quoted.as_str()[1..quoted.len() - 1];
            if value.trim().is_empty() {
                continue;
            }
            let value_start = attrs_start + quoted.start() + 1;
            let mut properties = HashMap::new();
            properties.insert("kind".to_string(), "attr".to_string());
            properties.insert("tag".to_string(), tag.to_string());
            properties.insert("attr".to_string(), name.clone());
            properties.insert("span_start".to_string(), value_start.to_string());
            properties
                .insert("span_end".to_string(), (value_start + value.len()).to_string());
            segments.push(ParsedSegment {
                id: Some(format!("attr-{}", segments.len() + 1)),
                source: value.to_string(),
                target: String::new(),
                target_present: false,
                state: None,
                notes: Vec::new(),
                context: Some(format!("<{tag} {name}=…>")),
                max_length: None,
                speaker: None,
                properties,
            });
        }
    }

    /// Close the open block segment at `inner_end`: the raw inner slice is
    /// normalized for the editor, while the recorded span covers only the
    /// trimmed extent so the splice preserves surrounding indentation.
    fn close_segment(
        &self,
        open: &OpenSegment,
        content: &str,
        inner_end: usize,
        segments: &mut Vec<ParsedSegment>,
    ) {
        let raw = &content[open.inner_start..inner_end];
        let source = self.normalize(raw);
        if source.is_empty() {
            return;
        }
        // Trim the span to the first/last non-whitespace bytes.
        let lead = raw.len() - raw.trim_start().len();
        let trail = raw.trim_end().len();
        let span_start = open.inner_start + lead;
        let span_end = open.inner_start + trail;

        let mut properties = HashMap::new();
        properties.insert("kind".to_string(), "text".to_string());
        properties.insert("tag".to_string(), open.tag.clone());
        properties.insert("span_start".to_string(), span_start.to_string());
        properties.insert("span_end".to_string(), span_end.to_string());
        segments.push(ParsedSegment {
            id: Some(format!("seg-{}", segments.len() + 1)),
            source,
            target: String::new(),
            target_present: false,
            state: None,
            notes: Vec::new(),
            context: Some(format!("<{}>", open.tag)),
            max_length: None,
            speaker: None,
            properties,
        });
    }

    fn parse_content(&self, content: &str) -> Vec<ParsedSegment> {
        let mut segments = Vec::new();
        let mut skip_depth = 0usize;
        let mut open_segment: Option<OpenSegment> = None;

        for cap in self.tag_re.captures_iter(content) {
            let whole = cap.get(0).expect("whole tag match");
            let is_closing = cap.get(1).map_or(false, |m| m.as_str() == "/");
            let tag = cap.get(2).map_or("", |m| m.as_str()).to_lowercase();
            let attrs_match = cap.get(3).expect("attr text group");
            let attrs = attrs_match.as_str();
            // `<tag …/>` self-closes — the `/` lands at the end of the attr text.
            let self_closing = attrs.trim_end().ends_with('/');

            if skip_depth > 0 {
                if is_skip_tag(&tag) {
                    if is_closing {
                        skip_depth -= 1;
                    } else if !self_closing {
                        skip_depth += 1;
                    }
                }
                continue;
            }

            if let Some(ref open) = open_segment {
                // Inside a translatable block.
                if is_closing && tag == open.tag {
                    self.close_segment(open, content, whole.start(), &mut segments);
                    open_segment = None;
                } else if is_closing && is_skip_tag(&tag) {
                    // A stray `</script>` etc. inside a segment is ignored —
                    // it cannot be opened here without the open being skipped.
                } else if is_closing || self_closing || is_inline_tag(&tag) {
                    // Inline markup stays literal in the segment source; the
                    // span slice carries it, so nothing to append here.
                } else if is_skip_tag(&tag) {
                    // script/style embedded mid-block: keep the text already
                    // collected, then let the subtree pass through untranslated.
                    self.close_segment(open, content, whole.start(), &mut segments);
                    open_segment = None;
                    skip_depth = 1;
                } else if is_block_tag(&tag) {
                    // A nested block closes the current segment — `<div>` only
                    // ever segments its own immediate text, so a wrapping
                    // container does not swallow its children's markup.
                    self.close_segment(open, content, whole.start(), &mut segments);
                    open_segment = None;
                    // Re-process this tag as a fresh opener below.
                    if is_closing {
                        continue;
                    }
                    self.extract_attributes(&tag, attrs, attrs_match.start(), &mut segments);
                    if !self_closing && !is_void_tag(&tag) {
                        open_segment = Some(OpenSegment {
                            tag,
                            inner_start: whole.end(),
                        });
                    }
                    continue;
                } else {
                    // Unknown non-inline element inside a segment: end the
                    // segment before it so the unknown subtree stays out of
                    // the translation surface.
                    self.close_segment(open, content, whole.start(), &mut segments);
                    open_segment = None;
                    continue;
                }
                // Attribute-bearing inline/void tags still contribute their
                // translatable attributes even inside a segment.
                if !is_closing {
                    self.extract_attributes(&tag, attrs, attrs_match.start(), &mut segments);
                }
                continue;
            }

            // No open segment.
            if is_closing {
                continue;
            }
            if is_skip_tag(&tag) {
                if !self_closing {
                    skip_depth = 1;
                }
                continue;
            }
            self.extract_attributes(&tag, attrs, attrs_match.start(), &mut segments);
            if is_block_tag(&tag) && !self_closing && !is_void_tag(&tag) {
                open_segment = Some(OpenSegment {
                    tag,
                    inner_start: whole.end(),
                });
            }
        }

        // Unterminated block at EOF: close it at the end of the content.
        if let Some(ref open) = open_segment {
            self.close_segment(open, content, content.len(), &mut segments);
        }

        segments
    }

    /// Splice translated segment text into the imported template at the byte
    /// spans recorded during parse. Working from the end of the document
    /// keeps earlier spans valid while earlier replacements land.
    fn write_translated<W: std::io::Write>(
        &self,
        mut output: W,
        file: &ParsedFile,
    ) -> ParserResult<()> {
        let template = file
            .metadata
            .properties
            .get(SOURCE_TEMPLATE_KEY)
            .ok_or_else(|| {
                ParserError::InvalidFormat(
                    "HTML export requires the imported source template".to_string(),
                )
            })?;

        let mut rendered = template.clone();
        let mut addressed: Vec<&ParsedSegment> = file
            .segments
            .iter()
            .filter(|s| s.target_present && s.target != s.source)
            .collect();
        addressed.sort_by_key(|s| {
            std::cmp::Reverse(
                s.properties
                    .get("span_start")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(usize::MAX),
            )
        });
        for segment in addressed {
            let start = segment
                .properties
                .get("span_start")
                .and_then(|v| v.parse::<usize>().ok());
            let end = segment
                .properties
                .get("span_end")
                .and_then(|v| v.parse::<usize>().ok());
            let (start, end) = match (start, end) {
                (Some(s), Some(e)) if s <= e && e <= rendered.len() => (s, e),
                _ => {
                    return Err(ParserError::InvalidFormat(format!(
                        "HTML export cannot locate the span recorded for segment {:?}",
                        segment.id
                    )))
                }
            };
            if !rendered.is_char_boundary(start) || !rendered.is_char_boundary(end) {
                return Err(ParserError::InvalidFormat(format!(
                    "HTML export span for segment {:?} is not on a character boundary",
                    segment.id
                )));
            }
            rendered.replace_range(start..end, &segment.target);
        }
        output.write_all(rendered.as_bytes())?;
        Ok(())
    }
}

impl BilingualParser for HtmlParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let content = String::from_utf8_lossy(data);
        let segments = self.parse_content(&content);
        Ok(ParsedFile {
            segments,
            source_lang: None,
            target_lang: None,
            format: FileFormat::Html,
            metadata: super::source_metadata(&content, Default::default()),
        })
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        self.write_translated(std::fs::File::create(path)?, file)
    }

    fn extensions(&self) -> &[&str] {
        &["html", "htm", "xhtml"]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(html: &str) -> ParsedFile {
        HtmlParser::new().parse_bytes(html.as_bytes()).unwrap()
    }

    fn sources(file: &ParsedFile) -> Vec<&str> {
        file.segments.iter().map(|s| s.source.as_str()).collect()
    }

    #[test]
    fn extracts_block_text_and_attributes() {
        let file = parse(
            r#"<!DOCTYPE html>
<html><head><title>Quest Log</title></head>
<body>
  <h1>Chapter One</h1>
  <p>The <b>hero</b> enters.</p>
  <img src="hero.png" alt="Hero portrait">
</body></html>"#,
        );
        let texts = sources(&file);
        assert!(texts.contains(&"Quest Log"));
        assert!(texts.contains(&"Chapter One"));
        // Inline markup stays literal in the source for tag-balance QA.
        assert!(texts.contains(&"The <b>hero</b> enters."));
        assert!(texts.contains(&"Hero portrait"));
    }

    #[test]
    fn skips_script_style_and_svg_subtrees() {
        let file = parse(
            r#"<p>Visible</p>
<script>var secret = "do not translate";</script>
<style>.cls { content: "nope"; }</style>
<svg><text>not extracted</text></svg>
<p>Also visible</p>"#,
        );
        let joined = sources(&file).join("\n");
        assert!(joined.contains("Visible"));
        assert!(joined.contains("Also visible"));
        assert!(!joined.contains("do not translate"));
        assert!(!joined.contains("nope"));
        assert!(!joined.contains("not extracted"));
    }

    #[test]
    fn nested_blocks_do_not_swallow_child_markup() {
        let file = parse("<div><p>First</p><p>Second</p></div>");
        assert_eq!(sources(&file), ["First", "Second"]);
    }

    #[test]
    fn records_exact_byte_spans() {
        let html = "<p>Hello</p><p>World</p>";
        let file = parse(html);
        assert_eq!(file.segments.len(), 2);
        let first = &file.segments[0];
        let start: usize = first.properties["span_start"].parse().unwrap();
        let end: usize = first.properties["span_end"].parse().unwrap();
        assert_eq!(&html[start..end], "Hello");
    }

    #[test]
    fn export_splices_translation_into_template() {
        let html = "<html>\n<body>\n  <p>Hello <b>World</b></p>\n  <img src=\"x.png\" alt=\"Greeting\">\n</body>\n</html>";
        let mut file = parse(html);
        let p = file
            .segments
            .iter_mut()
            .find(|s| s.source.contains("Hello"))
            .unwrap();
        p.target = "Bonjour <b>le monde</b>".to_string();
        p.target_present = true;
        let img = file
            .segments
            .iter_mut()
            .find(|s| s.source == "Greeting")
            .unwrap();
        img.target = "Salutation".to_string();
        img.target_present = true;

        let mut out = Vec::new();
        HtmlParser::new().write_translated(&mut out, &file).unwrap();
        let rendered = String::from_utf8(out).unwrap();
        assert!(rendered.contains("<p>Bonjour <b>le monde</b></p>"));
        assert!(rendered.contains("alt=\"Salutation\""));
        // Structure and untranslated whitespace survive untouched.
        assert!(rendered.contains("  <img src=\"x.png\""));
    }

    #[test]
    fn export_without_template_errors() {
        let mut file = parse("<p>Hello</p>");
        file.metadata.properties.clear();
        let mut out = Vec::new();
        assert!(HtmlParser::new().write_translated(&mut out, &file).is_err());
    }

    #[test]
    fn unterminated_block_still_segments() {
        let file = parse("<p>Trailing text without close");
        assert_eq!(sources(&file), ["Trailing text without close"]);
    }

    #[test]
    fn custom_element_names_are_recognized() {
        let file = parse("<game-dialog><p>Line</p></game-dialog>");
        assert_eq!(sources(&file), ["Line"]);
    }
}
