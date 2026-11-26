//! Obsidian vault interop (requirement #7):
//!
//! * [`export_obsidian_vault`]: exports a browsable Obsidian reference vault
//!   for a HouseCat project:
//!   - `Characters/`: character phases & voice cards with YAML frontmatter +
//!     optional same-voice approved example lines;
//!   - `Glossary/`: terms from linked project glossaries with source/target/
//!     status/notes and aliases;
//!   - `Notes/`: segment notes and Byron kit translator notes with
//!     `[[wikilinks]]` back to matching characters & glossary terms.
//!
//!   **Hard invariants:** NEVER exports Master TM, and NEVER writes into any
//!   `.byron` folder or imported kit root.
//! * [`import_obsidian_vault`]: imports Obsidian `.md` notes with YAML
//!   frontmatter into project glossary entries and/or character cards.
//!   Idempotent and supports `dry_run`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use uuid::Uuid;

use crate::db::{
    CharacterCardRepository, Database, DbError, GlossaryRepository, ProjectRepository,
    SegmentRepository,
};
use crate::models::{
    CharacterCard, Glossary, GlossaryEntry, Project, TermStatus,
};
use crate::services::byron_kit;
use crate::services::cards;
use crate::services::project_resources;

#[derive(Debug, Error)]
pub enum ObsidianError {
    #[error("database error: {0}")]
    Database(#[from] DbError),
    #[error("project {0} does not exist")]
    ProjectNotFound(Uuid),
    #[error("{0}")]
    ByronGuard(String),
    #[error("path {0} does not exist")]
    PathMissing(String),
    #[error("glossary {0} not found")]
    GlossaryNotFound(Uuid),
    #[error("I/O error at {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("YAML parse error in {path}: {detail}")]
    Yaml { path: String, detail: String },
    #[error("refusing to overwrite existing non-HouseCat note at {0}; pass `overwrite: true` to replace it")]
    ExistingNoteProtected(String),
    #[error("refusing to write through symlink at {0}")]
    SymlinkDestination(String),
    #[error("{0}")]
    Service(String),
}

pub type Result<T> = std::result::Result<T, ObsidianError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObsidianExportReport {
    pub project_id: Uuid,
    pub output_dir: String,
    pub characters_exported: usize,
    pub glossary_terms_exported: usize,
    pub notes_exported: usize,
    pub files_written: usize,
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObsidianImportReport {
    pub project_id: Uuid,
    pub vault_dir: String,
    pub files_scanned: usize,
    pub terms_imported: usize,
    pub terms_skipped: usize,
    pub cards_imported: usize,
    pub cards_updated: usize,
    pub cards_skipped: usize,
    pub glossary_id: Option<Uuid>,
    pub changed: bool,
}

fn slugify(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        fallback.to_string()
    } else if trimmed.len() > 64 {
        trimmed.chars().take(64).collect()
    } else {
        trimmed
    }
}

fn yaml_quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
}

const HOUSECAT_GENERATED_MARKER: &str = "housecat_generated: true";

fn ensure_not_byron(db: &Database, project_id: Uuid, target: &Path) -> Result<Vec<PathBuf>> {
    let kit_roots: Vec<PathBuf> = byron_kit::list_kits(db, project_id)
        .unwrap_or_default()
        .into_iter()
        .map(|k| PathBuf::from(k.kit_path))
        .collect();
    // Check both lexical path and canonicalized existing ancestor so symlinks
    // cannot mask a `.byron` or kit destination.
    byron_kit::refuse_byron_destination(&target.join("README.md"), &kit_roots)
        .map_err(|e| ObsidianError::ByronGuard(e.to_string()))?;
    if let Some(canon) = canonical_existing_ancestor(target) {
        byron_kit::refuse_byron_destination(&canon.join("README.md"), &kit_roots)
            .map_err(|e| ObsidianError::ByronGuard(e.to_string()))?;
    }
    Ok(kit_roots)
}

fn canonical_existing_ancestor(path: &Path) -> Option<PathBuf> {
    let mut cur = path.to_path_buf();
    loop {
        if cur.exists() {
            return std::fs::canonicalize(&cur).ok();
        }
        if !cur.pop() {
            return None;
        }
    }
}

