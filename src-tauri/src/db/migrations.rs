//! Database migrations

use rusqlite::Connection;
use thiserror::Error;

use super::schema::SCHEMA_VERSION;

#[derive(Error, Debug)]
pub enum MigrationError {
    #[error("Database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    
    #[error("Migration {0} failed: {1}")]
    MigrationFailed(i32, String),
    
    #[error("Cannot downgrade from version {0} to {1}")]
    CannotDowngrade(i32, i32),
}

pub type MigrationResult<T> = Result<T, MigrationError>;

/// Get current database schema version
pub fn get_version(conn: &Connection) -> MigrationResult<i32> {
    let version: i32 = conn.query_row(
        "SELECT MAX(version) FROM schema_version",
        [],
        |row| row.get(0),
    ).unwrap_or(0);
    
    Ok(version)
}

/// Run all pending migrations
pub fn migrate(conn: &mut Connection) -> MigrationResult<()> {
    let current = get_version(conn)?;
    
    if current > SCHEMA_VERSION {
        return Err(MigrationError::CannotDowngrade(current, SCHEMA_VERSION));
    }
    
    if current == SCHEMA_VERSION {
        return Ok(());
    }

    // Run migrations sequentially
    for version in (current + 1)..=SCHEMA_VERSION {
        run_migration(conn, version)?;
    }

    Ok(())
}

/// Run a specific migration
fn run_migration(conn: &mut Connection, version: i32) -> MigrationResult<()> {
    let tx = conn.transaction()?;
    
    match version {
        // Version 1 is the initial schema, handled by schema.rs
        1 => {},
        
        // Future migrations go here
        // 2 => {
        //     tx.execute_batch(r#"
        //         ALTER TABLE ...;
        //     "#)?;
        // },
        
        _ => {
            return Err(MigrationError::MigrationFailed(
                version,
                "Unknown migration version".to_string(),
            ));
        }
    }
    
    // Record migration
    tx.execute(
        "INSERT INTO schema_version (version) VALUES (?)",
        [version],
    )?;
    
    tx.commit()?;
    
    log::info!("Applied migration version {}", version);
    Ok(())
}

/// Migration definition for future use
#[derive(Debug)]
pub struct Migration {
    pub version: i32,
    pub description: &'static str,
    pub sql: &'static str,
}

/// List of all migrations
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        description: "Initial schema",
        sql: "", // Handled by schema.rs
    },
    // Future migrations:
    // Migration {
    //     version: 2,
    //     description: "Add delivery scheduling",
    //     sql: r#"
    //         ALTER TABLE projects ADD COLUMN scheduled_delivery TEXT;
    //         ALTER TABLE projects ADD COLUMN actual_completion TEXT;
    //     "#,
    // },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    #[test]
    fn test_get_version() {
        let db = Database::in_memory().unwrap();
        let conn = db.get().unwrap();
        let version = get_version(&conn).unwrap();
        assert_eq!(version, 1);
    }
}
