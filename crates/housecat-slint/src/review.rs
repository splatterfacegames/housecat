//! The review column (journeys H-15 and H-16): glue between
//! `ui/review.slint` and the workspace's glossary and QA reads, which are
//! registry actions (`glossary_match`, `qa_findings`, `qa_finding_ignore`,
//! `qa_finding_restore`).
//!
//! Nothing here decides what a term or a finding is. The terms marked in the
//! source pane, listed in the panel and inserted by F8 are exactly the ones
//! core's one recogniser returns, which is also what QA checks and what an MT
//! request is given as hints.

use std::cell::{Cell, RefCell};

use housecat_core::core::terminology::TargetForm;
use housecat_core::models::QaSeverity;
use housecat_core::services::terminology::SegmentTerminology;
use slint::{ModelRc, VecModel};
use tools_frontend_slint::marks::{self, Mark, MarkKind};
use tools_frontend_slint::spell::SpellSession;

use crate::{App, ListEntry};

/// What the review column holds besides the workspace's findings.
#[derive(Default)]
pub struct Review {
    /// The current segment's recognition, as last computed.
    pub terms: RefCell<Option<SegmentTerminology>>,
    /// The glossary marks in the source pane (byte ranges into the source).
    pub source_marks: RefCell<Vec<Mark>>,
    /// The finding the reason field is open for.
    pub reason_for: Cell<Option<usize>>,
    /// The shell's spell checker for the project's target language, and the
    /// language it was made for. `None` inside when the system has none.
    pub spell: RefCell<Option<(String, Option<SpellSession>)>>,
}

/// The language tags to ask the system's spell checker for, best first: the
/// project's own, then, for a bare language, the usual regions.
fn spell_languages(code: &str) -> Vec<String> {
    let mut tags = vec![code.to_string()];
    if !code.contains('-') {
        let regions: &[&str] = match code {
            "en" => &["en-US", "en-GB"],
            "pt" => &["pt-BR", "pt-PT"],
            _ => &[],
        };
        tags.extend(regions.iter().map(|tag| tag.to_string()));
        if regions.is_empty() {
            tags.push(format!("{code}-{}", code.to_uppercase()));
        }
    }
    tags
}

fn list(entries: Vec<(String, String)>) -> ModelRc<ListEntry> {
    ModelRc::new(VecModel::from(
        entries
            .into_iter()
            .map(|(title, detail)| ListEntry { title: title.into(), detail: detail.into() })
            .collect::<Vec<_>>(),
    ))
}

/// The preferred target of each activated entry the target does not use yet
/// (neither its preferred term nor an admitted synonym), in the order the
/// recognition presents the entries.
pub fn missing_terms(terms: &SegmentTerminology) -> Vec<String> {
    terms
        .entries
        .iter()
        .filter(|entry| {
            !terms.target_hits.iter().any(|hit| {
                hit.entry_id == entry.id
                    && matches!(hit.form, TargetForm::Preferred | TargetForm::AdmittedSynonym { .. })
            })
        })
        .map(|entry| entry.target_term.clone())
        .collect()
}

impl App {
    /// Squiggles from the shell's spell checker (jethaForge `spell`, the
    /// Windows checker or a Hunspell dictionary) for the project's target
    /// language, leaving out anything inside a tag or placeholder.
    /// `HOUSECAT_SPELL=off` turns it off. Empty when the system has no
    /// checker for the language.
    pub fn spell_marks(&self, target: &str, tags: &[Mark]) -> Vec<Mark> {
        if std::env::var("HOUSECAT_SPELL").is_ok_and(|value| value == "off") {
            return Vec::new();
        }
        let Some(language) = self.workspace.borrow().current_project().map(|project| project.target_lang.as_str().to_string()) else {
            return Vec::new();
        };
        let mut spell = self.review.spell.borrow_mut();
        if spell.as_ref().is_none_or(|(made_for, _)| *made_for != language) {
            let session = spell_languages(&language).iter().find_map(|tag| SpellSession::for_language(tag));
            *spell = Some((language, session));
        }
        let Some((_, Some(session))) = spell.as_ref() else {
            return Vec::new();
        };
        session
            .marks(target)
            .into_iter()
            .filter(|mark| !tags.iter().any(|tag| mark.range.start < tag.range.end && tag.range.start < mark.range.end))
            .collect()
    }

