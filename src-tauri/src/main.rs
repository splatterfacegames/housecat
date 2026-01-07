//! HouseCat - Tauri Application Entry Point
//!
//! Initializes the database, runs migrations, and registers all IPC commands.

#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

use std::sync::Arc;

use housecat::{
    commands::{
        // Project commands
        create_project, get_project, list_projects, update_project, delete_project, get_project_stats,
        // Segment commands
        get_segment, list_segments_by_file, list_segments_by_project,
        update_segment_target, confirm_segment, lock_segment, get_segment_with_context,
        // TM commands
        create_tm, get_tm, list_tms, delete_tm, find_tm_matches, add_tu_to_tm, concordance_search,
        // Glossary commands
        create_glossary, get_glossary, list_glossaries, delete_glossary,
        add_glossary_entry, list_glossary_entries, update_glossary_entry,
        delete_glossary_entry, find_matching_terms,
        // Git commands
        git_init, git_is_repo, git_create_checkpoint, git_get_history, git_get_commit_graph,
        git_list_branches, git_current_branch, git_create_branch, git_switch_branch,
        git_merge_branch, git_delete_branch, git_rollback_to, git_compare, git_has_changes,
        // File commands
        import_file, export_file, import_tmx, export_tmx,
        // MT commands
        translate_with_deepl, translate_with_openai, translate_with_ollama,
        test_deepl_connection, test_openai_connection, test_ollama_connection,
        // QA commands
        run_qa_check, run_batch_qa, get_default_qa_profile,
        // Settings commands
        get_settings, save_settings, get_data_directory,
        // Types
        AppState,
    },
    db::{Database, run_migrations},
};

fn main() {
    // Initialize the database
    let db = match initialize_database() {
        Ok(db) => db,
        Err(e) => {
            eprintln!("Failed to initialize database: {}", e);
            std::process::exit(1);
        }
    };

    let app_state = AppState { db: Arc::new(db) };

    tauri::Builder::default()
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            // Project commands
            create_project,
            get_project,
            list_projects,
            update_project,
            delete_project,
            get_project_stats,
            // Segment commands
            get_segment,
            list_segments_by_file,
            list_segments_by_project,
            update_segment_target,
            confirm_segment,
            lock_segment,
            get_segment_with_context,
            // TM commands
            create_tm,
            get_tm,
            list_tms,
            delete_tm,
            find_tm_matches,
            add_tu_to_tm,
            concordance_search,
            // Glossary commands
            create_glossary,
            get_glossary,
            list_glossaries,
            delete_glossary,
            add_glossary_entry,
            list_glossary_entries,
            update_glossary_entry,
            delete_glossary_entry,
            find_matching_terms,
            // Git commands
            git_init,
            git_is_repo,
            git_create_checkpoint,
            git_get_history,
            git_get_commit_graph,
            git_list_branches,
            git_current_branch,
            git_create_branch,
            git_switch_branch,
            git_merge_branch,
            git_delete_branch,
            git_rollback_to,
            git_compare,
            git_has_changes,
            // File commands
            import_file,
            export_file,
            import_tmx,
            export_tmx,
            // MT commands
            translate_with_deepl,
            translate_with_openai,
            translate_with_ollama,
            test_deepl_connection,
            test_openai_connection,
            test_ollama_connection,
            // QA commands
            run_qa_check,
            run_batch_qa,
            get_default_qa_profile,
            // Settings commands
            get_settings,
            save_settings,
            get_data_directory,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// Initialize the application database
fn initialize_database() -> Result<Database, Box<dyn std::error::Error>> {
    // Get the application data directory
    let dirs = directories::ProjectDirs::from("com", "housecat", "HouseCat")
        .ok_or("Could not determine application data directory")?;
    
    let data_dir = dirs.data_dir();
    std::fs::create_dir_all(data_dir)?;
    
    let db_path = data_dir.join("housecat.db");
    
    // Create database connection pool
    let db = Database::new(&db_path)?;
    
    // Run migrations
    run_migrations(&db)?;
    
    println!("Database initialized at: {:?}", db_path);
    
    Ok(db)
}
