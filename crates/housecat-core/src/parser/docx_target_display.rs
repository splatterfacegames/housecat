//! Authoring a DOCX target from the display form the editor shows.
//!
//! A preserved DOCX segment's source is stored in display form: each of the
//! paragraph's text slots as `<g id="N">text</g>` and each opaque code as
//! `<x id="N"/>`, numbered in paragraph order (`annotated_source_v1`). A
//! translator types the target the same way, and F9 puts the source's tags
//! back. The preserved engine takes only a canonical target graph, so this
//! turns the display form into one through the typed authoring API
//! ([`author_docx_target_v1`]):
//! - containers (runs, hyperlinks, fields) keep the source's arrangement;
//! - each `<g id="N">` puts its text into slot N's run, in that run's text
//!   interval;
//! - each `<x id="N"/>` keeps opaque code N where the source has it;
//! - fixed anchors and occurrences stay where they are.
//!
//! When the target names the slots in another order than the source, the
//! paragraph's top-level nodes are reordered to match, and the engine's own
//! movement rules accept or refuse that.
//!
//! The numbering is checked first: the display form rebuilt from the
//! skeleton must equal the stored source, or nothing is authored.
//!
//! A target with no tags at all is refused: an untagged string on a bound
//! segment never becomes "plain text", because nothing says which run it
//! belongs in.

use std::collections::{HashMap, HashSet};

use super::codec::author_docx_target_v1;
use super::{
    CanonicalDocxTargetStateV1, DocxSourceTargetNodeV1,
    DocxTargetAuthoringContextV1, DocxTargetDraftNodeV1, DocxTargetError, DocxTargetGraphDraftV1,
    DocxTargetIntentV1, VerifiedDocxTargetSkeletonV1,
};

/// One numbered display item, in paragraph order.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    Text { span_id: String },
    Code { code_id: String },
}

/// One token of a display-form target.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Slot { id: usize, text: String },
    Code { id: usize },
}

fn malformed(message: impl Into<String>) -> DocxTargetError {
    DocxTargetError::MalformedTargetGraph(message.into())
}

fn collect_items(nodes: &[DocxSourceTargetNodeV1], out: &mut Vec<Item>) {
    for node in nodes {
        match node {
            DocxSourceTargetNodeV1::Container { children, .. } => collect_items(children, out),
            DocxSourceTargetNodeV1::TextTemplate { span_id } => out.push(Item::Text { span_id: span_id.clone() }),
            DocxSourceTargetNodeV1::Opaque { code_id } => out.push(Item::Code { code_id: code_id.clone() }),
            DocxSourceTargetNodeV1::Anchor { .. } | DocxSourceTargetNodeV1::FixedOccurrence { .. } => {}
        }
    }
}

fn escape(text: &str, out: &mut String) {
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            _ => out.push(character),
        }
    }
}

/// The paragraph's source in display form, as the import wrote it.
fn display_of_source(skeleton: &VerifiedDocxTargetSkeletonV1, items: &[Item]) -> Result<String, DocxTargetError> {
    let mut out = String::new();
    for (index, item) in items.iter().enumerate() {
        let id = index + 1;
        match item {
            Item::Text { span_id } => {
                let template = skeleton
                    .text_templates
                    .iter()
                    .find(|template| &template.span_id == span_id)
                    .ok_or_else(|| malformed(format!("text slot {id} has no template")))?;
                out.push_str(&format!("<g id=\"{id}\">"));
                escape(&template.source, &mut out);
                out.push_str("</g>");
            }
            Item::Code { .. } => out.push_str(&format!("<x id=\"{id}\"/>")),
        }
    }
    Ok(out)
}

