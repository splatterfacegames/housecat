//! Template-backed XLIFF export (1.2 and 2.0).
//!
//! Generic XLIFF documents are too structurally varied to regenerate safely:
//! groups, notes, context, extension namespaces, skeletons and headers would
//! all be dropped by a synthesized writer. Instead the imported document is
//! kept verbatim and only the bytes a translator may change are rewritten —
//! the inner text of each bound `<target>`, or a newly inserted `<target>`
//! where the source document had none.
//!
//! Segments bind to their units positionally; every bound source is decoded
//! with the same rules the streaming parser uses and compared against the
//! stored segment, so a drifted template or a mismatched project fails the
//! export instead of writing a corrupted file.
//!
//! Private to `xliff`: byte ranges are computed against the exact template the
//! exporter hands in, not a public patching API.

use std::io::Write;
use std::ops::Range;
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use tempfile::NamedTempFile;

use super::{ParsedFile, ParsedSegment, ParserError, ParserResult};

/// Inline elements the streaming parser serializes into segment text for
/// XLIFF 1.2.
const INLINE_V1: &[&str] = &["g", "x", "bx", "ex", "bpt", "ept", "ph", "it", "mrk"];
/// XLIFF 2.x inline codes.
const INLINE_V2: &[&str] = &["pc", "cp", "ph", "sc", "ec", "mrk", "sm", "em"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum XliffVersion {
    V1,
    V2,
}

/// A source/target pair captured from the document, bound to byte ranges.
#[derive(Debug)]
struct BoundUnit {
    /// Inner range of an existing `<target>` element.
    target_inner: Option<Range<usize>>,
    /// Full element range when `<target/>` is self-closing.
    target_outer: Option<Range<usize>>,
    /// Position where a missing `<target>` is inserted: immediately after the
    /// last `</seg-source>` (or `</source>`) the unit carried.
    target_insert_at: usize,
    /// Segment text exactly as the import parser produced it.
    decoded_source: String,
    decoded_target: String,
}

#[derive(Debug)]
struct Scanned {
    version: XliffVersion,
    units: Vec<BoundUnit>,
}

/// Whether `template` looks like an XLIFF document — the gate that keeps a
/// cross-format export (a PO template handed to the XLIFF writer, for
/// example) on the regenerating writer instead of failing the round trip.
pub(super) fn is_xliff_document(template: &str) -> bool {
    let mut reader = Reader::from_str(template);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                return e.name().as_ref() == b"xliff" || e.local_name().as_ref() == b"xliff";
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
    let scanned = scan_document(template)?;
    if scanned.units.len() != file.segments.len() {
        return Err(invalid(format!(
            "XLIFF template has {} bound units but the export carries {} segments",
            scanned.units.len(),
            file.segments.len()
        )));
    }

    let mut output = template.to_string();
    let mut replacements: Vec<(usize, usize, String)> = Vec::new();
    for (index, (bound, segment)) in scanned.units.iter().zip(file.segments.iter()).enumerate() {
        validate_segment_identity(index, bound, segment)?;
        if segment.target == bound.decoded_target {
            continue;
        }
        let rendered = render_annotated_fragment(&segment.target, scanned.version)?;
        if let Some(inner) = &bound.target_inner {
            replacements.push((inner.start, inner.end, rendered));
        } else if let Some(outer) = &bound.target_outer {
            let raw_tag = template
                .get(outer.clone())
                .ok_or_else(|| invalid("invalid XLIFF target anchor"))?;
            let open = raw_tag
                .strip_suffix("/>")
                .ok_or_else(|| invalid("malformed self-closing XLIFF target"))?;
            replacements.push((outer.start, outer.end, format!("{open}>{rendered}</target>")));
        } else {
            replacements.push((
                bound.target_insert_at,
                bound.target_insert_at,
                format!("<target>{rendered}</target>"),
            ));
        }
    }

    replacements.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
    for (start, end, replacement) in &replacements {
        output.replace_range(*start..*end, replacement);
    }
    validate_output(&output, &scanned, file)?;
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
    bound: &BoundUnit,
    segment: &ParsedSegment,
) -> ParserResult<()> {
    if segment.source != bound.decoded_source {
        return Err(invalid(format!(
            "XLIFF source drift at bound unit {index}: the stored segment no longer \
             matches the imported document"
        )));
    }
    Ok(())
}

/// Re-scan the produced bytes and prove nothing outside the targets moved.
fn validate_output(output: &str, before: &Scanned, file: &ParsedFile) -> ParserResult<()> {
    let after = scan_document(output)?;
    if after.version != before.version || after.units.len() != before.units.len() {
        return Err(invalid("validated XLIFF output changed document structure"));
    }
    for (index, (before_unit, after_unit)) in
        before.units.iter().zip(after.units.iter()).enumerate()
    {
        if after_unit.decoded_source != before_unit.decoded_source {
            return Err(invalid(format!(
                "validated XLIFF output changed source of bound unit {index}"
            )));
        }
        if after_unit.decoded_target != file.segments[index].target {
            return Err(invalid(format!(
                "validated XLIFF output target mismatch at bound unit {index}"
            )));
        }
    }
    Ok(())
}

fn scan_document(content: &str) -> ParserResult<Scanned> {
    let mut reader = Reader::from_str(content);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();

    let mut version = None;
    // Elements currently open inside a unit; a skipped subtree (XLIFF 1.2
    // `<alttran>`) counts opens until balanced.
    let mut skip_depth = 0usize;
    let mut in_unit = false;
    // XLIFF 2.0 `<segment>` inside a `<unit>` (`<ignorable>` carries no
    // translatable content, matching the streaming parser).
    let mut in_segment = false;
    // Inner start and whether this is a target, for the open source/target.
    let mut container: Option<(usize, bool)> = None;
    let mut current_source: Option<Range<usize>> = None;
    let mut current_target_inner: Option<Range<usize>> = None;
    let mut current_target_outer: Option<Range<usize>> = None;
    let mut last_source_close = 0usize;
    let mut units = Vec::new();

    loop {
        let event_start = reader.buffer_position() as usize;
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = e.name().as_ref().to_vec();
                let local = local_name(&name);
                if skip_depth > 0 {
                    skip_depth += 1;
                } else if version.is_none() && local == b"xliff" {
                    version = Some(detect_version(e));
                } else if version == Some(XliffVersion::V1) && in_unit && local == b"alttran" {
                    skip_depth = 1;
                } else if version == Some(XliffVersion::V1) && local == b"trans-unit" {
                    if in_unit {
                        return Err(invalid("nested XLIFF trans-unit elements are unsupported"));
                    }
                    in_unit = true;
                    current_source = None;
                    current_target_inner = None;
                    current_target_outer = None;
                    last_source_close = 0;
                } else if version == Some(XliffVersion::V2) && local == b"unit" {
                    if in_unit {
                        return Err(invalid("nested XLIFF unit elements are unsupported"));
                    }
                    in_unit = true;
                } else if version == Some(XliffVersion::V2) && in_unit && local == b"segment" {
                    if in_segment {
                        return Err(invalid("nested XLIFF segment elements are unsupported"));
                    }
                    in_segment = true;
                    current_source = None;
                    current_target_inner = None;
                    current_target_outer = None;
                    last_source_close = 0;
                } else if container.is_none()
                    && content_area(version, in_unit, in_segment)
                    && (local == b"source" || local == b"seg-source")
                {
                    container = Some((reader.buffer_position() as usize, false));
                } else if container.is_none()
                    && content_area(version, in_unit, in_segment)
                    && local == b"target"
                {
                    container = Some((reader.buffer_position() as usize, true));
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name = e.name().as_ref().to_vec();
                let local = local_name(&name);
                if skip_depth == 0
                    && container.is_none()
                    && content_area(version, in_unit, in_segment)
                    && local == b"target"
                {
                    current_target_outer = Some(event_start..reader.buffer_position() as usize);
                }
            }
            Ok(Event::End(ref e)) => {
                let name = e.name().as_ref().to_vec();
                let local = local_name(&name);
                if skip_depth > 0 {
                    skip_depth -= 1;
                } else if container.is_some()
                    && (local == b"source" || local == b"seg-source" || local == b"target")
                {
                    let (inner_start, is_target) = container.take().unwrap();
                    let inner = inner_start..event_start;
                    if is_target {
                        current_target_inner = Some(inner);
                        current_target_outer = None;
                    } else {
                        if local == b"source" && current_source.is_none() {
                            current_source = Some(inner);
                        }
                        last_source_close = reader.buffer_position() as usize;
                    }
                } else if version == Some(XliffVersion::V1) && local == b"trans-unit" {
                    in_unit = false;
                    finish_unit(
                        content,
                        version.unwrap(),
                        &mut units,
                        &mut current_source,
                        &mut current_target_inner,
                        &mut current_target_outer,
                        last_source_close,
                    )?;
                } else if version == Some(XliffVersion::V2)
                    && in_segment
                    && local == b"segment"
                {
                    in_segment = false;
                    finish_unit(
                        content,
                        version.unwrap(),
                        &mut units,
                        &mut current_source,
                        &mut current_target_inner,
                        &mut current_target_outer,
                        last_source_close,
                    )?;
                } else if version == Some(XliffVersion::V2) && local == b"unit" {
                    in_unit = false;
                }
            }
            Ok(Event::Eof) => break,
            Err(error) => {
                return Err(ParserError::Xml(format!(
                    "XLIFF XML error at byte {event_start}: {error}"
                )))
            }
            _ => {}
        }
        buf.clear();
    }

    let version = version.ok_or_else(|| invalid("missing XLIFF root element"))?;
    if in_unit || in_segment || container.is_some() {
        return Err(invalid("unclosed XLIFF structural element"));
    }
    if units.is_empty() {
        return Err(invalid("XLIFF document contains no bound translation units"));
    }
    Ok(Scanned { version, units })
}

