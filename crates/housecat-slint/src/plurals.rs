//! The plural forms pane (journey H-10): every form of the open segment as
//! its own line, with what the target language calls it, what is wrong with
//! the entry and what a reader sees for a few counts.
//!
//! The forms are read with `services::plurals::read_unit` and each is saved
//! with the registry's `segment_variant_edit`, the same call the CLI and MCP
//! make. Nothing here decides which forms a language needs.

use housecat_core::services::plurals::{self, PluralRule, PluralUnit};
use uuid::Uuid;

use crate::workspace::Workspace;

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
            let result = workspace.action(
                "segment_icu_branch_edit",
                serde_json::json!({
                    "segment_id": unit.segment_id,
                    "argument": argument,
                    "selector": selector,
                    "text": text,
                    "operation_id": Uuid::new_v4(),
                }),
            )?;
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
