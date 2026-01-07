//! Git/version control commands

use std::path::PathBuf;

use crate::git::{BranchInfo, CommitGraph, CommitInfo, GitRepo, MergeResult, VersionDiff};

#[tauri::command]
pub async fn git_init(path: String) -> Result<(), String> {
    GitRepo::init(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn git_is_repo(path: String) -> Result<bool, String> {
    Ok(GitRepo::is_repo(&PathBuf::from(&path)))
}

#[tauri::command]
pub async fn git_create_checkpoint(path: String, message: String) -> Result<String, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.create_checkpoint(&message).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_get_history(path: String, max_count: Option<usize>) -> Result<Vec<CommitInfo>, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.get_history(max_count).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_get_commit_graph(path: String, max_count: Option<usize>) -> Result<CommitGraph, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.get_commit_graph(max_count).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_list_branches(path: String) -> Result<Vec<BranchInfo>, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.list_branches().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_current_branch(path: String) -> Result<String, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.current_branch().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_create_branch(path: String, name: String, message: String) -> Result<(), String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.create_branch(&name, &message).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_switch_branch(path: String, name: String) -> Result<(), String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.switch_branch(&name).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_merge_branch(path: String, branch_name: String) -> Result<String, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    let result = repo.merge_branch(&branch_name).map_err(|e| e.to_string())?;
    
    Ok(match result {
        MergeResult::UpToDate => "up_to_date".to_string(),
        MergeResult::FastForward => "fast_forward".to_string(),
        MergeResult::Merged => "merged".to_string(),
        MergeResult::Conflict => "conflict".to_string(),
    })
}

#[tauri::command]
pub async fn git_delete_branch(path: String, name: String) -> Result<(), String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.delete_branch(&name).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_rollback_to(path: String, commit_id: String) -> Result<(), String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.rollback_to(&commit_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_compare(path: String, from_ref: String, to_ref: String) -> Result<VersionDiff, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.compare(&from_ref, &to_ref).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_has_changes(path: String) -> Result<bool, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.has_changes().map_err(|e| e.to_string())
}
