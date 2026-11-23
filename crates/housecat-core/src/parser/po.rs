//! PO (GNU gettext) parser
//!
//! Parses .po and .pot files used in GNU gettext internationalization.
//! Format specification: https://www.gnu.org/software/gettext/manual/html_node/PO-Files.html

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::Write;
use std::path::Path;

use super::{
    source_metadata, BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError,
    ParserResult,
};
use crate::models::FileFormat;

/// PO/POT parser
pub struct PoParser;

/// A PO plural index is an integer in the file, so it must never drive an
/// unbounded allocation while parsing untrusted input.
const MAX_PO_PLURAL_INDEX: usize = 10_000;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct PoEntryIdentity {
    context: Option<String>,
    msgid: String,
    msgid_plural: Option<String>,
}

impl PoEntryIdentity {
    fn from_segment(segment: &ParsedSegment) -> Self {
        Self {
            context: segment.context.clone(),
            msgid: segment.source.clone(),
            msgid_plural: segment.properties.get("msgid_plural").cloned(),
        }
    }
}

struct PoTemplateBlock {
    body: String,
    separator: String,
}

enum PoTemplateField {
    Context,
    Msgid,
    MsgidPlural,
    Msgstr,
    MsgstrPlural(usize),
}

impl PoParser {
    pub fn new() -> Self {
        Self
    }

    /// Unescape PO string (handle \n, \", \\, etc.)
    fn unescape(s: &str) -> String {
        let mut result = String::with_capacity(s.len());
        let mut chars = s.chars().peekable();

        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => result.push('\n'),
                    Some('t') => result.push('\t'),
                    Some('r') => result.push('\r'),
                    Some('"') => result.push('"'),
                    Some('\\') => result.push('\\'),
                    Some(other) => {
                        result.push('\\');
                        result.push(other);
                    }
                    None => result.push('\\'),
                }
            } else {
                result.push(c);
            }
        }

        result
    }

    /// Escape string for PO format
    fn escape(s: &str) -> String {
        let mut result = String::with_capacity(s.len() * 2);

        for c in s.chars() {
            match c {
                '\n' => result.push_str("\\n"),
                '\t' => result.push_str("\\t"),
                '\r' => result.push_str("\\r"),
                '"' => result.push_str("\\\""),
                '\\' => result.push_str("\\\\"),
                _ => result.push(c),
            }
        }

        result
    }

    /// Format a multiline string for PO output
    fn format_multiline(prefix: &str, s: &str) -> String {
        let escaped = Self::escape(s);

        // If short enough, single line
        if !escaped.contains("\\n") && escaped.len() < 70 {
            return format!("{prefix} \"{escaped}\"\n");
        }

        // Split into multiple lines
        let mut result = format!("{prefix} \"\"\n");

        let newline_count = escaped.matches("\\n").count();
        for (i, part) in escaped.split("\\n").enumerate() {
            let suffix = if i < newline_count { "\\n" } else { "" };
            result.push_str(&format!("\"{part}{suffix}\"\n"));
        }

        result
    }

    fn plural_indices(
        properties: &std::collections::HashMap<String, String>,
    ) -> ParserResult<Vec<usize>> {
        let mut indices = Vec::new();
        for key in properties.keys() {
            let Some(raw_index) = key.strip_prefix("msgstr_") else {
                continue;
            };
            let index = raw_index.parse::<usize>().map_err(|_| {
                ParserError::InvalidFormat(format!("invalid PO plural metadata key: {key}"))
            })?;
            if index > MAX_PO_PLURAL_INDEX {
                return Err(ParserError::InvalidFormat(format!(
                    "PO plural index {index} exceeds maximum {MAX_PO_PLURAL_INDEX}"
                )));
            }
            indices.push(index);
        }
        indices.sort_unstable();
        if indices.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(ParserError::InvalidFormat(
                "duplicate PO plural metadata index".to_string(),
            ));
        }
        Ok(indices)
    }

    fn parse_plural_msgstr(line: &str) -> ParserResult<(usize, String)> {
        let rest = line
            .strip_prefix("msgstr[")
            .ok_or_else(|| ParserError::InvalidFormat("invalid PO plural form".to_string()))?;
        let closing = rest.find(']').ok_or_else(|| {
            ParserError::InvalidFormat(format!("malformed PO plural form: {line}"))
        })?;
        let raw_index = &rest[..closing];
        if raw_index.is_empty() {
            return Err(ParserError::InvalidFormat(format!(
                "missing PO plural index: {line}"
            )));
        }
        let index = raw_index.parse::<usize>().map_err(|_| {
            ParserError::InvalidFormat(format!("invalid PO plural index: {raw_index}"))
        })?;
        if index > MAX_PO_PLURAL_INDEX {
            return Err(ParserError::InvalidFormat(format!(
                "PO plural index {index} exceeds maximum {MAX_PO_PLURAL_INDEX}"
            )));
        }
        let prefix = format!("msgstr[{index}]");
        let quoted = extract_quoted(line, &prefix).ok_or_else(|| {
            ParserError::InvalidFormat(format!("invalid PO plural value: {line}"))
        })?;
        Ok((index, Self::unescape(&quoted)))
    }

    fn plural_is_translated(
        forms: &BTreeMap<usize, String>,
        declared_form_count: Option<usize>,
    ) -> bool {
        match declared_form_count {
            Some(count) if count > 0 => {
                (0..count).all(|index| forms.get(&index).is_some_and(|value| !value.is_empty()))
            }
            // Without a header count, the parser cannot know whether a missing
            // index is required. It can only require every represented form to
            // be nonempty and leave completeness to later format validation.
            _ => !forms.is_empty() && forms.values().all(|value| !value.is_empty()),
        }
    }

    fn header_language(header: &str) -> Option<String> {
        header.lines().find_map(|line| {
            line.strip_prefix("Language:")
                .map(|language| language.trim().to_string())
                .filter(|language| !language.is_empty())
        })
    }

    /// The property-key prefix that carried a plural form before variants
    /// existed. It is still the transport between this parser and the
    /// orchestration layer in both directions; it is no longer an authority
    /// for what a form says. See [`Self::variant_plan`] and
    /// [`Self::write_variant_projection`].
    pub const PLURAL_PROPERTY_PREFIX: &'static str = "msgstr_";

    /// The typed external identity of a parsed entry: the gettext key, as
    /// three components, never a concatenated string (any delimiter one might
    /// pick can occur inside `msgctxt`, `msgid` or `msgid_plural`).
    pub fn format_identity(
        context: Option<&str>,
        msgid: &str,
        properties: &std::collections::HashMap<String, String>,
    ) -> crate::models::DocumentUnitKey {
        crate::models::DocumentUnitKey::PoGettext {
            msgctxt: context
                .map(str::to_string)
                .or_else(|| properties.get("msgctxt").cloned()),
            msgid: msgid.to_string(),
            msgid_plural: properties.get("msgid_plural").cloned(),
        }
    }

    /// Every editable form of a parsed entry, in file order.
    ///
    /// A plural entry yields one [`VariantSelector::PoPluralIndex`] per
    /// `msgstr[N]` the file actually wrote — **including translated form
    /// zero**, and *only* the indices present, so a sparse entry keeps its
    /// gaps. Absence is not synthesized and index order is not identity. An
    /// ordinary entry yields exactly one [`VariantSelector::Singular`].
    ///
    /// The second element is the form's text, or `None` for the form that
    /// projects onto `Segment.target` (`Singular`, or plural index zero),
    /// whose value lives in the segment row and nowhere else.
    pub fn variant_plan(
        properties: &std::collections::HashMap<String, String>,
    ) -> ParserResult<Vec<(crate::models::VariantSelector, Option<String>)>> {
        use crate::models::VariantSelector;
        if !properties.contains_key("msgid_plural") {
            return Ok(vec![(VariantSelector::Singular, None)]);
        }
        let mut plan = Vec::new();
        for index in Self::plural_indices(properties)? {
            let index_u32 = u32::try_from(index).map_err(|_| {
                ParserError::InvalidFormat(format!("PO plural index {index} is out of range"))
            })?;
            let text = properties
                .get(&format!("{}{index}", Self::PLURAL_PROPERTY_PREFIX))
                .cloned()
                .ok_or_else(|| {
                    ParserError::InvalidFormat(format!(
                        "PO plural index {index} came from properties but has no value"
                    ))
                })?;
            let content = if index_u32 == 0 { None } else { Some(text) };
            plan.push((VariantSelector::PoPluralIndex { index: index_u32 }, content));
        }
        Ok(plan)
    }

    /// Remove every `msgstr_N` key. Called once a form has been persisted as
    /// a real variant, so nothing durable holds a hidden plural form.
    pub fn strip_plural_properties(properties: &mut std::collections::HashMap<String, String>) {
        properties.retain(|key, _| {
            !key.strip_prefix(Self::PLURAL_PROPERTY_PREFIX)
                .is_some_and(|rest| rest.parse::<usize>().is_ok())
        });
    }

    /// Write the variant rows back into the properties the writer reads, so
    /// the export's plural branch renders what the variants say and nothing
    /// else. Indices absent from `forms` stay absent from the output.
    pub fn write_variant_projection(
        properties: &mut std::collections::HashMap<String, String>,
        forms: &[(u32, String)],
    ) {
        Self::strip_plural_properties(properties);
        for (index, text) in forms {
            properties.insert(
                format!("{}{index}", Self::PLURAL_PROPERTY_PREFIX),
                text.clone(),
            );
        }
    }

    fn header_plural_form_count(header: &str) -> Option<usize> {
        let plural_forms = header
            .lines()
            .find_map(|line| line.strip_prefix("Plural-Forms:"))?;
        let raw_count = plural_forms
            .split(';')
            .find_map(|part| part.trim().strip_prefix("nplurals="))?;
        let count = raw_count.trim().parse::<usize>().ok()?;
        (count > 0 && count <= MAX_PO_PLURAL_INDEX.saturating_add(1)).then_some(count)
    }
}

