//! MCP presentation layer: tools, annotations, scope gating and framing.
//!
//! The stdio server is built from the injected upstream client; it never
//! builds an HTTP request or sees the credential. Untrusted task text is
//! framed by [`content`] and all failures become safe tool errors via
//! [`error`].

pub mod content;
pub mod error;
pub mod handlers;
pub mod server;

pub use server::Server;
