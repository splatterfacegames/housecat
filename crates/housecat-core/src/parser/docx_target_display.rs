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
//! nodes are reordered to match at every level (slots sharing one run's text
//! interval are joined in the typed order), and the engine's own movement
//! rules accept or refuse the result.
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


/// The text of a slot as the editor stored it. The import escapes `&`, `<`
/// and `>` in the source, but a translator types them as they are, so an
/// `&` that does not start a known reference is the character itself.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest.find(';').filter(|end| *end <= 12).and_then(|end| {
            let entity = &rest[1..end];
            let character = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => entity
                    .strip_prefix("#x")
                    .or_else(|| entity.strip_prefix("#X"))
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                    .or_else(|| entity.strip_prefix('#').and_then(|dec| dec.parse::<u32>().ok()))
                    .and_then(char::from_u32),
            }?;
            Some((character, end))
        });
        match decoded {
            Some((character, end)) => {
                out.push(character);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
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

/// Whether `rest` starts with one of the display form's tags.
fn starts_tag(rest: &str) -> bool {
    rest.starts_with("<g ") || rest.starts_with("</g>") || rest.starts_with("<x ")
}

/// Split a display-form target into slots and codes.
///
/// Inside a slot, a `<` that starts no tag is the character itself (the
/// translator typed it). Between tags, whitespace belongs to the slot before
/// it, or to the next one when nothing comes before; other text has no run to
/// go into, so it is refused.
fn parse(display: &str) -> Result<Vec<Token>, DocxTargetError> {
    let mut tokens: Vec<Token> = Vec::new();
    let mut leading = String::new();
    let mut rest = display;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("<g ") {
            let close = after.find('>').ok_or_else(|| malformed("an unclosed <g>"))?;
            let id = tag_id(&after[..close])?;
            let body = &after[close + 1..];
            let end = body.find("</g>").ok_or_else(|| malformed(format!("<g id=\"{id}\"> is not closed")))?;
            let raw = &body[..end];
            if raw.match_indices('<').any(|(at, _)| starts_tag(&raw[at..])) {
                return Err(malformed(format!("a tag inside <g id=\"{id}\">")));
            }
            let mut text = std::mem::take(&mut leading);
            text.push_str(&unescape(raw));
            tokens.push(Token::Slot { id, text });
            rest = &body[end + "</g>".len()..];
        } else if let Some(after) = rest.strip_prefix("<x ") {
            let close = after.find("/>").ok_or_else(|| malformed("an <x> that is not empty"))?;
            tokens.push(Token::Code { id: tag_id(&after[..close])? });
            rest = &after[close + 2..];
        } else {
            let next = rest
                .match_indices('<')
                .map(|(at, _)| at)
                .find(|at| starts_tag(&rest[*at..]))
                .unwrap_or(rest.len());
            let text = &rest[..next];
            if !text.trim().is_empty() {
                return Err(malformed(format!(
                    "text outside a tag ({:?}): put it inside one of the source's <g> tags",
                    text.chars().take(40).collect::<String>()
                )));
            }
            match tokens.iter_mut().rev().find_map(|token| match token {
                Token::Slot { text, .. } => Some(text),
                Token::Code { .. } => None,
            }) {
                Some(previous) => previous.push_str(&unescape(text)),
                None => leading.push_str(&unescape(text)),
            }
            rest = &rest[next..];
        }
    }
    if !leading.trim().is_empty() {
        return Err(malformed("text outside a tag"));
    }
    Ok(tokens)
}

/// The lowest target position among a node's slots and codes.
fn position(node: &DocxSourceTargetNodeV1, position_of: &HashMap<String, usize>) -> Option<usize> {
    match node {
        DocxSourceTargetNodeV1::Container { children, .. } => {
            children.iter().filter_map(|child| position(child, position_of)).min()
        }
        DocxSourceTargetNodeV1::TextTemplate { span_id } => position_of.get(span_id).copied(),
        DocxSourceTargetNodeV1::Opaque { code_id } => position_of.get(code_id).copied(),
        _ => None,
    }
}

/// `nodes` in the target's order: a node goes where its first slot or code
/// is in the target, and a node without one stays behind the node before
/// it. Already in order, nothing moves.
fn in_target_order<'a>(
    nodes: &'a [DocxSourceTargetNodeV1],
    position_of: &HashMap<String, usize>,
) -> Vec<&'a DocxSourceTargetNodeV1> {
    let mut key = 0usize;
    let mut keyed: Vec<(usize, usize, &DocxSourceTargetNodeV1)> = nodes
        .iter()
        .enumerate()
        .map(|(index, node)| {
            if let Some(found) = position(node, position_of) {
                key = found;
            }
            (key, index, node)
        })
        .collect();
    keyed.sort_by_key(|(key, index, _)| (*key, *index));
    keyed.into_iter().map(|(_, _, node)| node).collect()
}