    /// The spell checker's language, for the self-test's report.
    pub fn spell_language(&self) -> Option<String> {
        self.review.spell.borrow().as_ref().and_then(|(_, session)| session.as_ref().map(|s| s.language().to_string()))
    }

    /// Recognise the glossary terms of the current segment, mark them in the
    /// source pane (beside its tags) and list them in the panel. Called with
    /// the row's texts whenever either changes.
    pub fn refresh_terms(&self, source: &str, target: &str) {
        let terms = match self.workspace.borrow().terms(source, Some(target)) {
            Ok(terms) => terms,
            Err(message) => {
                // A project whose glossaries cannot be read says so once per
                // row, not on every key.
                if self.review.terms.borrow().is_some() {
                    self.toasts.error(format!("Glossary: {message}"));
                }
                None
            }
        };
        let glossary: Vec<Mark> = terms
            .iter()
            .flat_map(|terms| {
                terms.source_hits.iter().map(|hit| {
                    let target = terms
                        .entries
                        .iter()
                        .find(|entry| entry.id == hit.entry_id)
                        .map(|entry| entry.target_term.clone())
                        .unwrap_or_default();
                    Mark::new(hit.span.start..hit.span.end, MarkKind::Glossary, hit.entry_id.to_string())
                        .labelled(format!("Glossary: {} → {target}", hit.matched_text))
                })
            })
            .collect();
        let mut all = crate::tag_marks(source, false);
        all.extend(glossary.iter().cloned());
        self.window.set_source_marks(marks::styled(source, &all, &self.colors()));

        let (entries, note, complete) = match &terms {
            Some(terms) if !terms.entries.is_empty() => {
                let missing = missing_terms(terms);
                let entries = terms
                    .entries
                    .iter()
                    .map(|entry| {
                        let forbidden: Vec<&str> = terms
                            .target_hits
                            .iter()
                            .filter(|hit| hit.entry_id == entry.id && matches!(hit.form, TargetForm::Forbidden { .. }))
                            .map(|hit| hit.matched_text.as_str())
                            .collect();
                        let detail = if !forbidden.is_empty() {
                            format!("forbidden in the target: {}", forbidden.join(", "))
                        } else if missing.contains(&entry.target_term) {
                            "not in the target yet (F8 inserts it)".to_string()
                        } else {
                            "in the target".to_string()
                        };
                        (format!("{} → {}", entry.source_term, entry.target_term), detail)
                    })
                    .collect();
                let total = terms.entries.len();
                (entries, format!("Terms {} of {total}", total - missing.len()), missing.is_empty())
            }
            _ => (Vec::new(), String::new(), true),
        };
        self.window.set_glossary_terms(list(entries));
        self.window.set_glossary_note(note.into());
        self.window.set_glossary_complete(complete);
        *self.review.source_marks.borrow_mut() = glossary;
        *self.review.terms.borrow_mut() = terms;
    }

    /// F8: insert at the caret, as one undo step, the target term of the
    /// first glossary entry the target does not use yet.
    pub fn insert_next_term(&self) {
        if self.window.get_target_read_only() {
            return;
        }
        let next = self.review.terms.borrow().as_ref().and_then(|terms| missing_terms(terms).into_iter().next());
        match next {
            Some(term) => {
                self.window.invoke_focus_target();
                self.window.invoke_insert_in_target(term.into());
            }
            None if self.review.terms.borrow().as_ref().is_none_or(|terms| terms.entries.is_empty()) => {
                drop(self.toasts.info("No glossary term in this segment."))
            }
            None => drop(self.toasts.info("Every glossary term of the source is already in the target.")),
        }
    }

    /// Click on a glossary term row: insert its preferred target term into the editor.
    pub fn glossary_term_chosen(&self, index: usize) {
        if self.window.get_target_read_only() {
            return;
        }
        let target_term = self
            .review
            .terms
            .borrow()
            .as_ref()
            .and_then(|terms| terms.entries.get(index))
            .map(|entry| entry.target_term.clone());
        if let Some(term) = target_term {
            self.window.invoke_focus_target();
            self.window.invoke_insert_in_target(term.into());
        }
    }

