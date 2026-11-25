//! Scoped, template-backed SDLXLIFF preservation support.
//!
//! This module is private to `sdlxliff`: its JSON binding is a compatibility
//! envelope for the existing `ParsedSegment::properties` persistence path, not
//! a public mutation identity.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::ops::Range;
use std::path::Path;

use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;
use quick_xml::reader::{NsReader, Reader};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use super::super::{FileMetadata, ParsedFile, ParsedSegment, ParserError, ParserResult};
use crate::models::FileFormat;

const XLIFF_NS: &[u8] = b"urn:oasis:names:tc:xliff:document:1.2";
const SDL_NS: &[u8] = b"http://sdl.com/FileTypes/SdlXliff/1.0";
pub(super) const BINDING_KEY: &str = "housecat:sdl-binding:v1";
pub(super) const FILE_IDENTITY_KEY: &str = "housecat:sdl-file-identity:v1";

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SdlUnitKeyV1 {
    file_original: String,
    trans_unit_id: String,
    mrk_mid: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SdlBindingV1 {
    schema_version: u8,
    key: SdlUnitKeyV1,
    source_sha256: String,
    target_sha256: String,
    source: String,
    target: String,
    locked: bool,
    state: Option<String>,
    notes: Vec<String>,
    origin: Option<String>,
    percent: Option<String>,
    origin_system: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SdlFileIdentityV1 {
    schema_version: u8,
    pub(super) source_lang: Option<String>,
    pub(super) target_lang: Option<String>,
    pub(super) original_file: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct SdlSegmentDefinition {
    confirmation: Option<String>,
    origin: Option<String>,
    percent: Option<String>,
    origin_system: Option<String>,
    locked: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContainerKind {
    Source,
    SegSource,
    Target,
}

#[derive(Debug, Clone)]
struct ContainerCapture {
    kind: ContainerKind,
    inner_start: usize,
    state: Option<String>,
    has_segment_markers: bool,
}

#[derive(Debug, Clone)]
struct MarkerCapture {
    mid: String,
    inner_start: usize,
    nested_mrk_depth: usize,
}

#[derive(Debug, Clone)]
struct ContentCapture {
    mid: Option<String>,
    inner: Range<usize>,
    state: Option<String>,
    self_closing: bool,
}

#[derive(Debug, Clone)]
struct UnitCapture {
    file_original: String,
    trans_unit_id: String,
    translate_locked: bool,
    definitions: HashMap<String, SdlSegmentDefinition>,
    source: Vec<ContentCapture>,
    seg_source: Vec<ContentCapture>,
    target: Vec<ContentCapture>,
    notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InlineCode {
    kind: InlineCodeKind,
    name: String,
    id: String,
    pair_id: Option<String>,
    attributes: Vec<(String, String)>,
    native_payload: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InlineCodeKind {
    Start,
    End,
    Standalone,
    PairStart,
    PairEnd,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InlineGraph {
    codes: Vec<InlineCode>,
    editable: bool,
    /// The opening tags of the Trados comment markers
    /// (`<mrk mtype="x-sdl-comment" sdl:cid="...">`), outermost first. They
    /// annotate text rather than code it, so they are not codes and do not
    /// stop an edit; see [`keep_comments`].
    comments: Vec<String>,
}

#[derive(Debug)]
struct InlineFrame {
    name: String,
    id: String,
    code_index: usize,
    native_payload: Option<String>,
}

#[derive(Debug, Clone)]
struct BoundSegment {
    binding: SdlBindingV1,
    source_inner: Range<usize>,
    target_inner: Range<usize>,
    source_graph: InlineGraph,
    target_graph: InlineGraph,
    target_self_closing: bool,
}

#[derive(Debug, Clone)]
struct ScannedDocument {
    source_lang: Option<String>,
    target_lang: Option<String>,
    first_original: Option<String>,
    segments: Vec<BoundSegment>,
}

pub(super) fn parse_document(content: &str) -> ParserResult<ParsedFile> {
    let scanned = scan_document(strip_bom(content))?;
    let file_identity = scanned.file_identity()?;
    let mut segments = Vec::with_capacity(scanned.segments.len());
    for bound in scanned.segments {
        let binding_json = serde_json::to_string(&bound.binding).map_err(|error| {
            ParserError::InvalidFormat(format!(
                "SDLXLIFF preservation binding serialization failed: {error}"
            ))
        })?;
        let mut properties = HashMap::new();
        properties.insert(BINDING_KEY.to_string(), binding_json);
        if let Some(origin) = &bound.binding.origin {
            properties.insert("sdl:origin".to_string(), origin.clone());
        }
        if let Some(percent) = &bound.binding.percent {
            properties.insert("sdl:percent".to_string(), percent.clone());
        }
        if let Some(origin_system) = &bound.binding.origin_system {
            properties.insert("sdl:origin-system".to_string(), origin_system.clone());
        }
        properties.insert("sdl:locked".to_string(), bound.binding.locked.to_string());

        segments.push(ParsedSegment {
            id: bound
                .binding
                .key
                .mrk_mid
                .clone()
                .or_else(|| Some(bound.binding.key.trans_unit_id.clone())),
            source: bound.binding.source.clone(),
            // Import lift: an empty <mrk> target is absent; the binding stays metadata.
            target_present: !bound.binding.target.is_empty(),
            target: bound.binding.target.clone(),
            state: bound.binding.state.clone(),
            notes: bound.binding.notes.clone(),
            context: None,
            max_length: None,
            speaker: None,
            properties,
        });
    }

    let mut metadata = FileMetadata::default();
    metadata.original_file = Some(file_identity.original_file.clone());
    metadata.properties.insert(
        FILE_IDENTITY_KEY.to_string(),
        serde_json::to_string(&file_identity).map_err(|error| {
            invalid(format!(
                "SDLXLIFF file identity serialization failed: {error}"
            ))
        })?,
    );
    Ok(ParsedFile {
        segments,
        source_lang: file_identity.source_lang,
        target_lang: file_identity.target_lang,
        format: FileFormat::SdlXliff,
        metadata,
    })
}

pub(super) fn write_file(path: &Path, file: &ParsedFile, template: &str) -> ParserResult<()> {
    // The XML lexer does not count a UTF-8 BOM in reported byte positions, so
    // every captured range indexes the BOM-less body. The template keeps its
    // BOM, and the export puts it back.
    let bom = template.starts_with('\u{feff}');
    let template = strip_bom(template);
    let scanned = scan_document(template)?;
    validate_persisted_file_identity(file, &scanned)?;
    validate_file_metadata(file, &scanned)?;
    if file.segments.len() != scanned.segments.len() {
        return Err(invalid(format!(
            "SDLXLIFF binding count mismatch: template has {}, export has {}",
            scanned.segments.len(),
            file.segments.len()
        )));
    }

    let mut by_key = HashMap::with_capacity(scanned.segments.len());
    for (index, bound) in scanned.segments.iter().enumerate() {
        if by_key.insert(bound.binding.key.clone(), index).is_some() {
            return Err(invalid(format!(
                "ambiguous SDLXLIFF binding {}",
                describe_key(&bound.binding.key)
            )));
        }
    }

    let mut seen = HashSet::with_capacity(file.segments.len());
    let mut replacements = Vec::new();
    let mut expected_targets = HashMap::new();
    for segment in &file.segments {
        let bound_index = resolve_segment_binding(segment, &scanned, &by_key)?;
        if !seen.insert(bound_index) {
            return Err(invalid(format!(
                "multiple exported segments resolve to {}",
                describe_key(&scanned.segments[bound_index].binding.key)
            )));
        }
        let bound = &scanned.segments[bound_index];
        validate_unchanged_fields(segment, bound, template)?;
        if segment.target == bound.binding.target {
            expected_targets.insert(bound.binding.key.clone(), bound.binding.target.clone());
            continue;
        }
        if bound.binding.locked {
            return Err(ParserError::Unsupported(format!(
                "SDLXLIFF target {} is locked",
                describe_key(&bound.binding.key)
            )));
        }
        if bound.target_self_closing {
            return Err(ParserError::Unsupported(format!(
                "filling a self-closing SDLXLIFF target is unsupported for {}",
                describe_key(&bound.binding.key)
            )));
        }
        let rendered = render_annotated_fragment(&segment.target)?;
        let candidate = analyze_fragment(&rendered)?;
        validate_inline_edit(bound, &candidate, &segment.target)?;
        let (rendered, wrapped) = keep_comments(&bound.target_graph, &candidate, rendered);
        let expected = if wrapped { decode_fragment(&rendered)? } else { segment.target.clone() };
        expected_targets.insert(bound.binding.key.clone(), expected);
        replacements.push((bound.target_inner.start, bound.target_inner.end, rendered));
    }

    if seen.len() != scanned.segments.len() {
        let missing = scanned
            .segments
            .iter()
            .enumerate()
            .find(|(index, _)| !seen.contains(index))
            .map(|(_, bound)| describe_key(&bound.binding.key))
            .unwrap_or_else(|| "unknown".to_string());
        return Err(invalid(format!(
            "SDLXLIFF export is missing bound segment {missing}"
        )));
    }

    let no_op = replacements.is_empty();
    let mut output = template.to_string();
    replacements.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
    for (start, end, replacement) in replacements {
        output.replace_range(start..end, &replacement);
    }
    validate_output(template, &output, &scanned, &expected_targets, no_op)?;
    if bom {
        let mut bytes = Vec::with_capacity(output.len() + 3);
        bytes.extend_from_slice("\u{feff}".as_bytes());
        bytes.extend_from_slice(output.as_bytes());
        return publish_atomically(path, &bytes);
    }
    publish_atomically(path, output.as_bytes())
}

pub(super) fn restore_file_identity(
    properties: &HashMap<String, String>,
) -> ParserResult<SdlFileIdentityV1> {
    if let Some(raw) = properties.get(FILE_IDENTITY_KEY) {
        return decode_file_identity(raw);
    }
    let template = properties
        .get(super::super::SOURCE_TEMPLATE_KEY)
        .filter(|template| !template.is_empty())
        .ok_or_else(|| {
            invalid(
                "SDLXLIFF database projection requires preserved file identity or source template",
            )
        })?;
    scan_document(strip_bom(template))?.file_identity()
}

impl ScannedDocument {
    fn file_identity(&self) -> ParserResult<SdlFileIdentityV1> {
        Ok(SdlFileIdentityV1 {
            schema_version: 1,
            source_lang: self.source_lang.clone(),
            target_lang: self.target_lang.clone(),
            original_file: self
                .first_original
                .clone()
                .ok_or_else(|| invalid("SDLXLIFF document has no file original identity"))?,
        })
    }
}

fn decode_file_identity(raw: &str) -> ParserResult<SdlFileIdentityV1> {
    let identity: SdlFileIdentityV1 = serde_json::from_str(raw)
        .map_err(|error| invalid(format!("invalid SDLXLIFF file identity JSON: {error}")))?;
    if identity.schema_version != 1 {
        return Err(invalid(format!(
            "unsupported SDLXLIFF file identity schema {}",
            identity.schema_version
        )));
    }
    Ok(identity)
}

fn validate_persisted_file_identity(
    file: &ParsedFile,
    scanned: &ScannedDocument,
) -> ParserResult<()> {
    let Some(raw) = file.metadata.properties.get(FILE_IDENTITY_KEY) else {
        return Ok(());
    };
    let persisted = decode_file_identity(raw)?;
    if persisted != scanned.file_identity()? {
        return Err(invalid(
            "SDLXLIFF preserved file identity no longer matches source template",
        ));
    }
    Ok(())
}

fn validate_xml_document(content: &str) -> ParserResult<()> {
    // Validation must not impose a smaller document limit than HouseCat's
    // existing import path. DTDs and external entity resolution stay disabled,
    // so this parser performs no filesystem or network access.
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: u32::MAX,
        entity_resolver: None,
    };
    let document = roxmltree::Document::parse_with_options(content, options).map_err(|error| {
        ParserError::Xml(format!("strict SDLXLIFF XML validation failed: {error}"))
    })?;
    if document.descendants().any(|node| {
        node.pi()
            .is_some_and(|pi| pi.target.eq_ignore_ascii_case("xml"))
    }) {
        return Err(ParserError::Xml(
            "strict SDLXLIFF XML validation rejected reserved processing-instruction target XML"
                .to_string(),
        ));
    }
    Ok(())
}

/// Drop a UTF-8 BOM before position-sensitive scanning: quick-xml skips the
/// mark without counting it, so byte ranges captured against the stripped
/// body stay aligned with the string they index.
fn strip_bom(content: &str) -> &str {
    content.strip_prefix('\u{feff}').unwrap_or(content)
}

fn scan_document(content: &str) -> ParserResult<ScannedDocument> {
    validate_xml_document(content)?;
    let mut reader = NsReader::from_str(content);
    reader.config_mut().trim_text(false);

    let mut source_lang = None;
    let mut target_lang = None;
    let mut first_original = None;
    let mut current_file: Option<String> = None;
    let mut current_unit: Option<UnitCapture> = None;
    let mut current_container: Option<ContainerCapture> = None;
    let mut current_marker: Option<MarkerCapture> = None;
    let mut note_start: Option<usize> = None;
    let mut units = Vec::new();
    let mut saw_root = false;
    let mut file_originals = HashSet::new();
    let mut unit_identities = HashSet::new();

    loop {
        let event_start = reader.buffer_position() as usize;
        let (resolved, event) = reader.read_resolved_event().map_err(|error| {
            ParserError::Xml(format!("SDLXLIFF XML error at byte {event_start}: {error}"))
        })?;
        let namespace = resolved_namespace(resolved)?;
        let event_end = reader.buffer_position() as usize;
        match event {
            Event::Decl(decl) => {
                if let Some(encoding) = decl.encoding() {
                    let encoding = encoding.map_err(|error| {
                        ParserError::Encoding(format!(
                            "cannot decode SDLXLIFF XML declaration: {error}"
                        ))
                    })?;
                    if !encoding.eq_ignore_ascii_case(b"utf-8")
                        && !encoding.eq_ignore_ascii_case(b"utf8")
                    {
                        return Err(ParserError::Encoding(format!(
                            "unsupported SDLXLIFF encoding {}; this preservation slice requires UTF-8",
                            String::from_utf8_lossy(&encoding)
                        )));
                    }
                }
            }
            Event::Start(element) => {
                validate_attributes(&element)?;
                let local = element.local_name();
                if namespace.as_deref() == Some(XLIFF_NS) && local.as_ref() == b"xliff" {
                    if saw_root {
                        return Err(invalid("multiple SDLXLIFF root elements"));
                    }
                    saw_root = true;
                    let version = required_attr(&element, b"version", "xliff version")?;
                    if version != "1.2" {
                        return Err(ParserError::Unsupported(format!(
                            "SDLXLIFF preservation supports XLIFF 1.2, found {version}"
                        )));
                    }
                    if !declares_namespace(&element, SDL_NS)? {
                        return Err(invalid(
                            "File does not appear to be SDLXLIFF (missing SDL namespace declaration)",
                        ));
                    }
                } else if namespace.as_deref() == Some(XLIFF_NS) && local.as_ref() == b"file" {
                    if current_file.is_some() || current_unit.is_some() {
                        return Err(invalid("nested SDLXLIFF file elements are unsupported"));
                    }
                    let original = required_attr(&element, b"original", "file original")?;
                    if !file_originals.insert(original.clone()) {
                        return Err(invalid(format!(
                            "duplicate SDLXLIFF file original {original:?}"
                        )));
                    }
                    merge_language(
                        &mut source_lang,
                        optional_attr(&element, b"source-language")?,
                        "source",
                    )?;
                    merge_language(
                        &mut target_lang,
                        optional_attr(&element, b"target-language")?,
                        "target",
                    )?;
                    if first_original.is_none() {
                        first_original = Some(original.clone());
                    }
                    current_file = Some(original);
                } else if namespace.as_deref() == Some(XLIFF_NS) && local.as_ref() == b"trans-unit"
                {
                    if current_unit.is_some() {
                        return Err(invalid(
                            "nested SDLXLIFF trans-unit elements are unsupported",
                        ));
                    }
                    let file_original = current_file.clone().ok_or_else(|| {
                        invalid("SDLXLIFF trans-unit appears outside a file element")
                    })?;
                    let trans_unit_id = required_attr(&element, b"id", "trans-unit id")?;
                    if !unit_identities.insert((file_original.clone(), trans_unit_id.clone())) {
                        return Err(invalid(format!(
                            "duplicate SDLXLIFF trans-unit id {trans_unit_id:?} in file {file_original:?}"
                        )));
                    }
                    current_unit = Some(UnitCapture {
                        file_original,
                        trans_unit_id,
                        translate_locked: optional_attr(&element, b"translate")?
                            .is_some_and(|value| value.eq_ignore_ascii_case("no")),
                        definitions: HashMap::new(),
                        source: Vec::new(),
                        seg_source: Vec::new(),
                        target: Vec::new(),
                        notes: Vec::new(),
                    });
                } else if current_unit.is_some()
                    && namespace.as_deref() == Some(XLIFF_NS)
                    && matches!(local.as_ref(), b"source" | b"seg-source" | b"target")
                {
                    if current_container.is_some() {
                        return Err(invalid(
                            "nested SDLXLIFF source/target containers are unsupported",
                        ));
                    }
                    let kind = match local.as_ref() {
                        b"source" => ContainerKind::Source,
                        b"seg-source" => ContainerKind::SegSource,
                        _ => ContainerKind::Target,
                    };
                    current_container = Some(ContainerCapture {
                        kind,
                        inner_start: event_end,
                        state: if kind == ContainerKind::Target {
                            optional_attr(&element, b"state")?
                        } else {
                            None
                        },
                        has_segment_markers: false,
                    });
                } else if current_container.is_some()
                    && namespace.as_deref() == Some(XLIFF_NS)
                    && local.as_ref() == b"mrk"
                {
                    if let Some(marker) = current_marker.as_mut() {
                        marker.nested_mrk_depth += 1;
                    } else if optional_attr(&element, b"mtype")?.as_deref() == Some("seg") {
                        let mid = required_attr(&element, b"mid", "segment mrk mid")?;
                        current_container.as_mut().unwrap().has_segment_markers = true;
                        current_marker = Some(MarkerCapture {
                            mid,
                            inner_start: event_end,
                            nested_mrk_depth: 0,
                        });
                    }
                } else if current_unit.is_some()
                    && namespace.as_deref() == Some(SDL_NS)
                    && local.as_ref() == b"seg"
                {
                    insert_definition(current_unit.as_mut().unwrap(), &element)?;
                } else if current_unit.is_some()
                    && namespace.as_deref() == Some(XLIFF_NS)
                    && local.as_ref() == b"note"
                {
                    if note_start.replace(event_end).is_some() {
                        return Err(invalid("nested SDLXLIFF notes are unsupported"));
                    }
                }
            }
            Event::Empty(element) => {
                validate_attributes(&element)?;
                let local = element.local_name();
                if current_container.is_some()
                    && namespace.as_deref() == Some(XLIFF_NS)
                    && local.as_ref() == b"mrk"
                    && optional_attr(&element, b"mtype")?.as_deref() == Some("seg")
                {
                    let mid = required_attr(&element, b"mid", "segment mrk mid")?;
                    let container = current_container.as_mut().unwrap();
                    container.has_segment_markers = true;
                    let kind = container.kind;
                    let state = container.state.clone();
                    push_content(
                        current_unit.as_mut().unwrap(),
                        kind,
                        ContentCapture {
                            mid: Some(mid),
                            inner: event_end..event_end,
                            state,
                            self_closing: true,
                        },
                    );
                } else if current_unit.is_some()
                    && namespace.as_deref() == Some(SDL_NS)
                    && local.as_ref() == b"seg"
                {
                    insert_definition(current_unit.as_mut().unwrap(), &element)?;
                } else if current_unit.is_some()
                    && namespace.as_deref() == Some(XLIFF_NS)
                    && local.as_ref() == b"target"
                {
                    current_unit.as_mut().unwrap().target.push(ContentCapture {
                        mid: None,
                        inner: event_end..event_end,
                        state: optional_attr(&element, b"state")?,
                        self_closing: true,
                    });
                }
            }
            Event::End(element) => {
                let local = element.local_name();
                if current_marker.is_some()
                    && namespace.as_deref() == Some(XLIFF_NS)
                    && local.as_ref() == b"mrk"
                {
                    let marker = current_marker.as_mut().unwrap();
                    if marker.nested_mrk_depth > 0 {
                        marker.nested_mrk_depth -= 1;
                    } else {
                        let marker = current_marker.take().unwrap();
                        let capture = ContentCapture {
                            mid: Some(marker.mid),
                            inner: marker.inner_start..event_start,
                            state: current_container
                                .as_ref()
                                .and_then(|value| value.state.clone()),
                            self_closing: false,
                        };
                        push_content(
                            current_unit.as_mut().unwrap(),
                            current_container.as_ref().unwrap().kind,
                            capture,
                        );
                    }
                } else if current_container.is_some()
                    && namespace.as_deref() == Some(XLIFF_NS)
                    && matches!(local.as_ref(), b"source" | b"seg-source" | b"target")
                {
                    let expected = match local.as_ref() {
                        b"source" => ContainerKind::Source,
                        b"seg-source" => ContainerKind::SegSource,
                        _ => ContainerKind::Target,
                    };
                    let container = current_container.take().unwrap();
                    if container.kind != expected || current_marker.is_some() {
                        return Err(invalid("malformed SDLXLIFF source/target nesting"));
                    }
                    if !container.has_segment_markers {
                        push_content(
                            current_unit.as_mut().unwrap(),
                            container.kind,
                            ContentCapture {
                                mid: None,
                                inner: container.inner_start..event_start,
                                state: container.state,
                                self_closing: false,
                            },
                        );
                    }
                } else if note_start.is_some()
                    && namespace.as_deref() == Some(XLIFF_NS)
                    && local.as_ref() == b"note"
                {
                    let start = note_start.take().unwrap();
                    let note = decode_fragment(&content[start..event_start])?;
                    current_unit
                        .as_mut()
                        .unwrap()
                        .notes
                        .push(note.trim().to_string());
                } else if namespace.as_deref() == Some(XLIFF_NS) && local.as_ref() == b"trans-unit"
                {
                    if current_container.is_some()
                        || current_marker.is_some()
                        || note_start.is_some()
                    {
                        return Err(invalid("unclosed SDLXLIFF unit content"));
                    }
                    units.push(
                        current_unit.take().ok_or_else(|| {
                            invalid("SDLXLIFF trans-unit end has no matching start")
                        })?,
                    );
                } else if namespace.as_deref() == Some(XLIFF_NS) && local.as_ref() == b"file" {
                    if current_unit.is_some() {
                        return Err(invalid("SDLXLIFF file ended inside a trans-unit"));
                    }
                    current_file = None;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    if !saw_root {
        return Err(invalid("missing XLIFF 1.2 root element"));
    }
    if current_file.is_some() || current_unit.is_some() || current_container.is_some() {
        return Err(invalid("unclosed SDLXLIFF structural element"));
    }

    let mut segments = Vec::new();
    let mut keys = HashSet::new();
    for unit in units {
        finalize_unit(content, unit, &mut keys, &mut segments)?;
    }
    if segments.is_empty() {
        return Err(invalid(
            "SDLXLIFF document contains no bound translation units",
        ));
    }
    Ok(ScannedDocument {
        source_lang,
        target_lang,
        first_original,
        segments,
    })
}

fn finalize_unit(
    content: &str,
    unit: UnitCapture,
    keys: &mut HashSet<SdlUnitKeyV1>,
    output: &mut Vec<BoundSegment>,
) -> ParserResult<()> {
    let sources = if !unit.seg_source.is_empty() {
        &unit.seg_source
    } else {
        &unit.source
    };
    // translate="no" units are context, not work: a missing target is normal
    // for them, and their bytes ride through in the template untouched.
    if unit.translate_locked && unit.target.is_empty() {
        return Ok(());
    }
    if sources.is_empty() || unit.target.is_empty() {
        return Err(invalid(format!(
            "SDLXLIFF unit {} must have source and target content",
            unit.trans_unit_id
        )));
    }
    let segmented = sources.iter().any(|capture| capture.mid.is_some());
    if sources
        .iter()
        .any(|capture| capture.mid.is_some() != segmented)
        || unit
            .target
            .iter()
            .any(|capture| capture.mid.is_some() != segmented)
    {
        return Err(invalid(format!(
            "SDLXLIFF unit {} mixes segmented and unsegmented source/target content",
            unit.trans_unit_id
        )));
    }
    if !segmented && (sources.len() != 1 || unit.target.len() != 1) {
        return Err(invalid(format!(
            "SDLXLIFF unsegmented unit {} has ambiguous source/target elements",
            unit.trans_unit_id
        )));
    }

    let mut targets_by_mid = HashMap::new();
    if segmented {
        for target in &unit.target {
            let mid = target.mid.as_ref().unwrap();
            if targets_by_mid.insert(mid.clone(), target).is_some() {
                return Err(invalid(format!(
                    "duplicate target mrk mid {mid} in SDLXLIFF unit {}",
                    unit.trans_unit_id
                )));
            }
        }
    }

    let mut source_mids = HashSet::new();
    for (index, source) in sources.iter().enumerate() {
        let target = if segmented {
            let mid = source.mid.as_ref().unwrap();
            if !source_mids.insert(mid.clone()) {
                return Err(invalid(format!(
                    "duplicate source mrk mid {mid} in SDLXLIFF unit {}",
                    unit.trans_unit_id
                )));
            }
            targets_by_mid.get(mid).copied().ok_or_else(|| {
                invalid(format!(
                    "target mrk mid {mid} has no unique source binding in SDLXLIFF unit {}",
                    unit.trans_unit_id
                ))
            })?
        } else {
            &unit.target[index]
        };
        let key = SdlUnitKeyV1 {
            file_original: unit.file_original.clone(),
            trans_unit_id: unit.trans_unit_id.clone(),
            mrk_mid: source.mid.clone(),
        };
        if !keys.insert(key.clone()) {
            return Err(invalid(format!(
                "duplicate SDLXLIFF binding {}",
                describe_key(&key)
            )));
        }
        let definition = match source.mid.as_ref() {
            Some(mid) => unit.definitions.get(mid),
            None => unit.definitions.get(&unit.trans_unit_id).or_else(|| {
                (unit.definitions.len() == 1)
                    .then(|| unit.definitions.values().next())
                    .flatten()
            }),
        };
        let source_raw = &content[source.inner.clone()];
        let target_raw = &content[target.inner.clone()];
        let source_analysis = analyze_fragment(source_raw)?;
        let target_analysis = analyze_fragment(target_raw)?;
        let state = definition
            .and_then(|value| value.confirmation.clone())
            .or_else(|| target.state.clone());
        let binding = SdlBindingV1 {
            schema_version: 1,
            key,
            source_sha256: sha256(source_raw.as_bytes()),
            target_sha256: sha256(target_raw.as_bytes()),
            source: decode_fragment(source_raw)?,
            target: decode_fragment(target_raw)?,
            locked: definition.and_then(|value| value.locked).unwrap_or(false)
                || unit.translate_locked,
            state,
            notes: unit.notes.clone(),
            origin: definition.and_then(|value| value.origin.clone()),
            percent: definition.and_then(|value| value.percent.clone()),
            origin_system: definition.and_then(|value| value.origin_system.clone()),
        };
        output.push(BoundSegment {
            binding,
            source_inner: source.inner.clone(),
            target_inner: target.inner.clone(),
            source_graph: source_analysis,
            target_graph: target_analysis,
            target_self_closing: target.self_closing,
        });
    }
    if segmented && targets_by_mid.len() != sources.len() {
        return Err(invalid(format!(
            "SDLXLIFF unit {} contains a target without a unique source binding",
            unit.trans_unit_id
        )));
    }
    Ok(())
}

fn resolve_segment_binding(
    segment: &ParsedSegment,
    scanned: &ScannedDocument,
    by_key: &HashMap<SdlUnitKeyV1, usize>,
) -> ParserResult<usize> {
    if let Some(raw) = segment.properties.get(BINDING_KEY) {
        let binding: SdlBindingV1 = serde_json::from_str(raw).map_err(|error| {
            invalid(format!(
                "invalid SDLXLIFF preservation binding JSON: {error}"
            ))
        })?;
        if binding.schema_version != 1 {
            return Err(invalid(format!(
                "unsupported SDLXLIFF preservation binding schema {}",
                binding.schema_version
            )));
        }
        let index = by_key.get(&binding.key).copied().ok_or_else(|| {
            invalid(format!(
                "SDLXLIFF binding is missing from template: {}",
                describe_key(&binding.key)
            ))
        })?;
        if scanned.segments[index].binding != binding {
            return Err(invalid(format!(
                "SDLXLIFF preservation binding no longer matches template: {}",
                describe_key(&binding.key)
            )));
        }
        return Ok(index);
    }

    let legacy_id = segment
        .id
        .as_deref()
        .ok_or_else(|| invalid("SDLXLIFF segment has neither a typed binding nor a legacy ID"))?;
    let matches: Vec<_> = scanned
        .segments
        .iter()
        .enumerate()
        .filter(|(_, bound)| match &bound.binding.key.mrk_mid {
            Some(mid) => mid == legacy_id,
            None => bound.binding.key.trans_unit_id == legacy_id,
        })
        .map(|(index, _)| index)
        .collect();
    match matches.as_slice() {
        [index] => Ok(*index),
        [] => Err(invalid(format!(
            "legacy SDLXLIFF ID {legacy_id} has no template binding"
        ))),
        _ => Err(invalid(format!(
            "legacy SDLXLIFF ID {legacy_id} is ambiguous; typed scoped binding required"
        ))),
    }
}

fn validate_unchanged_fields(
    segment: &ParsedSegment,
    bound: &BoundSegment,
    template: &str,
) -> ParserResult<()> {
    let binding = &bound.binding;
    if sha256(
        template
            .as_bytes()
            .get(bound.source_inner.clone())
            .ok_or_else(|| {
                invalid(format!(
                    "invalid SDLXLIFF source anchor for {}",
                    describe_key(&binding.key)
                ))
            })?,
    ) != binding.source_sha256
    {
        return Err(invalid(format!(
            "SDLXLIFF source binding digest mismatch for {}",
            describe_key(&binding.key)
        )));
    }
    let expected_id = binding
        .key
        .mrk_mid
        .as_ref()
        .unwrap_or(&binding.key.trans_unit_id);
    if segment.id.as_deref() != Some(expected_id) {
        return Err(ParserError::Unsupported(format!(
            "changing SDLXLIFF external ID is unsupported for {}",
            describe_key(&binding.key)
        )));
    }
    if segment.source != binding.source {
        return Err(ParserError::Unsupported(format!(
            "changing SDLXLIFF source content is unsupported for {}",
            describe_key(&binding.key)
        )));
    }
    if segment.state != binding.state {
        return Err(ParserError::Unsupported(format!(
            "changing SDLXLIFF state is unsupported for {}",
            describe_key(&binding.key)
        )));
    }
    if segment.notes != binding.notes {
        return Err(ParserError::Unsupported(format!(
            "changing SDLXLIFF notes is unsupported for {}",
            describe_key(&binding.key)
        )));
    }
    if segment.context.is_some() {
        return Err(ParserError::Unsupported(format!(
            "changing SDLXLIFF context is unsupported for {}",
            describe_key(&binding.key)
        )));
    }
    if segment.max_length.is_some() {
        return Err(ParserError::Unsupported(format!(
            "changing SDLXLIFF maximum length is unsupported for {}",
            describe_key(&binding.key)
        )));
    }
    if segment.speaker.is_some() {
        return Err(ParserError::Unsupported(format!(
            "changing SDLXLIFF speaker is unsupported for {}",
            describe_key(&binding.key)
        )));
    }
    for (property, expected) in [
        ("sdl:origin", binding.origin.as_deref()),
        ("sdl:percent", binding.percent.as_deref()),
        ("sdl:origin-system", binding.origin_system.as_deref()),
        (
            "sdl:locked",
            Some(if binding.locked { "true" } else { "false" }),
        ),
    ] {
        if segment.properties.get(property).map(String::as_str) != expected {
            return Err(ParserError::Unsupported(format!(
                "changing SDLXLIFF property {property} is unsupported for {}",
                describe_key(&binding.key)
            )));
        }
    }
    Ok(())
}

fn validate_inline_edit(
    bound: &BoundSegment,
    candidate: &InlineGraph,
    candidate_text: &str,
) -> ParserResult<()> {
    if candidate_text.is_empty() {
        return Ok(());
    }
    if !bound.source_graph.editable || !candidate.editable {
        return Err(ParserError::Unsupported(format!(
            "unsupported inline construct in SDLXLIFF target {}",
            describe_key(&bound.binding.key)
        )));
    }
    if candidate.codes != bound.source_graph.codes {
        return Err(ParserError::InvalidFormat(format!(
            "SDLXLIFF inline code graph does not match source for {}",
            describe_key(&bound.binding.key)
        )));
    }
    if !bound.target_graph.editable && !bound.binding.target.is_empty() {
        return Err(ParserError::Unsupported(format!(
            "original SDLXLIFF target contains an unsupported inline construct for {}",
            describe_key(&bound.binding.key)
        )));
    }
    Ok(())
}

fn validate_output(
    original: &str,
    output: &str,
    before: &ScannedDocument,
    expected_targets: &HashMap<SdlUnitKeyV1, String>,
    no_op: bool,
) -> ParserResult<()> {
    let after = scan_document(output)?;
    if after.segments.len() != before.segments.len() {
        return Err(invalid("validated SDLXLIFF output changed binding count"));
    }
    let after_by_key: HashMap<_, _> = after
        .segments
        .iter()
        .map(|bound| (bound.binding.key.clone(), bound))
        .collect();
    for bound in &before.segments {
        let candidate = after_by_key.get(&bound.binding.key).ok_or_else(|| {
            invalid(format!(
                "validated SDLXLIFF output lost binding {}",
                describe_key(&bound.binding.key)
            ))
        })?;
        if candidate.binding.source != bound.binding.source
            || candidate.binding.source_sha256 != bound.binding.source_sha256
            || candidate.binding.state != bound.binding.state
            || candidate.binding.notes != bound.binding.notes
            || candidate.binding.locked != bound.binding.locked
            || candidate.binding.origin != bound.binding.origin
            || candidate.binding.percent != bound.binding.percent
            || candidate.binding.origin_system != bound.binding.origin_system
        {
            return Err(invalid(format!(
                "validated SDLXLIFF output changed non-target data for {}",
                describe_key(&bound.binding.key)
            )));
        }
        let expected = expected_targets.get(&bound.binding.key).ok_or_else(|| {
            invalid(format!(
                "validated SDLXLIFF output has no expected target for {}",
                describe_key(&bound.binding.key)
            ))
        })?;
        if &candidate.binding.target != expected {
            return Err(invalid(format!(
                "validated SDLXLIFF output target mismatch for {}",
                describe_key(&bound.binding.key)
            )));
        }
    }
    if no_op && output != original {
        return Err(invalid("SDLXLIFF no-op changed original bytes"));
    }
    Ok(())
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

fn validate_file_metadata(file: &ParsedFile, scanned: &ScannedDocument) -> ParserResult<()> {
    if file.format != FileFormat::SdlXliff {
        return Err(invalid("SDLXLIFF writer received a different file format"));
    }
    if file.source_lang != scanned.source_lang {
        return Err(ParserError::Unsupported(
            "changing SDLXLIFF source language is unsupported".to_string(),
        ));
    }
    if file.target_lang != scanned.target_lang {
        return Err(ParserError::Unsupported(
            "changing SDLXLIFF target language is unsupported".to_string(),
        ));
    }
    if file.metadata.original_file != scanned.first_original {
        return Err(ParserError::Unsupported(
            "changing SDLXLIFF original file identity is unsupported".to_string(),
        ));
    }
    Ok(())
}

fn analyze_fragment(raw: &str) -> ParserResult<InlineGraph> {
    let wrapped = format!(
        r#"<root xmlns="{}">{raw}</root>"#,
        String::from_utf8_lossy(XLIFF_NS)
    );
    let mut reader = NsReader::from_str(&wrapped);
    reader.config_mut().trim_text(false);
    let mut codes = Vec::new();
    let mut stack: Vec<InlineFrame> = Vec::new();
    let mut ids = HashSet::new();
    let mut editable = true;
    let mut comments = Vec::new();
    // One entry per open <mrk>: whether it is a comment marker.
    let mut markers: Vec<bool> = Vec::new();
    let mut depth = 0usize;
    loop {
        let position = reader.buffer_position();
        let (resolved, event) = reader.read_resolved_event().map_err(|error| {
            invalid(format!(
                "malformed SDLXLIFF inline fragment at byte {position}: {error}"
            ))
        })?;
        let namespace = resolved_namespace(resolved)?;
        match event {
            Event::Start(element) => {
                let name = String::from_utf8_lossy(element.local_name().as_ref()).to_string();
                if depth == 0 {
                    if name != "root" || namespace.as_deref() != Some(XLIFF_NS) {
                        return Err(invalid("invalid synthetic SDLXLIFF inline wrapper"));
                    }
                    depth = 1;
                    continue;
                }
                depth += 1;
                if stack
                    .last()
                    .is_some_and(|frame| frame.native_payload.is_some())
                {
                    editable = false;
                }
                if namespace.as_deref() == Some(XLIFF_NS) && name == "mrk" {
                    let comment = is_comment_marker(&name, &element)?;
                    markers.push(comment);
                    if comment {
                        comments.push(format!("<{}>", String::from_utf8_lossy(element.as_ref())));
                    } else {
                        editable = false;
                    }
                    continue;
                }
                if namespace.as_deref() != Some(XLIFF_NS) || !is_inline_name(&name) {
                    editable = false;
                    continue;
                }
                let id = code_id(&element, &name)?;
                if !ids.insert(id.clone()) {
                    return Err(invalid(format!("duplicate SDLXLIFF inline code ID {id}")));
                }
                let attributes = sorted_attributes(&element)?;
                let (kind, pair_id) = paired_kind(&name, &element, true)?;
                let code_index = codes.len();
                codes.push(InlineCode {
                    kind,
                    name: name.clone(),
                    id: id.clone(),
                    pair_id,
                    attributes,
                    native_payload: None,
                });
                stack.push(InlineFrame {
                    name: name.clone(),
                    id,
                    code_index,
                    native_payload: has_native_code_payload(&name).then(String::new),
                });
            }
            Event::Empty(element) => {
                let name = String::from_utf8_lossy(element.local_name().as_ref()).to_string();
                if stack
                    .last()
                    .is_some_and(|frame| frame.native_payload.is_some())
                {
                    editable = false;
                }
                if namespace.as_deref() != Some(XLIFF_NS) || !is_inline_name(&name) {
                    editable = false;
                    continue;
                }
                let id = code_id(&element, &name)?;
                if !ids.insert(id.clone()) {
                    return Err(invalid(format!("duplicate SDLXLIFF inline code ID {id}")));
                }
                let attributes = sorted_attributes(&element)?;
                let (kind, pair_id) = paired_kind(&name, &element, false)?;
                let native_payload = has_native_code_payload(&name).then(String::new);
                codes.push(InlineCode {
                    kind,
                    name,
                    id,
                    pair_id,
                    attributes,
                    native_payload,
                });
            }
            Event::End(element) => {
                let name = String::from_utf8_lossy(element.local_name().as_ref()).to_string();
                if depth == 1 {
                    if name != "root" || namespace.as_deref() != Some(XLIFF_NS) {
                        return Err(invalid("invalid synthetic SDLXLIFF inline wrapper end"));
                    }
                    break;
                }
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| invalid("unbalanced SDLXLIFF inline fragment depth"))?;
                if namespace.as_deref() == Some(XLIFF_NS) && name == "mrk" {
                    markers.pop().ok_or_else(|| invalid("unbalanced SDLXLIFF <mrk> in an inline fragment"))?;
                    continue;
                }
                if namespace.as_deref() != Some(XLIFF_NS) || !is_inline_name(&name) {
                    editable = false;
                    continue;
                }
                let frame = stack.pop().ok_or_else(|| {
                    invalid(format!("unbalanced SDLXLIFF inline closing element {name}"))
                })?;
                if frame.name != name {
                    return Err(invalid(format!(
                        "mismatched SDLXLIFF inline elements {}/{name}",
                        frame.name
                    )));
                }
                codes[frame.code_index].native_payload = frame.native_payload;
                codes.push(InlineCode {
                    kind: InlineCodeKind::End,
                    name,
                    id: frame.id,
                    pair_id: None,
                    attributes: Vec::new(),
                    native_payload: None,
                });
            }
            Event::Text(text) => {
                if let Some(payload) = stack
                    .last_mut()
                    .and_then(|frame| frame.native_payload.as_mut())
                {
                    payload.push_str(&text.unescape().map_err(|error| {
                        invalid(format!("invalid SDLXLIFF native-code payload: {error}"))
                    })?);
                }
            }
            Event::CData(text) => {
                if let Some(payload) = stack
                    .last_mut()
                    .and_then(|frame| frame.native_payload.as_mut())
                {
                    payload.push_str(&String::from_utf8_lossy(text.as_ref()));
                }
            }
            Event::Comment(_) | Event::PI(_) | Event::DocType(_) => {
                editable = false;
            }
            Event::Eof => return Err(invalid("unterminated SDLXLIFF inline fragment")),
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Err(invalid("unbalanced SDLXLIFF inline code graph"));
    }
    validate_pairs(&codes)?;
    Ok(InlineGraph { codes, editable, comments })
}

fn render_annotated_fragment(value: &str) -> ParserResult<String> {
    let mut output = String::with_capacity(value.len());
    let mut cursor = 0;
    let mut open_comments = 0usize;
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
            .ok_or_else(|| invalid("malformed SDLXLIFF inline tag in edited target"))?;
        if name.contains(':') {
            return Err(ParserError::Unsupported(format!(
                "unsupported or namespace-spoofed SDLXLIFF inline element {name}"
            )));
        }
        // A Trados comment marker the translator kept is markup, not text,
        // and so is the end tag that closes it.
        if name == "mrk" && token.contains("mtype=\"x-sdl-comment\"") && !token.ends_with("/>") {
            open_comments += 1;
            output.push_str(token);
            cursor = close + 1;
            continue;
        }
        if name == "/mrk" && open_comments > 0 {
            open_comments -= 1;
            output.push_str(token);
            cursor = close + 1;
            continue;
        }
        if !is_inline_name(name.trim_start_matches('/')) {
            output.push_str(&escape_xml_text(token));
            cursor = close + 1;
            continue;
        }
        output.push_str(token);
        cursor = close + 1;
    }
    if open_comments > 0 {
        return Err(invalid("an SDLXLIFF comment marker in the edited target is not closed"));
    }
    analyze_fragment(&output)?;
    Ok(output)
}

fn decode_fragment(raw: &str) -> ParserResult<String> {
    let wrapped = format!("<root>{raw}</root>");
    let mut reader = Reader::from_str(&wrapped);
    reader.config_mut().trim_text(false);
    let mut output = String::new();
    let mut depth = 0usize;
    loop {
        match reader.read_event() {
            Ok(Event::Start(element)) => {
                if depth > 0 {
                    output.push('<');
                    output.push_str(&String::from_utf8_lossy(element.as_ref()));
                    output.push('>');
                }
                depth += 1;
            }
            Ok(Event::Empty(element)) => {
                output.push('<');
                output.push_str(&String::from_utf8_lossy(element.as_ref()));
                output.push_str("/>");
            }
            Ok(Event::End(element)) => {
                depth = depth.saturating_sub(1);
                if depth > 0 {
                    output.push_str("</");
                    output.push_str(&String::from_utf8_lossy(element.name().as_ref()));
                    output.push('>');
                }
            }
            Ok(Event::Text(text)) => {
                let text = text.unescape().map_err(|error| {
                    ParserError::Xml(format!(
                        "SDLXLIFF text decode error: {error} (raw: {raw:?})"
                    ))
                })?;
                output.push_str(&text);
            }
            Ok(Event::CData(text)) => output.push_str(&String::from_utf8_lossy(text.as_ref())),
            Ok(Event::Comment(comment)) => {
                output.push_str("<!--");
                output.push_str(&String::from_utf8_lossy(comment.as_ref()));
                output.push_str("-->");
            }
            Ok(Event::Eof) => break,
            Err(error) => {
                return Err(ParserError::Xml(format!(
                    "SDLXLIFF fragment decode error: {error}"
                )))
            }
            _ => {}
        }
    }
    Ok(output)
}

fn insert_definition(unit: &mut UnitCapture, element: &BytesStart<'_>) -> ParserResult<()> {
    let id = required_attr(element, b"id", "sdl:seg id")?;
    let locked = optional_attr(element, b"locked")?
        .map(|value| parse_bool(&value, &format!("sdl:seg {id} locked")))
        .transpose()?;
    let definition = SdlSegmentDefinition {
        confirmation: optional_attr(element, b"conf")?,
        origin: optional_attr(element, b"origin")?,
        percent: optional_attr(element, b"percent")?,
        origin_system: optional_attr(element, b"origin-system")?,
        locked,
    };
    if unit.definitions.insert(id.clone(), definition).is_some() {
        return Err(invalid(format!(
            "duplicate sdl:seg definition {id} in SDLXLIFF unit {}",
            unit.trans_unit_id
        )));
    }
    Ok(())
}

fn push_content(unit: &mut UnitCapture, kind: ContainerKind, capture: ContentCapture) {
    match kind {
        ContainerKind::Source => unit.source.push(capture),
        ContainerKind::SegSource => unit.seg_source.push(capture),
        ContainerKind::Target => unit.target.push(capture),
    }
}

fn resolved_namespace(result: ResolveResult<'_>) -> ParserResult<Option<Vec<u8>>> {
    match result {
        ResolveResult::Unbound => Ok(None),
        ResolveResult::Bound(namespace) => Ok(Some(namespace.as_ref().to_vec())),
        ResolveResult::Unknown(prefix) => Err(ParserError::Xml(format!(
            "SDLXLIFF uses undeclared namespace prefix {}",
            String::from_utf8_lossy(&prefix)
        ))),
    }
}

fn required_attr(element: &BytesStart<'_>, name: &[u8], label: &str) -> ParserResult<String> {
    optional_attr(element, name)?.ok_or_else(|| invalid(format!("missing SDLXLIFF {label}")))
}

fn optional_attr(element: &BytesStart<'_>, name: &[u8]) -> ParserResult<Option<String>> {
    for attribute in element.attributes() {
        let attribute = attribute
            .map_err(|error| ParserError::Xml(format!("SDLXLIFF attribute error: {error}")))?;
        if attribute.key.as_ref() == name {
            return attribute
                .unescape_value()
                .map(|value| Some(value.into_owned()))
                .map_err(|error| {
                    ParserError::Xml(format!("SDLXLIFF attribute decode error: {error}"))
                });
        }
    }
    Ok(None)
}

fn sorted_attributes(element: &BytesStart<'_>) -> ParserResult<Vec<(String, String)>> {
    let mut attributes = Vec::new();
    for attribute in element.attributes() {
        let attribute = attribute
            .map_err(|error| ParserError::Xml(format!("SDLXLIFF attribute error: {error}")))?;
        attributes.push((
            String::from_utf8_lossy(attribute.key.as_ref()).to_string(),
            attribute
                .unescape_value()
                .map_err(|error| {
                    ParserError::Xml(format!("SDLXLIFF attribute decode error: {error}"))
                })?
                .into_owned(),
        ));
    }
    attributes.sort();
    Ok(attributes)
}

fn validate_attributes(element: &BytesStart<'_>) -> ParserResult<()> {
    let mut names = HashSet::new();
    for attribute in element.attributes() {
        let attribute = attribute
            .map_err(|error| ParserError::Xml(format!("SDLXLIFF attribute error: {error}")))?;
        let name = attribute.key.as_ref().to_vec();
        if !names.insert(name.clone()) {
            return Err(invalid(format!(
                "duplicate SDLXLIFF attribute {}",
                String::from_utf8_lossy(&name)
            )));
        }
        attribute.unescape_value().map_err(|error| {
            ParserError::Xml(format!("SDLXLIFF attribute decode error: {error}"))
        })?;
    }
    Ok(())
}

fn declares_namespace(element: &BytesStart<'_>, namespace: &[u8]) -> ParserResult<bool> {
    for attribute in element.attributes() {
        let attribute = attribute
            .map_err(|error| ParserError::Xml(format!("SDLXLIFF attribute error: {error}")))?;
        let name = attribute.key.as_ref();
        if (name == b"xmlns" || name.starts_with(b"xmlns:"))
            && attribute
                .unescape_value()
                .map_err(|error| {
                    ParserError::Xml(format!("SDLXLIFF namespace decode error: {error}"))
                })?
                .as_bytes()
                == namespace
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn code_id(element: &BytesStart<'_>, name: &str) -> ParserResult<String> {
    if let Some(id) = optional_attr(element, b"id")? {
        return Ok(id);
    }
    optional_attr(element, b"rid")?
        .ok_or_else(|| invalid(format!("SDLXLIFF inline element {name} has no id/rid")))
}

fn paired_kind(
    name: &str,
    element: &BytesStart<'_>,
    is_start: bool,
) -> ParserResult<(InlineCodeKind, Option<String>)> {
    let pair_id = optional_attr(element, b"rid")?;
    Ok(match name {
        "bpt" | "bx" => (InlineCodeKind::PairStart, pair_id),
        "ept" | "ex" => (InlineCodeKind::PairEnd, pair_id),
        _ if is_start => (InlineCodeKind::Start, None),
        _ => (InlineCodeKind::Standalone, None),
    })
}

fn validate_pairs(codes: &[InlineCode]) -> ParserResult<()> {
    let starts: Vec<_> = codes
        .iter()
        .filter(|code| code.kind == InlineCodeKind::PairStart)
        .map(|code| code.pair_id.as_deref().unwrap_or(&code.id))
        .collect();
    let ends: Vec<_> = codes
        .iter()
        .filter(|code| code.kind == InlineCodeKind::PairEnd)
        .map(|code| code.pair_id.as_deref().unwrap_or(&code.id))
        .collect();
    if starts != ends {
        return Err(invalid(format!(
            "unbalanced SDLXLIFF paired inline codes: starts={starts:?}, ends={ends:?}"
        )));
    }
    Ok(())
}

fn merge_language(
    current: &mut Option<String>,
    candidate: Option<String>,
    kind: &str,
) -> ParserResult<()> {
    if let Some(candidate) = candidate {
        if current.as_ref().is_some_and(|value| value != &candidate) {
            return Err(ParserError::Unsupported(format!(
                "multiple SDLXLIFF {kind} languages are unsupported in one document"
            )));
        }
        *current = Some(candidate);
    }
    Ok(())
}

fn parse_bool(value: &str, label: &str) -> ParserResult<bool> {
    match value {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err(invalid(format!("invalid {label} value {value:?}"))),
    }
}

/// Whether an element is a Trados comment marker: `<mrk mtype="x-sdl-comment">`.
fn is_comment_marker(name: &str, element: &BytesStart<'_>) -> ParserResult<bool> {
    Ok(name == "mrk" && optional_attr(element, b"mtype")?.as_deref() == Some("x-sdl-comment"))
}

/// A replaced target keeps the original target's comments. Every comment
/// marker of the original that the new text does not carry (by `sdl:cid`)
/// wraps the new text, outermost first, so every comment stays on its
/// segment and its definition in `doc-info` stays referenced. Markers the
/// translator kept, or copied from the source, stay where they were put.
/// Text a comment marked is gone with the old target; the comment now
/// covers the new one. Returns the fragment and whether it was wrapped.
fn keep_comments(original: &InlineGraph, candidate: &InlineGraph, rendered: String) -> (String, bool) {
    let cid = |tag: &str| {
        tag.split("sdl:cid=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .map(str::to_string)
    };
    let kept: HashSet<Option<String>> = candidate.comments.iter().map(|tag| cid(tag)).collect();
    let missing: Vec<&String> = original.comments.iter().filter(|tag| !kept.contains(&cid(tag))).collect();
    if missing.is_empty() {
        return (rendered, false);
    }
    let mut wrapped: String = missing.iter().map(|tag| tag.as_str()).collect();
    wrapped.push_str(&rendered);
    for _ in &missing {
        wrapped.push_str("</mrk>");
    }
    (wrapped, true)
}

fn is_inline_name(name: &str) -> bool {
    matches!(name, "g" | "x" | "bx" | "ex" | "bpt" | "ept" | "ph" | "it")
}

fn has_native_code_payload(name: &str) -> bool {
    matches!(name, "bpt" | "ept" | "ph" | "it")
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
    let (prefix, body) = if let Some(body) = body.strip_prefix('/') {
        ("/", body.trim_start())
    } else {
        ("", body)
    };
    let end = body
        .find(|character: char| character.is_whitespace())
        .unwrap_or(body.len());
    let name = &body[..end];
    if name.is_empty() || name.starts_with('!') || name.starts_with('?') {
        None
    } else if prefix.is_empty() {
        Some(name)
    } else {
        // The returned slice must borrow `token`, so include the slash from it.
        let slash = token.find('/')?;
        let start = slash;
        let end = start + 1 + name.len();
        Some(&token[start..end])
    }
}

fn describe_key(key: &SdlUnitKeyV1) -> String {
    format!(
        "file={:?}, trans-unit={:?}, mrk={:?}",
        key.file_original, key.trans_unit_id, key.mrk_mid
    )
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn escape_xml_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn invalid(message: impl Into<String>) -> ParserError {
    ParserError::InvalidFormat(message.into())
}
