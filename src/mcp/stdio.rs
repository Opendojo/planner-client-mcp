//! stdio transport: the v1 default (ADR-0011).

use rmcp::ServiceExt;

use super::server::Server;
use super::transport::ServeError;
use crate::client::Transport;

/// Serve the tools over stdin/stdout until the client closes the stream.
pub async fn serve<T: Transport + Clone + Send + Sync + 'static>(
    server: Server<T>,
) -> Result<(), ServeError> {
    let service = server
        .serve(rmcp::transport::stdio())
        .await
        .map_err(|error| ServeError::Stdio(error.to_string()))?;
    service
        .waiting()
        .await
        .map(|_| ())
        .map_err(|error| ServeError::Stdio(error.to_string()))
}