    /// Inline Quick-Add glossary term (H-15 step 4): adds to the project's first
    /// linked glossary (creating and linking one if the project has none yet).
    pub fn glossary_quick_add(&self, source_term: &str, target_term: &str) {
        let (src, tgt) = (source_term.trim(), target_term.trim());
        if src.is_empty() || tgt.is_empty() {
            drop(self.toasts.error("Enter both a source term and a target term."));
            return;
        }
        let Some((project_id, project_name, src_lang, tgt_lang)) =
            self.workspace.borrow().current_project().map(|p| {
                (
                    p.id,
                    p.name.clone(),
                    p.source_lang.clone(),
                    p.target_lang.clone(),
                )
            })
        else {
            drop(self.toasts.error("Open a project first."));
            return;
        };
        let db = self.workspace.borrow().database();
        let repo = housecat_core::db::GlossaryRepository::new(&db);
        let existing_link = db
            .get()
            .ok()
            .and_then(|conn| {
                housecat_core::db::glossary_repo::list_project_glossary_links(&conn, &project_id).ok()
            })
            .and_then(|links| links.into_iter().next().map(|l| l.glossary_id));
        let glossary_id = match existing_link {
            Some(id) => id,
            None => {
                let g = housecat_core::models::Glossary::new(
                    format!("{project_name} glossary"),
                    src_lang,
                    tgt_lang,
                );
                if let Err(err) = repo.create_glossary(&g) {
                    drop(self.toasts.error(format!("Could not create glossary: {err}")));
                    return;
                }
                if let Err(err) = self.workspace.borrow().action(
                    "project_glossary_link",
                    serde_json::json!({ "project_id": project_id, "glossary_id": g.id }),
                ) {
                    drop(self.toasts.error(format!("Could not link glossary: {err}")));
                    return;
                }
                g.id
            }
        };
        let entry = housecat_core::models::GlossaryEntry::new(
            glossary_id,
            src.to_string(),
            tgt.to_string(),
        );
        match repo.add_entry(&entry) {
            Ok(_) => {
                drop(self.toasts.success(format!("Added glossary term: {src} → {tgt}")));
                let source = self.current_source();
                let target = self.window.get_target_text().to_string();
                self.refresh_terms(&source, &target);
            }
            Err(err) => drop(self.toasts.error(format!("Could not add term: {err}"))),
        }
    }

    /// Run Byron-kit domain QA checks (`kit_qa_check`: glossary, alias windows, register, markers).
    pub fn run_kit_qa(&self) {
        let kit_id = self.kits.borrow().current_id().map(str::to_string).or_else(|| {
            let project = self.workspace.borrow().current_project().map(|p| p.id)?;
            let listed = self
                .workspace
                .borrow()
                .action("kit_list", serde_json::json!({ "project_id": project }))
                .ok()?;
            listed["kits"]
                .as_array()?
                .first()?
                .get("kit_id")?
                .as_str()
                .map(str::to_string)
        });
        let Some(kit_id) = kit_id else {
            drop(self.toasts.info("No Byron kit is imported in this project."));
            return;
        };
        match self
            .workspace
            .borrow()
            .action("kit_qa_check", serde_json::json!({ "kit_id": kit_id }))
        {
            Ok(val) => {
                let total = val["total_findings"].as_u64().unwrap_or(0);
                if total == 0 {
                    drop(self.toasts.success("Byron kit QA: 0 findings."));
                } else {
                    drop(self.toasts.warning(format!(
                        "Byron kit QA: {total} finding(s) across glossary, aliases, register and markers."
                    )));
                }
            }
            Err(err) => drop(self.toasts.error(err)),
        }
    }

    /// Show the workspace's findings in the QA list.
    pub fn refresh_findings(&self) {
        let workspace = self.workspace.borrow();
        let mut errors = 0i32;
        let mut warnings = 0i32;
        let mut notes = 0i32;
        let entries = workspace
            .findings
            .iter()
            .map(|finding| {
                let severity = match finding.severity {
                    QaSeverity::Error => {
                        if finding.ignored.is_none() { errors += 1; }
                        "Error"
                    }
                    QaSeverity::Warning => {
                        if finding.ignored.is_none() { warnings += 1; }
                        "Warning"
                    }
                    QaSeverity::Note => {
                        if finding.ignored.is_none() { notes += 1; }
                        "Note"
                    }
                };
                let state = match (&finding.ignored, finding.blocking) {
                    (Some(ignored), _) => format!("Ignored: {} · ", ignored.reason),
                    (None, true) => "Blocks a confirm · ".to_string(),
                    (None, false) => String::new(),
                };
                (
                    format!("Line {} · {severity} · {}", finding.segment_index + 1, finding.rule_name),
                    format!("{state}{}", finding.message),
                )
            })
            .collect();
        let count = workspace.findings.len();
        let blocking = workspace.findings.iter().filter(|finding| finding.blocking).count();
        let ignored = workspace.findings.iter().filter(|finding| finding.ignored.is_some()).count();
        let summary = if !workspace.findings_checked {
            "Not checked yet: F7 checks this file.".to_string()
        } else if count == 0 {
            "No findings in this file.".to_string()
        } else {
            format!("{count} findings · {blocking} block a confirm · {ignored} ignored")
        };
        drop(workspace);
        self.window.set_qa_findings(list(entries));
        self.window.set_qa_summary(summary.into());
        self.window.set_qa_errors(errors);
        self.window.set_qa_warnings(warnings);
        self.window.set_qa_notes(notes);
        self.window.set_qa_blocking(blocking as i32);
        let current = self.window.get_current_finding();
        if current >= count as i32 {
            self.window.set_current_finding((count as i32 - 1).max(0));
        }
        self.refresh_nav_bar();
    }

