//! The plural forms pane (journey H-10): every form of the open segment as
//! its own line, with what the target language calls it, what is wrong with
//! the entry and what a reader sees for a few counts.
//!
//! The forms are read with `services::plurals::read_unit` and each is saved
//! with the registry's `segment_variant_edit`, the same call the CLI and MCP
//! make. Nothing here decides which forms a language needs.

use housecat_core::services::plurals::{self, PluralForm, PluralRule, PluralUnit};
use uuid::Uuid;

use crate::workspace::Workspace;

/// Which form a dirty draft belongs to, across a reload of the pane.
#[derive(Debug, Clone, PartialEq, Eq)]
enum DraftKey {
    Po(u32),
    Icu {
        occurrence: u32,
        argument: String,
        selector: String,
    },
}

/// The open segment's plural forms, and what has been typed into each.
#[derive(Default)]
pub struct Plurals {
    pub unit: Option<PluralUnit>,
    pub rule: Option<PluralRule>,
    pub drafts: Vec<String>,
}

impl Plurals {
    /// Read segment `segment_id`'s forms; an ordinary segment has none.
    pub fn load(workspace: &Workspace, segment_id: Option<Uuid>) -> Self {
        let rule = workspace
            .current_project()
            .and_then(|project| plurals::rule_for(project.target_lang.as_str()));
        let unit = segment_id
            .and_then(|id| plurals::read_unit(&workspace.database(), id, rule).ok().flatten());
        let drafts = unit
            .as_ref()
            .map(|unit| unit.forms.iter().map(|form| form.text.clone()).collect())
            .unwrap_or_default();
        Self { unit, rule, drafts }
    }

    fn key(form: &PluralForm) -> DraftKey {
        if form.kind == "icu" {
            DraftKey::Icu {
                occurrence: form.icu_occurrence.unwrap_or(0),
                argument: form.icu_argument.clone().unwrap_or_default(),
                selector: form.icu_selector.clone().unwrap_or_default(),
            }
        } else {
            DraftKey::Po(form.index)
        }
    }

    /// Keep what was typed into sibling forms when a reload replaces this
    /// pane's unit. A saved form's new text wins; an unsaved one follows its
    /// own branch identity, not its position in the list.
    pub fn carry_dirty_from(&mut self, previous: &Plurals) {
        let (Some(previous_unit), Some(unit)) = (&previous.unit, &self.unit) else {
            return;
        };
        for (old_index, old_form) in previous_unit.forms.iter().enumerate() {
            let Some(old_draft) = previous.drafts.get(old_index) else {
                continue;
            };
            if old_draft == &old_form.text {
                continue;
            }
            let key = Self::key(old_form);
            let Some(new_index) = unit.forms.iter().position(|form| Self::key(form) == key) else {
                continue;
            };
            if let Some(new_draft) = self.drafts.get_mut(new_index) {
                *new_draft = old_draft.clone();
            }
        }
    }

    /// "Japanese uses one form: other." or the like, for the pane's title.
    pub fn summary(&self) -> String {
        match (&self.unit, self.rule) {
            (None, _) => String::new(),
            (Some(_), Some(rule)) => format!(
                "{} uses {} form{}: {}",
                rule.language,
                rule.forms(),
                if rule.forms() == 1 { "" } else { "s" },
                rule.names.join(", ")
            ),
            (Some(unit), None) => format!("{} forms", unit.forms.len()),
        }
    }

    /// Each form's label: "Form 0, other" for PO, or the ICU branch's
    /// `argument · selector`.
    pub fn label(&self, index: usize) -> String {
        self.unit
            .as_ref()
            .and_then(|unit| unit.forms.get(index))
            .map(|form| {
                if form.kind == "icu" {
                    form.name.clone()
                } else {
                    format!("Form {}, {}", form.index, form.name)
                }
            })
            .unwrap_or_default()
    }

    /// The source a form translates. ICU forms carry their own source branch;
    /// PO uses the singular for form 0 and the plural for the rest.
    pub fn source(&self, index: usize) -> String {
        match &self.unit {
            Some(unit) if unit.forms.get(index).is_some_and(|form| form.kind == "icu") => unit
                .forms
                .get(index)
                .map(|form| form.source.clone())
                .unwrap_or_default(),
            Some(unit) if index == 0 => unit.source_one.clone(),
            Some(unit) => unit.source_other.clone(),
            None => String::new(),
        }
    }

    /// The findings and the preview, one line each.
    pub fn notes(&self) -> Vec<String> {
        let Some(unit) = &self.unit else { return Vec::new() };
        let mut lines = unit.findings.clone();
        if lines.is_empty() {
            lines.push("Every form this language uses is filled.".to_string());
        }
        for preview in &unit.preview {
            if preview.kind == "option" {
                lines.push(format!("{}: {}", preview.selector, preview.text));
            } else {
                lines.push(format!("count {}: {}", preview.count, preview.text));
            }
        }
        lines
    }

