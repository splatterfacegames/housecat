//! Plural forms (journey H-10): which forms a target language uses, which of
//! a file's plural entries are not ready, and what a reader sees for a given
//! count.
//!
//! The forms themselves are variants (`models::variant`): one per
//! `msgstr[N]` of a PO plural entry, each edited on its own. This module only
//! reads them. The rules are gettext's `Plural-Forms` for the common
//! languages, so form `N` here is `msgstr[N]` in the file.

use serde::Serialize;
use uuid::Uuid;

use crate::db::{Database, DbError, ProjectRepository, SegmentRepository};
use crate::models::{DocumentUnitKey, VariantSelector};
use crate::services::variant::{self, VariantServiceError};

/// A language's plural rule: how many forms it has, what each is called, and
/// which form a count takes.
#[derive(Debug, Clone, Copy)]
pub struct PluralRule {
    pub language: &'static str,
    pub names: &'static [&'static str],
    pick: fn(u64) -> usize,
    required: &'static [&'static str],
    cldr_pick: fn(u64) -> &'static str,
}

impl PluralRule {
    pub fn forms(&self) -> usize {
        self.names.len()
    }

    /// The form (the `msgstr` index) a count takes.
    pub fn form_for(&self, count: u64) -> usize {
        (self.pick)(count).min(self.forms() - 1)
    }

    /// "one", "other" and so on for form `index`.
    pub fn name(&self, index: usize) -> &'static str {
        self.names.get(index).copied().unwrap_or("unused")
    }

    /// The CLDR cardinal categories an ICU message for this language must
    /// carry. Kept apart from gettext's `names`: Russian has three PO forms
    /// but its ICU messages still need `other`.
    pub fn required_categories(&self) -> &'static [&'static str] {
        self.required
    }

    /// The CLDR cardinal category a count selects for an ICU message.
    pub fn category_for(&self, count: u64) -> &'static str {
        (self.cldr_pick)(count)
    }
}

fn only(_: u64) -> usize {
    0
}
fn one_other(n: u64) -> usize {
    usize::from(n != 1)
}
fn zero_one_other(n: u64) -> usize {
    usize::from(n > 1)
}
fn slavic(n: u64) -> usize {
    if n % 10 == 1 && n % 100 != 11 {
        0
    } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
        1
    } else {
        2
    }
}
fn polish(n: u64) -> usize {
    if n == 1 {
        0
    } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
        1
    } else {
        2
    }
}
fn czech(n: u64) -> usize {
    match n {
        1 => 0,
        2..=4 => 1,
        _ => 2,
    }
}
fn arabic(n: u64) -> usize {
    match (n, n % 100) {
        (0, _) => 0,
        (1, _) => 1,
        (2, _) => 2,
        (_, 3..=10) => 3,
        (_, 11..=99) => 4,
        _ => 5,
    }
}

const ONE: &[&str] = &["other"];
const TWO: &[&str] = &["one", "other"];
const THREE: &[&str] = &["one", "few", "many"];
const FOUR: &[&str] = &["one", "few", "many", "other"];
const CZECH_CLDR: &[&str] = &["one", "few", "other"];
const SIX: &[&str] = &["zero", "one", "two", "few", "many", "other"];

fn cldr_only_other(_: u64) -> &'static str {
    "other"
}
fn cldr_one_other(n: u64) -> &'static str {
    if n == 1 {
        "one"
    } else {
        "other"
    }
}
fn cldr_zero_one_other(n: u64) -> &'static str {
    if n <= 1 {
        "one"
    } else {
        "other"
    }
}
fn cldr_slavic(n: u64) -> &'static str {
    if n % 10 == 1 && n % 100 != 11 {
        "one"
    } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
        "few"
    } else if n.is_multiple_of(10) || (5..=9).contains(&(n % 10)) || (11..=14).contains(&(n % 100))
    {
        "many"
    } else {
        "other"
    }
}
fn cldr_polish(n: u64) -> &'static str {
    if n == 1 {
        "one"
    } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
        "few"
    } else {
        "many"
    }
}
fn cldr_czech(n: u64) -> &'static str {
    match n {
        1 => "one",
        2..=4 => "few",
        _ => "other",
    }
}
fn cldr_arabic(n: u64) -> &'static str {
    match (n, n % 100) {
        (0, _) => "zero",
        (1, _) => "one",
        (2, _) => "two",
        (_, 3..=10) => "few",
        (_, 11..=99) => "many",
        _ => "other",
    }
}

