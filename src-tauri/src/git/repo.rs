//! Repository management

use std::path::{Path, PathBuf};
use std::process::Command;
use git2::{Repository, Signature, IndexAddOption};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum GitError {
    #[error("Git error: {0}")]
    Git(#[from] git2::Error),

    #[error("Repository not found at {0}")]
    NotFound(PathBuf),

    #[error("Repository already exists at {0}")]
    AlreadyExists(PathBuf),

    #[error("Invalid operation: {0}")]
    InvalidOperation(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

pub type GitResult<T> = Result<T, GitError>;

/// Default .gitattributes content for translation projects
/// Tracks common large binary files with LFS
const DEFAULT_GITATTRIBUTES: &str = r#"# Git LFS tracking for HouseCat translation projects
# Binary document formats
*.docx filter=lfs diff=lfs merge=lfs -text
*.xlsx filter=lfs diff=lfs merge=lfs -text
*.pptx filter=lfs diff=lfs merge=lfs -text
*.doc filter=lfs diff=lfs merge=lfs -text
*.xls filter=lfs diff=lfs merge=lfs -text
*.ppt filter=lfs diff=lfs merge=lfs -text
*.odt filter=lfs diff=lfs merge=lfs -text
*.ods filter=lfs diff=lfs merge=lfs -text
*.odp filter=lfs diff=lfs merge=lfs -text
*.pdf filter=lfs diff=lfs merge=lfs -text

# Adobe/Design files
*.idml filter=lfs diff=lfs merge=lfs -text
*.indd filter=lfs diff=lfs merge=lfs -text
*.psd filter=lfs diff=lfs merge=lfs -text
*.ai filter=lfs diff=lfs merge=lfs -text

# Images
*.png filter=lfs diff=lfs merge=lfs -text
*.jpg filter=lfs diff=lfs merge=lfs -text
*.jpeg filter=lfs diff=lfs merge=lfs -text
*.gif filter=lfs diff=lfs merge=lfs -text
*.bmp filter=lfs diff=lfs merge=lfs -text
*.tiff filter=lfs diff=lfs merge=lfs -text
*.webp filter=lfs diff=lfs merge=lfs -text
*.svg filter=lfs diff=lfs merge=lfs -text

# Video/Audio (for subtitle projects)
*.mp4 filter=lfs diff=lfs merge=lfs -text
*.mkv filter=lfs diff=lfs merge=lfs -text
*.avi filter=lfs diff=lfs merge=lfs -text
*.mov filter=lfs diff=lfs merge=lfs -text
*.mp3 filter=lfs diff=lfs merge=lfs -text
*.wav filter=lfs diff=lfs merge=lfs -text

# Archives
*.zip filter=lfs diff=lfs merge=lfs -text
*.rar filter=lfs diff=lfs merge=lfs -text
*.7z filter=lfs diff=lfs merge=lfs -text

# Large translation files (optional, uncomment if needed)
# *.tmx filter=lfs diff=lfs merge=lfs -text
# *.tbx filter=lfs diff=lfs merge=lfs -text
"#;

/// Git repository wrapper for translation projects
pub struct GitRepo {
    pub(crate) repo: Repository,
    path: PathBuf,
}

impl GitRepo {
    /// Initialize a new repository with LFS support
    pub fn init(path: &Path) -> GitResult<Self> {
        if path.join(".git").exists() {
            return Err(GitError::AlreadyExists(path.to_path_buf()));
        }

        let repo = Repository::init(path)?;

        // Create .gitattributes for LFS
        let gitattributes_path = path.join(".gitattributes");
        std::fs::write(&gitattributes_path, DEFAULT_GITATTRIBUTES)?;

        // Try to initialize Git LFS (fails gracefully if not installed)
        let _ = Self::init_lfs(path);

        // Stage and create initial commit with .gitattributes
        {
            let mut index = repo.index()?;
            index.add_path(Path::new(".gitattributes"))?;
            index.write()?;

            let sig = Signature::now("HouseCat", "housecat@local")?;
            let tree_id = index.write_tree()?;
            let tree = repo.find_tree(tree_id)?;

            repo.commit(
                Some("HEAD"),
                &sig,
                &sig,
                "Initialize project with version control\n\nConfigured Git LFS for binary files",
                &tree,
                &[],
            )?;
        }

        Ok(Self {
            repo,
            path: path.to_path_buf(),
        })
    }

    /// Initialize Git LFS for the repository
    /// Returns Ok if LFS was initialized, Err if LFS is not available (not fatal)
    fn init_lfs(path: &Path) -> Result<(), String> {
        // Try to run 'git lfs install --local' in the repo directory
        let output = Command::new("git")
            .args(["lfs", "install", "--local"])
            .current_dir(path)
            .output();

        match output {
            Ok(result) if result.status.success() => {
                log::info!("Git LFS initialized successfully");
                Ok(())
            }
            Ok(result) => {
                let stderr = String::from_utf8_lossy(&result.stderr);
                log::warn!("Git LFS initialization returned non-zero: {}", stderr);
                Err(format!("LFS init failed: {}", stderr))
            }
            Err(e) => {
                log::warn!("Git LFS not available: {}", e);
                Err(format!("LFS not available: {}", e))
            }
        }
    }

    /// Check if Git LFS is available on the system
    pub fn is_lfs_available() -> bool {
        Command::new("git")
            .args(["lfs", "version"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    /// Analyze files in the repository and find extensions not yet tracked
    /// Returns a list of extensions with recommendations based on file sizes
    pub fn analyze_untracked_extensions(&self) -> GitResult<Vec<ExtensionAnalysis>> {
        use std::collections::HashMap;
        use std::fs;

        // Read current .gitattributes to find already-tracked extensions
        let gitattributes_path = self.path.join(".gitattributes");
        let tracked_extensions: std::collections::HashSet<String> = if gitattributes_path.exists() {
            fs::read_to_string(&gitattributes_path)
                .unwrap_or_default()
                .lines()
                .filter_map(|line| {
                    let line = line.trim();
                    if line.starts_with('*') && line.contains("filter=lfs") {
                        // Extract extension like "*.docx" -> "docx"
                        line.split_whitespace()
                            .next()
                            .and_then(|s| s.strip_prefix("*."))
                            .map(|s| s.to_lowercase())
                    } else {
                        None
                    }
                })
                .collect()
        } else {
            std::collections::HashSet::new()
        };

        // Scan repository for files
        let mut extension_stats: HashMap<String, ExtensionStats> = HashMap::new();

        Self::scan_directory(&self.path, &mut extension_stats, &self.path)?;

        // Convert to analysis results
        let mut results: Vec<ExtensionAnalysis> = extension_stats
            .into_iter()
            .filter(|(ext, _)| !tracked_extensions.contains(&ext.to_lowercase()))
            .filter(|(ext, _)| !Self::is_known_text_extension(ext))
            .map(|(ext, stats)| {
                let avg_size = if stats.count > 0 {
                    stats.total_size / stats.count as u64
                } else {
                    0
                };

                // Recommend LFS for files averaging > 100KB or known binary types
                let recommend_lfs = avg_size > 100 * 1024 || Self::is_likely_binary(&ext);

                ExtensionAnalysis {
                    extension: ext,
                    file_count: stats.count,
                    total_size: stats.total_size,
                    avg_size,
                    recommend_lfs,
                    reason: if recommend_lfs {
                        if Self::is_likely_binary(&stats.extension) {
                            "Binary file format".to_string()
                        } else {
                            format!("Large average size ({})", Self::format_size(avg_size))
                        }
                    } else {
                        "Text-based format".to_string()
                    },
                }
            })
            .collect();

        // Sort by recommendation (LFS first) then by total size
        results.sort_by(|a, b| {
            b.recommend_lfs.cmp(&a.recommend_lfs)
                .then(b.total_size.cmp(&a.total_size))
        });

        Ok(results)
    }

    fn scan_directory(
        dir: &Path,
        stats: &mut std::collections::HashMap<String, ExtensionStats>,
        repo_root: &Path,
    ) -> GitResult<()> {
        use std::fs;

        if !dir.is_dir() {
            return Ok(());
        }

        // Skip .git directory
        if dir.file_name().map(|n| n == ".git").unwrap_or(false) {
            return Ok(());
        }

        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();

            if path.is_dir() {
                Self::scan_directory(&path, stats, repo_root)?;
            } else if path.is_file() {
                if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    let ext_lower = ext.to_lowercase();
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);

                    let stat = stats.entry(ext_lower.clone()).or_insert(ExtensionStats {
                        extension: ext_lower,
                        count: 0,
                        total_size: 0,
                    });
                    stat.count += 1;
                    stat.total_size += size;
                }
            }
        }

        Ok(())
    }

    fn is_known_text_extension(ext: &str) -> bool {
        matches!(
            ext.to_lowercase().as_str(),
            // Translation formats (already handled well by git)
            "xliff" | "xlf" | "tmx" | "tbx" | "sdlxliff" | "mqxliff" |
            // Code/config
            "json" | "xml" | "yaml" | "yml" | "toml" | "ini" | "cfg" |
            "html" | "htm" | "css" | "js" | "ts" | "jsx" | "tsx" |
            "py" | "rs" | "go" | "java" | "c" | "cpp" | "h" | "hpp" |
            "rb" | "php" | "swift" | "kt" | "scala" | "cs" |
            // Text
            "txt" | "md" | "rst" | "csv" | "tsv" | "log" |
            // Subtitles
            "srt" | "vtt" | "ass" | "ssa" | "sub" |
            // Localization
            "po" | "pot" | "properties" | "strings" | "resx" | "resw" |
            // Git
            "gitignore" | "gitattributes"
        )
    }

    fn is_likely_binary(ext: &str) -> bool {
        matches!(
            ext.to_lowercase().as_str(),
            // Documents
            "docx" | "doc" | "xlsx" | "xls" | "pptx" | "ppt" |
            "odt" | "ods" | "odp" | "pdf" |
            // Images
            "png" | "jpg" | "jpeg" | "gif" | "bmp" | "tiff" | "webp" |
            "ico" | "svg" | "psd" | "ai" | "eps" |
            // Design
            "idml" | "indd" | "sketch" | "fig" | "xd" |
            // Video/Audio
            "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" |
            "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" |
            // Archives
            "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" |
            // Executables
            "exe" | "dll" | "so" | "dylib" | "app" |
            // Fonts
            "ttf" | "otf" | "woff" | "woff2" | "eot"
        )
    }

    fn format_size(bytes: u64) -> String {
        if bytes >= 1024 * 1024 * 1024 {
            format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
        } else if bytes >= 1024 * 1024 {
            format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
        } else if bytes >= 1024 {
            format!("{:.1} KB", bytes as f64 / 1024.0)
        } else {
            format!("{} B", bytes)
        }
    }

    /// Add an extension to .gitattributes for LFS tracking
    pub fn track_extension_with_lfs(&self, extension: &str) -> GitResult<()> {
        let gitattributes_path = self.path.join(".gitattributes");
        let mut content = if gitattributes_path.exists() {
            std::fs::read_to_string(&gitattributes_path)?
        } else {
            String::new()
        };

        // Check if already tracked
        let pattern = format!("*.{}", extension.to_lowercase());
        if content.contains(&pattern) {
            return Ok(());
        }

        // Add new line
        if !content.ends_with('\n') && !content.is_empty() {
            content.push('\n');
        }
        content.push_str(&format!(
            "*.{} filter=lfs diff=lfs merge=lfs -text\n",
            extension.to_lowercase()
        ));

        std::fs::write(&gitattributes_path, content)?;
        Ok(())
    }

    /// Mark an extension as text (explicitly not LFS)
    pub fn track_extension_as_text(&self, extension: &str) -> GitResult<()> {
        let gitattributes_path = self.path.join(".gitattributes");
        let mut content = if gitattributes_path.exists() {
            std::fs::read_to_string(&gitattributes_path)?
        } else {
            String::new()
        };

        // Check if already tracked
        let pattern = format!("*.{}", extension.to_lowercase());
        if content.contains(&pattern) {
            return Ok(());
        }

        // Add new line marking as text
        if !content.ends_with('\n') && !content.is_empty() {
            content.push('\n');
        }
        content.push_str(&format!("*.{} text\n", extension.to_lowercase()));

        std::fs::write(&gitattributes_path, content)?;
        Ok(())
    }

    /// Open an existing repository
    pub fn open(path: &Path) -> GitResult<Self> {
        let repo = Repository::open(path)?;
        Ok(Self {
            repo,
            path: path.to_path_buf(),
        })
    }

    /// Check if a path is a Git repository
    pub fn is_repo(path: &Path) -> bool {
        Repository::open(path).is_ok()
    }

    /// Get the repository path
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Stage all changes
    pub fn stage_all(&self) -> GitResult<()> {
        let mut index = self.repo.index()?;
        index.add_all(["*"].iter(), IndexAddOption::DEFAULT, None)?;
        index.write()?;
        Ok(())
    }

    /// Stage specific files
    pub fn stage_files(&self, paths: &[&Path]) -> GitResult<()> {
        let mut index = self.repo.index()?;
        for path in paths {
            index.add_path(path)?;
        }
        index.write()?;
        Ok(())
    }

    /// Stage a single file by its absolute path
    pub fn stage_file(&self, abs_path: &Path) -> GitResult<()> {
        // Convert absolute path to relative path from repo root
        let relative = abs_path.strip_prefix(&self.path)
            .map_err(|_| GitError::InvalidOperation(
                format!("File {:?} is not inside repo {:?}", abs_path, self.path)
            ))?;

        let mut index = self.repo.index()?;
        index.add_path(relative)?;
        index.write()?;
        Ok(())
    }

    /// Check if there are uncommitted changes
    pub fn has_changes(&self) -> GitResult<bool> {
        let head = self.repo.head()?.peel_to_tree()?;
        let diff = self.repo.diff_tree_to_workdir_with_index(Some(&head), None)?;
        Ok(diff.deltas().count() > 0)
    }

    /// Get list of changed files in working tree compared to HEAD
    pub fn get_changed_files(&self) -> GitResult<Vec<GitFileChange>> {
        let head_result = self.repo.head();

        // Handle case where there's no HEAD (new repo with no commits)
        let diff = if let Ok(head) = head_result {
            let tree = head.peel_to_tree()?;
            self.repo.diff_tree_to_workdir_with_index(Some(&tree), None)?
        } else {
            // No commits yet, diff against empty tree
            self.repo.diff_tree_to_workdir_with_index(None, None)?
        };

        let mut changes = Vec::new();

        for delta in diff.deltas() {
            let status = match delta.status() {
                git2::Delta::Added => "added",
                git2::Delta::Deleted => "deleted",
                git2::Delta::Modified => "modified",
                git2::Delta::Renamed => "renamed",
                git2::Delta::Copied => "copied",
                git2::Delta::Untracked => "untracked",
                _ => "unknown",
            };

            let path = delta.new_file().path()
                .or_else(|| delta.old_file().path())
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();

            let filename = std::path::Path::new(&path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&path)
                .to_string();

            changes.push(GitFileChange {
                path: path.clone(),
                filename,
                status: status.to_string(),
                staged: false, // Will be determined separately
            });
        }

        // Also check the index for staged changes
        let index = self.repo.index()?;
        let mut staged_paths = std::collections::HashSet::new();

        // Get staged (index) changes
        if let Ok(head) = self.repo.head() {
            if let Ok(tree) = head.peel_to_tree() {
                if let Ok(index_diff) = self.repo.diff_tree_to_index(Some(&tree), Some(&index), None) {
                    for delta in index_diff.deltas() {
                        if let Some(p) = delta.new_file().path() {
                            staged_paths.insert(p.to_string_lossy().to_string());
                        }
                    }
                }
            }
        }

        // Mark staged files
        for change in &mut changes {
            if staged_paths.contains(&change.path) {
                change.staged = true;
            }
        }

        Ok(changes)
    }

    /// Get file content at HEAD commit
    pub fn get_file_at_head(&self, path: &str) -> GitResult<Option<String>> {
        let head = match self.repo.head() {
            Ok(h) => h,
            Err(_) => return Ok(None), // No HEAD (new repo)
        };

        let tree = head.peel_to_tree()?;
        let entry = match tree.get_path(std::path::Path::new(path)) {
            Ok(e) => e,
            Err(_) => return Ok(None), // File not in HEAD
        };

        let object = entry.to_object(&self.repo)?;
        let blob = object.as_blob()
            .ok_or_else(|| GitError::InvalidOperation("Not a blob".to_string()))?;

        let content = std::str::from_utf8(blob.content())
            .map_err(|e| GitError::InvalidOperation(format!("Invalid UTF-8: {}", e)))?;

        Ok(Some(content.to_string()))
    }

    /// Get list of untracked files (new files not yet added to git)
    /// Only returns files in formats that can actually be imported
    pub fn get_untracked_files(&self) -> GitResult<Vec<UntrackedFile>> {
        let mut options = git2::StatusOptions::new();
        options.include_untracked(true);
        options.recurse_untracked_dirs(true);
        options.exclude_submodules(true);

        let statuses = self.repo.statuses(Some(&mut options))?;
        let mut untracked = Vec::new();

        for entry in statuses.iter() {
            let status = entry.status();
            if status.contains(git2::Status::WT_NEW) {
                if let Some(path_str) = entry.path() {
                    let path = self.path.join(path_str);

                    // Get file metadata
                    if let Ok(metadata) = std::fs::metadata(&path) {
                        if metadata.is_file() {
                            let format = crate::models::FileFormat::from_path(&path);

                            // Only include formats that can actually be imported
                            if is_importable_format(&format) {
                                untracked.push(UntrackedFile {
                                    path: path.to_string_lossy().to_string(),
                                    relative_path: path_str.to_string(),
                                    filename: path.file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("unknown")
                                        .to_string(),
                                    format: format_to_string(format),
                                    size: metadata.len(),
                                });
                            }
                        }
                    }
                }
            }
        }

        Ok(untracked)
    }

    /// Get the current branch name
    pub fn current_branch(&self) -> GitResult<String> {
        let head = self.repo.head()?;
        let name = head.shorthand().unwrap_or("HEAD");
        Ok(name.to_string())
    }

    /// Get list of all branches
    pub fn list_branches(&self) -> GitResult<Vec<BranchInfo>> {
        let mut branches = Vec::new();

        for branch in self.repo.branches(Some(git2::BranchType::Local))? {
            let (branch, _) = branch?;
            let name = branch.name()?.unwrap_or("").to_string();
            let is_head = branch.is_head();

            let commit = branch.get().peel_to_commit()?;
            let commit_id = commit.id().to_string();
            let message = commit.message().unwrap_or("").to_string();

            branches.push(BranchInfo {
                name,
                is_head,
                commit_id,
                commit_message: message,
            });
        }

        Ok(branches)
    }

    /// Get the inner git2 repository (for advanced operations)
    pub fn inner(&self) -> &Repository {
        &self.repo
    }
}

/// Statistics for a file extension
#[derive(Debug, Clone)]
struct ExtensionStats {
    extension: String,
    count: usize,
    total_size: u64,
}

/// Analysis result for an untracked extension
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionAnalysis {
    pub extension: String,
    pub file_count: usize,
    pub total_size: u64,
    pub avg_size: u64,
    pub recommend_lfs: bool,
    pub reason: String,
}

/// A file change in the git working tree
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitFileChange {
    /// Path relative to repo root
    pub path: String,
    /// Filename only
    pub filename: String,
    /// Change status: added, modified, deleted, renamed, untracked
    pub status: String,
    /// Whether this change is staged
    pub staged: bool,
}

/// An untracked file detected in the repository
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UntrackedFile {
    /// Full absolute path
    pub path: String,
    /// Path relative to repo root
    pub relative_path: String,
    /// Filename only
    pub filename: String,
    /// Detected file format
    pub format: String,
    /// File size in bytes
    pub size: u64,
}

/// Check if a file format can be imported
/// This matches the formats supported by parse_file_by_format in commands/file.rs
fn is_importable_format(format: &crate::models::FileFormat) -> bool {
    use crate::models::FileFormat;
    matches!(
        format,
        FileFormat::Xliff
            | FileFormat::Xliff2
            | FileFormat::SdlXliff
            | FileFormat::Docx
            | FileFormat::Json
            | FileFormat::Srt
            | FileFormat::Vtt
            | FileFormat::Markdown
            | FileFormat::Yaml
            | FileFormat::AndroidXml
            | FileFormat::Po
            | FileFormat::Resx
            | FileFormat::Properties
    )
}

/// Convert FileFormat to string
fn format_to_string(format: crate::models::FileFormat) -> String {
    use crate::models::FileFormat;
    match format {
        FileFormat::Xliff => "xliff",
        FileFormat::Xliff2 => "xliff2",
        FileFormat::SdlXliff => "sdlxliff",
        FileFormat::Tmx => "tmx",
        FileFormat::Tbx => "tbx",
        FileFormat::Docx => "docx",
        FileFormat::Xlsx => "xlsx",
        FileFormat::Pptx => "pptx",
        FileFormat::Json => "json",
        FileFormat::Yaml => "yaml",
        FileFormat::Xml => "xml",
        FileFormat::Html => "html",
        FileFormat::Markdown => "markdown",
        FileFormat::Txt => "txt",
        FileFormat::Po => "po",
        FileFormat::Resx => "resx",
        FileFormat::Properties => "properties",
        FileFormat::Srt => "srt",
        FileFormat::Vtt => "vtt",
        FileFormat::AndroidXml => "android_xml",
        FileFormat::Csv => "csv",
        FileFormat::Idml => "idml",
        FileFormat::Mif => "mif",
        FileFormat::Unknown => "unknown",
    }.to_string()
}

/// Branch information (internal use)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchInfo {
    pub name: String,
    pub is_head: bool,
    pub commit_id: String,
    pub commit_message: String,
}

impl BranchInfo {
    /// Check if this branch is the current HEAD
    pub fn is_current(&self) -> bool {
        self.is_head
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_init_repo() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();
        assert!(GitRepo::is_repo(dir.path()));
        assert_eq!(repo.current_branch().unwrap(), "master");
    }

    #[test]
    fn test_open_repo() {
        let dir = tempdir().unwrap();
        GitRepo::init(dir.path()).unwrap();
        let repo = GitRepo::open(dir.path()).unwrap();
        assert!(repo.list_branches().unwrap().len() > 0);
    }
}