struct Plan<'a> {
    texts: &'a HashMap<String, String>,
    codes: &'a HashSet<String>,
    position_of: &'a HashMap<String, usize>,
    /// span id to (run id, interval id).
    intervals: &'a HashMap<String, (String, String)>,
    /// interval id to its spans.
    spans: &'a HashMap<String, Vec<String>>,
}

/// Build the draft for `nodes`: the source's arrangement in the target's
/// order, with the typed text in each slot and the codes the target kept.
/// Slots that share one text interval (adjacent `<w:t>` of one run) are one
/// text there, joined in the order they were typed.
fn draft(nodes: &[DocxSourceTargetNodeV1], plan: &Plan<'_>, written: &mut HashSet<String>) -> Vec<DocxTargetDraftNodeV1> {
    let mut out = Vec::new();
    for node in in_target_order(nodes, plan.position_of) {
        match node {
            DocxSourceTargetNodeV1::Container { container_id, children } => out.push(DocxTargetDraftNodeV1::Container {
                container_id: container_id.clone(),
                children: draft(children, plan, written),
            }),
            DocxSourceTargetNodeV1::TextTemplate { span_id } => {
                let Some((run_id, interval_id)) = plan.intervals.get(span_id) else { continue };
                if !written.insert(interval_id.clone()) {
                    continue;
                }
                let mut parts: Vec<(usize, &String)> = plan.spans[interval_id]
                    .iter()
                    .filter_map(|span| Some((*plan.position_of.get(span)?, plan.texts.get(span)?)))
                    .collect();
                parts.sort_by_key(|(at, _)| *at);
                let text: String = parts.into_iter().map(|(_, text)| text.as_str()).collect();
                if text.is_empty() {
                    continue;
                }
                out.push(DocxTargetDraftNodeV1::Text {
                    destination_run_id: run_id.clone(),
                    destination_text_interval_id: interval_id.clone(),
                    text,
                });
            }
            DocxSourceTargetNodeV1::Opaque { code_id } => {
                if plan.codes.contains(code_id) {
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
    for (at, token) in tokens.iter().enumerate() {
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
                position_of.insert(span_id.clone(), at);
            }
            (Token::Code { .. }, Item::Code { code_id }) => {
                codes.insert(code_id.clone());
                position_of.insert(code_id.clone(), at);
            }
            _ => return Err(DocxTargetError::ReferenceKindMismatch(format!("display id {id}"))),
        }
    }
    let mut intervals: HashMap<String, (String, String)> = HashMap::new();
    let mut spans: HashMap<String, Vec<String>> = HashMap::new();
    for interval in &skeleton.text_intervals {
        for span in &interval.source_span_ids {
            intervals.insert(span.clone(), (interval.source_run_id.clone(), interval.interval_id.clone()));
        }
        spans.insert(interval.interval_id.clone(), interval.source_span_ids.clone());
    }
    let plan = Plan { texts: &texts, codes: &codes, position_of: &position_of, intervals: &intervals, spans: &spans };
    let mut written = HashSet::new();
    let roots = draft(&skeleton.source_tree, &plan, &mut written);
    author_docx_target_v1(context, skeleton, DocxTargetIntentV1::Graph(DocxTargetGraphDraftV1 { roots }))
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
        assert_eq!(unescape("a &lt;b&gt; &#65;"), "a <b> A");
    }

    #[test]
    fn what_a_translator_types_as_it_is_stays_as_it_is() {
        // An & or < typed in a slot is the character, not markup.
        assert_eq!(
            parse("<g id=\"1\">R&D: x < y &amp; done</g>").unwrap(),
            vec![Token::Slot { id: 1, text: "R&D: x < y & done".into() }]
        );
        // A space typed between two slots stays in the line, in the slot
        // before it; one before every slot goes to the first.
        assert_eq!(
            parse(" <g id=\"1\">two</g> <g id=\"2\">words</g>").unwrap(),
            vec![Token::Slot { id: 1, text: " two ".into() }, Token::Slot { id: 2, text: "words".into() }]
        );
    }
}