fn unescape(text: &str) -> Result<String, DocxTargetError> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.find(';').ok_or_else(|| malformed("an & without its ;"))?;
        let entity = &rest[1..end];
        match entity {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ => {
                let code = entity
                    .strip_prefix("#x")
                    .or_else(|| entity.strip_prefix("#X"))
                    .map(|hex| u32::from_str_radix(hex, 16))
                    .or_else(|| entity.strip_prefix('#').map(|dec| dec.parse::<u32>()))
                    .ok_or_else(|| malformed(format!("unknown entity &{entity};")))?
                    .map_err(|_| malformed(format!("bad character reference &{entity};")))?;
                out.push(char::from_u32(code).ok_or_else(|| malformed(format!("bad character reference &{entity};")))?);
            }
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The `id="N"` of a tag's attributes.
fn tag_id(attributes: &str) -> Result<usize, DocxTargetError> {
    let attributes = attributes.trim();
    let value = attributes
        .strip_prefix("id=\"")
        .and_then(|rest| rest.strip_suffix('"'))
        .ok_or_else(|| malformed(format!("a tag with attributes {attributes:?}")))?;
    value.parse::<usize>().map_err(|_| malformed(format!("a tag id {value:?}")))
}

/// Split a display-form target into slots and codes. Text outside a slot
/// has no run to go into, so it is refused.
fn parse(display: &str) -> Result<Vec<Token>, DocxTargetError> {
    let mut tokens = Vec::new();
    let mut rest = display;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("<g ") {
            let close = after.find('>').ok_or_else(|| malformed("an unclosed <g>"))?;
            let id = tag_id(&after[..close])?;
            let body = &after[close + 1..];
            let end = body.find("</g>").ok_or_else(|| malformed(format!("<g id=\"{id}\"> is not closed")))?;
            let text = &body[..end];
            if text.contains('<') {
                return Err(malformed(format!("a tag inside <g id=\"{id}\">")));
            }
            tokens.push(Token::Slot { id, text: unescape(text)? });
            rest = &body[end + "</g>".len()..];
        } else if let Some(after) = rest.strip_prefix("<x ") {
            let close = after.find("/>").ok_or_else(|| malformed("an <x> that is not empty"))?;
            tokens.push(Token::Code { id: tag_id(&after[..close])? });
            rest = &after[close + 2..];
        } else {
            let next = rest.find('<').unwrap_or(rest.len());
            if next == 0 {
                return Err(malformed(format!("an unknown tag at {:?}", rest.chars().take(20).collect::<String>())));
            }
            let text = &rest[..next];
            if !text.trim().is_empty() {
                return Err(malformed(format!(
                    "text outside a tag ({:?}): put it inside one of the source's <g> tags",
                    text.chars().take(40).collect::<String>()
                )));
            }
            rest = &rest[next..];
        }
    }
    Ok(tokens)
}

/// Build the draft for `nodes`: the source's arrangement, with the typed
/// text in each slot and the codes the target kept.
fn draft(
    nodes: &[DocxSourceTargetNodeV1],
    texts: &HashMap<String, String>,
    codes: &HashSet<String>,
    intervals: &HashMap<String, (String, String)>,
    written: &mut HashSet<String>,
) -> Vec<DocxTargetDraftNodeV1> {
    let mut out = Vec::new();
    for node in nodes {
        match node {
            DocxSourceTargetNodeV1::Container { container_id, children } => out.push(DocxTargetDraftNodeV1::Container {
                container_id: container_id.clone(),
                children: draft(children, texts, codes, intervals, written),
            }),
            DocxSourceTargetNodeV1::TextTemplate { span_id } => {
                let Some(text) = texts.get(span_id).filter(|text| !text.is_empty()) else { continue };
                let Some((run_id, interval_id)) = intervals.get(span_id) else { continue };
                // Several spans can share one interval; each adds its text.
                written.insert(interval_id.clone());
                out.push(DocxTargetDraftNodeV1::Text {
                    destination_run_id: run_id.clone(),
                    destination_text_interval_id: interval_id.clone(),
                    text: text.clone(),
                });
            }
            DocxSourceTargetNodeV1::Opaque { code_id } => {
                if codes.contains(code_id) {
                    out.push(DocxTargetDraftNodeV1::OpaqueCode { code_id: code_id.clone() });
                }
            }
            DocxSourceTargetNodeV1::Anchor { anchor_id } => {
                out.push(DocxTargetDraftNodeV1::FixedAnchor { anchor_id: anchor_id.clone() })
            }
            DocxSourceTargetNodeV1::FixedOccurrence { occurrence_id } => {
                out.push(DocxTargetDraftNodeV1::FixedOccurrence { occurrence_id: occurrence_id.clone() })
            }
        }
    }
    out
}

/// The display positions a source node holds.
fn positions(node: &DocxSourceTargetNodeV1, position_of: &HashMap<String, usize>) -> Option<usize> {
    match node {
        DocxSourceTargetNodeV1::Container { children, .. } => {
            children.iter().filter_map(|child| positions(child, position_of)).min()
        }
        DocxSourceTargetNodeV1::TextTemplate { span_id } => position_of.get(span_id).copied(),
        DocxSourceTargetNodeV1::Opaque { code_id } => position_of.get(code_id).copied(),
        _ => None,
    }
}

