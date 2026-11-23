//! Template-backed RESX export.
//!
//! A real `.resx` file carries schema declarations, assembly-qualified header
//! readers/writers, design-time metadata and non-string `<data>` resources
//! (images, icons, typed blobs) that the streaming parser deliberately skips.
//! Regenerating the document would drop all of it, so export instead patches
//! the imported file in place: only the inner text of each bound `<value>` is
//! rewritten, and only when the segment carries a translation.
//!
//! Bound entries are the same ones the import parser accepts: `<data>`
//! elements without `type`/`mimetype` whose value is non-blank. Positional
//! binding plus a decoded-source equality check means a drifted template or a
//! mismatched project fails the export instead of producing a corrupted file.

use std::io::Write;
use std::ops::Range;
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use tempfile::NamedTempFile;

use super::{ParsedFile, ParsedSegment, ParserError, ParserResult};

/// Byte-range binding for one string resource.
#[derive(Debug)]
struct BoundData {
    name: Option<String>,
    /// Inner range of the `<value>` element.
    value_inner: Range<usize>,
    /// Value text exactly as the import parser produced it.
    decoded_source: String,
}

/// Whether `template` looks like a RESX document — the gate keeping a
/// cross-format export on the regenerating writer.
pub(super) fn is_resx_document(template: &str) -> bool {
    let mut reader = Reader::from_str(template);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                return e.local_name().as_ref() == b"root";
            }
            Ok(Event::Eof) => return false,
            Ok(_) => {}
            Err(_) => return false,
        }
        buf.clear();
    }
}

/// Drop a UTF-8 BOM before position-sensitive scanning: quick-xml skips the
/// mark without counting it, so byte ranges captured against the stripped
/// body stay aligned with the string they index.
fn strip_bom(content: &str) -> &str {
    content.strip_prefix('\u{feff}').unwrap_or(content)
}

pub(super) fn write_file(path: &Path, file: &ParsedFile, template: &str) -> ParserResult<()> {
    let bom = template.starts_with('\u{feff}');
    let template = strip_bom(template);
    let bound = scan_document(template)?;
    if bound.len() != file.segments.len() {
        return Err(invalid(format!(
            "RESX template has {} bound resources but the export carries {} segments",
            bound.len(),
            file.segments.len()
        )));
    }

    let mut output = template.to_string();
    let mut replacements: Vec<(usize, usize, String)> = Vec::new();
    for (index, (entry, segment)) in bound.iter().zip(file.segments.iter()).enumerate() {
        validate_segment_identity(index, entry, segment)?;
        // Untranslated segments keep the imported bytes verbatim — the export
        // contract for RESX is that the source string stands in for a missing
        // translation, and the document already contains it.
        if !segment.target_present || segment.target == entry.decoded_source {
            continue;
        }
        replacements.push((
            entry.value_inner.start,
            entry.value_inner.end,
            escape_xml_text(&segment.target),
        ));
    }

    replacements.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
    for (start, end, replacement) in &replacements {
        output.replace_range(*start..*end, replacement);
    }
    validate_output(template, &output, &bound, file)?;
    if bom {
        let mut bytes = Vec::with_capacity(output.len() + 3);
        bytes.extend_from_slice("\u{feff}".as_bytes());
        bytes.extend_from_slice(output.as_bytes());
        return publish_atomically(path, &bytes);
    }
    publish_atomically(path, output.as_bytes())
}

fn validate_segment_identity(
    index: usize,
    entry: &BoundData,
    segment: &ParsedSegment,
) -> ParserResult<()> {
    if segment.source != entry.decoded_source {
        return Err(invalid(format!(
            "RESX source drift at bound entry {index}: the stored segment no \
             longer matches the imported document"
        )));
    }
    if let Some(name) = &entry.name {
        let segment_name = segment.id.as_deref().or(segment.context.as_deref());
        if let Some(segment_name) = segment_name {
            if segment_name != name {
                return Err(invalid(format!(
                    "RESX name drift at bound entry {index}: template carries \
                     \"{name}\" but the segment carries \"{segment_name}\""
                )));
            }
        }
    }
    Ok(())
}

