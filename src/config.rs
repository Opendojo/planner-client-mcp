//! Configuration leaf: typed environment parsing and credential loading.
//!
//! No other in-repo module is used here; only this module's own credential
//! file is ever read. Values are validated without performing network I/O.

pub mod credentials;
pub mod env;

pub use credentials::{Credential, CredentialError};
pub use env::{Config, ConfigError, McpTransport, Scope};
