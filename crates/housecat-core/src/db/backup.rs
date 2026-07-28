//! Database backup with rotation
//!
//! Two paths:
//! - `backup_on_startup` file-copies the closed database before the
//!   connection pool opens (the file is quiescent at that point)
//! - `backup_live` uses SQLite's `VACUUM INTO`, which is safe on an
//!   open database and produces a clean, compacted snapshot

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// How many rotated backups to keep
pub const DEFAULT_KEEP: usize = 10;

const BACKUP_PREFIX: &str = "housecat-";
const BACKUP_SUFFIX: &str = ".db";

fn backup_file_name() -> String {
    let now = chrono::Local::now();
    format!("{}{}{}", BACKUP_PREFIX, now.format("%Y%m%d-%H%M%S"), BACKUP_SUFFIX)
}

/// Snapshot a closed database file into `backups_dir`, then prune old
/// backups. Call before opening the connection pool. Returns the backup
/// path, or None when there is no database yet (first launch).
pub fn backup_on_startup(
    db_path: &Path,
    backups_dir: &Path,
    keep: usize,
) -> io::Result<Option<PathBuf>> {
    if !db_path.exists() {
        return Ok(None);
    }

    fs::create_dir_all(backups_dir)?;
    let dest = backups_dir.join(backup_file_name());
    fs::copy(db_path, &dest)?;

    // A cleanly-closed SQLite database has its WAL checkpointed, but if
    // the previous session crashed the WAL holds committed data — keep it
    let wal = db_path.with_extension("db-wal");
    if wal.exists() {
        fs::copy(&wal, dest.with_extension("db-wal"))?;
    }

    prune_old_backups(backups_dir, keep)?;
    Ok(Some(dest))
}

/// Snapshot a live database using `VACUUM INTO`. Safe while the pool is
/// open. Returns the backup path.
pub fn backup_live(
    conn: &rusqlite::Connection,
    backups_dir: &Path,
    keep: usize,
) -> Result<PathBuf, String> {
    fs::create_dir_all(backups_dir).map_err(|e| e.to_string())?;
    let dest = backups_dir.join(backup_file_name());

    // VACUUM INTO refuses to overwrite; the timestamped name is unique
    // unless two backups land in the same second
    if dest.exists() {
        fs::remove_file(&dest).map_err(|e| e.to_string())?;
    }

    conn.execute("VACUUM INTO ?1", [dest.to_string_lossy().as_ref()])
        .map_err(|e| e.to_string())?;

    prune_old_backups(backups_dir, keep).map_err(|e| e.to_string())?;
    Ok(dest)
}

/// Delete the oldest backups beyond `keep`. Timestamped names sort
/// chronologically, so a lexicographic sort is enough.
fn prune_old_backups(backups_dir: &Path, keep: usize) -> io::Result<()> {
    let mut backups: Vec<PathBuf> = fs::read_dir(backups_dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with(BACKUP_PREFIX) && n.ends_with(BACKUP_SUFFIX))
                .unwrap_or(false)
        })
        .collect();

    backups.sort();

    if backups.len() > keep {
        let excess = backups.len() - keep;
        for old in &backups[..excess] {
            fs::remove_file(old)?;
            let wal = old.with_extension("db-wal");
            if wal.exists() {
                let _ = fs::remove_file(wal);
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_startup_backup_and_prune() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("housecat.db");
        let backups = dir.path().join("backups");

        // No database yet -> no backup
        assert!(backup_on_startup(&db_path, &backups, 3).unwrap().is_none());

        fs::write(&db_path, b"data").unwrap();
        let dest = backup_on_startup(&db_path, &backups, 3).unwrap().unwrap();
        assert!(dest.exists());
        assert_eq!(fs::read(&dest).unwrap(), b"data");

        // Simulate older backups; prune should keep the newest 3
        for i in 0..5 {
            fs::write(
                backups.join(format!("housecat-2020010{}-000000.db", i + 1)),
                b"old",
            )
            .unwrap();
        }
        prune_old_backups(&backups, 3).unwrap();
        let remaining = fs::read_dir(&backups).unwrap().count();
        assert_eq!(remaining, 3);
        // The newest (real) backup must survive
        assert!(dest.exists());
    }

    #[test]
    fn test_live_backup() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("housecat.db");
        let backups = dir.path().join("backups");

        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute("CREATE TABLE t (x TEXT)", []).unwrap();
        conn.execute("INSERT INTO t VALUES ('hello')", []).unwrap();

        let dest = backup_live(&conn, &backups, 5).unwrap();
        assert!(dest.exists());

        let check = rusqlite::Connection::open(&dest).unwrap();
        let val: String = check
            .query_row("SELECT x FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(val, "hello");
    }
}
