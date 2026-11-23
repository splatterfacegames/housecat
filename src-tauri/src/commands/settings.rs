//! Application settings commands

use tauri::State;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::AppState;

/// Structured, non-sensitive details emitted by the frontend when a command
/// fails.  The frontend applies an allow-list to `context`; this command keeps
/// the envelope stable for log collectors and support bundles.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendFailureDiagnostic {
    pub command: String,
    #[serde(default)]
    pub operation: String,
    pub operation_id: String,
    pub correlation_id: String,
    pub normalized_error: String,
    #[serde(default)]
    pub error_category: String,
    #[serde(default)]
    pub context: serde_json::Value,
}

#[tauri::command]
pub async fn record_backend_failure(diagnostic: BackendFailureDiagnostic) -> Result<(), String> {
    let encoded = serde_json::to_string(&redact_backend_failure(diagnostic))
        .map_err(|error| error.to_string())?;
    log::error!(target: "housecat::diagnostic", "backend_failure {encoded}");
    Ok(())
}

const UNKNOWN_CODE: &str = "unknown";
const FIXED_ERROR_CODE: &str = "backend_command_failed";

fn known_command(value: &str) -> &str {
    match value {
        "create_project" | "get_project" | "list_projects" | "update_project"
        | "delete_project" | "backup_project" | "restore_project"
        | "restore_project_portable" | "list_project_files" | "get_project_stats"
        | "calculate_project_stats" | "pretranslate_project" | "get_segment"
        | "list_segments_by_file" | "list_segments_by_project" | "update_segment_target"
        | "confirm_segment" | "lock_segment" | "get_segment_with_context"
        | "add_segment_note" | "get_segment_notes" | "find_in_project"
        | "replace_in_project" | "create_tm" | "get_tm" | "list_tms" | "delete_tm"
        | "find_tm_matches" | "add_tu_to_tm" | "concordance_search"
        | "list_project_tm_links" | "link_project_tm" | "unlink_project_tm"
        | "set_project_tm_link" | "create_glossary"
        | "get_glossary" | "list_glossaries" | "delete_glossary" | "add_glossary_entry"
        | "list_glossary_entries" | "update_glossary_entry" | "delete_glossary_entry"
        | "find_matching_terms" | "list_character_cards" | "get_character_card"
        | "create_character_card" | "save_character_card" | "unlink_character_card"
        | "delete_character_card_globally" | "list_character_card_revisions"
        | "import_character_card" | "export_character_card" | "read_character_avatar"
        | "list_project_speakers" | "set_speaker_card" | "get_segment_character_card"
        | "get_segment_voice_context" | "check_voice_consistency"
        | "list_stale_character_segments" | "request_character_rework"
        | "list_rework_requests" | "update_rework_request" | "git_init" | "git_is_repo"
        | "git_create_checkpoint" | "git_get_history" | "git_get_commit_graph"
        | "git_list_branches" | "git_current_branch" | "git_create_branch"
        | "git_switch_branch" | "git_merge_branch" | "git_delete_branch"
        | "git_rename_branch" | "git_merge_conflicts" | "git_abort_merge"
        | "git_get_file_diff" | "git_rollback_to" | "git_compare" | "git_has_changes" | "git_analyze_extensions"
        | "git_track_extension_lfs" | "git_track_extension_text" | "git_is_lfs_available"
        | "git_get_untracked_files" | "git_get_uncommitted_changes" | "git_stage_segments"
        | "git_unstage_segments" | "git_get_staged_segments"
        | "git_commit_translation_changes" | "import_file" | "reimport_file" | "export_file"
        | "import_tmx" | "import_bilingual_to_tm" | "export_tmx" | "translate_with_deepl"
        | "translate_with_openai" | "translate_with_ollama" | "test_deepl_connection"
        | "test_openai_connection" | "test_ollama_connection" | "detect_ollama_server"
        | "list_ollama_server_models" | "generate_commit_message" | "run_qa_check"
        | "run_batch_qa" | "get_default_qa_profile" | "get_settings" | "save_settings"
        | "get_data_directory" | "open_logs_directory" | "start_watching_project"
        | "stop_watching_project" | "is_watching_project" => value,
        _ => UNKNOWN_CODE,
    }
}

