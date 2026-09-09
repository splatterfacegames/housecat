//! Bilingual spreadsheet (XLSX) parser
//!
//! Translators very often do their first pass in a spreadsheet. This parser
//! imports such a sheet as a bilingual file by locating the source, target, id
//! and context columns from the header row, and can write the same layout back
//! out for review outside the tool.

use std::collections::HashMap;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use super::{BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError, ParserResult};
use crate::models::FileFormat;

/// Header names recognised for each column role, matched case-insensitively.
const ID_ALIASES: &[&str] = &["original index", "id", "key", "segment id", "index", "line number", "line"];
const SOURCE_ALIASES: &[&str] = &["source", "source text", "original", "english", "en", "src"];
const TARGET_ALIASES: &[&str] = &["target", "target text", "translation", "translated", "japanese", "ja", "trg"];
const CONTEXT_ALIASES: &[&str] = &["context", "info", "location", "file", "screen"];
const NOTE_ALIASES: &[&str] = &["notes", "note", "comment", "comments", "tone", "tag", "speaker", "character"];

/// Column roles resolved from the header row.
#[derive(Debug, Default)]
struct Columns {
    id: Option<usize>,
    source: Option<usize>,
    target: Option<usize>,
    context: Option<usize>,
    notes: Vec<usize>,
}

#[derive(Default)]
pub struct XlsxParser {
    /// Sheet name to import; the first sheet is used when unset.
    pub sheet: Option<String>,
}

