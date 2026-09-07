//! Diff utilities for comparing translations

use serde::{Deserialize, Serialize};

/// Character-level diff result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharDiff {
    pub operations: Vec<CharDiffOp>,
    pub html: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharDiffOp {
    pub op: DiffOp,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffOp {
    Equal,
    Insert,
    Delete,
}

/// Compute character-level diff between two strings
pub fn char_diff(old: &str, new: &str) -> CharDiff {
    let old_chars: Vec<char> = old.chars().collect();
    let new_chars: Vec<char> = new.chars().collect();
    
    let lcs = lcs_chars(&old_chars, &new_chars);
    let ops = build_char_diff_ops(&old_chars, &new_chars, &lcs);
    let html = ops_to_html(&ops);
    
    CharDiff {
        operations: ops,
        html,
    }
}

/// Find longest common subsequence of characters
fn lcs_chars(a: &[char], b: &[char]) -> Vec<char> {
    let m = a.len();
    let n = b.len();
    
    if m == 0 || n == 0 {
        return Vec::new();
    }
    
    // DP table
    let mut dp = vec![vec![0; n + 1]; m + 1];
    
    for i in 1..=m {
        for j in 1..=n {
            if a[i - 1] == b[j - 1] {
                dp[i][j] = dp[i - 1][j - 1] + 1;
            } else {
                dp[i][j] = dp[i - 1][j].max(dp[i][j - 1]);
            }
        }
    }
    
    // Backtrack
    let mut result = Vec::new();
    let mut i = m;
    let mut j = n;
    
    while i > 0 && j > 0 {
        if a[i - 1] == b[j - 1] {
            result.push(a[i - 1]);
            i -= 1;
            j -= 1;
        } else if dp[i - 1][j] > dp[i][j - 1] {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    
    result.reverse();
    result
}

/// Build diff operations from LCS
fn build_char_diff_ops(old: &[char], new: &[char], lcs: &[char]) -> Vec<CharDiffOp> {
    let mut ops = Vec::new();
    let mut old_idx = 0;
    let mut new_idx = 0;
    let mut lcs_idx = 0;
    
    while old_idx < old.len() || new_idx < new.len() {
        if lcs_idx < lcs.len() {
            // Deletions
            let mut deleted = String::new();
            while old_idx < old.len() && old[old_idx] != lcs[lcs_idx] {
                deleted.push(old[old_idx]);
                old_idx += 1;
            }
            if !deleted.is_empty() {
                ops.push(CharDiffOp {
                    op: DiffOp::Delete,
                    text: deleted,
                });
            }
            
            // Insertions
            let mut inserted = String::new();
            while new_idx < new.len() && new[new_idx] != lcs[lcs_idx] {
                inserted.push(new[new_idx]);
                new_idx += 1;
            }
            if !inserted.is_empty() {
                ops.push(CharDiffOp {
                    op: DiffOp::Insert,
                    text: inserted,
                });
            }
            
            // Equal
            if old_idx < old.len() && new_idx < new.len() {
                ops.push(CharDiffOp {
                    op: DiffOp::Equal,
                    text: lcs[lcs_idx].to_string(),
                });
                old_idx += 1;
                new_idx += 1;
                lcs_idx += 1;
            }
        } else {
            // Remaining deletions
            let mut deleted = String::new();
            while old_idx < old.len() {
                deleted.push(old[old_idx]);
                old_idx += 1;
            }
            if !deleted.is_empty() {
                ops.push(CharDiffOp {
                    op: DiffOp::Delete,
                    text: deleted,
                });
            }
            
            // Remaining insertions
            let mut inserted = String::new();
            while new_idx < new.len() {
                inserted.push(new[new_idx]);
                new_idx += 1;
            }
            if !inserted.is_empty() {
                ops.push(CharDiffOp {
                    op: DiffOp::Insert,
                    text: inserted,
                });
            }
        }
    }
    
    // Merge consecutive operations of the same type
    merge_ops(ops)
}

/// Merge consecutive operations of the same type
fn merge_ops(ops: Vec<CharDiffOp>) -> Vec<CharDiffOp> {
    let mut merged: Vec<CharDiffOp> = Vec::new();
    
    for op in ops {
        if let Some(last) = merged.last_mut() {
            if last.op == op.op {
                last.text.push_str(&op.text);
                continue;
            }
        }
        merged.push(op);
    }
    
    merged
}

/// Convert operations to HTML
fn ops_to_html(ops: &[CharDiffOp]) -> String {
    let mut html = String::new();
    
    for op in ops {
        let escaped = html_escape(&op.text);
        match op.op {
            DiffOp::Equal => html.push_str(&escaped),
            DiffOp::Insert => {
                html.push_str("<ins class=\"diff-insert\">");
                html.push_str(&escaped);
                html.push_str("</ins>");
            }
            DiffOp::Delete => {
                html.push_str("<del class=\"diff-delete\">");
                html.push_str(&escaped);
                html.push_str("</del>");
            }
        }
    }
    
    html
}

/// Escape HTML special characters
fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Simple line diff
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LineDiff {
    pub lines: Vec<LineDiffEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LineDiffEntry {
    pub op: DiffOp,
    pub line_num_old: Option<usize>,
    pub line_num_new: Option<usize>,
    pub text: String,
}

/// Compute line-level diff
pub fn line_diff(old: &str, new: &str) -> LineDiff {
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();
    
    let lcs = lcs_lines(&old_lines, &new_lines);
    let entries = build_line_diff(&old_lines, &new_lines, &lcs);
    
    LineDiff { lines: entries }
}

/// LCS for lines
fn lcs_lines<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<&'a str> {
    let m = a.len();
    let n = b.len();
    
    if m == 0 || n == 0 {
        return Vec::new();
    }
    
    let mut dp = vec![vec![0; n + 1]; m + 1];
    
    for i in 1..=m {
        for j in 1..=n {
            if a[i - 1] == b[j - 1] {
                dp[i][j] = dp[i - 1][j - 1] + 1;
            } else {
                dp[i][j] = dp[i - 1][j].max(dp[i][j - 1]);
            }
        }
    }
    
    let mut result = Vec::new();
    let mut i = m;
    let mut j = n;
    
    while i > 0 && j > 0 {
        if a[i - 1] == b[j - 1] {
            result.push(a[i - 1]);
            i -= 1;
            j -= 1;
        } else if dp[i - 1][j] > dp[i][j - 1] {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    
    result.reverse();
    result
}

/// Build line diff entries
fn build_line_diff<'a>(old: &[&'a str], new: &[&'a str], lcs: &[&'a str]) -> Vec<LineDiffEntry> {
    let mut entries = Vec::new();
    let mut old_idx = 0;
    let mut new_idx = 0;
    let mut lcs_idx = 0;
    
    while old_idx < old.len() || new_idx < new.len() {
        if lcs_idx < lcs.len() {
            // Deletions
            while old_idx < old.len() && old[old_idx] != lcs[lcs_idx] {
                entries.push(LineDiffEntry {
                    op: DiffOp::Delete,
                    line_num_old: Some(old_idx + 1),
                    line_num_new: None,
                    text: old[old_idx].to_string(),
                });
                old_idx += 1;
            }
            
            // Insertions
            while new_idx < new.len() && new[new_idx] != lcs[lcs_idx] {
                entries.push(LineDiffEntry {
                    op: DiffOp::Insert,
                    line_num_old: None,
                    line_num_new: Some(new_idx + 1),
                    text: new[new_idx].to_string(),
                });
                new_idx += 1;
            }
            
            // Equal
            if old_idx < old.len() && new_idx < new.len() {
                entries.push(LineDiffEntry {
                    op: DiffOp::Equal,
                    line_num_old: Some(old_idx + 1),
                    line_num_new: Some(new_idx + 1),
                    text: lcs[lcs_idx].to_string(),
                });
                old_idx += 1;
                new_idx += 1;
                lcs_idx += 1;
            }
        } else {
            while old_idx < old.len() {
                entries.push(LineDiffEntry {
                    op: DiffOp::Delete,
                    line_num_old: Some(old_idx + 1),
                    line_num_new: None,
                    text: old[old_idx].to_string(),
                });
                old_idx += 1;
            }
            
            while new_idx < new.len() {
                entries.push(LineDiffEntry {
                    op: DiffOp::Insert,
                    line_num_old: None,
                    line_num_new: Some(new_idx + 1),
                    text: new[new_idx].to_string(),
                });
                new_idx += 1;
            }
        }
    }
    
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_char_diff_simple() {
        let diff = char_diff("hello", "hallo");
        assert!(diff.html.contains("<del"));
        assert!(diff.html.contains("<ins"));
    }

    #[test]
    fn test_char_diff_identical() {
        let diff = char_diff("hello", "hello");
        assert!(!diff.html.contains("<del"));
        assert!(!diff.html.contains("<ins"));
    }

    #[test]
    fn test_line_diff() {
        let old = "line1\nline2\nline3";
        let new = "line1\nmodified\nline3";
        let diff = line_diff(old, new);
        
        assert!(diff.lines.iter().any(|e| e.op == DiffOp::Delete && e.text == "line2"));
        assert!(diff.lines.iter().any(|e| e.op == DiffOp::Insert && e.text == "modified"));
    }

    #[test]
    fn test_html_escape() {
        let escaped = html_escape("<script>alert('xss')</script>");
        assert!(!escaped.contains('<'));
        assert!(!escaped.contains('>'));
    }
}
