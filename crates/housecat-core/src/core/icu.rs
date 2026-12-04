//! ICU MessageFormat: a small, lossless parser for the part of the format
//! translators edit here.
//!
//! The parser keeps the original bytes. It records the spans of top-level
//! `plural`, `selectordinal` and `select` arguments and of their branches, so
//! replacing one branch cannot reformat a prefix, a sibling branch or an
//! unrelated argument. Apostrophes follow ICU's optional-quote rule: `''` is
//! a literal apostrophe, and a single apostrophe quotes syntax (`'{'`, `'}`,
//! `#'`) when it appears before it. An apostrophe in ordinary prose, as in
//! "don't", is left alone.

use std::fmt;

use serde::Serialize;

use crate::services::plurals::PluralRule;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IcuKind {
    Plural,
    SelectOrdinal,
    Select,
}

impl IcuKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Plural => "plural",
            Self::SelectOrdinal => "selectordinal",
            Self::Select => "select",
        }
    }

    fn from_type(text: &str) -> Option<Self> {
        if text.eq_ignore_ascii_case("plural") {
            Some(Self::Plural)
        } else if text.eq_ignore_ascii_case("selectordinal") {
            Some(Self::SelectOrdinal)
        } else if text.eq_ignore_ascii_case("select") {
            Some(Self::Select)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IcuBranch {
    pub selector: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IcuBlock {
    pub argument: String,
    pub kind: IcuKind,
    pub offset: Option<u32>,
    /// Which block this is among the message's blocks with the same
    /// argument, in source order. Two `{count, plural, ...}` blocks are
    /// occurrence 0 and 1, so editing one cannot overwrite the other.
    pub occurrence: u32,
    pub branches: Vec<IcuBranch>,
}

/// A parsed message. `raw` is the original string; `prefix` and `suffix` are
/// the text outside the first and last top-level block, so a caller can keep
/// the untouched parts without re-reading them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IcuMessage {
    pub raw: String,
    pub prefix: String,
    pub blocks: Vec<IcuBlock>,
    pub suffix: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IcuError {
    UnbalancedOpen(usize),
    UnbalancedClose(usize),
    UnclosedBranch { argument: String, selector: String },
    UnclosedBlock { argument: String },
    InvalidOffset(String),
    InvalidArgument(String),
    BlockNotFound { argument: String },
    BranchNotFound { argument: String, selector: String },
}

impl fmt::Display for IcuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnbalancedOpen(at) => write!(f, "unbalanced `{{` at byte {at}"),
            Self::UnbalancedClose(at) => write!(f, "unbalanced `}}` at byte {at}"),
            Self::UnclosedBranch { argument, selector } => {
                write!(f, "the `{selector}` branch of `{argument}` is not closed")
            }
            Self::UnclosedBlock { argument } => {
                write!(f, "the `{argument}` argument is not closed")
            }
            Self::InvalidOffset(text) => write!(f, "invalid plural offset `{text}`"),
            Self::InvalidArgument(text) => write!(f, "invalid argument `{text}`"),
            Self::BlockNotFound { argument } => {
                write!(f, "there is no ICU argument named `{argument}`")
            }
            Self::BranchNotFound { argument, selector } => {
                write!(f, "`{argument}` has no `{selector}` branch")
            }
        }
    }
}

impl std::error::Error for IcuError {}

#[derive(Debug, Clone, Copy)]
struct Span {
    start: usize,
    end: usize,
}

#[derive(Debug, Clone)]
struct BranchSpan {
    branch: IcuBranch,
    text_span: Span,
    whole: Span,
}

#[derive(Debug, Clone)]
struct BlockSpan {
    block: IcuBlock,
    span: Span,
    close: usize,
    branches: Vec<BranchSpan>,
}

#[derive(Debug, Clone, Default)]
struct MessageSpans {
    blocks: Vec<BlockSpan>,
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

fn skip_space(bytes: &[u8], mut at: usize, end: usize) -> usize {
    while at < end && is_space(bytes[at]) {
        at += 1;
    }
    at
}

/// If an apostrophe starts quoted text at `at`, the first byte after it.
///
/// `''` is always a literal apostrophe. A single apostrophe quotes when it
/// precedes syntax; elsewhere ("don't") it is ordinary prose. `hash` is true
/// inside a plural branch, where `#` is syntax.
fn apostrophe_end(bytes: &[u8], at: usize, end: usize, hash: bool) -> Option<usize> {
    if at >= end || bytes[at] != b'\'' {
        return None;
    }
    let next = (at + 1 < end).then(|| bytes[at + 1]);
    if next == Some(b'\'') {
        return Some(at + 2);
    }
    let quotes = matches!(next, Some(b'{') | Some(b'}')) || (hash && next == Some(b'#'));
    if !quotes {
        return None;
    }
    let mut cursor = at + 1;
    while cursor < end {
        if bytes[cursor] == b'\'' {
            if cursor + 1 < end && bytes[cursor + 1] == b'\'' {
                cursor += 2;
                continue;
            }
            return Some(cursor + 1);
        }
        cursor += 1;
    }
    // ICU treats an unmatched quote as extending to the end of the message.
    Some(end)
}

fn balanced_end(text: &str, open: usize, end: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut cursor = open;
    while cursor < end {
        if let Some(after) = apostrophe_end(bytes, cursor, end, false) {
            cursor = after;
            continue;
        }
        match bytes[cursor] {
            b'{' => depth += 1,
            b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(cursor + 1);
                }
            }
            _ => {}
        }
        cursor += 1;
    }
    None
}

