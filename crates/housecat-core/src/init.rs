//! Database initialization for HouseCat.
//!
//! Shared by the Tauri shell and the headless binary: resolves the database
//! path, snapshots a startup backup, opens the connection pool, and runs
//! migrations.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::db::{Database, backup, run_migrations};

/// Errors that can occur during database initialization.
#[derive(Debug, thiserror::Error)]
pub enum InitError {
    /// The platform application data directory could not be determined.
    #[error("Could not determine application data directory")]
    NoDataDir,

    /// Creating the data directory failed.
    #[error("Failed to create data directory: {0}")]
    CreateDataDir(#[source] std::io::Error),

    /// Opening the database connection pool failed.
    #[error(transparent)]
    Database(#[from] crate::db::DbError),

    /// Running migrations failed.
    #[error(transparent)]
    Migration(#[from] crate::db::migrations::MigrationError),

    /// A self-test was asked to run against the user's real data.
    #[error("{0}")]
    RefusedRealData(String),
}

/// Environment variable naming the database file to open.
pub const DB_ENV: &str = "HOUSECAT_DB";
/// Environment variable naming the directory that holds everything the
/// desktop app writes: database, backups, restore staging, logs and the
/// webview profile.
pub const DATA_DIR_ENV: &str = "HOUSECAT_DATA_DIR";
/// Environment variable that marks a run as a self-test. A self-test refuses
/// to start unless its data is isolated from the user's real data.
pub const SELFTEST_ENV: &str = "HOUSECAT_SELFTEST";

/// Where this run keeps its data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataLocation {
    /// Backups, restore staging, logs and the webview profile live here.
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    /// `true` when a flag or environment variable moved the data away from
    /// the platform default.
    pub isolated: bool,
}

impl DataLocation {
    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    /// The webview's profile (localStorage, cache, window state) for an
    /// isolated run. The default location keeps the platform's own.
    pub fn webview_dir(&self) -> PathBuf {
        self.data_dir.join("webview")
    }
}

static ACTIVE_LOCATION: OnceLock<DataLocation> = OnceLock::new();

/// Record the location this process is using, so code far from startup (the
/// "open data folder" command, for one) reports the same place. First call wins.
pub fn set_active_location(location: &DataLocation) {
    let _ = ACTIVE_LOCATION.set(location.clone());
}

/// The location recorded by [`set_active_location`], or the platform default.
pub fn active_location() -> Result<DataLocation, InitError> {
    match ACTIVE_LOCATION.get() {
        Some(location) => Ok(location.clone()),
        None => default_location(),
    }
}

fn default_location() -> Result<DataLocation, InitError> {
    let dirs = directories::ProjectDirs::from("com", "housecat", "HouseCat")
        .ok_or(InitError::NoDataDir)?;
    let data_dir = dirs.data_dir().to_path_buf();
    Ok(DataLocation {
        db_path: data_dir.join("housecat.db"),
        data_dir,
        isolated: false,
    })
}

/// The directories that hold the user's real HouseCat data on this machine:
/// the platform data directory's root (`%APPDATA%\housecat` on Windows) and
/// the webview profile's root (`%LOCALAPPDATA%\com.housecat.app`).
pub fn real_data_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(dirs) = directories::ProjectDirs::from("com", "housecat", "HouseCat") {
        // `data_dir()` is `<root>\HouseCat\data` on Windows; the root is the
        // organisation folder two levels up. Elsewhere it is the folder itself.
        let data = dirs.data_dir().to_path_buf();
        let root = if cfg!(windows) {
            data.parent()
                .and_then(Path::parent)
                .map(Path::to_path_buf)
                .unwrap_or(data)
        } else {
            data
        };
        roots.push(root);
    }
    if let Some(base) = directories::BaseDirs::new() {
        // Everything Tauri derives from the application identifier: local
        // data (the webview profile, plugin state), roaming data, config and
        // cache.
        for parent in [
            base.data_local_dir(),
            base.data_dir(),
            base.config_dir(),
            base.cache_dir(),
        ] {
            let root = parent.join(crate::secrets::SERVICE);
            if !roots.contains(&root) {
                roots.push(root);
            }
        }
    }
    roots
}

/// The first of `paths` that lies inside one of `roots`, with that root.
/// Used at startup to check the folders a shell derives on its own (from the
/// application identifier, say) as well as the ones HouseCat resolves.
pub fn first_path_inside(paths: &[PathBuf], roots: &[PathBuf]) -> Option<(PathBuf, PathBuf)> {
    for path in paths {
        for root in roots {
            if is_inside(path, root) {
                return Some((path.clone(), root.clone()));
            }
        }
    }
    None
}

/// Resolve where this run keeps its data.
///
/// Precedence: `db_flag` (the `--db` argument), then `HOUSECAT_DB`, then
/// `HOUSECAT_DATA_DIR` (database `housecat.db` inside it), then the platform
/// default. When `HOUSECAT_DATA_DIR` is set together with a database
/// override, the directory is the data directory and the database is where
/// the override says. Without it, the data directory is the database's own.
pub fn resolve_data_location(db_flag: Option<PathBuf>) -> Result<DataLocation, InitError> {
    let from_env = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    resolve_data_location_from(db_flag, from_env(DB_ENV), from_env(DATA_DIR_ENV))
}

fn resolve_data_location_from(
    db_flag: Option<PathBuf>,
    db_env: Option<PathBuf>,
    data_dir_env: Option<PathBuf>,
) -> Result<DataLocation, InitError> {
    let db_override = db_flag.or(db_env);
    match (db_override, data_dir_env) {
        (None, None) => default_location(),
        (Some(db_path), data_dir) => {
            let data_dir = data_dir.unwrap_or_else(|| {
                db_path
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("."))
            });
            Ok(DataLocation {
                data_dir,
                db_path,
                isolated: true,
            })
        }
        (None, Some(data_dir)) => Ok(DataLocation {
            db_path: data_dir.join("housecat.db"),
            data_dir,
            isolated: true,
        }),
    }
}