fn known_operation(value: &str) -> &str {
    if known_command(value) != UNKNOWN_CODE {
        return value;
    }
    match value {
        "project-stats-refresh" | "project-detailed-stats-refresh" | "project-pretranslation"
        | "glossary-match-refresh" | "file-import" | "file-reimport"
        | "project-files-refresh" | "git-lfs-probe" | "git-extension-probe"
        | "segment-batch-save" | "tm-match-refresh" | "qa-auto-check"
        | "character-revision-refresh" | "character-import-revision-refresh"
        | "character-avatar-lookup" | "voice-context-lookup" | "ollama-detection"
        | "auto-import-checkpoint" | "auto-import-scan" | "file-export"
        | "open-logs-directory" | "segment-batch-clear" | "segment-batch-confirm"
        | "segment-batch-propagation" | "segment-propagation" | "segment-propagation-undo" => value,
        _ => UNKNOWN_CODE,
    }
}

fn known_category(value: &str) -> &str {
    match value {
        "authentication" | "rate_limit" | "network" | "configuration" | "not_found"
        | "validation" | "backend" => value,
        _ => "backend",
    }
}

fn correlation_identifier(value: &str) -> &str {
    let local = value.strip_prefix("hc-").and_then(|rest| {
        let mut parts = rest.split('-');
        let timestamp = parts.next()?;
        let suffix = parts.next()?;
        (parts.next().is_none()
            && (1..=16).contains(&timestamp.len())
            && suffix.len() == 8
            && timestamp
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            && suffix
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()))
        .then_some(())
    });
    if uuid::Uuid::parse_str(value).is_ok() || local.is_some() {
        value
    } else {
        UNKNOWN_CODE
    }
}

fn redact_context(value: serde_json::Value) -> serde_json::Value {
    let Some(object) = value.as_object() else {
        return serde_json::Value::Object(serde_json::Map::new());
    };
    let mut safe = serde_json::Map::new();
    for (key, value) in object {
        let allowed_count = matches!(
            key.as_str(),
            "projectCount" | "fileCount" | "tmCount" | "glossaryCount" | "segmentCount"
        );
        if allowed_count {
            if let Some(count) = value.as_u64().filter(|count| *count <= 1_000_000) {
                safe.insert(key.clone(), serde_json::Value::Number(count.into()));
            }
        }
    }
    serde_json::Value::Object(safe)
}

fn redact_backend_failure(mut diagnostic: BackendFailureDiagnostic) -> BackendFailureDiagnostic {
    diagnostic.command = known_command(&diagnostic.command).to_string();
    diagnostic.operation = known_operation(&diagnostic.operation).to_string();
    diagnostic.operation_id = known_operation(&diagnostic.operation_id).to_string();
    diagnostic.correlation_id = correlation_identifier(&diagnostic.correlation_id).to_string();
    diagnostic.normalized_error = FIXED_ERROR_CODE.to_string();
    diagnostic.error_category = known_category(&diagnostic.error_category).to_string();
    diagnostic.context = redact_context(diagnostic.context);
    diagnostic
}

/// Every field the settings UI writes has to live here: the payload is stored
/// verbatim, so a field missing from this struct is silently dropped on save and
/// comes back `undefined` on the next launch.
///
/// `serde(default)` keeps rows written by older builds loadable.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct AppSettings {
    pub theme: String,
    pub language: String,
    pub auto_save: bool,
    pub auto_save_interval: u32,
    pub show_source_preview: bool,
    pub show_target_preview: bool,
    pub font_size: u32,
    pub editor_font_family: String,

    // Display options
    pub show_whitespace: bool,
    pub show_non_breaking_spaces: bool,
    pub show_bidi_chars: bool,
    pub show_paragraph_markers: bool,
    pub source_font_size: u32,
    pub target_font_size: u32,
    pub source_font_family: String,
    pub target_font_family: String,

    // Editor behavior
    pub go_to_next_untranslated_after_confirm: bool,
    pub insert_source_on_empty: bool,
    pub allow_translation_equal_source: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            language: "en".to_string(),
            auto_save: true,
            auto_save_interval: 60,
            show_source_preview: true,
            show_target_preview: true,
            font_size: 14,
            editor_font_family: "JetBrains Mono".to_string(),

            show_whitespace: false,
            show_non_breaking_spaces: false,
            show_bidi_chars: false,
            show_paragraph_markers: false,
            source_font_size: 14,
            target_font_size: 14,
            source_font_family: "system-ui".to_string(),
            target_font_family: "system-ui".to_string(),

            go_to_next_untranslated_after_confirm: true,
            insert_source_on_empty: false,
            allow_translation_equal_source: true,
        }
    }
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    let conn = state.db.get().map_err(|e| {
        log::error!("get_settings database connection failed: database_connection");
        e.to_string()
    })?;
    
    let result = conn.query_row(
        "SELECT value FROM app_settings WHERE key = 'settings'",
        [],
        |row| row.get::<_, String>(0),
    );
    
    match result {
        Ok(json) => serde_json::from_str(&json).map_err(|e| {
            log::error!("get_settings decode failed: invalid_settings");
            e.to_string()
        }),
        Err(_) => Ok(AppSettings::default()),
    }
}