    /// F7: check the open file and put the keyboard on its findings.
    pub fn check_file(&self) {
        if !self.flush() {
            return;
        }
        let result = self.workspace.borrow_mut().check_file();
        match result {
            Ok(_) => {
                self.refresh_findings();
                self.window.invoke_focus_qa_findings();
            }
            Err(message) => drop(self.toasts.error(message)),
        }
    }

    /// After a confirm (done or refused): check the line again.
    pub fn recheck_row(&self, row: usize) {
        let result = self.workspace.borrow_mut().check_row(row);
        if let Err(message) = result {
            self.toasts.error(format!("QA: {message}"));
        }
        self.refresh_findings();
    }

    /// Enter on a finding: go to its line, with the keyboard in the editor.
    pub fn finding_chosen(&self, index: usize) {
        let row = {
            let workspace = self.workspace.borrow();
            workspace.findings.get(index).and_then(|finding| workspace.row_of(finding))
        };
        if let Some(row) = row {
            let display = match self.model.display_index(row) {
                Some(idx) => idx,
                None => {
                    *self.model.filter.borrow_mut() = "all".to_string();
                    self.window.set_segment_filter("all".into());
                    self.model.rebuild_filter();
                    self.model.notify.reset();
                    row
                }
            };
            self.window.invoke_select_row(display as i32);
            self.window.invoke_focus_target();
        }
    }

    /// I on a finding: ask why it is to be ignored, or, for one already
    /// ignored, stop ignoring it.
    pub fn finding_toggled(&self, index: usize) {
        let ignored = self.workspace.borrow().findings.get(index).map(|finding| finding.ignored.is_some());
        match ignored {
            None => {}
            Some(true) => self.toggle_finding(index, ""),
            Some(false) => {
                self.review.reason_for.set(Some(index));
                self.window.set_qa_reason("".into());
                self.window.set_qa_reason_open(true);
                self.window.invoke_focus_qa_reason();
            }
        }
    }

    fn toggle_finding(&self, index: usize, reason: &str) {
        let result = self.workspace.borrow_mut().toggle_finding(index, reason);
        match result {
            Ok(value) if value.get("ignored").is_some() => drop(self.toasts.info("Finding ignored; the reason is kept with the project.")),
            Ok(_) => drop(self.toasts.info("Finding restored.")),
            Err(message) => drop(self.toasts.error(message)),
        }
        self.refresh_findings();
        self.window.set_current_finding(index as i32);
    }

    /// Enter in the reason field.
    pub fn reason_accepted(&self, text: &str) {
        let Some(index) = self.review.reason_for.take() else {
            return;
        };
        if text.trim().is_empty() {
            self.review.reason_for.set(Some(index));
            drop(self.toasts.error("Say why the finding is not a problem, then press Enter."));
            return;
        }
        self.window.set_qa_reason_open(false);
        self.toggle_finding(index, text);
        self.window.invoke_focus_qa_findings();
    }

    /// Escape in the reason field.
    pub fn reason_cancelled(&self) {
        self.review.reason_for.set(None);
        self.window.set_qa_reason_open(false);
        self.window.invoke_focus_qa_findings();
    }

    /// Close the project and open it again from the database.
    pub fn reopen_project(&self) {
        if !self.flush() {
            return;
        }
        let result = self.workspace.borrow_mut().reopen_project();
        if let Err(message) = result {
            self.toasts.error(message);
        }
        self.refresh_lists();
        self.reset_grid();
        self.refresh_findings();
    }
}