fn comparable(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    // Resolve what exists so a symlink or short name cannot hide a real path.
    let mut existing = absolute.clone();
    let mut tail = Vec::new();
    while !existing.exists() {
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name.to_os_string());
                existing = parent.to_path_buf();
            }
            _ => break,
        }
    }
    let mut resolved = existing.canonicalize().unwrap_or(existing);
    for name in tail.into_iter().rev() {
        resolved.push(name);
    }
    resolved
}

fn is_inside(path: &Path, root: &Path) -> bool {
    let path = comparable(path);
    let root = comparable(root);
    if cfg!(windows) {
        let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        lower(&path).starts_with(lower(&root))
    } else {
        path.starts_with(root)
    }
}

/// Refuse a self-test that would touch the user's real data.
///
/// A self-test must have its data moved away from the platform default, and
/// neither its data directory nor its database may lie inside a real data
/// root. `roots` is [`real_data_roots`] in production.
pub fn ensure_selftest_is_isolated(
    location: &DataLocation,
    roots: &[PathBuf],
) -> Result<(), InitError> {
    if !location.isolated {
        return Err(InitError::RefusedRealData(format!(
            "refusing to run a self-test on the real HouseCat data: set {DATA_DIR_ENV} (or pass --db) to a scratch location"
        )));
    }
    for root in roots {
        for path in [&location.data_dir, &location.db_path] {
            if is_inside(path, root) {
                return Err(InitError::RefusedRealData(format!(
                    "refusing to run a self-test: {} is inside the real HouseCat data folder {}",
                    path.display(),
                    root.display()
                )));
            }
        }
    }
    Ok(())
}

