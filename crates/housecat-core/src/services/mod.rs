//! Orchestration shared by the desktop shell and the headless binary.
//!
//! Anything that coordinates several repositories or engines to fulfil one
//! user-level operation lives here, so the Tauri commands, the CLI, and the
//! MCP tools are all thin callers of the same code and cannot drift apart.

pub mod actions;
pub mod archive;
pub mod assets;
pub mod bilingual_import;
pub mod character;
pub mod confirm;
pub mod docx_delivery;
pub mod edit;
pub mod file_io;
pub mod glossary_io;
pub mod find_replace;
pub mod git_diff;
pub mod plurals;
pub mod pretranslate;
pub mod project;
pub mod project_resources;
pub mod qa;
pub mod qa_review;
pub mod reconcile;
pub mod segmentation;
pub mod settings;
pub mod terminology;
pub mod tm_match;
pub mod tm_write;
pub mod tmx_io;
pub mod variant;
pub mod voice;
pub mod workspace_snapshot;
pub mod batch_edit;
pub mod batch_jobs;
pub mod checkpoints;
pub mod drafts;
pub mod onboarding;
pub mod agency_package;
pub mod byron_kit;
pub mod byron_kit_ext;
pub mod card_branches;
pub mod cards;
pub mod context_cues;
pub mod llm_assist;
pub mod lqa;
pub mod obsidian;
pub mod sync;
pub mod watcher;