impl Default for PoParser {
    fn default() -> Self {
        Self::new()
    }
}

impl BilingualParser for PoParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let raw_content = String::from_utf8_lossy(data);
        // A leading UTF-8 BOM is file framing, not part of the first
        // directive; the stored template keeps it so exports reproduce it.
        let content = raw_content.strip_prefix('\u{feff}').unwrap_or(raw_content.as_ref());
        let mut segments = Vec::new();
        let mut metadata = FileMetadata::default();

        // Parse state
        let mut current_msgctxt: Option<String> = None;
        let mut current_msgid = String::new();
        let mut current_msgid_plural: Option<String> = None;
        let mut current_msgstr = String::new();
        let mut current_msgstr_plural: BTreeMap<usize, String> = BTreeMap::new();
        let mut current_comments: Vec<String> = Vec::new();
        let mut current_flags: Vec<String> = Vec::new();
        let mut current_references: Vec<String> = Vec::new();
        let mut in_msgid = false;
        let mut in_msgid_plural = false;
        let mut in_msgstr = false;
        let mut in_msgstr_plural: Option<usize> = None;
        let mut in_msgctxt = false;
        let mut header_entry = false;
        let mut header_seen = false;

        let source_lang: Option<String> = None;
        let mut target_lang: Option<String> = None;
        let mut declared_plural_form_count: Option<usize> = None;

        let flush_entry = |segments: &mut Vec<ParsedSegment>,
                           msgctxt: &Option<String>,
                           msgid: &str,
                           msgid_plural: &Option<String>,
                           msgstr: &str,
                           msgstr_plural: &BTreeMap<usize, String>,
                           comments: &[String],
                           flags: &[String],
                           references: &[String],
                           header_entry: bool,
                           declared_plural_form_count: Option<usize>| {
            // Skip empty msgid (header entry)
            if msgid.is_empty() || header_entry {
                return;
            }

            let mut properties = std::collections::HashMap::new();

            if let Some(ctx) = msgctxt {
                properties.insert("msgctxt".to_string(), ctx.clone());
            }

            if let Some(plural) = msgid_plural {
                properties.insert("msgid_plural".to_string(), plural.clone());
            }

            if !msgstr_plural.is_empty() {
                for (index, value) in msgstr_plural {
                    properties.insert(format!("msgstr_{index}"), value.clone());
                }
            }

            if !flags.is_empty() {
                properties.insert("flags".to_string(), flags.join(","));
            }

            if !references.is_empty() {
                properties.insert("references".to_string(), references.join(" "));
            }

            let target = if msgid_plural.is_some() {
                msgstr_plural.get(&0).cloned().unwrap_or_default()
            } else {
                msgstr.to_string()
            };
            segments.push(ParsedSegment {
                id: msgctxt.clone(),
                source: msgid.to_string(),
                // Import lift: `msgstr ""` is absent. The fuzzy flag and the
                // per-form `msgstr_N` properties stay round-trip metadata.
                target_present: !target.is_empty(),
                target,
                state: if flags.contains(&"fuzzy".to_string()) {
                    Some("needs-translation".to_string())
                } else if msgid_plural.is_some()
                    && !PoParser::plural_is_translated(msgstr_plural, declared_plural_form_count)
                {
                    Some("initial".to_string())
                } else if msgid_plural.is_none() && msgstr.is_empty() {
                    Some("initial".to_string())
                } else {
                    Some("translated".to_string())
                },
                notes: comments.to_vec(),
                context: msgctxt.clone(),
                max_length: None,
                speaker: None,
                properties,
            });
        };

        for line in content.lines() {
            let line = line.trim();

            // Empty line - flush current entry
            if line.is_empty() {
                if header_entry {
                    metadata
                        .properties
                        .insert("housecat:po-header:v1".into(), current_msgstr.clone());
                    target_lang = Self::header_language(&current_msgstr).or(target_lang);
                    declared_plural_form_count = Self::header_plural_form_count(&current_msgstr)
                        .or(declared_plural_form_count);
                }
                flush_entry(
                    &mut segments,
                    &current_msgctxt,
                    &current_msgid,
                    &current_msgid_plural,
                    &current_msgstr,
                    &current_msgstr_plural,
                    &current_comments,
                    &current_flags,
                    &current_references,
                    header_entry,
                    declared_plural_form_count,
                );

                current_msgctxt = None;
                current_msgid.clear();
                current_msgid_plural = None;
                current_msgstr.clear();
                current_msgstr_plural.clear();
                current_comments.clear();
                current_flags.clear();
                current_references.clear();
                in_msgid = false;
                in_msgid_plural = false;
                in_msgstr = false;
                in_msgstr_plural = None;
                in_msgctxt = false;
                if header_entry {
                    header_seen = true;
                }
                header_entry = false;
                continue;
            }

            // Comments
            if let Some(stripped) = line.strip_prefix('#') {
                if let Some(comment) = stripped.strip_prefix('.') {
                    // Extracted comment
                    current_comments.push(comment.trim().to_string());
                } else if let Some(reference) = stripped.strip_prefix(':') {
                    // Reference
                    current_references.push(reference.trim().to_string());
                } else if let Some(flags) = stripped.strip_prefix(',') {
                    // Flags
                    for flag in flags.split(',') {
                        current_flags.push(flag.trim().to_string());
                    }
                } else if line.starts_with("# ") || line == "#" {
                    // Translator comment
                    current_comments.push(stripped.trim().to_string());
                }
                continue;
            }

            // Message context
            if line.starts_with("msgctxt ") {
                in_msgctxt = true;
                in_msgid = false;
                in_msgid_plural = false;
                in_msgstr = false;
                in_msgstr_plural = None;

                if let Some(quoted) = extract_quoted(line, "msgctxt ") {
                    current_msgctxt = Some(Self::unescape(&quoted));
                }
                continue;
            }

            // Message ID
            if line.starts_with("msgid ") {
                in_msgid = true;
                in_msgctxt = false;
                in_msgid_plural = false;
                in_msgstr = false;
                in_msgstr_plural = None;

                if let Some(quoted) = extract_quoted(line, "msgid ") {
                    current_msgid = Self::unescape(&quoted);
                    header_entry = current_msgid.is_empty() && !header_seen;
                }
                continue;
            }

            // Plural message ID
            if line.starts_with("msgid_plural ") {
                in_msgid_plural = true;
                in_msgid = false;
                in_msgctxt = false;
                in_msgstr = false;
                in_msgstr_plural = None;

                if let Some(quoted) = extract_quoted(line, "msgid_plural ") {
                    current_msgid_plural = Some(Self::unescape(&quoted));
                }
                continue;
            }

            // Message string (singular or indexed)
            if line.starts_with("msgstr") {
                in_msgid = false;
                in_msgid_plural = false;
                in_msgctxt = false;

                if line.starts_with("msgstr[") {
                    // Plural form msgstr[N]
                    let (index, value) = Self::parse_plural_msgstr(line)?;
                    if current_msgstr_plural.insert(index, value).is_some() {
                        return Err(ParserError::InvalidFormat(format!(
                            "duplicate PO plural form index: {index}"
                        )));
                    }
                    in_msgstr_plural = Some(index);
                    in_msgstr = false;
                } else {
                    // Singular msgstr
                    in_msgstr = true;
                    in_msgstr_plural = None;

                    if let Some(quoted) = extract_quoted(line, "msgstr ") {
                        current_msgstr = Self::unescape(&quoted);
                    }
                }
                continue;
            }

            // Continuation line (quoted string)
            if line.starts_with('"') && line.ends_with('"') && line.len() >= 2 {
                let quoted = &line[1..line.len() - 1];
                let unescaped = Self::unescape(quoted);

                if in_msgctxt {
                    if let Some(ref mut ctx) = current_msgctxt {
                        ctx.push_str(&unescaped);
                    }
                } else if in_msgid {
                    current_msgid.push_str(&unescaped);
                } else if in_msgid_plural {
                    if let Some(ref mut pl) = current_msgid_plural {
                        pl.push_str(&unescaped);
                    }
                } else if in_msgstr {
                    current_msgstr.push_str(&unescaped);
                } else if let Some(idx) = in_msgstr_plural {
                    let Some(value) = current_msgstr_plural.get_mut(&idx) else {
                        return Err(ParserError::InvalidFormat(format!(
                            "missing PO plural form for continuation: {idx}"
                        )));
                    };
                    value.push_str(&unescaped);
                }
            }
        }

        // Flush last entry
        if header_entry {
            metadata
                .properties
                .insert("housecat:po-header:v1".into(), current_msgstr.clone());
            target_lang = Self::header_language(&current_msgstr).or(target_lang);
            declared_plural_form_count =
                Self::header_plural_form_count(&current_msgstr).or(declared_plural_form_count);
        }
        flush_entry(
            &mut segments,
            &current_msgctxt,
            &current_msgid,
            &current_msgid_plural,
            &current_msgstr,
            &current_msgstr_plural,
            &current_comments,
            &current_flags,
            &current_references,
            header_entry,
            declared_plural_form_count,
        );

        Ok(ParsedFile {
            segments,
            source_lang,
            target_lang,
            format: FileFormat::Po,
            metadata: source_metadata(&raw_content, metadata),
        })
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        // Validate internal plural metadata before creating an output file.
        // This makes malformed hand-constructed ParsedFile values fail without
        // truncating an existing destination.
        for segment in &file.segments {
            if segment.properties.contains_key("msgid_plural") {
                Self::plural_indices(&segment.properties)?;
            }
        }
        if let Some(template) = file.metadata.properties.get(super::SOURCE_TEMPLATE_KEY) {
            let mut segments_by_identity = HashMap::new();
            for segment in &file.segments {
                let identity = PoEntryIdentity::from_segment(segment);
                if segments_by_identity.insert(identity, segment).is_some() {
                    return Err(ParserError::InvalidFormat(
                        "duplicate PO entry identity cannot be written safely".to_string(),
                    ));
                }
            }

            let mut output = String::with_capacity(template.len());
            let mut header_seen = false;
            let mut used = HashSet::new();
            for block in split_template_blocks(template) {
                let has_msgid = block
                    .body
                    .lines()
                    .any(|line| line.trim().starts_with("msgid \""));
                let is_header =
                    !header_seen && block.body.lines().any(|line| line.trim() == "msgid \"\"");
                if is_header {
                    header_seen = true;
                    output.push_str(&block.body);
                    output.push_str(&block.separator);
                    continue;
                }
                if !has_msgid {
                    output.push_str(&block.body);
                    output.push_str(&block.separator);
                    continue;
                }

                let original = parse_template_entry(&block.body)?;
                let identity = PoEntryIdentity::from_segment(&original);
                let Some(segment) = segments_by_identity.get(&identity) else {
                    return Err(ParserError::InvalidFormat(
                        "PO template entry has no matching parsed segment".to_string(),
                    ));
                };
                if !used.insert(identity) {
                    return Err(ParserError::InvalidFormat(
                        "duplicate PO template entry identity cannot be written safely".to_string(),
                    ));
                }
                if plural_targets_unchanged(&original, segment) {
                    output.push_str(&block.body);
                } else {
                    output.push_str(&replace_msgstr(&block.body, segment)?);
                }
                output.push_str(&block.separator);
            }
            if used.len() != segments_by_identity.len() {
                return Err(ParserError::InvalidFormat(
                    "parsed PO segments do not match the source template".to_string(),
                ));
            }
            std::fs::write(path, output)?;
            return Ok(());
        }
        let mut output = File::create(path)?;

        // Write header if not present
        let has_header = file
            .segments
            .first()
            .map(|s| s.source.is_empty())
            .unwrap_or(false);

        if let Some(header) = file.metadata.properties.get("housecat:po-header:v1") {
            writeln!(output, "msgid \"\"")?;
            write!(output, "{}", Self::format_multiline("msgstr", header))?;
            writeln!(output)?;
        } else if !has_header {
            writeln!(output, "# SOME DESCRIPTIVE TITLE.")?;
            writeln!(
                output,
                "# Copyright (C) YEAR THE PACKAGE'S COPYRIGHT HOLDER"
            )?;
            writeln!(
                output,
                "# This file is distributed under the same license as the PACKAGE package."
            )?;
            writeln!(output, "# FIRST AUTHOR <EMAIL@ADDRESS>, YEAR.")?;
            writeln!(output, "#")?;
            writeln!(output, "msgid \"\"")?;
            writeln!(output, "msgstr \"\"")?;
            writeln!(output, "\"Content-Type: text/plain; charset=UTF-8\\n\"")?;
            writeln!(output, "\"Content-Transfer-Encoding: 8bit\\n\"")?;
            if let Some(ref lang) = file.target_lang {
                writeln!(output, "\"Language: {lang}\\n\"")?;
            }
            writeln!(output)?;
        }

        for segment in &file.segments {
            // Skip header entry in output (already written)
            if segment.source.is_empty() && !has_header {
                continue;
            }

            // Write comments
            for note in &segment.notes {
                writeln!(output, "#. {note}")?;
            }

            // Write references
            if let Some(refs) = segment.properties.get("references") {
                writeln!(output, "#: {refs}")?;
            }

            // Write flags
            if let Some(flags) = segment.properties.get("flags") {
                writeln!(output, "#, {flags}")?;
            } else if segment.state.as_deref() == Some("needs-translation") {
                writeln!(output, "#, fuzzy")?;
            }

            // Write msgctxt
            if let Some(ref ctx) = segment.context {
                write!(output, "{}", Self::format_multiline("msgctxt", ctx))?;
            }

            // Write msgid
            write!(
                output,
                "{}",
                Self::format_multiline("msgid", &segment.source)
            )?;

            // Write msgid_plural if present
            if let Some(plural) = segment.properties.get("msgid_plural") {
                write!(output, "{}", Self::format_multiline("msgid_plural", plural))?;
            }

            // Write msgstr (or msgstr[N] for plurals)
            if segment.properties.contains_key("msgid_plural") {
                // Plural forms
                for index in Self::plural_indices(&segment.properties)? {
                    let value = if index == 0 {
                        // Form zero is the legacy editable target. Its
                        // metadata records presence; the target records its
                        // current value, including an explicit user clear.
                        segment.target.clone()
                    } else {
                        segment
                            .properties
                            .get(&format!("msgstr_{index}"))
                            .cloned()
                            .expect("plural index came from properties")
                    };
                    write!(
                        output,
                        "{}",
                        Self::format_multiline(&format!("msgstr[{index}]"), &value)
                    )?;
                }
            } else {
                write!(
                    output,
                    "{}",
                    Self::format_multiline("msgstr", &segment.target)
                )?;
            }

            writeln!(output)?;
        }

        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["po", "pot"]
    }
}