fn branch_close(text: &str, open: usize, end: usize, hash: bool) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 1usize;
    let mut cursor = open + 1;
    while cursor < end {
        if let Some(after) = apostrophe_end(bytes, cursor, end, hash) {
            cursor = after;
            continue;
        }
        match bytes[cursor] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(cursor);
                }
            }
            _ => {}
        }
        cursor += 1;
    }
    None
}

enum ArgumentAt {
    Simple(usize),
    Block(BlockSpan),
}

fn parse_style(
    text: &str,
    block_start: usize,
    argument: String,
    kind: IcuKind,
    mut cursor: usize,
    end: usize,
) -> Result<BlockSpan, IcuError> {
    let bytes = text.as_bytes();
    let mut offset = None;
    if kind != IcuKind::Select {
        let after_space = skip_space(bytes, cursor, end);
        if text[after_space..end].starts_with("offset") {
            let mut at = skip_space(bytes, after_space + "offset".len(), end);
            if at < end && bytes[at] == b':' {
                at = skip_space(bytes, at + 1, end);
                let digits = at;
                while at < end && bytes[at].is_ascii_digit() {
                    at += 1;
                }
                if digits == at {
                    return Err(IcuError::InvalidOffset(text[digits..end].to_string()));
                }
                offset = text[digits..at].parse::<u32>().ok();
                if offset.is_none() {
                    return Err(IcuError::InvalidOffset(text[digits..at].to_string()));
                }
                cursor = at;
            }
        }
    }

    let mut branches = Vec::new();
    loop {
        cursor = skip_space(bytes, cursor, end);
        if cursor >= end {
            return Err(IcuError::UnclosedBlock {
                argument: argument.clone(),
            });
        }
        if bytes[cursor] == b'}' {
            let block = IcuBlock {
                argument: argument.clone(),
                kind,
                offset,
                occurrence: 0,
                branches: branches
                    .iter()
                    .map(|branch: &BranchSpan| branch.branch.clone())
                    .collect(),
            };
            return Ok(BlockSpan {
                block,
                span: Span {
                    start: block_start,
                    end: cursor + 1,
                },
                close: cursor,
                branches,
            });
        }

        let selector_start = cursor;
        while cursor < end
            && !is_space(bytes[cursor])
            && bytes[cursor] != b'{'
            && bytes[cursor] != b'}'
        {
            cursor += 1;
        }
        if selector_start == cursor {
            return Err(IcuError::InvalidArgument(
                text[selector_start..end].chars().take(16).collect(),
            ));
        }
        let selector = text[selector_start..cursor].to_string();
        cursor = skip_space(bytes, cursor, end);
        if cursor >= end || bytes[cursor] != b'{' {
            return Err(IcuError::UnclosedBranch {
                argument: argument.clone(),
                selector,
            });
        }
        let open = cursor;
        let close = branch_close(text, open, end, kind != IcuKind::Select).ok_or_else(|| {
            IcuError::UnclosedBranch {
                argument: argument.clone(),
                selector: selector.clone(),
            }
        })?;
        branches.push(BranchSpan {
            branch: IcuBranch {
                selector,
                text: text[open + 1..close].to_string(),
            },
            text_span: Span {
                start: open + 1,
                end: close,
            },
            whole: Span {
                start: selector_start,
                end: close + 1,
            },
        });
        cursor = close + 1;
    }
}

fn parse_argument(text: &str, start: usize, end: usize) -> Result<ArgumentAt, IcuError> {
    let bytes = text.as_bytes();
    let mut cursor = skip_space(bytes, start + 1, end);
    let name_start = cursor;
    while cursor < end && bytes[cursor] != b',' && bytes[cursor] != b'}' {
        if bytes[cursor] == b'{' {
            return Err(IcuError::InvalidArgument(
                text[name_start..end.min(cursor + 1)].to_string(),
            ));
        }
        if let Some(after) = apostrophe_end(bytes, cursor, end, false) {
            cursor = after;
            continue;
        }
        cursor += 1;
    }
    if cursor >= end {
        return Err(IcuError::UnbalancedOpen(start));
    }
    let argument = text[name_start..cursor].trim().to_string();
    if argument.is_empty() {
        return Err(IcuError::InvalidArgument(String::new()));
    }
    if bytes[cursor] == b'}' {
        return Ok(ArgumentAt::Simple(cursor + 1));
    }

    cursor = skip_space(bytes, cursor + 1, end);
    let type_start = cursor;
    while cursor < end && bytes[cursor] != b',' && bytes[cursor] != b'}' {
        cursor += 1;
    }
    if cursor >= end {
        return Err(IcuError::UnbalancedOpen(start));
    }
    let Some(kind) = IcuKind::from_type(text[type_start..cursor].trim()) else {
        let close = balanced_end(text, start, end).ok_or(IcuError::UnbalancedOpen(start))?;
        return Ok(ArgumentAt::Simple(close));
    };
    if bytes[cursor] == b'}' {
        return Ok(ArgumentAt::Block(BlockSpan {
            block: IcuBlock {
                argument,
                kind,
                offset: None,
                occurrence: 0,
                branches: Vec::new(),
            },
            span: Span {
                start,
                end: cursor + 1,
            },
            close: cursor,
            branches: Vec::new(),
        }));
    }
    parse_style(text, start, argument, kind, cursor + 1, end).map(ArgumentAt::Block)
}