/// Open the database at `location`: startup backup, connection pool,
/// migrations. Backups go to `<data_dir>/backups`.
pub fn initialize_database_at(location: &DataLocation) -> Result<Database, InitError> {
    std::fs::create_dir_all(&location.data_dir).map_err(InitError::CreateDataDir)?;
    if let Some(parent) = location.db_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(InitError::CreateDataDir)?;
    }
    let backups_dir = location.data_dir.join("backups");
    // Diagnostics go to stderr, never stdout (see `initialize_database`).
    match backup::backup_on_startup(&location.db_path, &backups_dir, backup::DEFAULT_KEEP) {
        Ok(Some(path)) => eprintln!("Database backed up to: {:?}", path),
        Ok(None) => {}
        Err(e) => eprintln!("Warning: database backup failed: {}", e),
    }
    let db = Database::new(location.db_path.clone())?;
    run_migrations(&db)?;
    eprintln!("Database initialized at: {:?}", location.db_path);
    Ok(db)
}

/// Initialize the application database.
///
/// With `db_override == None` the database lives at the platform-standard
/// application data directory (desktop behavior). With `Some(path)` the given
/// database file is used instead (headless mode), and the startup backup is
/// placed in a `backups/` directory next to it.
pub fn initialize_database(db_override: Option<PathBuf>) -> Result<Database, InitError> {
    let (data_dir, db_path) = match db_override {
        Some(path) => {
            let dir = path
                .parent()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            (dir, path)
        }
        None => {
            // Get the application data directory
            let dirs = directories::ProjectDirs::from("com", "housecat", "HouseCat")
                .ok_or(InitError::NoDataDir)?;
            let data_dir = dirs.data_dir().to_path_buf();
            let db_path = data_dir.join("housecat.db");
            (data_dir, db_path)
        }
    };

    std::fs::create_dir_all(&data_dir).map_err(InitError::CreateDataDir)?;

    // Snapshot the database before opening it, so a corrupting bug or
    // failed migration in this session can't take the only copy with it
    let backups_dir = data_dir.join("backups");
    // Diagnostics go to stderr, never stdout: the headless binary writes JSON
    // to stdout and speaks JSON-RPC over stdio, so a stray line there is a
    // protocol error, not just noise.
    match backup::backup_on_startup(&db_path, &backups_dir, backup::DEFAULT_KEEP) {
        Ok(Some(path)) => eprintln!("Database backed up to: {:?}", path),
        Ok(None) => {}
        Err(e) => eprintln!("Warning: database backup failed: {}", e),
    }

    // Create database connection pool
    let db = Database::new(db_path.clone())?;

    // Run migrations
    run_migrations(&db)?;

    eprintln!("Database initialized at: {:?}", db_path);

    Ok(db)
}

#[cfg(test)]
mod location_tests {
    use super::*;

    #[test]
    fn with_nothing_set_the_platform_default_is_used_and_is_not_isolated() {
        let location = resolve_data_location_from(None, None, None).unwrap();
        assert!(!location.isolated);
        assert_eq!(location.db_path, location.data_dir.join("housecat.db"));
        let roots = real_data_roots();
        assert!(roots.iter().any(|root| is_inside(&location.data_dir, root)));
    }

    #[test]
    fn the_flag_beats_the_environment_and_the_data_dir_follows_the_database() {
        let location = resolve_data_location_from(
            Some(PathBuf::from("/scratch/flag/one.db")),
            Some(PathBuf::from("/scratch/env/two.db")),
            None,
        )
        .unwrap();
        assert!(location.isolated);
        assert_eq!(location.db_path, PathBuf::from("/scratch/flag/one.db"));
        assert_eq!(location.data_dir, PathBuf::from("/scratch/flag"));

        let from_env =
            resolve_data_location_from(None, Some(PathBuf::from("/scratch/env/two.db")), None)
                .unwrap();
        assert_eq!(from_env.db_path, PathBuf::from("/scratch/env/two.db"));
        assert_eq!(from_env.data_dir, PathBuf::from("/scratch/env"));
    }