fn parse_template_entry(block: &str) -> ParserResult<ParsedSegment> {
    let mut context = None;
    let mut msgid = String::new();
    let mut msgid_plural = None;
    let mut msgstr = String::new();
    let mut msgstr_plural = BTreeMap::new();
    let mut field = None;
    let mut seen_msgid = false;
    let mut seen_msgstr = false;

    for raw_line in block.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(quoted) = extract_quoted(line, "msgctxt") {
            if context.is_some() {
                return Err(ParserError::InvalidFormat(
                    "duplicate PO context directive".into(),
                ));
            }
            context = Some(PoParser::unescape(&quoted));
            field = Some(PoTemplateField::Context);
        } else if let Some(quoted) = extract_quoted(line, "msgid_plural") {
            if msgid_plural.is_some() {
                return Err(ParserError::InvalidFormat(
                    "duplicate PO plural source directive".into(),
                ));
            }
            msgid_plural = Some(PoParser::unescape(&quoted));
            field = Some(PoTemplateField::MsgidPlural);
        } else if let Some(quoted) = extract_quoted(line, "msgid") {
            if seen_msgid {
                return Err(ParserError::InvalidFormat(
                    "multiple PO entries without an unambiguous separator".into(),
                ));
            }
            seen_msgid = true;
            msgid = PoParser::unescape(&quoted);
            field = Some(PoTemplateField::Msgid);
        } else if line.starts_with("msgstr[") {
            if seen_msgstr {
                return Err(ParserError::InvalidFormat(
                    "mixed singular and plural PO targets".into(),
                ));
            }
            let (index, value) = PoParser::parse_plural_msgstr(line)?;
            if msgstr_plural.insert(index, value).is_some() {
                return Err(ParserError::InvalidFormat(format!(
                    "duplicate PO template plural form index: {index}"
                )));
            }
            field = Some(PoTemplateField::MsgstrPlural(index));
        } else if let Some(quoted) = extract_quoted(line, "msgstr") {
            if seen_msgstr || !msgstr_plural.is_empty() {
                return Err(ParserError::InvalidFormat(
                    "duplicate or mixed PO target directives".into(),
                ));
            }
            seen_msgstr = true;
            msgstr = PoParser::unescape(&quoted);
            field = Some(PoTemplateField::Msgstr);
        } else if line.starts_with('"') && line.ends_with('"') && line.len() >= 2 {
            let value = PoParser::unescape(&line[1..line.len() - 1]);
            match field.as_ref() {
                Some(PoTemplateField::Context) => context
                    .as_mut()
                    .ok_or_else(|| ParserError::InvalidFormat("missing PO context".to_string()))?
                    .push_str(&value),
                Some(PoTemplateField::Msgid) => msgid.push_str(&value),
                Some(PoTemplateField::MsgidPlural) => msgid_plural
                    .as_mut()
                    .ok_or_else(|| {
                        ParserError::InvalidFormat("missing PO plural source".to_string())
                    })?
                    .push_str(&value),
                Some(PoTemplateField::Msgstr) => msgstr.push_str(&value),
                Some(PoTemplateField::MsgstrPlural(index)) => msgstr_plural
                    .get_mut(index)
                    .ok_or_else(|| {
                        ParserError::InvalidFormat("missing PO plural target".to_string())
                    })?
                    .push_str(&value),
                None => {
                    return Err(ParserError::InvalidFormat(
                        "PO continuation has no field".to_string(),
                    ));
                }
            }
        } else {
            return Err(ParserError::InvalidFormat(format!(
                "unrecognized PO template line: {raw_line}"
            )));
        }
    }

    if msgid.is_empty() && msgid_plural.is_none() {
        return Err(ParserError::InvalidFormat(
            "PO template entry has no identifiable source".to_string(),
        ));
    }
    let mut properties = std::collections::HashMap::new();
    if let Some(plural) = msgid_plural {
        properties.insert("msgid_plural".to_string(), plural);
    }
    for (index, target) in msgstr_plural {
        properties.insert(format!("msgstr_{index}"), target);
    }
    let target = if properties.contains_key("msgid_plural") {
        properties.get("msgstr_0").cloned().unwrap_or_default()
    } else {
        msgstr
    };
    Ok(ParsedSegment {
        id: context.clone(),
        source: msgid,
        // The template entry is compared by text only; its lift is the same
        // rule so the pair stays valid.
        target_present: !target.is_empty(),
        target,
        state: None,
        notes: Vec::new(),
        context,
        max_length: None,
        speaker: None,
        properties,
    })
}