fn finish_unit(
    content: &str,
    version: XliffVersion,
    units: &mut Vec<BoundUnit>,
    current_source: &mut Option<Range<usize>>,
    current_target_inner: &mut Option<Range<usize>>,
    current_target_outer: &mut Option<Range<usize>>,
    last_source_close: usize,
) -> ParserResult<()> {
    let Some(source_inner) = current_source.take() else {
        return Ok(());
    };
    let decoded_source = decode_annotated(&content[source_inner.clone()], version)?;
    // Mirror the streaming parser: units with an empty source produce no
    // segment at all.
    if decoded_source.is_empty() {
        return Ok(());
    }
    let target_inner = current_target_inner.take();
    let decoded_target = target_inner
        .as_ref()
        .map(|inner| decode_annotated(&content[inner.clone()], version))
        .transpose()?
        .unwrap_or_default();
    units.push(BoundUnit {
        target_inner,
        target_outer: current_target_outer.take(),
        target_insert_at: last_source_close,
        decoded_source,
        decoded_target,
    });
    Ok(())
}

/// Whether the scanner is inside the content-carrying part of a unit — a
/// `trans-unit` for 1.2, a `segment` for 2.0.
fn content_area(version: Option<XliffVersion>, in_unit: bool, in_segment: bool) -> bool {
    match version {
        Some(XliffVersion::V1) => in_unit,
        Some(XliffVersion::V2) => in_unit && in_segment,
        None => false,
    }
}

