//! HouseCat - Tauri Application Entry Point
//!
//! Initializes the database, runs migrations, and registers all IPC commands.

#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

use std::sync::Arc;

use housecat_lib::commands::{AppState, WatcherState};

fn main() {
    let database = match housecat_lib::startup::database_argument(std::env::args_os().skip(1)) {
        Ok(database) => database,
        Err(error) => {
            eprintln!("{}", error);
            std::process::exit(2);
        }
    };
    // Initialize the database
    let db = match housecat_core::init::initialize_database(database) {
        Ok(db) => db,
        Err(e) => {
            eprintln!("Failed to initialize database: {}", e);
            std::process::exit(1);
        }
    };

    let app_state = AppState { db: Arc::new(db) };
    let watcher_state = WatcherState::new();

    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .targets([
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir {
                        file_name: Some("housecat".to_string()),
                    }),
                ])
                .level(log::LevelFilter::Info)
                .max_file_size(2 * 1024 * 1024)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepAll)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_shell::init())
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
            housecat_lib::commands::list_project_files,
            housecat_lib::commands::get_project_stats,
            housecat_lib::commands::calculate_project_stats,
            housecat_lib::commands::pretranslate_project,
            // Segment commands
            housecat_lib::commands::get_segment,
            housecat_lib::commands::list_segments_by_file,
            housecat_lib::commands::list_segments_by_project,
            housecat_lib::commands::update_segment_target,
            housecat_lib::commands::apply_segment_edit,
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
            // Git commands
            housecat_lib::commands::git_init,
            housecat_lib::commands::git_is_repo,
            housecat_lib::commands::git_get_working_changes,
            housecat_lib::commands::git_get_file_diff,
            housecat_lib::commands::git_create_checkpoint,
            housecat_lib::commands::git_create_checkpoint_selected,
            housecat_lib::commands::git_get_history,
            housecat_lib::commands::git_get_commit_graph,
            housecat_lib::commands::git_list_branches,
            housecat_lib::commands::git_current_branch,
            housecat_lib::commands::git_create_branch,
            housecat_lib::commands::git_switch_branch,
            housecat_lib::commands::git_merge_branch,
            housecat_lib::commands::git_delete_branch,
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
            housecat_lib::commands::git_extract_translations,
            housecat_lib::commands::git_apply_historical_translations,
            housecat_lib::commands::git_revert_segment_translation,
            // File commands
            housecat_lib::commands::import_file,
            housecat_lib::commands::reimport_file,
            housecat_lib::commands::batch_reimport_files,
            housecat_lib::commands::export_file,
            housecat_lib::commands::save_project_files,
            housecat_lib::commands::import_tmx,
            housecat_lib::commands::export_tmx,
            // MT commands
            housecat_lib::commands::translate_with_deepl,
            housecat_lib::commands::translate_with_openai,
            housecat_lib::commands::translate_with_ollama,
            housecat_lib::commands::translate_with_ollama_prompt,
            housecat_lib::commands::test_deepl_connection,
            housecat_lib::commands::test_openai_connection,
            housecat_lib::commands::test_ollama_connection,
            housecat_lib::commands::detect_ollama_server,
            housecat_lib::commands::list_ollama_server_models,
            housecat_lib::commands::translate_with_openai_compatible,
            housecat_lib::commands::translate_with_openai_compatible_prompt,
            housecat_lib::commands::detect_lm_studio_server,
            housecat_lib::commands::list_openai_compatible_models,
            housecat_lib::commands::test_openai_compatible_connection,
            housecat_lib::commands::generate_commit_message,
            housecat_lib::commands::generate_commit_message_openai_compatible,
            // QA commands
            housecat_lib::commands::run_qa_check,
            housecat_lib::commands::run_batch_qa,
            housecat_lib::commands::get_default_qa_profile,
            // Settings commands
            housecat_lib::commands::get_settings,
            housecat_lib::commands::save_settings,
            housecat_lib::commands::get_data_directory,
            housecat_lib::commands::backup_database,
            housecat_lib::commands::list_database_backups,
            housecat_lib::commands::set_secret,
            housecat_lib::commands::get_secret,
            // File watcher commands
            housecat_lib::commands::start_watching_project,
            housecat_lib::commands::stop_watching_project,
            housecat_lib::commands::is_watching_project,
            // Git watcher commands
            housecat_lib::commands::start_watching_git,
            housecat_lib::commands::stop_watching_git,
            housecat_lib::commands::is_watching_git,
            // Character card commands (legacy card surface, database-backed)
            housecat_lib::commands::create_character_card_group,
            housecat_lib::commands::update_character_card_group,
            housecat_lib::commands::delete_character_card_group,
            housecat_lib::commands::list_character_card_groups,
            housecat_lib::commands::create_character_card,
            housecat_lib::commands::update_character_card,
            housecat_lib::commands::delete_character_card,
            housecat_lib::commands::get_character_card,
            housecat_lib::commands::list_character_cards,
            housecat_lib::commands::import_character_card,
            housecat_lib::commands::list_importable_character_cards,
            // Character commands (characters, phases, aliases, project links)
            housecat_lib::commands::create_character,
            housecat_lib::commands::get_character,
            housecat_lib::commands::get_character_by_key,
            housecat_lib::commands::list_characters,
            housecat_lib::commands::list_characters_for_project,
            housecat_lib::commands::update_character,
            housecat_lib::commands::delete_character,
            housecat_lib::commands::set_character_default_phase,
            housecat_lib::commands::create_character_phase,
            housecat_lib::commands::update_character_phase,
            housecat_lib::commands::set_character_phase_voice_spec,
            housecat_lib::commands::delete_character_phase,
            housecat_lib::commands::get_character_phase,
            housecat_lib::commands::list_character_phases,
            housecat_lib::commands::list_character_aliases,
            housecat_lib::commands::list_character_aliases_for_project,
            housecat_lib::commands::remove_character_alias,
            housecat_lib::commands::resolve_speaker,
            housecat_lib::commands::link_character_to_project,
            housecat_lib::commands::unlink_character_from_project,
            housecat_lib::commands::list_project_characters,
            housecat_lib::commands::import_sillytavern_card,
            housecat_lib::commands::import_sillytavern_card_file,
            housecat_lib::commands::ingest_legacy_cards,
            housecat_lib::commands::legacy_ingest_marker,
            housecat_lib::commands::export_characters_to_files,
            // Voice commands (phase boundaries, materialization, attribution)
            housecat_lib::commands::mark_phase_boundary,
            housecat_lib::commands::clear_phase_boundary,
            housecat_lib::commands::list_phase_boundaries,
            housecat_lib::commands::rematerialize_phases,
            housecat_lib::commands::set_segment_speaker,
            housecat_lib::commands::set_segment_phase,
            housecat_lib::commands::list_unattributed_speakers,
            housecat_lib::commands::add_character_alias,
            housecat_lib::commands::resolve_speakers,
            // Text analysis commands
            housecat_lib::commands::analyze_phrases,
            housecat_lib::commands::extract_project_ngrams,
            housecat_lib::commands::analyze_character_voice,
            housecat_lib::commands::get_voice_analysis_prompt,
            housecat_lib::commands::suggest_tm_entries,
            housecat_lib::commands::analyze_translation_consistency,
            // Revision history commands
            housecat_lib::commands::get_segment_history,
            housecat_lib::commands::get_revision,
            housecat_lib::commands::get_latest_revision,
            housecat_lib::commands::get_revision_diff,
            housecat_lib::commands::get_revision_count,
            housecat_lib::commands::create_revision,
            // Translation prompt commands
            housecat_lib::commands::create_prompt,
            housecat_lib::commands::update_prompt,
            housecat_lib::commands::get_prompt,
            housecat_lib::commands::get_prompt_versions,
            housecat_lib::commands::list_prompts,
            housecat_lib::commands::delete_prompt,
            housecat_lib::commands::duplicate_prompt,
            housecat_lib::commands::get_latest_prompt_by_name,
            housecat_lib::commands::render_prompt,
            // Project context commands
            housecat_lib::commands::get_project_context,
            housecat_lib::commands::save_project_context,
            housecat_lib::commands::get_project_context_for_prompt,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