fn split_template_blocks(template: &str) -> Vec<PoTemplateBlock> {
    let mut blocks = Vec::new();
    let mut body = String::new();
    let mut separator = String::new();

    for line in template.split_inclusive('\n') {
        let content = line
            .strip_suffix('\n')
            .and_then(|without_lf| without_lf.strip_suffix('\r').or(Some(without_lf)))
            .unwrap_or(line);
        if content.trim().is_empty() {
            if body.is_empty() {
                // Preserve leading whitespace as part of the first block.
                body.push_str(line);
            } else {
                separator.push_str(line);
            }
        } else {
            if !separator.is_empty() {
                blocks.push(PoTemplateBlock {
                    body: std::mem::take(&mut body),
                    separator: std::mem::take(&mut separator),
                });
            }
            body.push_str(line);
        }
    }
    if !body.is_empty() || !separator.is_empty() {
        blocks.push(PoTemplateBlock { body, separator });
    }
    blocks
}

fn plural_targets_unchanged(original: &ParsedSegment, segment: &ParsedSegment) -> bool {
    if original.properties.contains_key("msgid_plural") {
        original.target == segment.target
            && PoParser::plural_indices(&original.properties).ok()
                == PoParser::plural_indices(&segment.properties).ok()
            && PoParser::plural_indices(&original.properties)
                .ok()
                .is_some_and(|indices| {
                    indices.into_iter().all(|index| {
                        original.properties.get(&format!("msgstr_{index}"))
                            == segment.properties.get(&format!("msgstr_{index}"))
                    })
                })
    } else {
        original.target == segment.target
    }
}