/// Language codes, gettext form names, the form a count takes, the CLDR
/// categories an ICU message needs, and the CLDR category a count takes.
type Rule = (
    &'static [&'static str],
    &'static [&'static str],
    fn(u64) -> usize,
    &'static [&'static str],
    fn(u64) -> &'static str,
);

const RULES: &[Rule] = &[
    (
        &["ja", "zh", "ko", "vi", "th", "id", "ms", "lo", "my"],
        ONE,
        only,
        ONE,
        cldr_only_other,
    ),
    (
        &[
            "en", "de", "nl", "sv", "da", "no", "nb", "nn", "fi", "et", "it", "es", "el", "hu",
            "tr", "bg", "ca", "he", "hi",
        ],
        TWO,
        one_other,
        TWO,
        cldr_one_other,
    ),
    (
        &["fr", "pt-BR"],
        TWO,
        zero_one_other,
        TWO,
        cldr_zero_one_other,
    ),
    (&["pt"], TWO, one_other, TWO, cldr_one_other),
    (
        &["ru", "uk", "be", "sr", "hr", "bs"],
        THREE,
        slavic,
        FOUR,
        cldr_slavic,
    ),
    (&["pl"], THREE, polish, FOUR, cldr_polish),
    (&["cs", "sk"], THREE, czech, CZECH_CLDR, cldr_czech),
    (&["ar"], SIX, arabic, SIX, cldr_arabic),
];

