//! CSV Parser
//!
//! Parses CSV files for translation with configurable column mapping.
//! Supports various delimiters and quote characters.

use super::common::{ParsedSegment, Parser, ParserError};
use std::io::BufRead;
use uuid::Uuid;

/// CSV parser configuration
#[derive(Debug, Clone)]
pub struct CsvParserConfig {
    /// Column index for source text (0-based)
    pub source_column: usize,
    /// Column index for target text (0-based), None if no target column
    pub target_column: Option<usize>,
    /// Column index for context/ID (0-based), None if no context column
    pub context_column: Option<usize>,
    /// Column index for max length (0-based), None if no max length column
    pub max_length_column: Option<usize>,
    /// Field delimiter
    pub delimiter: char,
    /// Quote character
    pub quote_char: char,
    /// Skip first row (header)
    pub skip_header: bool,
    /// Character encoding (UTF-8 assumed by default)
    pub encoding: String,
}

impl Default for CsvParserConfig {
    fn default() -> Self {
        Self {
            source_column: 0,
            target_column: Some(1),
            context_column: None,
            max_length_column: None,
            delimiter: ',',
            quote_char: '"',
            skip_header: true,
            encoding: "UTF-8".to_string(),
        }
    }
}

/// CSV file parser
pub struct CsvParser {
    config: CsvParserConfig,
}

impl CsvParser {
    pub fn new() -> Self {
        Self::with_config(CsvParserConfig::default())
    }

    pub fn with_config(config: CsvParserConfig) -> Self {
        Self { config }
    }

    /// Parse a single CSV line into fields
    fn parse_line(&self, line: &str) -> Vec<String> {
        let mut fields = Vec::new();
        let mut current_field = String::new();
        let mut in_quotes = false;
        let mut chars = line.chars().peekable();

        while let Some(c) = chars.next() {
            if c == self.config.quote_char {
                if in_quotes {
                    // Check for escaped quote (double quote)
                    if chars.peek() == Some(&self.config.quote_char) {
                        current_field.push(c);
                        chars.next();
                    } else {
                        in_quotes = false;
                    }
                } else {
                    in_quotes = true;
                }
            } else if c == self.config.delimiter && !in_quotes {
                fields.push(current_field.trim().to_string());
                current_field = String::new();
            } else {
                current_field.push(c);
            }
        }

        // Add last field
        fields.push(current_field.trim().to_string());

        fields
    }

    /// Get field value by index, returning empty string if out of bounds
    fn get_field<'a>(&self, fields: &'a [String], index: usize) -> &'a str {
        fields.get(index).map(|s| s.as_str()).unwrap_or("")
    }
}

impl Parser for CsvParser {
    fn parse(&self, content: &str, file_id: Uuid) -> Result<Vec<ParsedSegment>, ParserError> {
        let mut segments = Vec::new();
        let lines = content.lines();

        for (line_num, line) in lines.enumerate() {
            // Skip header if configured
            if self.config.skip_header && line_num == 0 {
                continue;
            }

            // Skip empty lines
            if line.trim().is_empty() {
                continue;
            }

            let fields = self.parse_line(line);

            // Get source text
            let source = self.get_field(&fields, self.config.source_column).to_string();

            // Skip empty source
            if source.is_empty() {
                continue;
            }

            // Get target text if configured
            let target = self.config.target_column
                .map(|col| self.get_field(&fields, col).to_string())
                .unwrap_or_default();

            // Get context if configured
            let context = self.config.context_column
                .map(|col| self.get_field(&fields, col).to_string())
                .filter(|s| !s.is_empty());

            // Get max length if configured
            let max_length = self.config.max_length_column
                .and_then(|col| self.get_field(&fields, col).parse::<u32>().ok());

            let segment_number = if self.config.skip_header {
                line_num - 1
            } else {
                line_num
            };

            segments.push(ParsedSegment {
                speaker: None,
                id: Uuid::new_v4(),
                file_id,
                segment_number,
                source,
                target,
                context,
                max_length,
                is_translatable: true,
            });
        }

        Ok(segments)
    }