fn replace_msgstr(block: &str, segment: &ParsedSegment) -> ParserResult<String> {
    let newline = if block.contains("\r\n") { "\r\n" } else { "\n" };
    let had_terminal_newline = block.ends_with('\n');
    let mut lines: Vec<String> = block
        .split_terminator('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_string())
        .collect();
    let plural = segment.properties.contains_key("msgid_plural");
    let indices = if plural {
        PoParser::plural_indices(&segment.properties)?
    } else {
        vec![0]
    };
    for index in indices {
        let prefix = if plural {
            format!("msgstr[{index}]")
        } else {
            "msgstr".to_string()
        };
        let Some(pos) = lines.iter().position(|line| {
            line.strip_prefix(&prefix)
                .and_then(|rest| rest.chars().next())
                .is_some_and(char::is_whitespace)
        }) else {
            if plural {
                return Err(ParserError::InvalidFormat(format!(
                    "PO template does not contain plural form {index}"
                )));
            }
            break;
        };
        let value = if plural {
            if index == 0 {
                // `target` is the editor's canonical value.  Metadata may be
                // stale after import, so it must not overwrite an edited
                // first plural form.
                segment.target.clone()
            } else {
                segment
                    .properties
                    .get(&format!("msgstr_{index}"))
                    .cloned()
                    .unwrap_or_else(|| segment.target.clone())
            }
        } else {
            segment.target.clone()
        };
        let rendered = PoParser::format_multiline(&prefix, &value);
        let replacement: Vec<String> = rendered
            .split_terminator('\n')
            .map(str::to_string)
            .collect();
        let mut end = pos + 1;
        while end < lines.len() && lines[end].trim_start().starts_with('"') {
            end += 1;
        }
        lines.splice(pos..end, replacement);
        if !plural {
            break;
        }
    }
    let mut output = lines.join(newline);
    if had_terminal_newline {
        output.push_str(newline);
    }
    Ok(output)
}

/// Extract quoted string from a line like 'prefix "content"'
fn extract_quoted(line: &str, prefix: &str) -> Option<String> {
    let rest = line.strip_prefix(prefix)?;
    let trimmed = rest.trim();

    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        Some(trimmed[1..trimmed.len() - 1].to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn ambiguous_adjacent_entries_cannot_retarget_output() {
        let input = "msgid \"One\"\nmsgid_plural \"Ones\"\nmsgstr[0] \"UN\"\nmsgid \"Two\"\nmsgid_plural \"Twos\"\nmsgstr[1] \"DEUXS\"\n";
        let parser = PoParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        parsed.segments[0].target = "CHANGED".into();
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("output.po");
        std::fs::write(&output, "sentinel").unwrap();
        assert!(parser.write_file(&output, &parsed).is_err());
        assert_eq!(std::fs::read_to_string(output).unwrap(), "sentinel");
    }

    #[test]
    fn template_free_export_preserves_plural_rule_and_custom_header() {
        let input = "msgid \"\"\nmsgstr \"Language: fr\\nPlural-Forms: nplurals=2; plural=(n > 1);\\nX-Client: preserved\\n\"\n\nmsgid \"One\"\nmsgid_plural \"Ones\"\nmsgstr[0] \"UN\"\nmsgstr[1] \"UNS\"\n";
        let parser = PoParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        let header = parsed.metadata.properties["housecat:po-header:v1"].clone();
        parsed
            .metadata
            .properties
            .remove(super::super::SOURCE_TEMPLATE_KEY);
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("output.po");
        parser.write_file(&output, &parsed).unwrap();
        let restored = parser.parse_file(&output).unwrap();
        assert_eq!(
            restored.metadata.properties["housecat:po-header:v1"],
            header
        );
        assert_eq!(restored.segments[0].target, "UN");
        assert_eq!(restored.segments[0].properties["msgstr_1"], "UNS");
    }

    use super::*;
    use std::process::Command;

    const PO_SAMPLE: &str = r#"# Translation file
# Copyright (C) 2024
msgid ""
msgstr ""
"Content-Type: text/plain; charset=UTF-8\n"
"Language: ja\n"

#: src/main.c:10
#, fuzzy
msgid "Hello, world!"
msgstr "こんにちは、世界！"

#. Developer comment
#: src/main.c:20
msgctxt "menu"
msgid "File"
msgstr "ファイル"

#: src/main.c:30
msgid "One item"
msgid_plural "Multiple items"
msgstr[0] "1件"
msgstr[1] "複数件"
"#;

    #[test]
    fn test_parse_po() {
        let parser = PoParser::new();
        let result = parser.parse_bytes(PO_SAMPLE.as_bytes()).unwrap();

        // Should have 3 entries (header is skipped for empty msgid entries)
        assert!(result.segments.len() >= 2);

        // Check first real entry
        let hello = result
            .segments
            .iter()
            .find(|s| s.source == "Hello, world!")
            .unwrap();
        assert_eq!(hello.target, "こんにちは、世界！");
        assert_eq!(hello.state.as_deref(), Some("needs-translation")); // fuzzy flag

        // Check entry with context
        let file_entry = result.segments.iter().find(|s| s.source == "File").unwrap();
        assert_eq!(file_entry.target, "ファイル");
        assert_eq!(file_entry.context.as_deref(), Some("menu"));
    }

    #[test]
    fn template_export_preserves_header_flags_references_and_plural_fields() {
        let input = "# translator\nmsgid \"\"\nmsgstr \"Language: ja\\n\"\n\n#: menu.rs:1\n#, fuzzy\nmsgctxt \"menu\"\nmsgid \"One\"\nmsgid_plural \"Many\"\nmsgstr[0] \"Old\"\nmsgstr[1] \"Olds\"\n";
        let parser = PoParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        parsed.segments[0].target = "New".into();
        parsed.segments[0]
            .properties
            .insert("msgstr_0".into(), "New".into());
        parsed.segments[0]
            .properties
            .insert("msgstr_1".into(), "News".into());
        let path = std::env::temp_dir().join(format!("housecat-po-{}.po", uuid::Uuid::new_v4()));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(output.contains("Language: ja"));
        assert!(output.contains("#, fuzzy"));
        assert!(output.contains("#: menu.rs:1"));
        assert!(output.contains("msgstr[1] \"News\""));
    }

    #[test]
    fn template_export_preserves_multiline_msgid_alignment_and_terminal_newline() {
        let input = r#"msgid ""
"header\n"
msgstr ""

msgid ""
"first "
"continued"
msgstr "old"
"#;
        let parser = PoParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        let segment = parsed
            .segments
            .iter_mut()
            .find(|s| s.source == "first continued")
            .unwrap();
        segment.target = "new translation".into();
        assert_eq!(segment.target, "new translation");
        let path =
            std::env::temp_dir().join(format!("housecat-po-multiline-{}.po", uuid::Uuid::new_v4()));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(output.contains("msgid \"\"\n\"first \"\n\"continued\""));
        assert!(output.contains("msgstr \"new translation\""), "{}", output);
        assert!(output.ends_with('\n'));
    }

    #[test]
    fn template_export_uses_edited_target_for_plural_zero() {
        let input = "msgid \"One\"\nmsgid_plural \"Many\"\nmsgstr[0] \"old zero\"\nmsgstr[1] \"old many\"\n";
        let parser = PoParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        assert_eq!(parsed.segments.len(), 1);
        parsed.segments[0].target = "edited zero".into();
        parsed.segments[0]
            .properties
            .insert("msgstr_0".into(), "stale zero".into());
        parsed.segments[0]
            .properties
            .insert("msgstr_1".into(), "edited many".into());
        let path =
            std::env::temp_dir().join(format!("housecat-po-plural-{}.po", uuid::Uuid::new_v4()));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(output.contains("msgstr[0] \"edited zero\""), "{output}");
        assert!(!output.contains("stale zero"), "{output}");
        assert!(output.contains("msgstr[1] \"edited many\""), "{output}");
    }

    fn fixture_path(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("tests/acceptance/competitive/variants")
            .join(name)
    }

    fn assert_python_fixture_oracle(case: &str, output: &std::path::Path) {
        let status = Command::new("python")
            .arg(fixture_path("validate_variants.py"))
            .arg(case)
            .arg(output)
            .status()
            .expect("Python standard-library fixture oracle is available");
        assert!(status.success(), "fixture oracle failed for {case}");
    }

    #[test]
    fn all_plural_forms_project_zero_and_noop_without_loss() {
        let input_path = fixture_path("po-all-forms.input.po");
        let input = std::fs::read(&input_path).unwrap();
        let parser = PoParser::new();
        let parsed = parser.parse_bytes(&input).unwrap();
        assert_eq!(parsed.target_lang.as_deref(), Some("fr"));
        assert_eq!(parsed.segments.len(), 1);
        let segment = &parsed.segments[0];
        assert_eq!(segment.target, "Supprimer un fichier");
        assert_eq!(
            segment.properties.get("msgstr_0").map(String::as_str),
            Some("Supprimer un fichier")
        );
        assert_eq!(
            segment.properties.get("msgstr_1").map(String::as_str),
            Some("Supprimer {count} fichiers")
        );
        assert_eq!(segment.state.as_deref(), Some("needs-translation"));
        assert_eq!(segment.context.as_deref(), Some("toolbar.delete"));
        assert_eq!(
            segment.properties.get("references").map(String::as_str),
            Some("src/menu.rs:42 src/toolbar.rs:9")
        );

        let temp = tempfile::tempdir().unwrap();
        let output = temp.path().join("all-forms.po");
        parser.write_file(&output, &parsed).unwrap();
        assert_python_fixture_oracle("po-noop", &output);
    }

    #[test]
    fn plural_zero_edit_and_explicit_clear_do_not_touch_sibling() {
        let parser = PoParser::new();
        let input = std::fs::read(fixture_path("po-all-forms.input.po")).unwrap();
        let mut parsed = parser.parse_bytes(&input).unwrap();
        parsed.segments[0].target = "Supprimer exactement un fichier".into();
        let temp = tempfile::tempdir().unwrap();
        let edited = temp.path().join("edited.po");
        parser.write_file(&edited, &parsed).unwrap();
        let edited = parser.parse_file(&edited).unwrap();
        assert_eq!(edited.segments[0].target, "Supprimer exactement un fichier");
        assert_eq!(
            edited.segments[0]
                .properties
                .get("msgstr_1")
                .map(String::as_str),
            Some("Supprimer {count} fichiers")
        );

        parsed.segments[0].target.clear();
        let cleared_path = temp.path().join("cleared.po");
        parser.write_file(&cleared_path, &parsed).unwrap();
        let cleared = parser.parse_file(&cleared_path).unwrap();
        assert!(cleared.segments[0].target.is_empty());
        assert!(cleared.segments[0].properties.contains_key("msgstr_0"));
        assert_eq!(
            cleared.segments[0]
                .properties
                .get("msgstr_1")
                .map(String::as_str),
            Some("Supprimer {count} fichiers")
        );
    }

    #[test]
    fn sparse_plural_indices_and_explicit_empty_forms_are_not_normalized() {
        let parser = PoParser::new();
        let input = std::fs::read(fixture_path("po-sparse-empty.input.po")).unwrap();
        let parsed = parser.parse_bytes(&input).unwrap();
        assert_eq!(parsed.target_lang.as_deref(), Some("ja"));
        assert_eq!(parsed.segments[0].target, "");
        assert!(!parsed.segments[0].properties.contains_key("msgstr_0"));
        assert_eq!(
            parsed.segments[0]
                .properties
                .get("msgstr_1")
                .map(String::as_str),
            Some("複数ファイル")
        );
        assert_eq!(
            parsed.segments[0]
                .properties
                .get("msgstr_3")
                .map(String::as_str),
            Some("")
        );
        assert_eq!(parsed.segments[0].state.as_deref(), Some("initial"));

        let temp = tempfile::tempdir().unwrap();
        let template_output = temp.path().join("sparse-template.po");
        parser.write_file(&template_output, &parsed).unwrap();
        assert_python_fixture_oracle("po-noop-sparse", &template_output);

        let mut template_free = parsed.clone();
        template_free.metadata.properties.clear();
        let rebuilt_output = temp.path().join("sparse-rebuilt.po");
        parser.write_file(&rebuilt_output, &template_free).unwrap();
        let rebuilt = std::fs::read_to_string(&rebuilt_output).unwrap();
        assert!(!rebuilt.contains("msgstr[0]"), "{rebuilt}");
        assert!(rebuilt.contains("msgstr[1] \"複数ファイル\""), "{rebuilt}");
        assert!(rebuilt.contains("msgstr[3] \"\""), "{rebuilt}");
    }

    #[test]
    fn plural_status_requires_every_header_declared_form() {
        let parser = PoParser::new();
        let missing_zero = "msgid \"\"\nmsgstr \"\"\n\"Plural-Forms: nplurals=2; plural=(n != 1);\\n\"\n\nmsgid \"One\"\nmsgid_plural \"Many\"\nmsgstr[0] \"\"\nmsgstr[1] \"many\"\n";
        let parsed = parser.parse_bytes(missing_zero.as_bytes()).unwrap();
        assert_eq!(parsed.segments[0].state.as_deref(), Some("initial"));

        let all_present = missing_zero.replace("msgstr[0] \"\"", "msgstr[0] \"one\"");
        let parsed = parser.parse_bytes(all_present.as_bytes()).unwrap();
        assert_eq!(parsed.segments[0].state.as_deref(), Some("translated"));

        let no_header = "msgid \"One\"\nmsgid_plural \"Many\"\nmsgstr[1] \"represented\"\n";
        let parsed = parser.parse_bytes(no_header.as_bytes()).unwrap();
        // Without nplurals the parser can validate only represented forms; a
        // later PO validator must decide whether an absent index is required.
        assert_eq!(parsed.segments[0].state.as_deref(), Some("translated"));
    }

    #[test]
    fn template_structure_and_multiline_targets_preserve_noop_and_edit_scope() {
        let parser = PoParser::new();
        let temp = tempfile::tempdir().unwrap();

        let whitespace =
            std::fs::read_to_string(fixture_path("po-whitespace-separator.input.template.po"))
                .unwrap()
                .replace("@@SPACE_ONLY_SEPARATOR@@", " ")
                .into_bytes();
        let whitespace_parsed = parser.parse_bytes(&whitespace).unwrap();
        assert_eq!(whitespace_parsed.segments.len(), 2);
        let whitespace_output = temp.path().join("whitespace.po");
        parser
            .write_file(&whitespace_output, &whitespace_parsed)
            .unwrap();
        assert_python_fixture_oracle("po-noop-whitespace-separator", &whitespace_output);

        let leading = std::fs::read(fixture_path("po-leading-newline.input.po")).unwrap();
        let mut leading_parsed = parser.parse_bytes(&leading).unwrap();
        assert_eq!(leading_parsed.segments[0].target, "\nOne");
        let leading_output = temp.path().join("leading.po");
        parser.write_file(&leading_output, &leading_parsed).unwrap();
        assert_python_fixture_oracle("po-noop-leading-newline", &leading_output);
        leading_parsed.segments[0].target = "\nChanged".into();
        let leading_edited = temp.path().join("leading-edited.po");
        parser.write_file(&leading_edited, &leading_parsed).unwrap();
        assert_eq!(
            parser.parse_file(&leading_edited).unwrap().segments[0].target,
            "\nChanged"
        );

        let indented =
            "msgid \"One\"\nmsgid_plural \"Many\"\nmsgstr[0] \"\"\n  \"One\"\nmsgstr[1] \"many\"\n";
        let mut indented_parsed = parser.parse_bytes(indented.as_bytes()).unwrap();
        indented_parsed.segments[0].target = "Changed".into();
        let indented_output = temp.path().join("indented-edited.po");
        parser
            .write_file(&indented_output, &indented_parsed)
            .unwrap();
        let indented_reparsed = parser.parse_file(&indented_output).unwrap();
        assert_eq!(indented_reparsed.segments[0].target, "Changed");
        assert_eq!(
            indented_reparsed.segments[0]
                .properties
                .get("msgstr_1")
                .map(String::as_str),
            Some("many")
        );

        let crlf = b"msgid \"One\"\r\nmsgid_plural \"Many\"\r\nmsgstr[0] \"one\"\r\nmsgstr[1] \"many\"\r\n";
        let crlf_parsed = parser.parse_bytes(crlf).unwrap();
        let crlf_output = temp.path().join("crlf.po");
        parser.write_file(&crlf_output, &crlf_parsed).unwrap();
        assert_eq!(std::fs::read(&crlf_output).unwrap(), crlf);
    }

    #[test]
    fn multiline_escaped_japanese_plural_forms_round_trip() {
        let input = "msgid \"One \\\"file\\\"\"\nmsgid_plural \"Many files\\\\paths\"\nmsgstr[0] \"\"\n\"ひとつ\\n\"\n\"\\\"ファイル\\\"\"\nmsgstr[2] \"複数\\\\パス\"\n";
        let parser = PoParser::new();
        let parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        assert_eq!(parsed.segments[0].target, "ひとつ\n\"ファイル\"");
        assert_eq!(
            parsed.segments[0]
                .properties
                .get("msgstr_2")
                .map(String::as_str),
            Some("複数\\パス")
        );
        let temp = tempfile::tempdir().unwrap();
        let output = temp.path().join("escaped.po");
        parser.write_file(&output, &parsed).unwrap();
        let reparsed = parser.parse_file(&output).unwrap();
        assert_eq!(reparsed.segments[0].target, "ひとつ\n\"ファイル\"");
        assert_eq!(
            reparsed.segments[0]
                .properties
                .get("msgstr_2")
                .map(String::as_str),
            Some("複数\\パス")
        );
    }

    #[test]
    fn invalid_or_duplicate_plural_indices_fail_before_output() {
        let parser = PoParser::new();
        for invalid in [
            "msgid \"One\"\nmsgid_plural \"Many\"\nmsgstr[] \"bad\"\n",
            "msgid \"One\"\nmsgid_plural \"Many\"\nmsgstr[not-a-number] \"bad\"\n",
            "msgid \"One\"\nmsgid_plural \"Many\"\nmsgstr[10001] \"bad\"\n",
            "msgid \"One\"\nmsgid_plural \"Many\"\nmsgstr[1] \"first\"\nmsgstr[1] \"second\"\n",
        ] {
            assert!(parser.parse_bytes(invalid.as_bytes()).is_err(), "{invalid}");
        }

        let temp = tempfile::tempdir().unwrap();
        let output = temp.path().join("must-not-exist.po");
        let mut parsed = ParsedFile {
            segments: vec![ParsedSegment {
                id: None,
                source: "One".into(),
                target: "One target".into(),
                target_present: true,
                state: None,
                notes: vec![],
                context: None,
                max_length: None,
                speaker: None,
                properties: std::collections::HashMap::from([
                    ("msgid_plural".into(), "Many".into()),
                    ("msgstr_bad".into(), "bad".into()),
                ]),
            }],
            source_lang: None,
            target_lang: None,
            format: FileFormat::Po,
            metadata: FileMetadata::default(),
        };
        assert!(parser.write_file(&output, &parsed).is_err());
        assert!(!output.exists());
        parsed.segments[0].properties.remove("msgstr_bad");
        parsed.segments[0]
            .properties
            .insert("msgstr_10001".into(), "bad".into());
        assert!(parser.write_file(&output, &parsed).is_err());
        assert!(!output.exists());
    }

    #[test]
    fn test_escape_unescape() {
        let original = "Hello\nWorld\twith \"quotes\" and \\backslash";
        let escaped = PoParser::escape(original);
        let unescaped = PoParser::unescape(&escaped);
        assert_eq!(original, unescaped);
    }
}
