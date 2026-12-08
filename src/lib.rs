//! Local MCP bridge from an AI client (stdio) to `planner-server` (HTTP).
//!
//! This crate owns configuration, credential loading, audit and the MCP
//! presentation boundary. The typed upstream client and pure task model are
//! reused from the sibling `planner-client` library (ADR-0001) and exposed
//! through the [`domain`] and [`client`] façades.
//!
//! ```no_run
//! use planner_client_mcp::config::Config;
//! let config = Config::from_env().expect("valid environment");
//! assert!(!config.scope.permits_writes());
//! ```

pub mod audit;
pub mod client;
pub mod config;
pub mod domain;
pub mod logging;
pub mod mcp;