    #[test]
    fn a_data_dir_alone_holds_the_database_and_everything_else() {
        let location =
            resolve_data_location_from(None, None, Some(PathBuf::from("/scratch/run"))).unwrap();
        assert!(location.isolated);
        assert_eq!(location.data_dir, PathBuf::from("/scratch/run"));
        assert_eq!(location.db_path, PathBuf::from("/scratch/run/housecat.db"));
        assert_eq!(location.logs_dir(), PathBuf::from("/scratch/run/logs"));
        assert_eq!(location.webview_dir(), PathBuf::from("/scratch/run/webview"));

        // With both, the directory is the data directory and the database is
        // where the override says.
        let both = resolve_data_location_from(
            None,
            Some(PathBuf::from("/elsewhere/x.db")),
            Some(PathBuf::from("/scratch/run")),
        )
        .unwrap();
        assert_eq!(both.data_dir, PathBuf::from("/scratch/run"));
        assert_eq!(both.db_path, PathBuf::from("/elsewhere/x.db"));
    }

    #[test]
    fn a_selftest_on_the_default_location_is_refused() {
        let location = resolve_data_location_from(None, None, None).unwrap();
        let error = ensure_selftest_is_isolated(&location, &real_data_roots()).unwrap_err();
        assert!(error.to_string().contains("refusing to run a self-test"), "{error}");
    }

    #[test]
    fn a_selftest_whose_override_points_into_real_data_is_refused() {
        let real = tempfile::tempdir().unwrap();
        let roots = vec![real.path().join("housecat"), real.path().join("com.housecat.app")];
        std::fs::create_dir_all(&roots[0]).unwrap();

        for (data_dir, db_path) in [
            (roots[0].join("HouseCat").join("data"), roots[0].join("HouseCat").join("data").join("housecat.db")),
            (real.path().join("scratch"), roots[0].join("sneaky.db")),
            (roots[1].join("EBWebView"), real.path().join("scratch").join("x.db")),
        ] {
            let location = DataLocation {
                data_dir,
                db_path,
                isolated: true,
            };
            let error = ensure_selftest_is_isolated(&location, &roots).unwrap_err();
            assert!(error.to_string().contains("inside the real HouseCat data folder"), "{error}");
        }

        // A sibling whose name merely starts the same way is not inside it.
        let sibling = DataLocation {
            data_dir: real.path().join("housecat-selftest"),
            db_path: real.path().join("housecat-selftest").join("housecat.db"),
            isolated: true,
        };
        ensure_selftest_is_isolated(&sibling, &roots).unwrap();
    }

    #[test]
    fn identifier_derived_folders_are_checked_against_every_real_root() {
        let roots = real_data_roots();
        assert!(roots
            .iter()
            .any(|root| root.ends_with(crate::secrets::SERVICE)));
        // The real app's own folder is inside; a test identity beside it is not.
        let real = roots
            .iter()
            .find(|root| root.ends_with(crate::secrets::SERVICE))
            .unwrap()
            .clone();
        let beside = real.with_file_name(format!("{}.test-1234", crate::secrets::SERVICE));
        assert_eq!(
            first_path_inside(&[beside.clone(), real.join("EBWebView")], &roots).map(|hit| hit.1),
            Some(real.clone())
        );
        assert_eq!(first_path_inside(&[beside], &roots), None);
    }

    #[test]
    fn an_isolated_location_opens_its_own_database_and_backups() {
        let dir = tempfile::tempdir().unwrap();
        let location = resolve_data_location_from(None, None, Some(dir.path().join("run"))).unwrap();
        ensure_selftest_is_isolated(&location, &real_data_roots()).unwrap();
        drop(initialize_database_at(&location).unwrap());
        assert!(location.db_path.is_file());
        // A second open snapshots the first into the run's own backups folder.
        drop(initialize_database_at(&location).unwrap());
        assert!(location.data_dir.join("backups").is_dir());
    }
}