fn parse_spans(text: &str) -> Result<MessageSpans, IcuError> {
    let bytes = text.as_bytes();
    let mut spans = MessageSpans::default();
    let mut cursor = 0usize;
    while cursor < bytes.len() {
        if let Some(after) = apostrophe_end(bytes, cursor, bytes.len(), false) {
            cursor = after;
            continue;
        }
        match bytes[cursor] {
            b'{' => match parse_argument(text, cursor, bytes.len())? {
                ArgumentAt::Simple(end) => cursor = end,
                ArgumentAt::Block(mut block) => {
                    cursor = block.span.end;
                    block.block.occurrence = spans
                        .blocks
                        .iter()
                        .filter(|seen| seen.block.argument == block.block.argument)
                        .count() as u32;
                    spans.blocks.push(block);
                }
            },
            b'}' => return Err(IcuError::UnbalancedClose(cursor)),
            _ => cursor += 1,
        }
    }
    Ok(spans)
}

/// Parse every top-level ICU plural/selectordinal/select block.
pub fn parse_icu(message: &str) -> Result<Vec<IcuBlock>, IcuError> {
    Ok(parse_spans(message)?
        .blocks
        .into_iter()
        .map(|block| block.block)
        .collect())
}

/// Parse the message and keep its outer text as well as its blocks.
pub fn parse_icu_message(message: &str) -> Result<IcuMessage, IcuError> {
    let spans = parse_spans(message)?;
    let prefix = spans
        .blocks
        .first()
        .map(|block| message[..block.span.start].to_string())
        .unwrap_or_else(|| message.to_string());
    let suffix = spans
        .blocks
        .last()
        .map(|block| message[block.span.end..].to_string())
        .unwrap_or_default();
    Ok(IcuMessage {
        raw: message.to_string(),
        prefix,
        blocks: spans.blocks.into_iter().map(|block| block.block).collect(),
        suffix,
    })
}

/// True when `message` has at least one complete top-level ICU block.
pub fn has_icu_block(message: &str) -> bool {
    parse_spans(message).is_ok_and(|spans| !spans.blocks.is_empty())
}

/// True when the text mentions an ICU construct even if it is malformed.
///
/// QA uses this so a broken block is reported instead of being mistaken for
/// prose that happens to contain a brace.
pub fn mentions_icu(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    ["plural", "selectordinal", "select"].iter().any(|kind| {
        lower.match_indices(kind).any(|(at, _)| {
            let before = lower[..at].chars().next_back();
            let after = lower[at + kind.len()..].chars().next();
            before.is_some_and(|c| c == '{' || c == ',' || c.is_whitespace())
                && after.is_some_and(|c| c == ',' || c == '}' || c.is_whitespace())
        })
    })
}

fn find_block<'a>(
    spans: &'a MessageSpans,
    argument: &str,
    occurrence: u32,
) -> Option<&'a BlockSpan> {
    spans
        .blocks
        .iter()
        .find(|block| block.block.argument == argument && block.block.occurrence == occurrence)
}

fn find_branch<'a>(block: &'a BlockSpan, selector: &str) -> Option<&'a BranchSpan> {
    block
        .branches
        .iter()
        .find(|branch| branch.branch.selector == selector)
}

/// Replace one branch's text, leaving every other byte where it was.
pub fn replace_branch(
    message: &str,
    argument: &str,
    selector: &str,
    new_text: &str,
) -> Result<String, IcuError> {
    replace_branch_at(message, argument, 0, selector, new_text)
}

/// Replace one branch of the `occurrence`-th block named `argument`.
pub fn replace_branch_at(
    message: &str,
    argument: &str,
    occurrence: u32,
    selector: &str,
    new_text: &str,
) -> Result<String, IcuError> {
    let spans = parse_spans(message)?;
    let block =
        find_block(&spans, argument, occurrence).ok_or_else(|| IcuError::BlockNotFound {
            argument: argument.to_string(),
        })?;
    let branch = find_branch(block, selector).ok_or_else(|| IcuError::BranchNotFound {
        argument: argument.to_string(),
        selector: selector.to_string(),
    })?;
    let mut out = String::with_capacity(message.len() + new_text.len());
    out.push_str(&message[..branch.text_span.start]);
    out.push_str(new_text);
    out.push_str(&message[branch.text_span.end..]);
    Ok(out)
}

/// Replace one branch's text, inserting the branch before `other` when the
/// message does not have it yet.
pub fn upsert_branch(
    message: &str,
    argument: &str,
    selector: &str,
    new_text: &str,
) -> Result<String, IcuError> {
    upsert_branch_at(message, argument, 0, selector, new_text)
}