const LANGUAGE_NAMES: &[(&str, &str)] = &[
    ("ja", "Japanese"),
    ("zh", "Chinese"),
    ("ko", "Korean"),
    ("vi", "Vietnamese"),
    ("th", "Thai"),
    ("id", "Indonesian"),
    ("en", "English"),
    ("de", "German"),
    ("nl", "Dutch"),
    ("sv", "Swedish"),
    ("it", "Italian"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("pt", "Portuguese"),
    ("ru", "Russian"),
    ("uk", "Ukrainian"),
    ("pl", "Polish"),
    ("cs", "Czech"),
    ("ar", "Arabic"),
    ("tr", "Turkish"),
];

/// The plural rule for a language code such as `ja-JP` or `pt-BR`, if this
/// table knows it.
pub fn rule_for(code: &str) -> Option<PluralRule> {
    let code = code.trim();
    let base = code
        .split(['-', '_'])
        .next()
        .unwrap_or(code)
        .to_ascii_lowercase();
    let exact = RULES
        .iter()
        .find(|(codes, ..)| codes.iter().any(|c| c.eq_ignore_ascii_case(code)));
    let found = exact.or_else(|| {
        RULES
            .iter()
            .find(|(codes, ..)| codes.contains(&base.as_str()))
    })?;
    let name = LANGUAGE_NAMES
        .iter()
        .find(|(c, _)| *c == base)
        .map_or("This language", |(_, name)| *name);
    let (_, names, pick, required, cldr_pick) = *found;
    Some(PluralRule {
        language: name,
        names,
        pick,
        required,
        cldr_pick,
    })
}

/// A number placeholder in source or target text: printf (`%d`, `%1$d`,
/// `%s` is not one), ICU `#`, or a brace placeholder (`{count}`, `{0}`,
/// `{n}`).
pub fn has_number(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let mut j = i + 1;
                while j < bytes.len()
                    && (bytes[j].is_ascii_digit() || bytes[j] == b'$' || bytes[j] == b'l')
                {
                    j += 1;
                }
                if j < bytes.len() && matches!(bytes[j], b'd' | b'i' | b'u') {
                    return true;
                }
            }
            b'#' => return true,
            b'{' => {
                if let Some(end) = text[i..].find('}') {
                    let inner = text[i + 1..i + end].trim();
                    let name = inner.split(',').next().unwrap_or("").trim();
                    if name.chars().all(|c| c.is_ascii_digit())
                        || ["count", "n", "num", "number", "amount", "quantity"].contains(&name)
                    {
                        return !name.is_empty();
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// Put a count into a form's text, for the preview.
pub fn with_count(text: &str, count: u64) -> String {
    let n = count.to_string();
    let mut out = text
        .replace("%d", &n)
        .replace("%i", &n)
        .replace("%u", &n)
        .replace('#', &n);
    for name in ["count", "n", "num", "number", "amount", "quantity", "0"] {
        out = out.replace(&format!("{{{name}}}"), &n);
    }
    out
}

/// One plural form as the check reads it.
#[derive(Debug, Clone, Serialize)]
pub struct PluralForm {
    pub variant_id: Uuid,
    /// `msgstr[N]`'s `N`, or the ICU branch's position for an ICU message.
    pub index: u32,
    /// What the target language calls it ("one", "other"), or "unused".
    /// For ICU this is `argument · selector`, such as `count · one`.
    pub name: String,
    pub text: String,
    pub revision: i64,
    /// The source branch this form translates. PO forms use the singular for
    /// form zero and the plural for the rest.
    #[serde(default)]
    pub source: String,
    /// `"po"` for a gettext `msgstr[N]`, `"icu"` for a message branch.
    #[serde(default)]
    pub kind: String,
    /// For ICU forms, the argument and selector to edit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icu_argument: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icu_selector: Option<String>,
    /// For ICU forms, which block this is among blocks with the same
    /// argument. Two `{count, plural, ...}` blocks are 0 and 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icu_occurrence: Option<u32>,
}

/// A plural entry: its forms, what is wrong with it, and a preview.
#[derive(Debug, Clone, Serialize)]
pub struct PluralUnit {
    pub segment_id: Uuid,
    /// The source's singular and plural.
    pub source_one: String,
    pub source_other: String,
    pub source_epoch: i64,
    pub forms: Vec<PluralForm>,
    /// Each problem, in a sentence. Empty when the entry is ready.
    pub findings: Vec<String>,
    /// For counts 0, 1, 2 and 5: the form taken and the text a reader sees.
    pub preview: Vec<PluralPreview>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluralPreview {
    pub count: u64,
    pub form: u32,
    pub text: String,
    /// The ICU branch a plural preview used, or the select option rendered.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub selector: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub argument: String,
    /// `"count"` for plural counts and `"option"` for a select option.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluralReport {
    pub language: String,
    /// How many forms the target language uses, and what they are called.
    pub forms_needed: usize,
    pub form_names: Vec<String>,
    pub units: Vec<PluralUnit>,
    /// How many entries have no findings.
    pub ready: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum PluralError {
    #[error("no file {0}")]
    NoFile(Uuid),
    #[error("{0}")]
    Database(#[from] DbError),
    #[error("{0}")]
    Variant(#[from] VariantServiceError),
}

const PREVIEW_COUNTS: [u64; 4] = [0, 1, 2, 5];

/// Read one PO plural entry's forms and check them against `rule`.
fn read_po_unit(
    db: &Database,
    segment_id: Uuid,
    rule: Option<PluralRule>,
) -> Result<Option<PluralUnit>, PluralError> {
    let Some(read) = variant::read_unit_variants(db, segment_id)? else {
        return Ok(None);
    };
    let mut forms: Vec<PluralForm> = read
        .variants
        .iter()
        .filter_map(|v| match v.selector {
            VariantSelector::PoPluralIndex { index } => Some(PluralForm {
                variant_id: v.variant_id,
                index,
                name: rule.map_or_else(
                    || format!("form {index}"),
                    |r| {
                        if (index as usize) < r.forms() {
                            r.name(index as usize).to_string()
                        } else {
                            "unused".to_string()
                        }
                    },
                ),
                text: v.content.text.clone(),
                revision: v.revision.0,
                source: String::new(),
                kind: "po".to_string(),
                icu_argument: None,
                icu_selector: None,
                icu_occurrence: None,
            }),
            _ => None,
        })
        .collect();
    if forms.is_empty() {
        return Ok(None);
    }
    forms.sort_by_key(|f| f.index);
    let (source_one, source_other) = match &read.unit.format_identity {
        DocumentUnitKey::PoGettext {
            msgid,
            msgid_plural,
            ..
        } => (
            msgid.clone(),
            msgid_plural.clone().unwrap_or_else(|| msgid.clone()),
        ),
        _ => (String::new(), String::new()),
    };
    for form in &mut forms {
        form.source = if form.index == 0 {
            source_one.clone()
        } else {
            source_other.clone()
        };
    }
    let mut findings = Vec::new();
    let mut preview = Vec::new();
    let source_counts = has_number(&source_one) || has_number(&source_other);
    if let Some(rule) = rule {
        let needed = rule.forms();
        for form in &forms {
            let i = form.index as usize;
            if i >= needed {
                if !form.text.trim().is_empty() {
                    findings.push(format!(
                        "Form {i} is filled, but {} never uses it: {} has {} form{}.",
                        rule.language,
                        rule.language,
                        needed,
                        if needed == 1 { "" } else { "s" }
                    ));
                }
            } else if form.text.trim().is_empty() {
                findings.push(format!("The {} form ({i}) is empty.", rule.name(i)));
            }
        }
        if forms.len() < needed {
            findings.push(format!(
                "{} needs {needed} forms; the file has {}. Ask for the file with the right Plural-Forms header.",
                rule.language,
                forms.len()
            ));
        }
        // The general form must show the number when the source does.
        let last = needed.min(forms.len()).saturating_sub(1);
        if let Some(form) = forms.get(last) {
            if source_counts && !form.text.trim().is_empty() && !has_number(&form.text) {
                findings.push(format!(
                    "The {} form ({last}) has no number placeholder, so the count won't show.",
                    rule.name(last)
                ));
            }
        }
        for count in PREVIEW_COUNTS {
            let index = rule.form_for(count);
            if let Some(form) = forms.iter().find(|f| f.index as usize == index) {
                preview.push(PluralPreview {
                    count,
                    form: form.index,
                    text: with_count(&form.text, count),
                    selector: String::new(),
                    argument: String::new(),
                    kind: String::new(),
                });
            }
        }
    } else {
        for form in &forms {
            if form.text.trim().is_empty() {
                findings.push(format!("Form {} is empty.", form.index));
            }
        }
    }
    Ok(Some(PluralUnit {
        segment_id,
        source_one,
        source_other,
        source_epoch: read.unit.source_epoch.0,
        forms,
        findings,
        preview,
    }))
}

/// Read one entry's forms: first a PO entry's `msgstr[N]` variants, then an
/// ICU message's branches. An ordinary segment has neither.
pub fn read_unit(
    db: &Database,
    segment_id: Uuid,
    rule: Option<PluralRule>,
) -> Result<Option<PluralUnit>, PluralError> {
    if let Some(unit) = read_po_unit(db, segment_id, rule)? {
        return Ok(Some(unit));
    }
    read_icu_unit(db, segment_id, rule)
}

fn source_pair(blocks: &[crate::core::icu::IcuBlock]) -> (String, String) {
    let Some(block) = blocks.first() else {
        return (String::new(), String::new());
    };
    let one = block
        .branches
        .iter()
        .find(|branch| branch.selector == "one" || branch.selector == "=1")
        .or_else(|| block.branches.first())
        .map(|branch| branch.text.clone())
        .unwrap_or_default();
    let other = block
        .branches
        .iter()
        .find(|branch| branch.selector == "other")
        .or_else(|| block.branches.last())
        .map(|branch| branch.text.clone())
        .unwrap_or_default();
    (one, other)
}

fn matching_block<'a>(
    blocks: &'a [crate::core::icu::IcuBlock],
    block: &crate::core::icu::IcuBlock,
) -> Option<&'a crate::core::icu::IcuBlock> {
    blocks
        .iter()
        .find(|candidate| {
            candidate.argument == block.argument
                && candidate.kind == block.kind
                && candidate.occurrence == block.occurrence
        })
        .or_else(|| {
            blocks.iter().find(|candidate| {
                candidate.argument == block.argument && candidate.occurrence == block.occurrence
            })
        })
}

fn branch_text<'a>(block: Option<&'a crate::core::icu::IcuBlock>, selector: &str) -> &'a str {
    block
        .and_then(|block| {
            block
                .branches
                .iter()
                .find(|branch| branch.selector == selector)
        })
        .map_or("", |branch| branch.text.as_str())
}

/// Turn a source ICU message into the empty structure a target starts from:
/// the source's own branches plus every category the target locale requires,
/// all empty. Prefixes, suffixes, offsets and nested argument text stay where
/// the source has them until a branch is replaced.
pub(crate) fn icu_skeleton(
    source: &str,
    rule: Option<PluralRule>,
) -> Result<String, crate::core::icu::IcuError> {
    use crate::core::icu::{self, IcuKind};

    let blocks = icu::parse_icu(source)?;
    let mut out = source.to_string();
    for block in &blocks {
        for branch in &block.branches {
            out = icu::replace_branch_at(
                &out,
                &block.argument,
                block.occurrence,
                &branch.selector,
                "",
            )?;
        }
    }
    let blanked = icu::parse_icu(&out)?;
    for block in &blanked {
        let mut needed: Vec<&str> = Vec::new();
        if block.kind != IcuKind::Select {
            needed.extend(rule.map_or(&["other"][..], |rule| rule.required_categories()));
        } else {
            needed.push("other");
        }
        for selector in needed {
            if !block
                .branches
                .iter()
                .any(|branch| branch.selector == selector)
            {
                out = icu::upsert_branch_at(&out, &block.argument, block.occurrence, selector, "")?;
            }
        }
    }
    Ok(out)
}

fn read_icu_unit(
    db: &Database,
    segment_id: Uuid,
    rule: Option<PluralRule>,
) -> Result<Option<PluralUnit>, PluralError> {
    use crate::core::icu::{self, IcuKind};

    let Some(segment) = SegmentRepository::new(db).get_segment(&segment_id)? else {
        return Ok(None);
    };
    let source_blocks = icu::parse_icu(&segment.source).unwrap_or_default();
    let target_blocks = icu::parse_icu(&segment.target).unwrap_or_default();
    if source_blocks.is_empty() && target_blocks.is_empty() {
        return Ok(None);
    }
    let source_epoch =
        variant::read_unit_variants(db, segment_id)?.map_or(0, |read| read.unit.source_epoch.0);
    let driving = if source_blocks.is_empty() {
        &target_blocks
    } else {
        &source_blocks
    };

    let mut forms = Vec::new();
    for block in driving {
        let source_block = matching_block(&source_blocks, block);
        let target_block = matching_block(&target_blocks, block);
        let mut selectors: Vec<String> = Vec::new();
        if let Some(source_block) = source_block {
            selectors.extend(
                source_block
                    .branches
                    .iter()
                    .map(|branch| branch.selector.clone()),
            );
        }
        if let Some(target_block) = target_block {
            for branch in &target_block.branches {
                if !selectors.contains(&branch.selector) {
                    selectors.push(branch.selector.clone());
                }
            }
        }
        if block.kind == IcuKind::Select {
            if !selectors.iter().any(|selector| selector == "other") {
                selectors.push("other".to_string());
            }
        } else {
            for category in rule.map_or(&["other"][..], |rule| rule.required_categories()) {
                if !selectors.iter().any(|selector| selector == category) {
                    selectors.push((*category).to_string());
                }
            }
        }

        for selector in selectors {
            let source_text = branch_text(source_block, &selector).to_string();
            let target_text = branch_text(target_block, &selector).to_string();
            let index = forms.len() as u32;
            forms.push(PluralForm {
                variant_id: Uuid::nil(),
                index,
                name: format!("{} · {selector}", block.argument),
                text: target_text,
                revision: 0,
                source: source_text,
                kind: "icu".to_string(),
                icu_argument: Some(block.argument.clone()),
                icu_selector: Some(selector),
                icu_occurrence: Some(block.occurrence),
            });
        }
    }
    if forms.is_empty() {
        return Ok(None);
    }

    let (source_one, source_other) = source_pair(&source_blocks);
    let findings = icu::validate_icu(&segment.source, &segment.target, rule);
    let preview_message = if !target_blocks.is_empty() {
        segment.target.clone()
    } else if !source_blocks.is_empty() {
        icu_skeleton(&segment.source, rule).unwrap_or_else(|_| segment.source.clone())
    } else {
        segment.target.clone()
    };
    let preview = icu::preview_icu(&preview_message, rule)
        .into_iter()
        .map(|preview| {
            let form = forms
                .iter()
                .find(|form| {
                    form.icu_argument.as_deref() == Some(preview.argument.as_str())
                        && form.icu_selector.as_deref() == Some(preview.selector.as_str())
                        && form.icu_occurrence == Some(preview.occurrence)
                })
                .map_or(0, |form| form.index);
            let kind = if preview.count.is_some() {
                "count"
            } else {
                "option"
            };
            PluralPreview {
                count: preview.count.unwrap_or(0),
                form,
                text: preview.text,
                selector: preview.selector,
                argument: preview.argument,
                kind: kind.to_string(),
            }
        })
        .collect();

    Ok(Some(PluralUnit {
        segment_id,
        source_one,
        source_other,
        source_epoch,
        forms,
        findings,
        preview,
    }))
}

/// Check every plural entry of a file against its project's target language.
pub fn check_file(db: &Database, file_id: Uuid) -> Result<PluralReport, PluralError> {
    let projects = ProjectRepository::new(db);
    let file = projects
        .get_file(&file_id)?
        .ok_or(PluralError::NoFile(file_id))?;
    let target = projects
        .get_project(&file.project_id)?
        .map(|p| p.target_lang.as_str().to_string())
        .unwrap_or_default();
    let rule = rule_for(&target);
    let mut units = Vec::new();
    for segment in SegmentRepository::new(db).list_segments_by_file(&file_id)? {
        if let Some(unit) = read_unit(db, segment.id, rule)? {
            units.push(unit);
        }
    }
    let ready = units.iter().filter(|u| u.findings.is_empty()).count();
    Ok(PluralReport {
        language: rule.map_or_else(|| target.clone(), |r| r.language.to_string()),
        forms_needed: rule.map_or(0, |r| r.forms()),
        form_names: rule
            .map(|r| r.names.iter().map(|n| n.to_string()).collect())
            .unwrap_or_default(),
        units,
        ready,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_pick_the_form_gettext_would() {
        let ja = rule_for("ja-JP").unwrap();
        assert_eq!(
            (ja.forms(), ja.form_for(5), ja.language),
            (1, 0, "Japanese")
        );
        let en = rule_for("en-US").unwrap();
        assert_eq!((en.form_for(1), en.form_for(0), en.form_for(5)), (0, 1, 1));
        let fr = rule_for("fr").unwrap();
        assert_eq!((fr.form_for(0), fr.form_for(1), fr.form_for(2)), (0, 0, 1));
        let ru = rule_for("ru-RU").unwrap();
        assert_eq!(
            [1, 2, 5, 11, 21, 22].map(|n| ru.form_for(n)),
            [0, 1, 2, 2, 0, 1]
        );
        assert_eq!(rule_for("ar").unwrap().forms(), 6);
        assert!(rule_for("xx").is_none());
    }

    #[test]
    fn skeleton_keeps_repeated_blocks_and_exact_branches() {
        let source =
            "{count, plural, =0 {Nobody} other {# found}} and {count, plural, other {# sold}}";
        let skeleton = icu_skeleton(source, rule_for("en")).unwrap();
        assert_eq!(
            skeleton,
            "{count, plural, =0 {} one {} other {}} and {count, plural, one {} other {}}"
        );
        let blocks = crate::core::icu::parse_icu(&skeleton).unwrap();
        assert_eq!(blocks[0].occurrence, 0);
        assert_eq!(blocks[1].occurrence, 1);

        let findings = crate::core::icu::validate_icu(source, &skeleton, rule_for("en"));
        assert!(
            findings
                .iter()
                .any(|finding| finding.contains("=0") && finding.contains("empty")),
            "{findings:?}"
        );
    }

    #[test]
    fn number_placeholders_are_found_and_filled() {
        for yes in [
            "%d lanterns",
            "%1$d found",
            "{count} lanterns",
            "{0} items",
            "# lanterns",
            "{count, number}",
        ] {
            assert!(has_number(yes), "{yes}");
        }
        for no in ["lanterns", "%s found", "{name} found", "100%"] {
            assert!(!has_number(no), "{no}");
        }
        assert_eq!(with_count("提灯を%d個見つけた", 5), "提灯を5個見つけた");
        assert_eq!(with_count("{count} lanterns", 2), "2 lanterns");
    }
}
