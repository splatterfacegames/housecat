//! MCP (Model Context Protocol) server.
//!
//! `args` is always compiled so `housecat-headless mcp` exists as a subcommand
//! even in a build without the `mcp` feature; it then reports that support was
//! not compiled in rather than the subcommand silently disappearing.

pub mod args;

#[cfg(feature = "mcp")]
mod server;

#[cfg(feature = "mcp")]
pub use server::serve;