/// Upsert one branch of the `occurrence`-th block named `argument`.
pub fn upsert_branch_at(
    message: &str,
    argument: &str,
    occurrence: u32,
    selector: &str,
    new_text: &str,
) -> Result<String, IcuError> {
    let spans = parse_spans(message)?;
    let block =
        find_block(&spans, argument, occurrence).ok_or_else(|| IcuError::BlockNotFound {
            argument: argument.to_string(),
        })?;
    if find_branch(block, selector).is_some() {
        return replace_branch_at(message, argument, occurrence, selector, new_text);
    }

    let (at, mut insertion) = if let Some(other) = find_branch(block, "other") {
        (other.whole.start, format!("{selector} {{{new_text}}} "))
    } else {
        let mut insertion = String::new();
        let previous_is_space = message[..block.close]
            .chars()
            .next_back()
            .is_some_and(char::is_whitespace);
        if !previous_is_space {
            insertion.push(' ');
        }
        insertion.push_str(&format!("{selector} {{{new_text}}}"));
        (block.close, insertion)
    };
    if at == 0 {
        insertion = format!("{insertion} ");
    }
    let mut out = String::with_capacity(message.len() + insertion.len());
    out.push_str(&message[..at]);
    out.push_str(&insertion);
    out.push_str(&message[at..]);
    Ok(out)
}

fn validate_block_syntax(spans: &MessageSpans, findings: &mut Vec<String>) {
    for block in &spans.blocks {
        if !block
            .branches
            .iter()
            .any(|branch| branch.branch.selector == "other")
        {
            findings.push(format!(
                "The `{}` {} block has no `other` branch.",
                block.block.argument,
                block.block.kind.as_str()
            ));
        }
        for branch in &block.branches {
            if !branch.branch.text.contains('{') {
                continue;
            }
            match parse_spans(&branch.branch.text) {
                Ok(nested) => validate_block_syntax(&nested, findings),
                Err(error) => findings.push(format!(
                    "The `{}` branch of `{}` is not valid ICU: {}.",
                    branch.branch.selector, block.block.argument, error
                )),
            }
        }
    }
}

/// Syntax-only checks: balanced braces, closed branches and `other`, including
/// ICU messages nested inside branch bodies.
pub fn validate_syntax(message: &str) -> Vec<String> {
    let spans = match parse_spans(message) {
        Ok(spans) => spans,
        Err(error) => return vec![error.to_string()],
    };
    let mut findings = Vec::new();
    validate_block_syntax(&spans, &mut findings);
    findings
}

fn required_categories(rule: Option<PluralRule>, kind: IcuKind) -> Vec<&'static str> {
    match kind {
        IcuKind::Select => vec!["other"],
        IcuKind::Plural | IcuKind::SelectOrdinal => {
            rule.map_or_else(|| vec!["other"], |rule| rule.required_categories().to_vec())
        }
    }
}

fn matching_target_block<'a>(target: &'a MessageSpans, source: &IcuBlock) -> Option<&'a BlockSpan> {
    target
        .blocks
        .iter()
        .find(|block| {
            block.block.argument == source.argument
                && block.block.kind == source.kind
                && block.block.occurrence == source.occurrence
        })
        .or_else(|| {
            target.blocks.iter().find(|block| {
                block.block.argument == source.argument
                    && block.block.occurrence == source.occurrence
            })
        })
}

fn target_branch<'a>(block: Option<&'a BlockSpan>, selector: &str) -> Option<&'a IcuBranch> {
    block.and_then(|block| {
        block
            .branches
            .iter()
            .find(|branch| branch.branch.selector == selector)
            .map(|branch| &branch.branch)
    })
}

fn has_count_marker(text: &str, argument: &str) -> bool {
    let bytes = text.as_bytes();
    let mut cursor = 0usize;
    while cursor < bytes.len() {
        if let Some(after) = apostrophe_end(bytes, cursor, bytes.len(), true) {
            cursor = after;
            continue;
        }
        match bytes[cursor] {
            b'#' => return true,
            b'{' => {
                if let Some(relative) = text[cursor + 1..].find('}') {
                    let close = cursor + 1 + relative;
                    let inner = &text[cursor + 1..close];
                    let name = inner.split(',').next().unwrap_or("").trim();
                    if name == argument {
                        return true;
                    }
                    cursor = close + 1;
                    continue;
                }
            }
            _ => {}
        }
        cursor += 1;
    }
    false
}

