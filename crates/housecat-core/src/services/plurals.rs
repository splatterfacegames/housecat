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
const SIX: &[&str] = &["zero", "one", "two", "few", "many", "other"];

/// Language codes, form names, and which form a count takes.
type Rule = (&'static [&'static str], &'static [&'static str], fn(u64) -> usize);

const RULES: &[Rule] = &[
    (&["ja", "zh", "ko", "vi", "th", "id", "ms", "lo", "my"], ONE, only),
    (
        &["en", "de", "nl", "sv", "da", "no", "nb", "nn", "fi", "et", "it", "es", "el", "hu", "tr", "bg", "ca", "he", "hi"],
        TWO,
        one_other,
    ),
    (&["fr", "pt-BR"], TWO, zero_one_other),
    (&["pt"], TWO, one_other),
    (&["ru", "uk", "be", "sr", "hr", "bs"], THREE, slavic),
    (&["pl"], THREE, polish),
    (&["cs", "sk"], THREE, czech),
    (&["ar"], SIX, arabic),
];

const LANGUAGE_NAMES: &[(&str, &str)] = &[
    ("ja", "Japanese"), ("zh", "Chinese"), ("ko", "Korean"), ("vi", "Vietnamese"), ("th", "Thai"),
    ("id", "Indonesian"), ("en", "English"), ("de", "German"), ("nl", "Dutch"), ("sv", "Swedish"),
    ("it", "Italian"), ("es", "Spanish"), ("fr", "French"), ("pt", "Portuguese"), ("ru", "Russian"),
    ("uk", "Ukrainian"), ("pl", "Polish"), ("cs", "Czech"), ("ar", "Arabic"), ("tr", "Turkish"),
];

/// The plural rule for a language code such as `ja-JP` or `pt-BR`, if this
/// table knows it.
pub fn rule_for(code: &str) -> Option<PluralRule> {
    let code = code.trim();
    let base = code.split(['-', '_']).next().unwrap_or(code).to_ascii_lowercase();
    let exact = RULES
        .iter()
        .find(|(codes, ..)| codes.iter().any(|c| c.eq_ignore_ascii_case(code)));
    let found = exact.or_else(|| RULES.iter().find(|(codes, ..)| codes.contains(&base.as_str())))?;
    let name = LANGUAGE_NAMES
        .iter()
        .find(|(c, _)| *c == base)
        .map_or("This language", |(_, name)| *name);
    let (_, names, pick) = *found;
    Some(PluralRule { language: name, names, pick })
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
                while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'$' || bytes[j] == b'l') {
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
    let mut out = text.replace("%d", &n).replace("%i", &n).replace("%u", &n).replace('#', &n);
    for name in ["count", "n", "num", "number", "amount", "quantity", "0"] {
        out = out.replace(&format!("{{{name}}}"), &n);
    }
    out
}

/// One plural form as the check reads it.
#[derive(Debug, Clone, Serialize)]
pub struct PluralForm {
    pub variant_id: Uuid,
    /// `msgstr[N]`'s `N`.
    pub index: u32,
    /// What the target language calls it ("one", "other"), or "unused".
    pub name: String,
    pub text: String,
    pub revision: i64,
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

/// Read one plural entry's forms and check them against `rule`.
pub fn read_unit(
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
                name: rule.map_or_else(|| format!("form {index}"), |r| {
                    if (index as usize) < r.forms() { r.name(index as usize).to_string() } else { "unused".to_string() }
                }),
                text: v.content.text.clone(),
                revision: v.revision.0,
            }),
            _ => None,
        })
        .collect();
    if forms.is_empty() {
        return Ok(None);
    }
    forms.sort_by_key(|f| f.index);
    let (source_one, source_other) = match &read.unit.format_identity {
        DocumentUnitKey::PoGettext { msgid, msgid_plural, .. } => {
            (msgid.clone(), msgid_plural.clone().unwrap_or_else(|| msgid.clone()))
        }
        _ => (String::new(), String::new()),
    };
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
                preview.push(PluralPreview { count, form: form.index, text: with_count(&form.text, count) });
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

/// Check every plural entry of a file against its project's target language.
pub fn check_file(db: &Database, file_id: Uuid) -> Result<PluralReport, PluralError> {
    let projects = ProjectRepository::new(db);
    let file = projects.get_file(&file_id)?.ok_or(PluralError::NoFile(file_id))?;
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
        form_names: rule.map(|r| r.names.iter().map(|n| n.to_string()).collect()).unwrap_or_default(),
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
        assert_eq!((ja.forms(), ja.form_for(5), ja.language), (1, 0, "Japanese"));
        let en = rule_for("en-US").unwrap();
        assert_eq!((en.form_for(1), en.form_for(0), en.form_for(5)), (0, 1, 1));
        let fr = rule_for("fr").unwrap();
        assert_eq!((fr.form_for(0), fr.form_for(1), fr.form_for(2)), (0, 0, 1));
        let ru = rule_for("ru-RU").unwrap();
        assert_eq!([1, 2, 5, 11, 21, 22].map(|n| ru.form_for(n)), [0, 1, 2, 2, 0, 1]);
        assert_eq!(rule_for("ar").unwrap().forms(), 6);
        assert!(rule_for("xx").is_none());
    }

    #[test]
    fn number_placeholders_are_found_and_filled() {
        for yes in ["%d lanterns", "%1$d found", "{count} lanterns", "{0} items", "# lanterns", "{count, number}"] {
            assert!(has_number(yes), "{yes}");
        }
        for no in ["lanterns", "%s found", "{name} found", "100%"] {
            assert!(!has_number(no), "{no}");
        }
        assert_eq!(with_count("提灯を%d個見つけた", 5), "提灯を5個見つけた");
        assert_eq!(with_count("{count} lanterns", 2), "2 lanterns");
    }
}