    fn export(&self, segments: &[ParsedSegment], original: &str) -> Result<String, ParserError> {
        let mut result = Vec::new();
        let original_lines: Vec<&str> = original.lines().collect();

        // Add header if present
        if self.config.skip_header && !original_lines.is_empty() {
            result.push(original_lines[0].to_string());
        }

        // Create a map of segment_number to target
        let translations: std::collections::HashMap<usize, &str> = segments
            .iter()
            .map(|s| (s.segment_number, s.target.as_str()))
            .collect();

        // Process each line
        let start_line = if self.config.skip_header { 1 } else { 0 };
        for (line_idx, line) in original_lines.iter().enumerate().skip(start_line) {
            if line.trim().is_empty() {
                result.push(String::new());
                continue;
            }

            let segment_number = if self.config.skip_header {
                line_idx - 1
            } else {
                line_idx
            };

            let fields = self.parse_line(line);
            let mut output_fields = fields.clone();

            // Update target column if we have a translation
            if let Some(target_col) = self.config.target_column {
                if let Some(target) = translations.get(&segment_number) {
                    // Ensure we have enough columns
                    while output_fields.len() <= target_col {
                        output_fields.push(String::new());
                    }
                    output_fields[target_col] = target.to_string();
                }
            }

            // Build output line
            let output_line = output_fields
                .iter()
                .map(|f| self.escape_field(f))
                .collect::<Vec<_>>()
                .join(&self.config.delimiter.to_string());

            result.push(output_line);
        }

        Ok(result.join("\n"))
    }

    fn file_extensions(&self) -> Vec<&str> {
        vec!["csv", "tsv", "txt"]
    }

    fn format_name(&self) -> &str {
        "CSV"
    }
}

impl CsvParser {
    /// Escape a field for CSV output
    fn escape_field(&self, field: &str) -> String {
        let needs_quoting = field.contains(self.config.delimiter)
            || field.contains(self.config.quote_char)
            || field.contains('\n')
            || field.contains('\r');

        if needs_quoting {
            let escaped = field.replace(
                self.config.quote_char,
                &format!("{}{}", self.config.quote_char, self.config.quote_char),
            );
            format!("{}{}{}", self.config.quote_char, escaped, self.config.quote_char)
        } else {
            field.to_string()
        }
    }
}

impl Default for CsvParser {
    fn default() -> Self {
        Self::new()
    }
}

/// TSV (Tab-Separated Values) parser preset
pub fn tsv_parser() -> CsvParser {
    CsvParser::with_config(CsvParserConfig {
        delimiter: '\t',
        ..Default::default()
    })
}

/// Semicolon-separated parser preset (common in European locales)
pub fn semicolon_parser() -> CsvParser {
    CsvParser::with_config(CsvParserConfig {
        delimiter: ';',
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_simple_csv() {
        let parser = CsvParser::new();
        let file_id = Uuid::new_v4();
        let content = r#"source,target,context
Hello,Bonjour,greeting
World,Monde,noun"#;

        let segments = parser.parse(content, file_id).unwrap();
        
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].source, "Hello");
        assert_eq!(segments[0].target, "Bonjour");
        assert_eq!(segments[1].source, "World");
        assert_eq!(segments[1].target, "Monde");
    }

    #[test]
    fn test_parse_quoted_fields() {
        let parser = CsvParser::new();
        let file_id = Uuid::new_v4();
        let content = r#"source,target
"Hello, World","Bonjour, Monde"
"Say ""Hello""","Dites ""Bonjour"""#;

        let segments = parser.parse(content, file_id).unwrap();
        
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].source, "Hello, World");
        assert_eq!(segments[0].target, "Bonjour, Monde");
        assert_eq!(segments[1].source, "Say \"Hello\"");
        assert_eq!(segments[1].target, "Dites \"Bonjour\"");
    }

    #[test]
    fn test_tsv_parser() {
        let parser = tsv_parser();
        let file_id = Uuid::new_v4();
        let content = "source\ttarget\nHello\tBonjour\nWorld\tMonde";

        let segments = parser.parse(content, file_id).unwrap();
        
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].source, "Hello");
        assert_eq!(segments[0].target, "Bonjour");
    }

    #[test]
    fn test_export_csv() {
        let parser = CsvParser::new();
        let file_id = Uuid::new_v4();
        let original = "source,target\nHello,\nWorld,";

        let mut segments = parser.parse(original, file_id).unwrap();
        segments[0].target = "Bonjour".to_string();
        segments[1].target = "Monde".to_string();

        let exported = parser.export(&segments, original).unwrap();
        
        assert!(exported.contains("Hello,Bonjour"));
        assert!(exported.contains("World,Monde"));
    }

    #[test]
    fn test_with_context_column() {
        let parser = CsvParser::with_config(CsvParserConfig {
            source_column: 0,
            target_column: Some(1),
            context_column: Some(2),
            ..Default::default()
        });
        let file_id = Uuid::new_v4();
        let content = "source,target,context\nHello,Bonjour,greeting";

        let segments = parser.parse(content, file_id).unwrap();
        
        assert_eq!(segments[0].context, Some("greeting".to_string()));
    }
}