/// Re-scan the produced bytes and prove only the intended values changed.
///
/// Both documents are scanned with empty values kept: a translation the
/// translator deliberately cleared is written as `<value></value>`, which the
/// import scan would skip, and skipping it here would make a correct export
/// look like a resource had disappeared.
fn validate_output(
    template: &str,
    output: &str,
    bound: &[BoundData],
    file: &ParsedFile,
) -> ParserResult<()> {
    let before = scan_entries(template, true)?;
    let after = scan_entries(output, true)?;
    if after.len() != before.len() {
        return Err(invalid("validated RESX output changed resource structure"));
    }
    for (index, (before_entry, after_entry)) in before.iter().zip(after.iter()).enumerate() {
        if after_entry.name != before_entry.name {
            return Err(invalid(format!(
                "validated RESX output changed resource name at entry {index}"
            )));
        }
        if after_entry.decoded_source != before_entry.decoded_source {
            // The only legitimate change is a replaced translation on a bound
            // entry whose segment carries a target.
            let segment = bound
                .iter()
                .position(|entry| entry.value_inner.start == before_entry.value_inner.start)
                .map(|bound_index| &file.segments[bound_index]);
            let intended = segment.is_some_and(|segment| {
                segment.target_present && after_entry.decoded_source == segment.target
            });
            if !intended {
                return Err(invalid(format!(
                    "validated RESX output value mismatch at entry {index}"
                )));
            }
        }
    }
    Ok(())
}

/// The translatable entries of a document: the import scan.
fn scan_document(content: &str) -> ParserResult<Vec<BoundData>> {
    scan_entries(content, false)
}

fn scan_entries(content: &str, keep_empty: bool) -> ParserResult<Vec<BoundData>> {
    let mut reader = Reader::from_str(content);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();

    let mut in_data = false;
    let mut data_has_typed_payload = false;
    let mut data_name: Option<String> = None;
    // Inner-start position of the open <value>/<comment> container.
    let mut container: Option<(usize, bool)> = None; // (inner_start, is_value)
    let mut value_inner: Option<Range<usize>> = None;
    let mut bound = Vec::new();

    loop {
        let event_start = reader.buffer_position() as usize;
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = e.name().as_ref().to_vec();
                let local = local_name(&name);
                if local == b"data" {
                    in_data = true;
                    data_has_typed_payload = false;
                    data_name = None;
                    value_inner = None;
                    for attribute in e.attributes().flatten() {
                        match local_name(attribute.key.as_ref()) {
                            b"name" => {
                                data_name = Some(
                                    String::from_utf8_lossy(&attribute.value).to_string(),
                                );
                            }
                            b"type" | b"mimetype" => data_has_typed_payload = true,
                            _ => {}
                        }
                    }
                } else if in_data && container.is_none() && local == b"value" {
                    container = Some((reader.buffer_position() as usize, true));
                }
            }
            Ok(Event::End(ref e)) => {
                let name = e.name().as_ref().to_vec();
                let local = local_name(&name);
                if container.is_some() && local == b"value" {
                    let (inner_start, _) = container.take().unwrap();
                    value_inner = Some(inner_start..event_start);
                } else if local == b"data" {
                    in_data = false;
                    if !data_has_typed_payload && data_name.is_some() {
                        if let Some(inner) = value_inner.take() {
                            let decoded_source = decode_text(&content[inner.clone()])?;
                            if keep_empty || !decoded_source.trim().is_empty() {
                                bound.push(BoundData {
                                    name: data_name.take(),
                                    value_inner: inner,
                                    decoded_source,
                                });
                            }
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(error) => {
                return Err(ParserError::Xml(format!(
                    "RESX XML error at byte {event_start}: {error}"
                )))
            }
            _ => {}
        }
        buf.clear();
    }

    if in_data || container.is_some() {
        return Err(invalid("unclosed RESX data element"));
    }
    Ok(bound)
}

/// Decode `<value>` inner text the way the import parser does: text runs
/// unescaped, CDATA literal.
fn decode_text(raw: &str) -> ParserResult<String> {
    let wrapped = format!("<root>{raw}</root>");
    let mut reader = Reader::from_str(&wrapped);
    reader.config_mut().trim_text(false);
    let mut output = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Text(text)) => output.push_str(&text.unescape().unwrap_or_default()),
            Ok(Event::CData(text)) => {
                output.push_str(&String::from_utf8_lossy(text.as_ref()));
            }
            Ok(Event::Eof) => break,
            Err(error) => {
                return Err(ParserError::Xml(format!(
                    "RESX fragment decode error: {error}"
                )))
            }
            _ => {}
        }
    }
    Ok(output)
}

fn local_name(name: &[u8]) -> &[u8] {
    name.iter()
        .rposition(|byte| *byte == b':')
        .map(|position| &name[position + 1..])
        .unwrap_or(name)
}

fn escape_xml_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn publish_atomically(path: &Path, bytes: &[u8]) -> ParserResult<()> {
    let parent = path
        .parent()
        .filter(|value| !value.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut staging = NamedTempFile::new_in(parent)?;
    staging.write_all(bytes)?;
    staging.flush()?;
    staging.as_file().sync_all()?;
    staging
        .persist(path)
        .map_err(|error| ParserError::Io(error.error))?;
    Ok(())
}

fn invalid(message: impl Into<String>) -> ParserError {
    ParserError::InvalidFormat(message.into())
}
