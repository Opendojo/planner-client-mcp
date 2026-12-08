//! Transport selection for the MCP surface (ADR-0010, ADR-0011).

use std::net::SocketAddr;

use thiserror::Error;

use super::{http, server::Server, stdio};
use crate::client::Transport;

/// Selected MCP transport and its listener options.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportConfig {
    /// JSON-RPC over stdin/stdout.
    Stdio,
    /// Streamable HTTP on an explicit loopback address.
    Http {
        /// Loopback listener address.
        addr: SocketAddr,
        /// Accepted `Host` values.
        allowed_hosts: Vec<String>,
        /// Accepted browser origins; a foreign `Origin` is rejected.
        allowed_origins: Vec<String>,
    },
}

/// Failure while serving a transport; never contains a credential.
#[derive(Debug, Error)]
pub enum ServeError {
    /// The stdio service failed.
    #[error("stdio transport: {0}")]
    Stdio(String),
    /// The HTTP service failed.
    #[error("HTTP transport: {0}")]
    Http(String),
    /// The loopback listener could not be bound.
    #[error("HTTP bind: {0}")]
    Bind(String),
}

/// Serve the injected server over the selected transport.
pub async fn serve<T: Transport + Clone + Send + Sync + 'static>(
    server: Server<T>,
    config: TransportConfig,
) -> Result<(), ServeError> {
    match config {
        TransportConfig::Stdio => stdio::serve(server).await,
        TransportConfig::Http {
            addr,
            allowed_hosts,
            allowed_origins,
        } => http::serve(server, addr, allowed_hosts, allowed_origins).await,
    }
}
