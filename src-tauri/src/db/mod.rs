//! Database layer for HouseCat
//!
//! Uses SQLite with rusqlite for local-first data storage.

pub mod schema;
pub mod migrations;
pub mod connection;
pub mod tm_repo;
pub mod glossary_repo;
pub mod project_repo;
pub mod segment_repo;

pub use connection::*;
pub use schema::*;