fn refuse_symlink_chain(root: &Path, rel: &str) -> Result<()> {
    if std::fs::symlink_metadata(root)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err(ObsidianError::SymlinkDestination(root.display().to_string()));
    }
    let mut cur = root.to_path_buf();
    for comp in Path::new(rel).components() {
        cur.push(comp);
        if std::fs::symlink_metadata(&cur)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err(ObsidianError::SymlinkDestination(cur.display().to_string()));
        }
    }
    Ok(())
}

/// Export a browsable Obsidian reference vault for `project_id`.
///
/// Layout:
/// - `README.md`
/// - `Characters/<name>.md`
/// - `Glossary/<term>.md`
/// - `Notes/<note>.md`
///
/// Never exports Master TM, never writes into any `.byron` folder, refuses
/// symlink escapes, and refuses overwriting pre-existing non-HouseCat notes
/// unless `overwrite` is true.
pub fn export_obsidian_vault(
    db: &Database,
    project_id: Uuid,
    output_dir: &Path,
    include_examples: bool,
    overwrite: bool,
    dry_run: bool,
) -> Result<ObsidianExportReport> {
    let project = ProjectRepository::new(db)
        .get_project(&project_id)?
        .ok_or(ObsidianError::ProjectNotFound(project_id))?;

    let kit_roots = ensure_not_byron(db, project_id, output_dir)?;

    let mut planned: BTreeMap<String, String> = BTreeMap::new();

    // ------------------------------------------------------------
    // 1. Characters/ (cards + phases + optional project examples; NEVER Master TM)
    // ------------------------------------------------------------
    let project_cards = cards::list_cards(db, &project_id)
        .map_err(|e| ObsidianError::Service(e.to_string()))?;
    let all_segments = SegmentRepository::new(db).list_segments_by_project(&project_id)?;

    let mut character_links: Vec<(String, String)> = Vec::new(); // (display_name, wiki_target)
    let mut used_char_slugs: BTreeSet<String> = BTreeSet::new();

    for card in &project_cards {
        let base_slug = slugify(&card.data.name, &card.id.to_string());
        let slug = unique_slug(&mut used_char_slugs, base_slug, &card.id);
        let rel = format!("Characters/{slug}.md");
        let wiki_target = format!("Characters/{slug}");
        character_links.push((card.data.name.clone(), wiki_target));

        let mut md = String::new();
        md.push_str("---\n");
        md.push_str("type: character_card\n");
        md.push_str("housecat_generated: true\n");
        md.push_str(&format!("card_id: {}\n", yaml_quote(&card.id.to_string())));
        if let Some(cid) = card.character_id {
            md.push_str(&format!("character_id: {}\n", yaml_quote(&cid.to_string())));
        }
        if let Some(pid) = card.phase_id {
            md.push_str(&format!("phase_id: {}\n", yaml_quote(&pid.to_string())));
        }
        md.push_str(&format!("name: {}\n", yaml_quote(&card.data.name)));
        md.push_str(&format!("revision: {}\n", card.revision));
        if !card.data.tags.is_empty() {
            md.push_str("tags:\n");
            for tag in &card.data.tags {
                md.push_str(&format!("  - {}\n", yaml_quote(tag)));
            }
        }
        md.push_str("---\n\n");
        md.push_str(&format!("# {}\n\n", card.data.name));
        if !card.data.description.trim().is_empty() {
            md.push_str("## Description\n\n");
            md.push_str(card.data.description.trim());
            md.push_str("\n\n");
        }
        if !card.data.personality.trim().is_empty() {
            md.push_str("## Personality\n\n");
            md.push_str(card.data.personality.trim());
            md.push_str("\n\n");
        }
        if !card.data.scenario.trim().is_empty() {
            md.push_str("## Scenario\n\n");
            md.push_str(card.data.scenario.trim());
            md.push_str("\n\n");
        }
        if !card.data.mes_example.trim().is_empty() {
            md.push_str("## Example Dialogue\n\n");
            md.push_str(card.data.mes_example.trim());
            md.push_str("\n\n");
        }
        if !card.data.creator_notes.trim().is_empty() {
            md.push_str("## Translator Notes\n\n");
            md.push_str(card.data.creator_notes.trim());
            md.push_str("\n\n");
        }

        // Approved/reviewed project segments spoken by this character/phase (strictly
        // project-local segments, never Master TM).
        if include_examples {
            if let Some(cid) = card.character_id {
                let examples: Vec<_> = all_segments
                    .iter()
                    .filter(|s| {
                        s.speaker_id == Some(cid)
                            && card.phase_id.is_none_or(|p| s.phase_id == Some(p))
                            && s.target_present
                            && !s.target.trim().is_empty()
                    })
                    .take(10)
                    .collect();
                if !examples.is_empty() {
                    md.push_str("## Project Lines\n\n");
                    for seg in examples {
                        md.push_str(&format!("- {} => {}\n", seg.source, seg.target));
                    }
                    md.push('\n');
                }
            }
        }
        planned.insert(rel, md);
    }

    // ------------------------------------------------------------
    // 2. Glossary/ (linked project glossaries)
    // ------------------------------------------------------------
    let glossary_links = project_resources::list_glossary_links(db, &project_id)
        .map_err(|e| ObsidianError::Service(e.to_string()))?;
    let glossary_repo = GlossaryRepository::new(db);
    let mut term_links: Vec<(String, String)> = Vec::new();
    let mut used_term_slugs: BTreeSet<String> = BTreeSet::new();
    let mut glossary_terms_exported = 0usize;

    for link in &glossary_links {
        let entries = glossary_repo.list_entries(&link.glossary_id)?;
        for entry in entries {
            let base_slug = slugify(&entry.source_term, &entry.id.to_string());
            let slug = unique_slug(&mut used_term_slugs, base_slug, &entry.id);
            let rel = format!("Glossary/{slug}.md");
            let wiki_target = format!("Glossary/{slug}");
            term_links.push((entry.source_term.clone(), wiki_target));
            glossary_terms_exported += 1;

            let status_str = serde_json::to_value(entry.status)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_else(|| "approved".to_string());

            let mut md = String::new();
            md.push_str("---\n");
            md.push_str("type: glossary_term\n");
            md.push_str("housecat_generated: true\n");
            md.push_str(&format!("glossary_id: {}\n", yaml_quote(&entry.glossary_id.to_string())));
            md.push_str(&format!("entry_id: {}\n", yaml_quote(&entry.id.to_string())));
            md.push_str(&format!("source_term: {}\n", yaml_quote(&entry.source_term)));
            md.push_str(&format!("target_term: {}\n", yaml_quote(&entry.target_term)));
            md.push_str(&format!("status: {}\n", yaml_quote(&status_str)));
            md.push_str(&format!("source_lang: {}\n", yaml_quote(project.source_lang.as_str())));
            md.push_str(&format!("target_lang: {}\n", yaml_quote(project.target_lang.as_str())));
            if !entry.source_synonyms.is_empty() {
                md.push_str("aliases:\n");
                for syn in &entry.source_synonyms {
                    md.push_str(&format!("  - {}\n", yaml_quote(syn)));
                }
            }
            md.push_str("---\n\n");
            md.push_str(&format!("# {}\n\n", entry.source_term));
            if entry.target_term.trim().is_empty() {
                md.push_str("**Target:** *(pending)*\n\n");
            } else {
                md.push_str(&format!("**Target:** {}\n\n", entry.target_term));
            }
            if let Some(ref def) = entry.source_definition {
                if !def.trim().is_empty() {
                    md.push_str("## Definition\n\n");
                    md.push_str(def.trim());
                    md.push_str("\n\n");
                }
            }
            if let Some(ref notes) = entry.notes {
                if !notes.trim().is_empty() {
                    md.push_str("## Notes\n\n");
                    md.push_str(notes.trim());
                    md.push_str("\n\n");
                }
            }
            planned.insert(rel, md);
        }
    }

    // ------------------------------------------------------------
    // 3. Notes/ (segment notes + Byron kit translator notes with [[wikilinks]])
    // ------------------------------------------------------------
    let mut notes_exported = 0usize;
    let mut used_note_slugs: BTreeSet<String> = BTreeSet::new();

    for seg in &all_segments {
        for note in &seg.notes {
            if note.content.trim().is_empty() {
                continue;
            }
            let base = format!("seg-{}-{}", seg.index + 1, &note.id.to_string()[..8]);
            let slug = unique_slug(&mut used_note_slugs, base, &note.id);
            let rel = format!("Notes/{slug}.md");
            notes_exported += 1;

            let related = find_wikilinks(&format!("{} {}", seg.source, note.content), &character_links, &term_links);
            let mut md = String::new();
            md.push_str("---\n");
            md.push_str("type: segment_note\n");
            md.push_str("housecat_generated: true\n");
            md.push_str(&format!("note_id: {}\n", yaml_quote(&note.id.to_string())));
            md.push_str(&format!("segment_id: {}\n", yaml_quote(&seg.id.to_string())));
            md.push_str(&format!("segment_index: {}\n", seg.index));
            if let Some(ref author) = note.author {
                md.push_str(&format!("author: {}\n", yaml_quote(author)));
            }
            md.push_str("---\n\n");
            md.push_str(&format!("# Segment {} Note\n\n", seg.index + 1));
            md.push_str(&format!("> **Source:** {}\n", seg.source.replace('\n', " ")));
            if seg.target_present && !seg.target.trim().is_empty() {
                md.push_str(&format!("> **Target:** {}\n", seg.target.replace('\n', " ")));
            }
            md.push('\n');
            md.push_str(note.content.trim());
            md.push('\n');
            if !related.is_empty() {
                md.push_str("\n## Related\n\n");
                for link in related {
                    md.push_str(&format!("- {link}\n"));
                }
            }
            planned.insert(rel, md);
        }
    }

    let kit_notes = byron_kit::list_notes(db, project_id).unwrap_or_default();
    for kn in &kit_notes {
        let slug = slugify(&kn.id, &kn.id);
        let rel = format!("Notes/{slug}.md");
        notes_exported += 1;

        let search_text = format!(
            "{} {}",
            kn.excerpt.as_deref().unwrap_or_default(),
            kn.note
        );
        let related = find_wikilinks(&search_text, &character_links, &term_links);
        let mut md = String::new();
        md.push_str("---\n");
        md.push_str("type: kit_note\n");
        md.push_str("housecat_generated: true\n");
        md.push_str(&format!("note_id: {}\n", yaml_quote(&kn.id)));
        md.push_str(&format!("kit_id: {}\n", yaml_quote(&kn.kit_id.to_string())));
        md.push_str(&format!("target_kind: {}\n", yaml_quote(&kn.target_kind)));
        md.push_str(&format!("target_id: {}\n", yaml_quote(&kn.target_id)));
        if let Some(ref pos) = kn.position {
            md.push_str(&format!("position: {}\n", yaml_quote(pos)));
        }
        md.push_str("---\n\n");
        md.push_str(&format!("# Kit Note ({} {})\n\n", kn.target_kind, kn.target_id));
        if let Some(ref excerpt) = kn.excerpt {
            md.push_str(&format!("> {}\n\n", excerpt.replace('\n', " ")));
        }
        md.push_str(kn.note.trim());
        md.push('\n');
        if !related.is_empty() {
            md.push_str("\n## Related\n\n");
            for link in related {
                md.push_str(&format!("- {link}\n"));
            }
        }
        planned.insert(rel, md);
    }

    // ------------------------------------------------------------
    // 4. README.md vault index
    // ------------------------------------------------------------
    let readme = build_readme(&project, &character_links, &term_links, notes_exported);
    planned.insert("README.md".to_string(), readme);

    // Pre-validate every destination against symlinks, `.byron` escapes, and
    // accidental clobbering of user-authored notes BEFORE writing anything (and
    // in dry_run too so dry_run predicts real-run refusals accurately).
    for (rel, content) in &planned {
        refuse_symlink_chain(output_dir, rel)?;
        let dest = output_dir.join(rel);
        byron_kit::refuse_byron_destination(&dest, &kit_roots)
            .map_err(|e| ObsidianError::ByronGuard(e.to_string()))?;
        if dest.is_file() {
            let existing = std::fs::read_to_string(&dest).ok();
            if let Some(ref existing_text) = existing {
                if existing_text != content
                    && !overwrite
                    && !existing_text.contains(HOUSECAT_GENERATED_MARKER)
                {
                    return Err(ObsidianError::ExistingNoteProtected(
                        dest.display().to_string(),
                    ));
                }
            }
        }
    }

    let mut changed = false;
    for (rel, content) in &planned {
        let dest = output_dir.join(rel);
        let existing = std::fs::read_to_string(&dest).ok();
        if existing.as_deref() != Some(content.as_str()) {
            changed = true;
            if !dry_run {
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent).map_err(|source| ObsidianError::Io {
                        path: parent.display().to_string(),
                        source,
                    })?;
                }
                std::fs::write(&dest, content).map_err(|source| ObsidianError::Io {
                    path: dest.display().to_string(),
                    source,
                })?;
            }
        }
    }

    Ok(ObsidianExportReport {
        project_id,
        output_dir: output_dir.display().to_string(),
        characters_exported: project_cards.len(),
        glossary_terms_exported,
        notes_exported,
        files_written: planned.len(),
        changed: changed && !dry_run,
    })
}