/// Author the canonical target for `display`, the target as the editor
/// holds it, checked against `source_display`, the stored source.
pub fn author_docx_display_target_v1(
    context: &DocxTargetAuthoringContextV1,
    skeleton: &VerifiedDocxTargetSkeletonV1,
    source_display: &str,
    display: &str,
) -> Result<CanonicalDocxTargetStateV1, DocxTargetError> {
    if !display.contains('<') {
        // Never "plain text": which run would it go into? (The frozen rule;
        // there is no first-Run heuristic.)
        return Err(malformed(
            "an untagged plain string: put the text inside the source's <g> tags (F9 puts each one back)",
        ));
    }
    let mut items = Vec::new();
    collect_items(&skeleton.source_tree, &mut items);
    if display_of_source(skeleton, &items)? != source_display {
        return Err(malformed("the stored source does not match this paragraph's display numbering"));
    }
    let tokens = parse(display)?;
    let mut texts: HashMap<String, String> = HashMap::new();
    let mut codes: HashSet<String> = HashSet::new();
    let mut position_of: HashMap<String, usize> = HashMap::new();
    let mut seen = HashSet::new();
    for (position, token) in tokens.iter().enumerate() {
        let id = match token {
            Token::Slot { id, .. } | Token::Code { id } => *id,
        };
        if !seen.insert(id) {
            return Err(DocxTargetError::DuplicateReference(format!("display id {id}")));
        }
        let item = id
            .checked_sub(1)
            .and_then(|index| items.get(index))
            .ok_or_else(|| DocxTargetError::UnknownReference(format!("display id {id}")))?;
        match (token, item) {
            (Token::Slot { text, .. }, Item::Text { span_id }) => {
                texts.insert(span_id.clone(), text.clone());
                position_of.insert(span_id.clone(), position);
            }
            (Token::Code { .. }, Item::Code { code_id }) => {
                codes.insert(code_id.clone());
                position_of.insert(code_id.clone(), position);
            }
            _ => return Err(DocxTargetError::ReferenceKindMismatch(format!("display id {id}"))),
        }
    }
    let intervals: HashMap<String, (String, String)> = skeleton
        .text_intervals
        .iter()
        .flat_map(|interval| {
            interval
                .source_span_ids
                .iter()
                .map(move |span| (span.clone(), (interval.source_run_id.clone(), interval.interval_id.clone())))
        })
        .collect();

    // In the source's order unless the target reordered the slots: then the
    // top-level nodes follow the target, each unnamed one staying behind the
    // node before it.
    let mut roots: Vec<DocxSourceTargetNodeV1> = skeleton.source_tree.clone();
    let order: Vec<usize> = tokens
        .iter()
        .map(|token| match token {
            Token::Slot { id, .. } | Token::Code { id } => *id,
        })
        .collect();
    if order.windows(2).any(|pair| pair[0] > pair[1]) {
        let mut key = 0usize;
        let mut keyed: Vec<(usize, usize, DocxSourceTargetNodeV1)> = roots
            .into_iter()
            .enumerate()
            .map(|(index, node)| {
                if let Some(position) = positions(&node, &position_of) {
                    key = position;
                }
                (key, index, node)
            })
            .collect();
        keyed.sort_by_key(|(key, index, _)| (*key, *index));
        roots = keyed.into_iter().map(|(_, _, node)| node).collect();
    }
    let mut written = HashSet::new();
    let draft_roots = draft(&roots, &texts, &codes, &intervals, &mut written);
    author_docx_target_v1(context, skeleton, DocxTargetIntentV1::Graph(DocxTargetGraphDraftV1 { roots: draft_roots }))
}

#[cfg(test)]
mod tests {
    use super::{parse, unescape, Token};

    #[test]
    fn a_display_target_splits_into_slots_and_codes() {
        let tokens = parse("<g id=\"1\">Hello &amp; </g><x id=\"2\"/><g id=\"3\">world&#xD;</g>").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Slot { id: 1, text: "Hello & ".into() },
                Token::Code { id: 2 },
                Token::Slot { id: 3, text: "world\r".into() },
            ]
        );
        assert!(parse("loose <g id=\"1\">x</g>").is_err(), "text outside a tag has no run");
        assert!(parse("<g id=\"1\">a<x id=\"2\"/></g>").is_err(), "a code inside a slot");
        assert_eq!(unescape("a &lt;b&gt; &#65;").unwrap(), "a <b> A");
    }
}