impl XlsxParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Import a specific sheet instead of the first one.
    pub fn with_sheet(sheet: impl Into<String>) -> Self {
        Self {
            sheet: Some(sheet.into()),
        }
    }

    fn resolve_columns(header: &[String]) -> Columns {
        let normalized: Vec<String> = header.iter().map(|h| h.trim().to_lowercase()).collect();
        let mut columns = Columns::default();
        let mut taken: Vec<usize> = Vec::new();

        // Aliases are tried in priority order, so a sheet with both
        // "Line Number" and "Original Index" keys off the latter.
        let resolve = |aliases: &[&str], taken: &mut Vec<usize>| -> Option<usize> {
            for alias in aliases {
                let found = normalized
                    .iter()
                    .enumerate()
                    .find(|(index, name)| name.as_str() == *alias && !taken.contains(index));
                if let Some((index, _)) = found {
                    taken.push(index);
                    return Some(index);
                }
            }
            None
        };

        columns.source = resolve(SOURCE_ALIASES, &mut taken);
        columns.target = resolve(TARGET_ALIASES, &mut taken);
        columns.id = resolve(ID_ALIASES, &mut taken);
        columns.context = resolve(CONTEXT_ALIASES, &mut taken);

        for (index, name) in normalized.iter().enumerate() {
            if !taken.contains(&index) && NOTE_ALIASES.contains(&name.as_str()) {
                columns.notes.push(index);
            }
        }

        // Sheets without a recognisable header still import as source/target.
        if columns.source.is_none() {
            columns.source = Some(0);
            if columns.target.is_none() {
                columns.target = Some(1);
            }
        }

        columns
    }

    /// True when the first row looks like a header rather than data.
    fn has_header(header: &[String]) -> bool {
        header.iter().any(|cell| {
            let key = cell.trim().to_lowercase();
            SOURCE_ALIASES.contains(&key.as_str())
                || TARGET_ALIASES.contains(&key.as_str())
                || ID_ALIASES.contains(&key.as_str())
        })
    }

    fn rows_to_parsed(&self, rows: Vec<Vec<String>>, header: Vec<String>) -> ParsedFile {
        let columns = Self::resolve_columns(&header);
        let cell = |row: &[String], index: Option<usize>| -> String {
            index
                .and_then(|i| row.get(i))
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        };

        let mut segments = Vec::new();

        for row in &rows {
            let source = cell(row, columns.source);
            if source.is_empty() {
                continue;
            }

            let target = cell(row, columns.target);
            let id = {
                let value = cell(row, columns.id);
                if value.is_empty() {
                    None
                } else {
                    Some(value)
                }
            };
            let context = {
                let value = cell(row, columns.context);
                if value.is_empty() {
                    None
                } else {
                    Some(value)
                }
            };

            let mut notes = Vec::new();
            let mut properties = HashMap::new();
            for &index in &columns.notes {
                let value = cell(row, Some(index));
                if value.is_empty() {
                    continue;
                }
                let label = header
                    .get(index)
                    .map(|h| h.trim().to_string())
                    .unwrap_or_else(|| format!("column {}", index + 1));
                notes.push(format!("{label}: {value}"));
                properties.insert(label.to_lowercase(), value);
            }

            segments.push(ParsedSegment {
                id,
                source,
                // Import lift: a bilingual sheet has no empty-target syntax.
                target_present: !target.is_empty(),
                target: target.clone(),
                state: if target.is_empty() {
                    None
                } else {
                    Some("translated".to_string())
                },
                notes,
                context,
                max_length: None,
                speaker: None,
                properties,
            });
        }

        ParsedFile {
            segments,
            source_lang: None,
            target_lang: None,
            format: FileFormat::Xlsx,
            metadata: FileMetadata::default(),
        }
    }

    /// Read shared strings, which cells of type `s` refer to by index.
    fn read_shared_strings(xml: &str) -> Vec<String> {
        let mut reader = Reader::from_str(xml);
        let mut buf = Vec::new();
        let mut strings = Vec::new();
        let mut current = String::new();
        let mut depth = 0usize;
        let mut in_text = false;

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => match e.name().as_ref() {
                    b"si" => {
                        depth += 1;
                        current.clear();
                    }
                    b"t" => in_text = true,
                    _ => {}
                },
                Ok(Event::Text(ref e)) if in_text && depth > 0 => {
                    current.push_str(&e.unescape().unwrap_or_default());
                }
                Ok(Event::End(ref e)) => match e.name().as_ref() {
                    b"t" => in_text = false,
                    b"si" => {
                        depth -= 1;
                        strings.push(std::mem::take(&mut current));
                    }
                    _ => {}
                },
                Ok(Event::Eof) => break,
                Err(_) => break,
                _ => {}
            }
            buf.clear();
        }

        strings
    }

    /// Column index of a cell reference such as `AB12` (zero-based).
    fn column_index(reference: &str) -> usize {
        let mut index = 0usize;
        for c in reference.chars() {
            if !c.is_ascii_alphabetic() {
                break;
            }
            index = index * 26 + (c.to_ascii_uppercase() as usize - 'A' as usize + 1);
        }
        index.saturating_sub(1)
    }

    fn read_sheet(xml: &str, shared: &[String]) -> Vec<Vec<String>> {
        let mut reader = Reader::from_str(xml);
        let mut buf = Vec::new();
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut row: Vec<String> = Vec::new();
        let mut column = 0usize;
        let mut cell_type = String::new();
        let mut value = String::new();
        let mut in_value = false;
        let mut in_cell = false;

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => match e.name().as_ref() {
                    b"row" => row.clear(),
                    b"c" => {
                        in_cell = true;
                        value.clear();
                        cell_type.clear();
                        column = row.len();
                        for attr in e.attributes().flatten() {
                            match attr.key.as_ref() {
                                b"r" => {
                                    column = Self::column_index(
                                        &String::from_utf8_lossy(&attr.value),
                                    );
                                }
                                b"t" => {
                                    cell_type = String::from_utf8_lossy(&attr.value).to_string();
                                }
                                _ => {}
                            }
                        }
                    }
                    // `v` holds numbers and shared-string indices, `t` inline strings.
                    b"v" | b"t" => in_value = in_cell,
                    _ => {}
                },
                Ok(Event::Text(ref e)) if in_value => {
                    value.push_str(&e.unescape().unwrap_or_default());
                }
                Ok(Event::End(ref e)) => match e.name().as_ref() {
                    b"v" | b"t" => in_value = false,
                    b"c" => {
                        in_cell = false;
                        let text = match cell_type.as_str() {
                            "s" => value
                                .trim()
                                .parse::<usize>()
                                .ok()
                                .and_then(|i| shared.get(i).cloned())
                                .unwrap_or_default(),
                            "inlineStr" | "str" => value.clone(),
                            // Numeric cells are exported as "1.0" by some
                            // producers; whole numbers read better as ids.
                            _ => normalize_number(&value),
                        };
                        if row.len() <= column {
                            row.resize(column + 1, String::new());
                        }
                        row[column] = text;
                    }
                    b"row" => rows.push(std::mem::take(&mut row)),
                    _ => {}
                },
                Ok(Event::Eof) => break,
                Err(_) => break,
                _ => {}
            }
            buf.clear();
        }

        rows
    }

    /// Map sheet names to their part paths inside the package.
    fn sheet_paths<R: Read + std::io::Seek>(
        archive: &mut ZipArchive<R>,
    ) -> ParserResult<Vec<(String, String)>> {
        let workbook = read_zip_entry(archive, "xl/workbook.xml")?;
        let rels = read_zip_entry(archive, "xl/_rels/workbook.xml.rels").unwrap_or_default();

        let mut targets: HashMap<String, String> = HashMap::new();
        let mut reader = Reader::from_str(&rels);
        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Empty(ref e)) | Ok(Event::Start(ref e))
                    if e.name().as_ref() == b"Relationship" =>
                {
                    let mut id = String::new();
                    let mut target = String::new();
                    for attr in e.attributes().flatten() {
                        match attr.key.as_ref() {
                            b"Id" => id = String::from_utf8_lossy(&attr.value).to_string(),
                            b"Target" => target = String::from_utf8_lossy(&attr.value).to_string(),
                            _ => {}
                        }
                    }
                    if !id.is_empty() && !target.is_empty() {
                        let target = target.trim_start_matches('/').to_string();
                        let path = if target.starts_with("xl/") {
                            target
                        } else {
                            format!("xl/{target}")
                        };
                        targets.insert(id, path);
                    }
                }
                Ok(Event::Eof) => break,
                Err(_) => break,
                _ => {}
            }
            buf.clear();
        }

        let mut sheets = Vec::new();
        let mut reader = Reader::from_str(&workbook);
        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Empty(ref e)) | Ok(Event::Start(ref e)) if e.name().as_ref() == b"sheet" => {
                    let mut name = String::new();
                    let mut rel = String::new();
                    for attr in e.attributes().flatten() {
                        match attr.key.as_ref() {
                            b"name" => name = String::from_utf8_lossy(&attr.value).to_string(),
                            b"r:id" | b"id" => rel = String::from_utf8_lossy(&attr.value).to_string(),
                            _ => {}
                        }
                    }
                    if let Some(path) = targets.get(&rel) {
                        sheets.push((name, path.clone()));
                    }
                }
                Ok(Event::Eof) => break,
                Err(_) => break,
                _ => {}
            }
            buf.clear();
        }

        if sheets.is_empty() {
            sheets.push(("Sheet1".to_string(), "xl/worksheets/sheet1.xml".to_string()));
        }

        Ok(sheets)
    }
}