/// Validate source and target ICU messages for one target locale.
///
/// Findings are sentences for a translator, not machine codes. They cover
/// syntax, the CLDR categories the target language requires, empty required
/// branches, a lost count placeholder, and select options that no longer
/// match the source.
fn validate_icu_level(
    source_spans: &MessageSpans,
    target_spans: &MessageSpans,
    rule: Option<PluralRule>,
    findings: &mut Vec<String>,
) {
    for block in &source_spans.blocks {
        if !block
            .branches
            .iter()
            .any(|branch| branch.branch.selector == "other")
        {
            findings.push(format!(
                "The source `{}` {} block has no `other` branch.",
                block.block.argument,
                block.block.kind.as_str()
            ));
        }
    }
    for block in &target_spans.blocks {
        let source_has_it = source_spans.blocks.iter().any(|source| {
            source.block.argument == block.block.argument
                && source.block.occurrence == block.block.occurrence
        });
        if !source_has_it
            && !block
                .branches
                .iter()
                .any(|branch| branch.branch.selector == "other")
        {
            findings.push(format!(
                "The target `{}` {} block has no `other` branch.",
                block.block.argument,
                block.block.kind.as_str()
            ));
        }
    }

    for source_block in &source_spans.blocks {
        let target_block = matching_target_block(target_spans, &source_block.block);
        match source_block.block.kind {
            IcuKind::Plural | IcuKind::SelectOrdinal => {
                let required = required_categories(rule, source_block.block.kind);
                for category in required {
                    match target_branch(target_block, category) {
                        None => findings.push(format!(
                            "The `{}` branch is missing from `{}` for {}.",
                            category,
                            source_block.block.argument,
                            rule.map_or("this language", |rule| rule.language)
                        )),
                        Some(branch) if branch.text.trim().is_empty() => findings.push(format!(
                            "The `{}` branch of `{}` is empty.",
                            category, source_block.block.argument
                        )),
                        Some(_) => {}
                    }
                }

                for source_branch in &source_block.branches {
                    let selector = source_branch.branch.selector.as_str();
                    let Some(number) = selector.strip_prefix('=') else {
                        continue;
                    };
                    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
                        continue;
                    }
                    match target_branch(target_block, selector) {
                        None => findings.push(format!(
                            "The `{}` branch is missing from `{}`.",
                            selector, source_block.block.argument
                        )),
                        Some(branch) if branch.text.trim().is_empty() => findings.push(format!(
                            "The `{}` branch of `{}` is empty.",
                            selector, source_block.block.argument
                        )),
                        Some(_) => {}
                    }
                }

                if let Some(source_other) = source_block
                    .branches
                    .iter()
                    .find(|branch| branch.branch.selector == "other")
                {
                    let source_shows_count =
                        has_count_marker(&source_other.branch.text, &source_block.block.argument);
                    if source_shows_count {
                        if let Some(target_other) = target_branch(target_block, "other") {
                            if !target_other.text.trim().is_empty()
                                && !has_count_marker(
                                    &target_other.text,
                                    &source_block.block.argument,
                                )
                            {
                                findings.push(format!(
                                    "The `other` branch of `{}` has no `#` or `{{{}}}` placeholder, so the count won't show.",
                                    source_block.block.argument, source_block.block.argument
                                ));
                            }
                        }
                    }
                }
            }
            IcuKind::Select => {
                let mut selectors: Vec<&str> = source_block
                    .branches
                    .iter()
                    .map(|branch| branch.branch.selector.as_str())
                    .collect();
                if !selectors.contains(&"other") {
                    selectors.push("other");
                }
                for selector in selectors {
                    match target_branch(target_block, selector) {
                        None => findings.push(format!(
                            "The `{}` option is missing from `{}`.",
                            selector, source_block.block.argument
                        )),
                        Some(branch) if branch.text.trim().is_empty() => findings.push(format!(
                            "The `{}` option of `{}` is empty.",
                            selector, source_block.block.argument
                        )),
                        Some(_) => {}
                    }
                }
            }
        }
        for source_branch in &source_block.branches {
            let target_text = target_branch(target_block, &source_branch.branch.selector)
                .map_or("", |branch| branch.text.as_str());
            if source_branch.branch.text.contains('{') || target_text.contains('{') {
                validate_nested_icu(&source_branch.branch.text, target_text, rule, findings);
            }
        }
    }
}

fn validate_nested_icu(
    source: &str,
    target: &str,
    rule: Option<PluralRule>,
    findings: &mut Vec<String>,
) {
    let source_spans = match parse_spans(source) {
        Ok(spans) => spans,
        Err(error) => {
            findings.push(format!("Source ICU syntax: {error}."));
            return;
        }
    };
    let target_spans = match parse_spans(target) {
        Ok(spans) => spans,
        Err(error) => {
            findings.push(format!("Target ICU syntax: {error}."));
            return;
        }
    };
    if source_spans.blocks.is_empty() && target_spans.blocks.is_empty() {
        return;
    }
    validate_icu_level(&source_spans, &target_spans, rule, findings);
}

/// Validate source and target ICU messages for one target locale.
///
/// Findings are sentences for a translator, not machine codes. They cover
/// syntax, the CLDR categories the target language requires, empty required
/// branches, a lost count placeholder, exact-count branches, and select
/// options that no longer match the source. Nested ICU messages are checked
/// with the same rules.
pub fn validate_icu(source: &str, target: &str, rule: Option<PluralRule>) -> Vec<String> {
    let mut findings = Vec::new();
    let source_spans = match parse_spans(source) {
        Ok(spans) => spans,
        Err(error) => {
            findings.push(format!("Source ICU syntax: {error}."));
            return findings;
        }
    };
    let target_spans = match parse_spans(target) {
        Ok(spans) => spans,
        Err(error) => {
            findings.push(format!("Target ICU syntax: {error}."));
            return findings;
        }
    };
    validate_icu_level(&source_spans, &target_spans, rule, &mut findings);
    findings
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IcuPreview {
    pub argument: String,
    pub selector: String,
    pub text: String,
    /// Which block this is among blocks with the same argument.
    pub occurrence: u32,
    /// `None` for a select option; the count for a plural/selectordinal form.
    pub count: Option<u64>,
}

/// A literal piece of a message a translator edits: text outside a block or a
/// branch body, after nested ICU blocks have been split out as well.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IcuTextSegment {
    pub text: String,
    /// `#` is the count placeholder in this piece.
    pub hash_is_placeholder: bool,
}

