//! Opt-in loopback Streamable HTTP transport (ADR-0010).

use std::net::SocketAddr;
use std::sync::Arc;

use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};

use super::server::Server;
use super::transport::ServeError;
use crate::client::Transport;

/// Serve the tools at `/mcp` on a loopback listener until shutdown.
pub async fn serve<T: Transport + Clone + Send + Sync + 'static>(
    server: Server<T>,
    addr: SocketAddr,
    allowed_hosts: Vec<String>,
    allowed_origins: Vec<String>,
) -> Result<(), ServeError> {
    let mut config = StreamableHttpServerConfig::default()
        .with_allowed_hosts(allowed_hosts)
        .enforce_origin_validation();
    config.allowed_origins = allowed_origins;

    let session_manager = Arc::new(LocalSessionManager::default());
    let service = StreamableHttpService::new(move || Ok(server.clone()), session_manager, config);
    let app = axum::Router::new().nest_service("/mcp", service);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|error| ServeError::Bind(error.to_string()))?;
    axum::serve(listener, app)
        .await
        .map_err(|error| ServeError::Http(error.to_string()))
}