#[tauri::command]
pub async fn save_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<(), String> {
    let conn = state.db.get().map_err(|e| {
        log::error!("save_settings database connection failed: database_connection");
        e.to_string()
    })?;
    let json = serde_json::to_string(&settings).map_err(|e| {
        log::error!("save_settings encode failed: settings_encoding");
        e.to_string()
    })?;
    
    conn.execute(
        "INSERT OR REPLACE INTO app_settings (key, value) VALUES ('settings', ?)",
        [json],
    ).map_err(|e| {
        log::error!("save_settings database write failed: database_write");
        e.to_string()
    })?;
    
    Ok(())
}

#[tauri::command]
pub async fn get_data_directory() -> Result<String, String> {
    // The location this run actually uses, which is not the platform default
    // when `--db`, HOUSECAT_DB or HOUSECAT_DATA_DIR moved it.
    let location = housecat_core::init::active_location().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&location.data_dir).map_err(|e| e.to_string())?;

    Ok(location.data_dir.to_string_lossy().to_string())
}

/// Open the directory containing diagnostic logs in the platform file manager.
#[tauri::command]
pub async fn open_logs_directory() -> Result<(), String> {
    let log_dir = housecat_core::init::active_location()
        .map_err(|e| e.to_string())?
        .logs_dir();
    std::fs::create_dir_all(&log_dir).map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    std::process::Command::new("explorer").arg(&log_dir).spawn().map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    std::process::Command::new("open").arg(&log_dir).spawn().map_err(|e| e.to_string())?;
    #[cfg(all(unix, not(target_os = "macos")))]
    std::process::Command::new("xdg-open").arg(&log_dir).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;
    use tempfile::TempDir;

    fn diagnostic_logger() -> &'static TempDir {
        static LOGGER: OnceLock<&'static TempDir> = OnceLock::new();
        LOGGER.get_or_init(|| {
            let directory = Box::leak(Box::new(tempfile::tempdir().unwrap()));
            crate::resilience::init_logging(directory.path()).unwrap();
            directory
        })
    }

    #[test]
    fn round_trips_editor_behavior_and_display_settings() {
        let settings = AppSettings {
            go_to_next_untranslated_after_confirm: false,
            show_whitespace: true,
            target_font_family: "Noto Sans JP".to_string(),
            ..Default::default()
        };

        let json = serde_json::to_string(&settings).unwrap();
        let loaded: AppSettings = serde_json::from_str(&json).unwrap();

        assert!(!loaded.go_to_next_untranslated_after_confirm);
        assert!(loaded.show_whitespace);
        assert_eq!(loaded.target_font_family, "Noto Sans JP");
    }

    #[test]
    fn fills_defaults_for_rows_written_by_older_builds() {
        let legacy = r#"{"theme":"light","language":"en","auto_save":true,
            "auto_save_interval":60,"show_source_preview":true,
            "show_target_preview":true,"font_size":14,
            "editor_font_family":"JetBrains Mono"}"#;

        let loaded: AppSettings = serde_json::from_str(legacy).unwrap();

        assert_eq!(loaded.theme, "light");
        assert!(loaded.go_to_next_untranslated_after_confirm);
        assert_eq!(loaded.source_font_family, "system-ui");
    }

    #[test]
    fn redacts_untrusted_failure_fields_at_the_persistence_boundary() {
        let sentinel = "DIAGNOSTIC_SECRET_SOURCE_TARGET_GLOSSARY_RESPONSE";
        let diagnostic = redact_backend_failure(BackendFailureDiagnostic {
            command: format!("C:/private/{sentinel}"),
            operation: sentinel.to_string(),
            operation_id: format!("C:/private/{sentinel}"),
            correlation_id: "corr-opaque".to_string(),
            normalized_error: format!("backend said {sentinel}"),
            error_category: "not-a-category".to_string(),
            context: serde_json::json!({
                "projectId": "project-opaque-id",
                "path": format!("C:/private/{sentinel}"),
                "sourceText": sentinel,
                "responseBody": sentinel,
                "tmCount": 3,
            }),
        });

        let encoded = serde_json::to_string(&diagnostic).unwrap();
        assert!(!encoded.contains(sentinel));
        assert!(!encoded.contains("C:/private"));
        assert_eq!(diagnostic.command, UNKNOWN_CODE);
        assert_eq!(diagnostic.operation, UNKNOWN_CODE);
        assert_eq!(diagnostic.operation_id, UNKNOWN_CODE);
        assert_eq!(diagnostic.correlation_id, UNKNOWN_CODE);
        assert_eq!(diagnostic.normalized_error, FIXED_ERROR_CODE);
        assert_eq!(diagnostic.error_category, "backend");
        assert_eq!(diagnostic.context, serde_json::json!({
            "tmCount": 3,
        }));
    }

    #[test]
    fn drops_string_context_ids_and_rejects_path_like_correlations() {
        for correlation_id in [
            "C:secret.txt",
            "hc-C:secret.txt",
            "DIAGNOSTIC_SECRET_SOURCE_TARGET_GLOSSARY_RESPONSE",
        ] {
            let diagnostic = redact_backend_failure(BackendFailureDiagnostic {
                command: "git_analyze_extensions".to_string(),
                operation: "git-extension-probe".to_string(),
                operation_id: "git-extension-probe".to_string(),
                correlation_id: correlation_id.to_string(),
                normalized_error: "untrusted error".to_string(),
                error_category: "backend".to_string(),
                context: serde_json::json!({
                    "projectId": "DIAGNOSTIC_SECRET_SOURCE_TARGET_GLOSSARY_RESPONSE",
                    "fileId": "file-opaque-id",
                    "tmCount": 2,
                }),
            });

            assert_eq!(diagnostic.correlation_id, UNKNOWN_CODE);
            assert_eq!(diagnostic.context, serde_json::json!({ "tmCount": 2 }));
        }

        let long_local_id = format!("hc-{}-12345678", "a".repeat(64));
        assert_eq!(correlation_identifier(&long_local_id), UNKNOWN_CODE);
        assert_eq!(
            correlation_identifier("hc-mcr5l6x0-a1b2c3d4"),
            "hc-mcr5l6x0-a1b2c3d4"
        );
        assert_eq!(
            correlation_identifier("123e4567-e89b-12d3-a456-426614174000"),
            "123e4567-e89b-12d3-a456-426614174000"
        );
    }

    #[test]
    fn record_backend_failure_persists_only_redacted_bytes() {
        let directory = diagnostic_logger();
        let sentinel = "PERSISTED_DIAGNOSTIC_SECRET_SOURCE_TARGET_RESPONSE";
        let diagnostic = BackendFailureDiagnostic {
            command: format!("C:/private/{sentinel}"),
            operation: sentinel.to_string(),
            operation_id: sentinel.to_string(),
            correlation_id: "not-a-correlation".to_string(),
            normalized_error: sentinel.to_string(),
            error_category: "backend".to_string(),
            context: serde_json::json!({
                "projectId": sentinel,
                "responseBody": sentinel,
                "tmCount": 7,
            }),
        };
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(record_backend_failure(diagnostic))
            .unwrap();

        let contents = std::fs::read_to_string(directory.path().join("logs/housecat.log")).unwrap();
        assert!(!contents.contains(sentinel));
        assert!(!contents.contains("C:/private"));
        assert!(contents.contains("backend_failure"));
        assert!(contents.contains("\"tmCount\":7"));
    }
}
