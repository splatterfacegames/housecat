//! HTML Parser
//!
//! Parses HTML files for translation, extracting text content while preserving structure.
//! Supports configurable options for what to extract (alt text, title attributes, etc.)

use super::common::{BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError, ParserResult};
use crate::models::FileFormat;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// HTML parser configuration
#[derive(Debug, Clone)]
pub struct HtmlParserConfig {
    /// Extract text from these tags (default: most text-containing tags)
    pub translatable_tags: HashSet<String>,
    /// Extract content from these attributes (default: alt, title, placeholder)
    pub translatable_attributes: HashSet<String>,
    /// Skip content inside these tags (default: script, style, code, pre)
    pub skip_tags: HashSet<String>,
    /// Treat <br> as paragraph break
    pub br_as_paragraph: bool,
    /// Compress whitespace
    pub compress_whitespace: bool,
    /// Remove HTML comments from output
    pub remove_comments: bool,
}

impl Default for HtmlParserConfig {
    fn default() -> Self {
        let mut translatable_tags = HashSet::new();
        for tag in &[
            "p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "td", "th", "caption",
            "label", "legend", "figcaption", "summary", "dt", "dd", "blockquote",
            "q", "cite", "address", "span", "div", "a", "em", "strong", "b", "i",
            "u", "s", "small", "mark", "ins", "del", "sub", "sup", "abbr", "time",
            "option", "button", "title", "meta",
        ] {
            translatable_tags.insert(tag.to_string());
        }

        let mut translatable_attributes = HashSet::new();
        for attr in &["alt", "title", "placeholder", "aria-label", "aria-describedby"] {
            translatable_attributes.insert(attr.to_string());
        }

        let mut skip_tags = HashSet::new();
        for tag in &["script", "style", "code", "pre", "kbd", "samp", "var", "noscript"] {
            skip_tags.insert(tag.to_string());
        }

        Self {
            translatable_tags,
            translatable_attributes,
            skip_tags,
            br_as_paragraph: false,
            compress_whitespace: true,
            remove_comments: true,
        }
    }
}

/// HTML file parser
pub struct HtmlParser {
    config: HtmlParserConfig,
    // Regex patterns
    tag_pattern: Regex,
    comment_pattern: Regex,
    attr_pattern: Regex,
    whitespace_pattern: Regex,
}

impl HtmlParser {
    pub fn new() -> Self {
        Self::with_config(HtmlParserConfig::default())
    }

    pub fn with_config(config: HtmlParserConfig) -> Self {
        Self {
            config,
            tag_pattern: Regex::new(r"<(/?)(\w+)([^>]*)>").unwrap(),
            comment_pattern: Regex::new(r"<!--[\s\S]*?-->").unwrap(),
            attr_pattern: Regex::new(r#"(\w+)\s*=\s*["']([^"']*)["']"#).unwrap(),
            whitespace_pattern: Regex::new(r"\s+").unwrap(),
        }
    }

    /// Extract text content and attributes from HTML
    fn extract_segments(&self, content: &str) -> Vec<ParsedSegment> {
        let mut segments = Vec::new();
        let mut segment_number = 0;

        // Remove comments if configured
        let content = if self.config.remove_comments {
            self.comment_pattern.replace_all(content, "").to_string()
        } else {
            content.to_string()
        };

        // Track position and tag stack
        let mut last_end = 0;
        let mut skip_depth = 0;
        let mut current_text = String::new();
        let mut tag_stack: Vec<String> = Vec::new();

        for cap in self.tag_pattern.captures_iter(&content) {
            let full_match = cap.get(0).unwrap();
            let is_closing = cap.get(1).map_or(false, |m| m.as_str() == "/");
            let tag_name = cap.get(2).map_or("", |m| m.as_str()).to_lowercase();
            let attrs = cap.get(3).map_or("", |m| m.as_str());

            // Get text before this tag
            if full_match.start() > last_end && skip_depth == 0 {
                let text = &content[last_end..full_match.start()];
                current_text.push_str(text);
            }

            // Handle skip tags
            if self.config.skip_tags.contains(&tag_name) {
                if is_closing {
                    skip_depth = skip_depth.saturating_sub(1);
                } else if !attrs.ends_with('/') {
                    // Not self-closing
                    skip_depth += 1;
                }
            }

            // Handle tag stack and segment extraction
            if skip_depth == 0 {
                if is_closing {
                    // Closing tag - might end a segment
                    if let Some(last_tag) = tag_stack.pop() {
                        if last_tag == tag_name && self.config.translatable_tags.contains(&tag_name) {
                            // End of translatable block - create segment
                            let text = self.normalize_text(&current_text);
                            if !text.is_empty() {
                                segments.push(ParsedSegment {
                                    speaker: None,
                                    id: Some(format!("seg_{}", segment_number)),
                                    source: text,
                                    target: String::new(),
                                    state: None,
                                    notes: Vec::new(),
                                    context: Some(format!("<{}>", tag_name)),
                                    max_length: None,
                                    properties: HashMap::new(),
                                });
                                segment_number += 1;
                            }
                            current_text.clear();
                        }
                    }
                } else {
                    // Opening tag
                    
                    // Extract translatable attributes
                    for attr_cap in self.attr_pattern.captures_iter(attrs) {
                        let attr_name = attr_cap.get(1).map_or("", |m| m.as_str()).to_lowercase();
                        let attr_value = attr_cap.get(2).map_or("", |m| m.as_str());

                        if self.config.translatable_attributes.contains(&attr_name) && !attr_value.is_empty() {
                            segments.push(ParsedSegment {
                                speaker: None,
                                id: Some(format!("attr_{}", segment_number)),
                                source: attr_value.to_string(),
                                target: String::new(),
                                state: None,
                                notes: Vec::new(),
                                context: Some(format!("<{} {}=...>", tag_name, attr_name)),
                                max_length: None,
                                properties: HashMap::new(),
                            });
                            segment_number += 1;
                        }
                    }

                    // Track tag stack
                    if !attrs.ends_with('/') && !is_self_closing(&tag_name) {
                        tag_stack.push(tag_name.clone());
                    }

                    // Handle br as paragraph break
                    if self.config.br_as_paragraph && tag_name == "br" {
                        let text = self.normalize_text(&current_text);
                        if !text.is_empty() {
                            segments.push(ParsedSegment {
                                speaker: None,
                                id: Some(format!("seg_{}", segment_number)),
                                source: text,
                                target: String::new(),
                                state: None,
                                notes: Vec::new(),
                                context: None,
                                max_length: None,
                                properties: HashMap::new(),
                            });
                            segment_number += 1;
                        }
                        current_text.clear();
                    }
                }
            }

            last_end = full_match.end();
        }

        // Handle remaining text
        if last_end < content.len() && skip_depth == 0 {
            current_text.push_str(&content[last_end..]);
        }

        // Final segment
        let text = self.normalize_text(&current_text);
        if !text.is_empty() {
            segments.push(ParsedSegment {
                speaker: None,
                id: Some(format!("seg_{}", segment_number)),
                source: text,
                target: String::new(),
                state: None,
                notes: Vec::new(),
                context: None,
                max_length: None,
                properties: HashMap::new(),
            });
        }

        segments
    }

    /// Normalize text (compress whitespace, trim)
    fn normalize_text(&self, text: &str) -> String {
        let text = if self.config.compress_whitespace {
            self.whitespace_pattern.replace_all(text, " ").to_string()
        } else {
            text.to_string()
        };
        text.trim().to_string()
    }
}

/// Check if a tag is self-closing
fn is_self_closing(tag: &str) -> bool {
    matches!(
        tag,
        "br" | "hr" | "img" | "input" | "meta" | "link" | "area" | "base" | "col" | "embed"
            | "param" | "source" | "track" | "wbr"
    )
}

impl Parser for HtmlParser {
    fn parse(&self, content: &str, file_id: Uuid) -> Result<Vec<ParsedSegment>, ParserError> {
        Ok(self.extract_segments(content, file_id))
    }

