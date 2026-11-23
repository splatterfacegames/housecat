//! HouseCat - Tauri Application Entry Point
//!
//! Initializes the database, runs migrations, and registers all IPC commands.

#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

use std::path::PathBuf;
use std::sync::Arc;

use housecat_lib::{
    commands::{AppState, WatcherState},
    db::Database,
};

fn main() {
    // Initialize the database
    let db = match initialize_database() {
        Ok(db) => db,
        Err(e) => {
            let _ = e;
            eprintln!("Failed to initialize database");
            std::process::exit(1);
        }
    };

    let app_state = AppState { db: Arc::new(db) };
    let watcher_state = WatcherState::new();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_shell::init())
        // Native multi-window docking: the shared stack owns session
        // ownership, panel transfer and its rollback.
        .plugin(tools_frontend_host_tauri::init())
        .manage(app_state)
        .manage(watcher_state)
        .invoke_handler(tauri::generate_handler![
            // Project commands
            housecat_lib::commands::create_project,
            housecat_lib::commands::get_project,
            housecat_lib::commands::list_projects,
            housecat_lib::commands::update_project,
            housecat_lib::commands::delete_project,
            housecat_lib::commands::backup_project,
            housecat_lib::commands::restore_project,
            housecat_lib::commands::restore_project_portable,
            housecat_lib::commands::snapshot_workspace,
            housecat_lib::commands::restore_workspace_snapshot,
            housecat_lib::commands::list_project_files,
            housecat_lib::commands::get_project_stats,
            housecat_lib::commands::calculate_project_stats,
            housecat_lib::commands::pretranslate_project,
            // Segment commands
            housecat_lib::commands::get_segment,
            housecat_lib::commands::list_segments_by_file,
            housecat_lib::commands::list_segments_by_project,
            housecat_lib::commands::update_segment_target,
            housecat_lib::commands::confirm_segment,
            housecat_lib::commands::lock_segment,
            housecat_lib::commands::get_segment_with_context,
            housecat_lib::commands::add_segment_note,
            housecat_lib::commands::get_segment_notes,
            housecat_lib::commands::find_in_project,
            housecat_lib::commands::replace_in_project,
            // TM commands
            housecat_lib::commands::create_tm,
            housecat_lib::commands::get_tm,
            housecat_lib::commands::list_tms,
            housecat_lib::commands::delete_tm,
            housecat_lib::commands::find_tm_matches,
            housecat_lib::commands::add_tu_to_tm,
            housecat_lib::commands::concordance_search,
            housecat_lib::commands::list_project_tm_links,
            housecat_lib::commands::link_project_tm,
            housecat_lib::commands::unlink_project_tm,
            housecat_lib::commands::set_project_tm_link,
            // Glossary commands
            housecat_lib::commands::create_glossary,
            housecat_lib::commands::get_glossary,
            housecat_lib::commands::list_glossaries,
            housecat_lib::commands::delete_glossary,
            housecat_lib::commands::add_glossary_entry,
            housecat_lib::commands::list_glossary_entries,
            housecat_lib::commands::update_glossary_entry,
            housecat_lib::commands::delete_glossary_entry,
            housecat_lib::commands::find_matching_terms,
            housecat_lib::commands::import_glossary,
            housecat_lib::commands::export_glossary,
            housecat_lib::commands::list_project_glossary_links,
            housecat_lib::commands::link_project_glossary,
            housecat_lib::commands::unlink_project_glossary,
            housecat_lib::commands::reprioritise_project_glossary,
            // Character card commands
            housecat_lib::commands::list_character_cards,
            housecat_lib::commands::get_character_card,
            housecat_lib::commands::list_characters,
            housecat_lib::commands::list_characters_for_project,
            housecat_lib::commands::list_character_phases,
            housecat_lib::commands::create_character,
            housecat_lib::commands::link_character_to_project,
            housecat_lib::commands::create_character_phase,
            // The rest of the voice workflow (see commands/voice.rs).
            housecat_lib::commands::get_character,
            housecat_lib::commands::update_character,
            housecat_lib::commands::delete_character,
            housecat_lib::commands::set_character_default_phase,
            housecat_lib::commands::unlink_character_from_project,
            housecat_lib::commands::list_project_characters,
            housecat_lib::commands::update_character_phase,
            housecat_lib::commands::delete_character_phase,
            housecat_lib::commands::list_character_aliases,
            housecat_lib::commands::list_character_aliases_for_project,
            housecat_lib::commands::add_character_alias,
            housecat_lib::commands::remove_character_alias,
            housecat_lib::commands::list_unattributed_speakers,
            housecat_lib::commands::resolve_speakers,
            housecat_lib::commands::set_segment_speaker,
            housecat_lib::commands::set_segment_phase,
            housecat_lib::commands::mark_phase_boundary,
            housecat_lib::commands::clear_phase_boundary,
            housecat_lib::commands::list_phase_boundaries,
            housecat_lib::commands::rematerialize_phases,
            housecat_lib::commands::import_sillytavern_card,
            housecat_lib::commands::import_sillytavern_card_file,
            housecat_lib::commands::export_characters_to_files,
            housecat_lib::commands::create_character_card,
            housecat_lib::commands::save_character_card,
            housecat_lib::commands::unlink_character_card,
            housecat_lib::commands::delete_character_card_globally,
            housecat_lib::commands::list_character_card_revisions,
            housecat_lib::commands::import_character_card,
            housecat_lib::commands::export_character_card,
            housecat_lib::commands::read_character_avatar,
            housecat_lib::commands::list_project_speakers,
            housecat_lib::commands::set_speaker_card,
            housecat_lib::commands::get_segment_character_card,
            housecat_lib::commands::get_segment_voice_context,
            housecat_lib::commands::check_voice_consistency,
            housecat_lib::commands::list_stale_character_segments,
            housecat_lib::commands::request_character_rework,
            housecat_lib::commands::list_rework_requests,
            housecat_lib::commands::update_rework_request,
            // Revision-checked edits
            housecat_lib::commands::apply_segment_edit,
            housecat_lib::commands::apply_segment_batch,
            housecat_lib::commands::undo_segment_batch,
            housecat_lib::commands::apply_grid_propagation_batch,
            housecat_lib::commands::discover_batch_recovery,
            housecat_lib::commands::resume_batch_operation,
            housecat_lib::commands::acknowledge_batch_operation,
            // Revision-checked edits, schema 2 (explicit target presence)
            housecat_lib::commands::apply_segment_edit_v2,
            housecat_lib::commands::apply_segment_batch_v2,
            housecat_lib::commands::undo_segment_batch_v2,
            housecat_lib::commands::apply_grid_propagation_batch_v2,
            housecat_lib::commands::resume_batch_operation_v2,
            // Git commands
            housecat_lib::commands::git_init,
            housecat_lib::commands::git_is_repo,
            housecat_lib::commands::git_create_checkpoint,
            housecat_lib::commands::git_get_history,
            housecat_lib::commands::git_get_commit_graph,
            housecat_lib::commands::git_list_branches,
            housecat_lib::commands::git_current_branch,
            housecat_lib::commands::git_create_branch,
            housecat_lib::commands::git_switch_branch,
            housecat_lib::commands::git_merge_branch,
            housecat_lib::commands::git_delete_branch,
            housecat_lib::commands::git_rename_branch,
            housecat_lib::commands::git_merge_conflicts,
            housecat_lib::commands::git_abort_merge,
            housecat_lib::commands::git_get_file_diff,
            housecat_lib::commands::git_rollback_to,
            housecat_lib::commands::git_compare,
            housecat_lib::commands::git_has_changes,
            housecat_lib::commands::git_analyze_extensions,
            housecat_lib::commands::git_track_extension_lfs,
            housecat_lib::commands::git_track_extension_text,
            housecat_lib::commands::git_is_lfs_available,
            housecat_lib::commands::git_get_untracked_files,
            housecat_lib::commands::git_get_uncommitted_changes,
            housecat_lib::commands::git_stage_segments,
            housecat_lib::commands::git_unstage_segments,
            housecat_lib::commands::git_get_staged_segments,
            housecat_lib::commands::git_commit_translation_changes,
            // File commands
            housecat_lib::commands::import_file,
            housecat_lib::commands::reimport_file,
            housecat_lib::commands::restore_removed_segments,
            housecat_lib::commands::export_file,
            housecat_lib::commands::export_file_preserved,
            // Editable document variants (plural forms)
            housecat_lib::commands::edit_document_variant,
            housecat_lib::commands::list_document_variants,
            housecat_lib::commands::import_tmx,
            housecat_lib::commands::import_bilingual_to_tm,
            housecat_lib::commands::export_tmx,
            // MT commands
            housecat_lib::commands::translate_with_deepl,
            housecat_lib::commands::translate_with_openai,
            housecat_lib::commands::translate_with_ollama,
            housecat_lib::commands::test_deepl_connection,
            housecat_lib::commands::test_openai_connection,
            housecat_lib::commands::translate_with_openai_compatible,
            housecat_lib::commands::detect_lm_studio_server,
            housecat_lib::commands::list_openai_compatible_models,
            housecat_lib::commands::test_openai_compatible_connection,
            housecat_lib::commands::set_secret,
            housecat_lib::commands::get_secret,
            housecat_lib::commands::test_ollama_connection,
            housecat_lib::commands::detect_ollama_server,
            housecat_lib::commands::list_ollama_server_models,
            housecat_lib::commands::generate_commit_message,
            // QA commands
            housecat_lib::commands::run_qa_check,
            housecat_lib::commands::preview_segmentation,
            housecat_lib::commands::preview_segmentation_rules,
            housecat_lib::commands::run_batch_qa,
            housecat_lib::commands::get_default_qa_profile,
            // Settings commands
            housecat_lib::commands::get_settings,
            housecat_lib::commands::save_settings,
            housecat_lib::commands::get_data_directory,
            housecat_lib::commands::open_logs_directory,
            housecat_lib::commands::record_backend_failure,
            // File watcher commands
            housecat_lib::commands::start_watching_project,
            housecat_lib::commands::stop_watching_project,
            housecat_lib::commands::is_watching_project,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// The database this launch should open, if the command line named one.
///
/// `--db <path>` (or `--db=<path>`) exists so a build can be exercised against
/// a scratch database instead of the one holding the user's real work. Without
/// it the platform application-data location is used, as before.
fn db_override_from_args() -> Option<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let arg = arg.to_string_lossy().into_owned();
        if let Some(path) = arg.strip_prefix("--db=") {
            return Some(PathBuf::from(path));
        }
        if arg == "--db" {
            return args.next().map(PathBuf::from);
        }
    }
    None
}

/// Initialize the application database.
///
/// The path resolution, the startup backup and the migrations all live in
/// `housecat_core::init`, shared with the headless binary; file logging is the
/// one part that belongs to the desktop shell.
fn initialize_database() -> Result<Database, Box<dyn std::error::Error>> {
    let db_override = db_override_from_args();

    let log_dir = match &db_override {
        Some(path) => path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(".")),
        None => directories::ProjectDirs::from("com", "housecat", "HouseCat")
            .ok_or("Could not determine application data directory")?
            .data_dir()
            .to_path_buf(),
    };
    std::fs::create_dir_all(&log_dir)?;
    if let Err(error) = housecat_lib::resilience::init_logging(&log_dir) {
        let _ = error;
        eprintln!("Failed to initialize file logging");
        housecat_lib::resilience::install_fallback_panic_hook();
    }

    let db = housecat_lib::init::initialize_database(db_override)?;

    log::info!("Database initialized");

    Ok(db)
}
