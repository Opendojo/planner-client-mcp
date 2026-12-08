//! MCP presentation layer: tools, annotations, scope gating and framing.
//!
//! The stdio or loopback HTTP transport is selected by [`transport`]; tools,
//! framing and error mapping are identical on both (ADR-0010, ADR-0011).

pub mod content;
pub mod error;
pub mod handlers;
pub mod http;
pub mod server;
pub mod stdio;
pub mod transport;

pub use server::Server;
pub use transport::{ServeError, TransportConfig};