fn unique_slug(used: &mut BTreeSet<String>, base: String, id: &Uuid) -> String {
    if used.insert(base.clone()) {
        base
    } else {
        let short = &id.to_string()[..8];
        let disambiguated = format!("{base}-{short}");
        used.insert(disambiguated.clone());
        disambiguated
    }
}

fn find_wikilinks(
    haystack: &str,
    characters: &[(String, String)],
    terms: &[(String, String)],
) -> Vec<String> {
    let mut out = BTreeSet::new();
    for (name, target) in characters {
        if !name.trim().is_empty() && haystack.contains(name.as_str()) {
            out.insert(format!("[[{target}|{name}]]"));
        }
    }
    for (term, target) in terms {
        if !term.trim().is_empty() && haystack.contains(term.as_str()) {
            out.insert(format!("[[{target}|{term}]]"));
        }
    }
    out.into_iter().collect()
}

fn build_readme(
    project: &Project,
    characters: &[(String, String)],
    terms: &[(String, String)],
    notes_count: usize,
) -> String {
    let mut md = String::new();
    md.push_str("---\n");
    md.push_str("type: housecat_vault\n");
    md.push_str("housecat_generated: true\n");
    md.push_str(&format!("project_id: {}\n", yaml_quote(&project.id.to_string())));
    md.push_str(&format!("project_name: {}\n", yaml_quote(&project.name)));
    md.push_str(&format!("source_lang: {}\n", yaml_quote(project.source_lang.as_str())));
    md.push_str(&format!("target_lang: {}\n", yaml_quote(project.target_lang.as_str())));
    md.push_str("---\n\n");
    md.push_str(&format!("# {} — Reference Vault\n\n", project.name));
    md.push_str(&format!(
        "Languages: `{}` → `{}` | Characters: {} | Glossary terms: {} | Notes: {}\n\n",
        project.source_lang,
        project.target_lang,
        characters.len(),
        terms.len(),
        notes_count
    ));
    if !characters.is_empty() {
        md.push_str("## Characters\n\n");
        for (name, target) in characters {
            md.push_str(&format!("- [[{target}|{name}]]\n"));
        }
        md.push('\n');
    }
    if !terms.is_empty() {
        md.push_str("## Glossary\n\n");
        for (term, target) in terms {
            md.push_str(&format!("- [[{target}|{term}]]\n"));
        }
        md.push('\n');
    }
    md
}