    /// Save form `index` with what was typed: a PO variant through
    /// `segment_variant_edit`, an ICU branch through
    /// `segment_icu_branch_edit`. Returns what to tell the translator.
    pub fn save(&self, workspace: &Workspace, index: usize) -> Result<String, String> {
        let unit = self.unit.as_ref().ok_or("This segment has no plural forms.")?;
        let form = unit.forms.get(index).ok_or("There is no such form.")?;
        let text = self.drafts.get(index).cloned().unwrap_or_default();
        if text == form.text {
            return Ok(format!("Form {} is unchanged.", form.index));
        }
        if form.kind == "icu" {
            let argument = form.icu_argument.as_deref().ok_or("This ICU branch has no argument.")?;
            let selector = form.icu_selector.as_deref().ok_or("This ICU branch has no selector.")?;
            let mut request = serde_json::json!({
                "segment_id": unit.segment_id,
                "argument": argument,
                "selector": selector,
                "text": text,
                "operation_id": Uuid::new_v4(),
            });
            if let Some(occurrence) = form.icu_occurrence {
                request["occurrence"] = serde_json::json!(occurrence);
            }
            let result = workspace.action("segment_icu_branch_edit", request)?;
            if result.get("changed").and_then(serde_json::Value::as_bool) == Some(false) {
                return Err(format!("{} was not saved.", form.name));
            }
            return Ok(format!("{} saved", form.name));
        }
        let result = workspace.action(
            "segment_variant_edit",
            serde_json::json!({
                "unit_id": unit.segment_id,
                "variant_id": form.variant_id,
                "text": text,
                "expected_variant_revision": form.revision,
                "expected_source_epoch": unit.source_epoch,
                "operation_id": Uuid::new_v4(),
            }),
        )?;
        if result.get("changed").and_then(serde_json::Value::as_bool) == Some(false) {
            return Err(format!("Form {} was not saved.", form.index));
        }
        Ok(format!("Form {} ({}) saved", form.index, form.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(index: u32, occurrence: u32, selector: &str, text: &str) -> PluralForm {
        PluralForm {
            variant_id: Uuid::nil(),
            index,
            name: format!("count · {selector}"),
            text: text.to_string(),
            revision: 0,
            source: format!("# {selector} source"),
            kind: "icu".to_string(),
            icu_argument: Some("count".to_string()),
            icu_selector: Some(selector.to_string()),
            icu_occurrence: Some(occurrence),
        }
    }

    fn unit(forms: Vec<PluralForm>) -> PluralUnit {
        PluralUnit {
            segment_id: Uuid::nil(),
            source_one: String::new(),
            source_other: String::new(),
            source_epoch: 0,
            forms,
            findings: Vec::new(),
            preview: Vec::new(),
        }
    }

    #[test]
    fn saving_one_branch_keeps_a_dirty_sibling_draft() {
        let previous = Plurals {
            unit: Some(unit(vec![
                form(0, 0, "one", "# lantern"),
                form(1, 0, "other", "# lanterns"),
            ])),
            rule: None,
            drafts: vec![
                "# lanterne (unsaved)".to_string(),
                "# lantern(e)s".to_string(),
            ],
        };
        let mut loaded = Plurals {
            unit: Some(unit(vec![
                form(0, 0, "one", "# lantern"),
                form(1, 0, "other", "# lantern(e)s"),
            ])),
            rule: None,
            drafts: vec!["# lantern".to_string(), "# lantern(e)s".to_string()],
        };
        loaded.carry_dirty_from(&previous);
        assert_eq!(
            loaded.drafts,
            ["# lanterne (unsaved)", "# lantern(e)s"],
            "the unsaved sibling follows its branch, and the saved branch keeps its new text"
        );
    }

    #[test]
    fn dirty_drafts_follow_occurrence_not_row_position() {
        let previous = Plurals {
            unit: Some(unit(vec![
                form(0, 0, "other", "# found"),
                form(1, 1, "other", "# sold"),
            ])),
            rule: None,
            drafts: vec!["# trouvés (unsaved)".to_string(), "# sold".to_string()],
        };
        let mut loaded = Plurals {
            unit: Some(unit(vec![
                form(0, 1, "other", "# sold"),
                form(1, 0, "other", "# found"),
            ])),
            rule: None,
            drafts: vec!["# sold".to_string(), "# found".to_string()],
        };
        loaded.carry_dirty_from(&previous);
        assert_eq!(loaded.drafts, ["# sold", "# trouvés (unsaved)"]);
    }
}
