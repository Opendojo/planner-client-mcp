//! The `planner_health` tool: unauthenticated liveness and readiness probes.

use std::time::Instant;

use serde_json::json;

use crate::audit::{AuditEvent, AuditWriter};
use crate::client::retry::RetryPolicy;
use crate::client::{Client, Error, Transport};
use crate::mcp::content::frame_health;
use crate::mcp::error::ToolError;

/// Probe both health endpoints and frame the summary as data.
pub async fn health<T: Transport + Clone>(
    client: &Client<T>,
    audit: &AuditWriter,
    label: &str,
    max_retries: u8,
) -> Result<String, ToolError> {
    let started = Instant::now();
    let policy = RetryPolicy::new(max_retries);

    let liveness = policy.run(|| async { client.health().await }).await;
    let readiness = policy.run(|| async { client.ready().await }).await;
    let failure = liveness
        .as_ref()
        .err()
        .or(readiness.as_ref().err())
        .map(|error| ToolError::from_upstream(error));

    let status = match liveness.as_ref() {
        Ok(()) => 200,
        Err(error) => match &**error {
            Error::Api { status, .. } | Error::UnexpectedStatus { status, .. } => *status,
            _ => 0,
        },
    };
    audit
        .append(&AuditEvent {
            label,
            tool: "planner_health",
            outcome: if failure.is_some() { "error" } else { "ok" },
            status,
            duration_ms: started.elapsed().as_millis() as u64,
        })
        .map_err(|_| ToolError::audit_failed())?;

    match failure {
        Some(error) => Err(error),
        None => Ok(frame_health(&json!({
            "liveness": "ok",
            "readiness": "ok"
        }))),
    }
}