fn collect_translatable(
    text: &str,
    spans: &MessageSpans,
    hash: bool,
    out: &mut Vec<IcuTextSegment>,
) {
    let mut cursor = 0usize;
    for block in &spans.blocks {
        if cursor < block.span.start {
            out.push(IcuTextSegment {
                text: text[cursor..block.span.start].to_string(),
                hash_is_placeholder: hash,
            });
        }
        let branch_hash = hash || block.block.kind != IcuKind::Select;
        for branch in &block.branches {
            let branch_text = &text[branch.text_span.start..branch.text_span.end];
            match parse_spans(branch_text) {
                Ok(nested) if !nested.blocks.is_empty() => {
                    collect_translatable(branch_text, &nested, branch_hash, out);
                }
                _ => out.push(IcuTextSegment {
                    text: branch_text.to_string(),
                    hash_is_placeholder: branch_hash,
                }),
            }
        }
        cursor = block.span.end;
    }
    if cursor < text.len() {
        out.push(IcuTextSegment {
            text: text[cursor..].to_string(),
            hash_is_placeholder: hash,
        });
    }
}

/// Split a message with at least one valid top-level ICU block into the text
/// pieces QA should read placeholders from, with ICU syntax left out. Returns
/// `None` when there is no valid top-level block.
pub(crate) fn translatable_segments(message: &str) -> Option<Vec<IcuTextSegment>> {
    let spans = parse_spans(message).ok()?;
    if spans.blocks.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    collect_translatable(message, &spans, false, &mut out);
    Some(out)
}

/// How many `#` count placeholders `text` has, ignoring quoted ones.
pub(crate) fn count_markers(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut count = 0usize;
    let mut cursor = 0usize;
    while cursor < bytes.len() {
        if let Some(after) = apostrophe_end(bytes, cursor, bytes.len(), true) {
            cursor = after;
            continue;
        }
        if bytes[cursor] == b'#' {
            count += 1;
        }
        cursor += 1;
    }
    count
}

fn render_text(text: &str, count: Option<u64>, argument: &str, hash: bool) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    while cursor < bytes.len() {
        if bytes[cursor] == b'\'' {
            if cursor + 1 < bytes.len() && bytes[cursor + 1] == b'\'' {
                out.push('\'');
                cursor += 2;
                continue;
            }
            let next = (cursor + 1 < bytes.len()).then(|| bytes[cursor + 1]);
            let quotes = matches!(next, Some(b'{') | Some(b'}')) || (hash && next == Some(b'#'));
            if quotes {
                let end = apostrophe_end(bytes, cursor, bytes.len(), hash).unwrap_or(bytes.len());
                let mut content_end = end;
                if content_end > cursor + 1 && bytes[content_end - 1] == b'\'' {
                    content_end -= 1;
                }
                out.push_str(&text[cursor + 1..content_end].replace("''", "'"));
                cursor = end;
                continue;
            }
        }
        if let Some(count) = count {
            if hash && bytes[cursor] == b'#' {
                out.push_str(&count.to_string());
                cursor += 1;
                continue;
            }
            if bytes[cursor] == b'{' {
                if let Some(relative) = text[cursor + 1..].find('}') {
                    let close = cursor + 1 + relative;
                    let inner = &text[cursor + 1..close];
                    let name = inner.split(',').next().unwrap_or("").trim();
                    if name == argument {
                        out.push_str(&count.to_string());
                        cursor = close + 1;
                        continue;
                    }
                }
            }
        }
        let ch = text[cursor..].chars().next().unwrap_or('\0');
        out.push(ch);
        cursor += ch.len_utf8();
    }
    out
}

fn select_branch(block: &BlockSpan, count: u64, rule: Option<PluralRule>) -> (String, String) {
    let exact = format!("={count}");
    if let Some(branch) = find_branch(block, &exact) {
        return (branch.branch.selector.clone(), branch.branch.text.clone());
    }
    let effective = count.saturating_sub(u64::from(block.block.offset.unwrap_or(0)));
    let category = rule.map_or("other", |rule| rule.category_for(effective));
    if let Some(branch) = find_branch(block, category) {
        return (branch.branch.selector.clone(), branch.branch.text.clone());
    }
    if let Some(branch) = find_branch(block, "other") {
        return (branch.branch.selector.clone(), branch.branch.text.clone());
    }
    (String::new(), String::new())
}