fn read_zip_entry<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
) -> ParserResult<String> {
    let mut entry = archive.by_name(name)?;
    let mut content = String::new();
    entry.read_to_string(&mut content)?;
    Ok(content)
}

/// Render a numeric cell without a redundant fractional part.
fn normalize_number(value: &str) -> String {
    let trimmed = value.trim();
    match trimmed.parse::<f64>() {
        Ok(number) if number.fract() == 0.0 && number.abs() < 1e15 => {
            format!("{}", number as i64)
        }
        _ => trimmed.to_string(),
    }
}

fn xml_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Control characters other than tab/newline are illegal in XML.
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' && c != '\r' => {}
            _ => out.push(c),
        }
    }
    out
}

impl BilingualParser for XlsxParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        let mut parsed = self.parse_bytes(&data)?;
        parsed.metadata.original_file =
            path.file_name().map(|n| n.to_string_lossy().to_string());
        Ok(parsed)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let mut archive = ZipArchive::new(Cursor::new(data))?;

        let shared = read_zip_entry(&mut archive, "xl/sharedStrings.xml")
            .map(|xml| Self::read_shared_strings(&xml))
            .unwrap_or_default();

        let sheets = Self::sheet_paths(&mut archive)?;
        let (_, sheet_path) = match self.sheet {
            Some(ref wanted) => sheets
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
                .cloned()
                .ok_or_else(|| ParserError::InvalidFormat(format!("Sheet '{wanted}' not found")))?,
            None => sheets[0].clone(),
        };

        let sheet_xml = read_zip_entry(&mut archive, &sheet_path)?;
        let mut rows = Self::read_sheet(&sheet_xml, &shared);
        if rows.is_empty() {
            return Err(ParserError::InvalidFormat("Spreadsheet has no rows".to_string()));
        }

        let header = if Self::has_header(&rows[0]) {
            rows.remove(0)
        } else {
            Vec::new()
        };

        Ok(self.rows_to_parsed(rows, header))
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        let mut sheet = String::from(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        );

        let push_row = |sheet: &mut String, index: usize, cells: [&str; 4]| {
            sheet.push_str(&format!("<row r=\"{index}\">"));
            for (column, value) in cells.iter().enumerate() {
                let reference = format!("{}{}", (b'A' + column as u8) as char, index);
                sheet.push_str(&format!(
                    "<c r=\"{}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                    reference,
                    xml_escape(value)
                ));
            }
            sheet.push_str("</row>");
        };

        push_row(&mut sheet, 1, ["ID", "Source", "Target", "Context"]);
        for (offset, segment) in file.segments.iter().enumerate() {
            push_row(
                &mut sheet,
                offset + 2,
                [
                    segment.id.as_deref().unwrap_or(""),
                    &segment.source,
                    &segment.target,
                    segment.context.as_deref().unwrap_or(""),
                ],
            );
        }
        sheet.push_str("</sheetData></worksheet>");

        let output = std::fs::File::create(path)?;
        let mut zip = ZipWriter::new(output);
        let options = SimpleFileOptions::default();

        let parts: [(&str, &str); 4] = [
            (
                "[Content_Types].xml",
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
            ),
            (
                "_rels/.rels",
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
            ),
            (
                "xl/workbook.xml",
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Translation" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
        ];

        for (name, content) in parts {
            zip.start_file(name, options)
                .map_err(ParserError::Zip)?;
            zip.write_all(content.as_bytes())?;
        }

        zip.start_file("xl/worksheets/sheet1.xml", options)
            .map_err(ParserError::Zip)?;
        zip.write_all(sheet.as_bytes())?;
        zip.finish().map_err(ParserError::Zip)?;

        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["xlsx"]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_file() -> ParsedFile {
        ParsedFile {
            segments: vec![
                ParsedSegment {
                    id: Some("1".to_string()),
                    source: "I can't do that.".to_string(),
                    target: "それはできない。".to_string(),
                    target_present: true,
                    state: Some("translated".to_string()),
                    notes: vec![],
                    context: Some("TEXT, input.moon".to_string()),
                    max_length: None,
                    speaker: None,
                    properties: HashMap::new(),
                },
                ParsedSegment {
                    id: Some("2".to_string()),
                    source: "Tom & \"Jerry\" <ok>".to_string(),
                    target: String::new(),
                    target_present: false,
                    state: None,
                    notes: vec![],
                    context: None,
                    max_length: None,
                    speaker: None,
                    properties: HashMap::new(),
                },
            ],
            source_lang: None,
            target_lang: None,
            format: FileFormat::Xlsx,
            metadata: FileMetadata::default(),
        }
    }

    #[test]
    fn round_trips_through_a_written_workbook() {
        let parser = XlsxParser::new();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.xlsx");
        parser.write_file(&path, &sample_file()).unwrap();

        let parsed = parser.parse_file(&path).unwrap();
        assert_eq!(parsed.segments.len(), 2);
        assert_eq!(parsed.segments[0].id.as_deref(), Some("1"));
        assert_eq!(parsed.segments[0].target, "それはできない。");
        assert_eq!(parsed.segments[0].context.as_deref(), Some("TEXT, input.moon"));
        // XML-sensitive characters survive escaping.
        assert_eq!(parsed.segments[1].source, "Tom & \"Jerry\" <ok>");
        assert!(parsed.segments[1].target.is_empty());
        assert_eq!(parsed.segments[1].state, None);
    }

    #[test]
    fn resolves_language_named_columns() {
        let columns = XlsxParser::resolve_columns(&[
            "Line Number".to_string(),
            "Original Index".to_string(),
            "Tag".to_string(),
            "Info".to_string(),
            "English".to_string(),
            "Japanese".to_string(),
            "Tone".to_string(),
        ]);
        // "Original Index" wins over "Line Number".
        assert_eq!(columns.id, Some(1));
        assert_eq!(columns.source, Some(4));
        assert_eq!(columns.target, Some(5));
        assert_eq!(columns.context, Some(3));
        assert_eq!(columns.notes, vec![2, 6]);
    }

    #[test]
    fn falls_back_to_the_first_two_columns() {
        let columns = XlsxParser::resolve_columns(&["Foo".to_string(), "Bar".to_string()]);
        assert_eq!(columns.source, Some(0));
        assert_eq!(columns.target, Some(1));
        assert!(!XlsxParser::has_header(&["Foo".to_string(), "Bar".to_string()]));
        assert!(XlsxParser::has_header(&["English".to_string(), "Japanese".to_string()]));
    }

    #[test]
    fn reads_columns_beyond_z_and_skips_gaps() {
        let shared: Vec<String> = vec![];
        let xml = r#"<worksheet><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>a</t></is></c><c r="C1" t="inlineStr"><is><t>c</t></is></c><c r="AB1" t="inlineStr"><is><t>ab</t></is></c></row></sheetData></worksheet>"#;
        let rows = XlsxParser::read_sheet(xml, &shared);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0][0], "a");
        assert_eq!(rows[0][1], "");
        assert_eq!(rows[0][2], "c");
        assert_eq!(rows[0][27], "ab");
    }
}