    fn export(&self, segments: &[ParsedSegment], original: &str) -> Result<String, ParserError> {
        // For HTML, we need to replace the original text with translations
        // This is a simplified implementation that works for basic cases
        
        let mut result = original.to_string();
        
        // Build a map of source -> target
        let translations: std::collections::HashMap<&str, &str> = segments
            .iter()
            .filter(|s| !s.target.is_empty())
            .map(|s| (s.source.as_str(), s.target.as_str()))
            .collect();
        
        // Replace text content
        for (source, target) in &translations {
            if !source.is_empty() {
                result = result.replace(source, target);
            }
        }
        
        Ok(result)
    }

    fn file_extensions(&self) -> Vec<&str> {
        vec!["html", "htm", "xhtml"]
    }

    fn format_name(&self) -> &str {
        "HTML"
    }
}

impl Default for HtmlParser {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_simple_html() {
        let parser = HtmlParser::new();
        let file_id = Uuid::new_v4();
        let content = r#"
            <html>
            <head><title>Hello World</title></head>
            <body>
                <h1>Welcome</h1>
                <p>This is a paragraph.</p>
                <img src="test.jpg" alt="Test image">
            </body>
            </html>
        "#;

        let segments = parser.parse(content, file_id).unwrap();
        
        // Should extract title, h1, p, and img alt
        assert!(segments.len() >= 3);
        
        // Check for specific content
        let sources: Vec<&str> = segments.iter().map(|s| s.source.as_str()).collect();
        assert!(sources.iter().any(|s| s.contains("Hello World")));
        assert!(sources.iter().any(|s| s.contains("Welcome")));
        assert!(sources.iter().any(|s| s.contains("paragraph")));
    }

    #[test]
    fn test_skip_script_tags() {
        let parser = HtmlParser::new();
        let file_id = Uuid::new_v4();
        let content = r#"
            <p>Visible text</p>
            <script>var x = "Should not appear";</script>
            <p>More visible text</p>
        "#;

        let segments = parser.parse(content, file_id).unwrap();
        let all_text: String = segments.iter().map(|s| s.source.as_str()).collect();
        
        assert!(all_text.contains("Visible text"));
        assert!(!all_text.contains("Should not appear"));
    }

    #[test]
    fn test_extract_attributes() {
        let parser = HtmlParser::new();
        let file_id = Uuid::new_v4();
        let content = r#"<img src="test.jpg" alt="Image description" title="Image title">"#;

        let segments = parser.parse(content, file_id).unwrap();
        let sources: Vec<&str> = segments.iter().map(|s| s.source.as_str()).collect();
        
        assert!(sources.iter().any(|s| *s == "Image description"));
        assert!(sources.iter().any(|s| *s == "Image title"));
    }
}