/// Render each plural count a translator wants to see, and every select
/// option, without touching the stored message.
pub fn preview_icu(message: &str, rule: Option<PluralRule>) -> Vec<IcuPreview> {
    let spans = match parse_spans(message) {
        Ok(spans) => spans,
        Err(_) => return Vec::new(),
    };
    let mut previews = Vec::new();
    for block in &spans.blocks {
        match block.block.kind {
            IcuKind::Plural | IcuKind::SelectOrdinal => {
                for count in [0u64, 1, 2, 5] {
                    let (selector, text) = select_branch(block, count, rule);
                    let effective =
                        count.saturating_sub(u64::from(block.block.offset.unwrap_or(0)));
                    previews.push(IcuPreview {
                        argument: block.block.argument.clone(),
                        selector,
                        text: render_text(&text, Some(effective), &block.block.argument, true),
                        occurrence: block.block.occurrence,
                        count: Some(count),
                    });
                }
            }
            IcuKind::Select => {
                for branch in &block.branches {
                    previews.push(IcuPreview {
                        argument: block.block.argument.clone(),
                        selector: branch.branch.selector.clone(),
                        text: render_text(&branch.branch.text, None, &block.block.argument, false),
                        occurrence: block.block.occurrence,
                        count: None,
                    });
                }
            }
        }
    }
    previews
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::plurals::rule_for;

    const EN: &str = "{count, plural, one {# lantern} other {# lanterns}}";

    #[test]
    fn parses_blocks_and_keeps_the_outer_text() {
        let message = format!("You found {EN} in the cave.");
        let parsed = parse_icu_message(&message).unwrap();
        assert_eq!(parsed.prefix, "You found ");
        assert_eq!(parsed.suffix, " in the cave.");
        assert_eq!(parsed.blocks.len(), 1);
        assert_eq!(parsed.blocks[0].argument, "count");
        assert_eq!(parsed.blocks[0].kind, IcuKind::Plural);
        assert_eq!(parsed.blocks[0].branches[0].selector, "one");
        assert_eq!(parsed.blocks[0].branches[0].text, "# lantern");
        assert_eq!(parsed.blocks[0].branches[1].text, "# lanterns");
    }

    #[test]
    fn apostrophes_do_not_hide_or_break_blocks() {
        let message =
            "Don't '{literal}' {count, plural, offset:1 =0 {none} =1 {one ''} other {# lanterns}}";
        let parsed = parse_icu_message(message).unwrap();
        assert_eq!(parsed.prefix, "Don't '{literal}' ");
        let block = &parsed.blocks[0];
        assert_eq!(block.offset, Some(1));
        assert_eq!(block.branches[0].selector, "=0");
        assert_eq!(block.branches[1].text, "one ''");
        assert_eq!(block.branches[2].text, "# lanterns");
    }

    #[test]
    fn nested_braces_and_sibling_arguments_survive_a_replace() {
        let message = "{gender, select, female {She} other {They}} has {count, plural, one {{n} lantern} other {{n} lanterns}}.";
        let out = replace_branch(message, "count", "other", "{n} lights").unwrap();
        assert_eq!(
            out,
            "{gender, select, female {She} other {They}} has {count, plural, one {{n} lantern} other {{n} lights}}."
        );
        let out = replace_branch(
            &out,
            "gender",
            "female",
            "She has {count, plural, one {one} other {many}}",
        )
        .unwrap();
        assert!(out.contains("female {She has {count, plural, one {one} other {many}}}"));
        assert!(out.contains("count, plural, one {{n} lantern} other {{n} lights}"));
    }

    #[test]
    fn upsert_inserts_before_other_and_preserves_the_rest() {
        let message = "{count, plural, offset:2 one {one} other {other}}";
        let out = upsert_branch(message, "count", "few", "a few").unwrap();
        assert_eq!(
            out,
            "{count, plural, offset:2 one {one} few {a few} other {other}}"
        );
        let replaced = upsert_branch(&out, "count", "few", "few").unwrap();
        assert_eq!(
            replaced,
            "{count, plural, offset:2 one {one} few {few} other {other}}"
        );
    }

    #[test]
    fn syntax_errors_are_named() {
        assert!(validate_syntax("{count, plural, one {x}}")
            .iter()
            .any(|f| f.contains("other")));
        assert!(parse_icu("{count, plural, one {x}").is_err());
        assert!(parse_icu("{count, plural, one x}").is_err());
        assert!(parse_icu("plain }").is_err());
    }

    #[test]
    fn locale_validation_requires_the_target_categories() {
        let en = rule_for("en").unwrap();
        let missing = validate_icu(EN, "{count, plural, one {one}}", Some(en));
        assert!(missing.iter().any(|f| f.contains("other")), "{missing:?}");

        let ru = rule_for("ru").unwrap();
        let russian = validate_icu(
            EN,
            "{count, plural, one {one} few {few} many {many}}",
            Some(ru),
        );
        assert!(russian.iter().any(|f| f.contains("other")), "{russian:?}");

        let ja = rule_for("ja").unwrap();
        let japanese = validate_icu(EN, "{count, plural, other {#}}", Some(ja));
        assert!(japanese.is_empty(), "{japanese:?}");

        let ar = rule_for("ar").unwrap();
        let arabic = validate_icu(
            EN,
            "{count, plural, zero {zero} one {one} two {two} few {few} many {many} other {#}}",
            Some(ar),
        );
        assert!(arabic.is_empty(), "{arabic:?}");
    }

    #[test]
    fn validation_checks_empty_branches_and_the_count() {
        let en = rule_for("en").unwrap();
        let empty = validate_icu(EN, "{count, plural, one {} other {# lanterns}}", Some(en));
        assert!(empty.iter().any(|f| f.contains("empty")), "{empty:?}");

        let no_count = validate_icu(EN, "{count, plural, one {one} other {lanterns}}", Some(en));
        assert!(
            no_count.iter().any(|f| f.contains("count won't show")),
            "{no_count:?}"
        );

        let select = "{gender, select, female {She} male {He} other {They}}";
        let target = "{gender, select, female {Elle} other {Iels}}";
        let missing = validate_icu(select, target, Some(en));
        assert!(missing.iter().any(|f| f.contains("male")), "{missing:?}");
    }

    #[test]
    fn preview_uses_exact_matches_offset_rules_and_other() {
        let message =
            "{count, plural, offset:1 =0 {Nobody} =1 {Just you} one {# person} other {# people}}";
        let previews = preview_icu(message, rule_for("en"));
        let texts: Vec<&str> = previews
            .iter()
            .map(|preview| preview.text.as_str())
            .collect();
        assert_eq!(texts, ["Nobody", "Just you", "1 person", "4 people"]);

        let select = "{gender, select, female {She} male {He} other {They}}";
        let previews = preview_icu(select, None);
        assert_eq!(previews.len(), 3);
        assert_eq!(previews[0].selector, "female");
        assert_eq!(previews[0].text, "She");
        assert_eq!(previews[0].count, None);
    }

    #[test]
    fn a_trailing_apostrophe_is_prose_not_a_panic() {
        assert_eq!(apostrophe_end(b"'", 0, 1, false), None);
        assert_eq!(apostrophe_end(b"don't", 4, 5, false), None);
        let parsed = parse_icu_message("{count, plural, other {x}}'").unwrap();
        assert_eq!(parsed.suffix, "'");
        assert_eq!(render_text("don't", None, "count", false), "don't");
    }

    #[test]
    fn a_multibyte_selector_error_does_not_split_a_character() {
        let error = parse_icu("{count, plural, {日本語🎌の}}").unwrap_err();
        match error {
            IcuError::InvalidArgument(excerpt) => assert_eq!(excerpt, "{日本語🎌の}}"),
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[test]
    fn repeated_arguments_are_separate_occurrences() {
        let message = "{count, plural, other {# found}} and {count, plural, other {# sold}}";
        let blocks = parse_icu(message).unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].occurrence, 0);
        assert_eq!(blocks[1].occurrence, 1);

        let first = replace_branch_at(message, "count", 0, "other", "# found!").unwrap();
        assert_eq!(
            first,
            "{count, plural, other {# found!}} and {count, plural, other {# sold}}"
        );
        let second = replace_branch_at(message, "count", 1, "other", "# sold!").unwrap();
        assert_eq!(
            second,
            "{count, plural, other {# found}} and {count, plural, other {# sold!}}"
        );
        assert!(replace_branch_at(message, "count", 2, "other", "x").is_err());
    }

    #[test]
    fn placeholder_projection_reads_branch_text_without_icu_syntax() {
        let segments = translatable_segments(
            "You found {count, plural, one {# lantern for {name}} other {# lanterns}}!",
        )
        .unwrap();
        let texts: Vec<&str> = segments
            .iter()
            .map(|segment| segment.text.as_str())
            .collect();
        assert_eq!(
            texts,
            ["You found ", "# lantern for {name}", "# lanterns", "!"]
        );
        assert!(!segments[0].hash_is_placeholder);
        assert!(segments[1].hash_is_placeholder);
        assert!(segments[2].hash_is_placeholder);
        assert!(!segments[3].hash_is_placeholder);
        assert_eq!(count_markers(&segments[1].text), 1);
        assert!(translatable_segments("plain {name}").is_none());
    }

    #[test]
    fn nested_icu_is_validated_recursively() {
        let source = "{count, plural, one {{gender, select, male {He} other {They}}} other {{gender, select, male {He} other {They}}}}";
        let target = "{count, plural, one {{gender, select, male {Il}}} other {{gender, select, male {Il} other {Iel}}}}";
        let syntax = validate_syntax(target);
        assert!(
            syntax
                .iter()
                .any(|finding| finding.contains("gender") && finding.contains("other")),
            "{syntax:?}"
        );
        let findings = validate_icu(source, target, rule_for("en"));
        assert!(
            findings
                .iter()
                .any(|finding| finding.contains("gender") && finding.contains("other")),
            "{findings:?}"
        );

        let source_bad = "{count, plural, other {{gender, select, male {He}}}}";
        let findings = validate_icu(source_bad, source_bad, rule_for("en"));
        assert!(
            findings
                .iter()
                .any(|finding| finding.contains("source") && finding.contains("gender")),
            "{findings:?}"
        );
    }

    #[test]
    fn exact_count_branches_must_be_present_and_filled() {
        let en = rule_for("en").unwrap();
        let source = "{count, plural, =0 {Nobody} =1 {Just you} one {# person} other {# people}}";
        let findings = validate_icu(
            source,
            "{count, plural, =0 {} one {# person} other {# people}}",
            Some(en),
        );
        assert!(
            findings
                .iter()
                .any(|finding| finding.contains("=0") && finding.contains("empty")),
            "{findings:?}"
        );
        assert!(
            findings
                .iter()
                .any(|finding| finding.contains("=1") && finding.contains("missing")),
            "{findings:?}"
        );
        assert!(validate_icu(source, source, Some(en)).is_empty());
    }
}