fn local_name(name: &[u8]) -> &[u8] {
    name.iter()
        .rposition(|byte| *byte == b':')
        .map(|position| &name[position + 1..])
        .unwrap_or(name)
}

fn detect_version(element: &quick_xml::events::BytesStart<'_>) -> XliffVersion {
    for attribute in element.attributes().flatten() {
        if local_name(attribute.key.as_ref()) == b"version"
            && attribute.value.as_ref().starts_with(b"2")
        {
            return XliffVersion::V2;
        }
    }
    XliffVersion::V1
}

fn inline_names(version: XliffVersion) -> &'static [&'static str] {
    match version {
        XliffVersion::V1 => INLINE_V1,
        XliffVersion::V2 => INLINE_V2,
    }
}

/// Decode inner XML into the exact segment-text representation the streaming
/// parser produces: character data unescaped, known inline elements
/// re-serialized as `<name attr="v">`, `</name>` or `<name attr="v"/>` with
/// attributes in document order and raw (still-escaped) values, and every
/// other construct contributing only its text content.
fn decode_annotated(raw: &str, version: XliffVersion) -> ParserResult<String> {
    let inline = inline_names(version);
    let wrapped = format!("<root>{raw}</root>");
    let mut reader = Reader::from_str(&wrapped);
    reader.config_mut().trim_text(false);
    let mut output = String::new();
    let mut depth = 0usize;
    loop {
        match reader.read_event() {
            Ok(Event::Start(element)) => {
                if depth > 0 {
                    let name = element.name().as_ref().to_vec();
                    if inline.contains(&String::from_utf8_lossy(&name).as_ref()) {
                        push_start_tag(&mut output, &element, false);
                    }
                }
                depth += 1;
            }
            Ok(Event::Empty(element)) => {
                if depth > 0 {
                    let name = element.name().as_ref().to_vec();
                    if inline.contains(&String::from_utf8_lossy(&name).as_ref()) {
                        push_start_tag(&mut output, &element, true);
                    }
                }
            }
            Ok(Event::End(element)) => {
                depth = depth.saturating_sub(1);
                if depth > 0 {
                    let name = element.name().as_ref().to_vec();
                    if inline.contains(&String::from_utf8_lossy(&name).as_ref()) {
                        output.push_str("</");
                        output.push_str(&String::from_utf8_lossy(&name));
                        output.push('>');
                    }
                }
            }
            Ok(Event::Text(text)) => {
                if depth > 0 {
                    output.push_str(&text.unescape().unwrap_or_default());
                }
            }
            Ok(Event::CData(text)) => {
                if depth > 0 {
                    output.push_str(&String::from_utf8_lossy(text.as_ref()));
                }
            }
            Ok(Event::Eof) => break,
            Err(error) => {
                return Err(ParserError::Xml(format!(
                    "XLIFF fragment decode error: {error}"
                )))
            }
            _ => {}
        }
    }
    Ok(output)
}