// ============================================================
// Import: Obsidian .md notes -> Glossary entries & Character cards
// ============================================================

fn collect_markdown_files(root: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    if root.is_file() {
        if root
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
        {
            out.push(root.to_path_buf());
        }
        return Ok(());
    }
    for entry in std::fs::read_dir(root).map_err(|source| ObsidianError::Io {
        path: root.display().to_string(),
        source,
    })? {
        let entry = entry.map_err(|source| ObsidianError::Io {
            path: root.display().to_string(),
            source,
        })?;
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if ft.is_dir() {
            if !name.starts_with('.') {
                collect_markdown_files(&path, out)?;
            }
        } else if ft.is_file()
            && !name.starts_with('.')
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
        {
            out.push(path);
        }
    }
    Ok(())
}

/// Split optional YAML frontmatter (`--- ... ---`) from the Markdown body.
fn split_frontmatter(text: &str) -> (Option<String>, String) {
    let normalized = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = normalized.lines();
    if lines.next().map(str::trim) != Some("---") {
        return (None, normalized.to_string());
    }
    let mut fm = Vec::new();
    let mut closed = false;
    let mut body_lines = Vec::new();
    for line in lines {
        if !closed && line.trim() == "---" {
            closed = true;
            continue;
        }
        if !closed {
            fm.push(line);
        } else {
            body_lines.push(line);
        }
    }
    if closed {
        (Some(fm.join("\n")), body_lines.join("\n"))
    } else {
        (None, normalized.to_string())
    }
}