/// Serialize an element exactly like the streaming parser does when it
/// captures an inline tag: `<name k="v">` or `<name k="v"/>`, attributes in
/// document order with raw values and double quotes.
fn push_start_tag(
    output: &mut String,
    element: &quick_xml::events::BytesStart<'_>,
    self_closing: bool,
) {
    output.push('<');
    output.push_str(&String::from_utf8_lossy(element.name().as_ref()));
    for attribute in element.attributes().flatten() {
        output.push(' ');
        output.push_str(&String::from_utf8_lossy(attribute.key.as_ref()));
        output.push_str("=\"");
        output.push_str(&String::from_utf8_lossy(&attribute.value));
        output.push('"');
    }
    output.push_str(if self_closing { "/>" } else { ">" });
}

/// Render an edited target as XML: tokens spelling a known inline element go
/// through verbatim so placeholders survive as markup; everything else is
/// escaped text, so a stray `<` becomes literal `&lt;` instead of breaking the
/// document. The result is then validated for well-formedness.
fn render_annotated_fragment(value: &str, version: XliffVersion) -> ParserResult<String> {
    let inline = inline_names(version);
    let mut output = String::with_capacity(value.len());
    let mut cursor = 0;
    while cursor < value.len() {
        let Some(relative) = value[cursor..].find('<') else {
            output.push_str(&escape_xml_text(&value[cursor..]));
            break;
        };
        let open = cursor + relative;
        output.push_str(&escape_xml_text(&value[cursor..open]));
        let Some(close) = find_tag_end(value, open) else {
            output.push_str(&escape_xml_text(&value[open..]));
            break;
        };
        let token = &value[open..=close];
        let name = lexical_tag_name(token)
            .ok_or_else(|| invalid("malformed XLIFF inline tag in edited target"))?;
        if inline.contains(&name.trim_start_matches('/')) {
            output.push_str(token);
        } else {
            output.push_str(&escape_xml_text(token));
        }
        cursor = close + 1;
    }
    decode_annotated(&output, version).map_err(|error| {
        ParserError::InvalidFormat(format!(
            "edited XLIFF target is not well-formed markup: {error}"
        ))
    })?;
    Ok(output)
}

fn find_tag_end(value: &str, open: usize) -> Option<usize> {
    let mut quote = None;
    for (relative, character) in value[open + 1..].char_indices() {
        match (quote, character) {
            (None, '\'' | '"') => quote = Some(character),
            (Some(active), value) if active == value => quote = None,
            (None, '>') => return Some(open + 1 + relative),
            _ => {}
        }
    }
    None
}

fn lexical_tag_name(token: &str) -> Option<&str> {
    let body = token.strip_prefix('<')?.strip_suffix('>')?.trim();
    let body = body.strip_suffix('/').unwrap_or(body).trim_end();
    let body = body.strip_prefix('/').unwrap_or(body).trim_start();
    let end = body
        .find(|character: char| character.is_whitespace())
        .unwrap_or(body.len());
    let name = &body[..end];
    if name.is_empty() || name.starts_with('!') || name.starts_with('?') {
        None
    } else {
        Some(name)
    }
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