fn extract_section(body: &str, heading: &str) -> Option<String> {
    let target = format!("## {heading}");
    let mut collecting = false;
    let mut lines = Vec::new();
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case(&target) {
            collecting = true;
            continue;
        }
        if collecting && trimmed.starts_with("## ") {
            break;
        }
        if collecting {
            lines.push(line);
        }
    }
    let text = lines.join("\n").trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

fn string_list(val: Option<&Value>) -> Vec<String> {
    match val {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        Some(Value::String(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
        _ => Vec::new(),
    }
}

/// Import Obsidian Markdown notes with YAML frontmatter into glossary entries
/// and/or character cards in `project_id`.
pub fn import_obsidian_vault(
    db: &Database,
    project_id: Uuid,
    vault_dir: &Path,
    glossary_id: Option<Uuid>,
    dry_run: bool,
) -> Result<ObsidianImportReport> {
    let project = ProjectRepository::new(db)
        .get_project(&project_id)?
        .ok_or(ObsidianError::ProjectNotFound(project_id))?;

    if !vault_dir.exists() {
        return Err(ObsidianError::PathMissing(vault_dir.display().to_string()));
    }

    let mut md_files = Vec::new();
    collect_markdown_files(vault_dir, &mut md_files)?;
    md_files.sort();

    let glossary_repo = GlossaryRepository::new(db);
    let mut target_glossary_id = match glossary_id {
        Some(gid) => {
            glossary_repo
                .get_glossary(&gid)?
                .ok_or(ObsidianError::GlossaryNotFound(gid))?;
            Some(gid)
        }
        None => project_resources::list_glossary_links(db, &project_id)
            .map_err(|e| ObsidianError::Service(e.to_string()))?
            .first()
            .map(|l| l.glossary_id),
    };

    let mut existing_terms: Vec<GlossaryEntry> = match target_glossary_id {
        Some(gid) => glossary_repo.list_entries(&gid)?,
        None => Vec::new(),
    };
    let mut existing_cards: Vec<CharacterCard> = cards::list_cards(db, &project_id)
        .map_err(|e| ObsidianError::Service(e.to_string()))?;

    let mut terms_imported = 0usize;
    let mut terms_skipped = 0usize;
    let mut cards_imported = 0usize;
    let mut cards_updated = 0usize;
    let mut cards_skipped = 0usize;

    for path in &md_files {
        let raw = std::fs::read_to_string(path).map_err(|source| ObsidianError::Io {
            path: path.display().to_string(),
            source,
        })?;
        let (Some(fm_text), body) = split_frontmatter(&raw) else {
            continue;
        };
        let fm: Value = serde_yaml::from_str(&fm_text).map_err(|e| ObsidianError::Yaml {
            path: path.display().to_string(),
            detail: e.to_string(),
        })?;
        let Some(obj) = fm.as_object() else { continue };

        let note_type = obj
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_ascii_lowercase();

        let is_term = note_type == "glossary_term"
            || note_type == "glossary"
            || obj.contains_key("source_term");
        let is_card = note_type == "character_card"
            || note_type == "character"
            || (note_type.is_empty() && obj.contains_key("name") && !is_term);

        if is_term {
            let source_term = obj
                .get("source_term")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let Some(source_term) = source_term else { continue };
            let target_term = obj
                .get("target_term")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default()
                .to_string();
            let status = match obj.get("status").and_then(Value::as_str) {
                Some("pending") => TermStatus::Pending,
                Some("deprecated") => TermStatus::Deprecated,
                Some("forbidden") => TermStatus::Forbidden,
                Some("approved") => TermStatus::Approved,
                _ => {
                    if target_term.is_empty() {
                        TermStatus::Pending
                    } else {
                        TermStatus::Approved
                    }
                }
            };
            let synonyms = string_list(obj.get("aliases"));
            let definition = extract_section(&body, "Definition");
            let notes = extract_section(&body, "Notes");

            let duplicate = existing_terms.iter().any(|e| {
                e.source_term == source_term && e.target_term == target_term && e.status == status
            });
            if duplicate {
                terms_skipped += 1;
                continue;
            }

            if !dry_run {
                let gid = match target_glossary_id {
                    Some(gid) => gid,
                    None => {
                        let glossary = Glossary::new(
                            format!("Obsidian: {}", project.name),
                            project.source_lang.clone(),
                            project.target_lang.clone(),
                        );
                        glossary_repo.create_glossary(&glossary)?;
                        project_resources::link_glossary(db, &project_id, &glossary.id, None)
                            .map_err(|e| ObsidianError::Service(e.to_string()))?;
                        target_glossary_id = Some(glossary.id);
                        glossary.id
                    }
                };
                let mut entry = GlossaryEntry::new(gid, source_term.to_string(), target_term);
                entry.status = status;
                entry.source_synonyms = synonyms;
                entry.source_definition = definition;
                entry.notes = notes;
                glossary_repo.add_entry(&entry)?;
                existing_terms.push(entry);
            }
            terms_imported += 1;
        } else if is_card {
            let name = obj
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let Some(name) = name else { continue };
            let description = extract_section(&body, "Description");
            let personality = extract_section(&body, "Personality");
            let scenario = extract_section(&body, "Scenario");
            let mes_example = extract_section(&body, "Example Dialogue");
            let creator_notes = extract_section(&body, "Translator Notes")
                .or_else(|| {
                    let trimmed = body.trim();
                    if description.is_none() && personality.is_none() && !trimmed.is_empty() {
                        Some(trimmed.to_string())
                    } else {
                        None
                    }
                });
            let tags = string_list(obj.get("tags"));
            let fm_card_id = obj
                .get("card_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());

            let existing_idx = existing_cards.iter().position(|c| {
                if let Some(cid) = fm_card_id {
                    let stored_obs_id = c
                        .data
                        .extensions
                        .get("housecat")
                        .and_then(|h| h.get("obsidian_card_id"))
                        .and_then(Value::as_str);
                    c.id.to_string() == cid || stored_obs_id == Some(cid)
                } else {
                    c.data.name.eq_ignore_ascii_case(name)
                }
            });

            if let Some(idx) = existing_idx {
                let card = &existing_cards[idx];
                let mut updated = card.data.clone();
                let mut has_changes = false;
                if let Some(d) = description.filter(|v| v != &card.data.description) {
                    updated.description = d;
                    has_changes = true;
                }
                if let Some(p) = personality.filter(|v| v != &card.data.personality) {
                    updated.personality = p;
                    has_changes = true;
                }
                if let Some(s) = scenario.filter(|v| v != &card.data.scenario) {
                    updated.scenario = s;
                    has_changes = true;
                }
                if let Some(m) = mes_example.filter(|v| v != &card.data.mes_example) {
                    updated.mes_example = m;
                    has_changes = true;
                }
                if let Some(n) = creator_notes.filter(|v| v != &card.data.creator_notes) {
                    updated.creator_notes = n;
                    has_changes = true;
                }
                if !tags.is_empty() && tags != card.data.tags {
                    updated.tags = tags;
                    has_changes = true;
                }
                if !has_changes {
                    cards_skipped += 1;
                    continue;
                }
                if !dry_run {
                    let _ = cards::save_card(
                        db,
                        &project_id,
                        &card.id,
                        &updated,
                        card.avatar_path.as_deref(),
                        Some("Imported from Obsidian vault"),
                    )
                    .map_err(|e| ObsidianError::Service(e.to_string()))?;
                    existing_cards[idx].data = updated;
                }
                cards_updated += 1;
            } else {
                let mut card = CharacterCard::new(project_id, name.to_string());
                if let Some(d) = description {
                    card.data.description = d;
                }
                if let Some(p) = personality {
                    card.data.personality = p;
                }
                if let Some(s) = scenario {
                    card.data.scenario = s;
                }
                if let Some(m) = mes_example {
                    card.data.mes_example = m;
                }
                if let Some(n) = creator_notes {
                    card.data.creator_notes = n;
                }
                if !tags.is_empty() {
                    card.data.tags = tags;
                }
                if let Some(cid) = fm_card_id {
                    let hc = card
                        .data
                        .extensions
                        .entry("housecat".to_string())
                        .or_insert_with(|| Value::Object(serde_json::Map::new()));
                    if let Some(map) = hc.as_object_mut() {
                        map.insert("obsidian_card_id".to_string(), Value::String(cid.to_string()));
                    }
                }
                if !dry_run {
                    CharacterCardRepository::new(db).create_card(&card)?;
                }
                existing_cards.push(card);
                cards_imported += 1;
            }
        }
    }

    let changed = !dry_run && (terms_imported > 0 || cards_imported > 0 || cards_updated > 0);
    Ok(ObsidianImportReport {
        project_id,
        vault_dir: vault_dir.display().to_string(),
        files_scanned: md_files.len(),
        terms_imported,
        terms_skipped,
        cards_imported,
        cards_updated,
        cards_skipped,
        glossary_id: target_glossary_id,
        changed,
    })
}
