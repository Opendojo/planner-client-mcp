//! Stable, safe MCP tool errors (AGENTS.md §9).
//!
//! Mapping uses the library's typed `ErrorKind` and predicates only. Raw
//! problem detail, response headers and transport driver messages never
//! reach the AI.

use crate::client::{Error, ErrorKind};
use crate::domain::TaskStatus;

/// A tool error with a stable code and an AI-facing hint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolError {
    /// Stable code from the §9 mapping table.
    pub code: &'static str,
    /// Safe hint; never contains upstream body text or the credential.
    pub hint: String,
}

impl ToolError {
    /// A failed audit append; the tool call must fail (ADR-0007).
    pub fn audit_failed() -> Self {
        Self::tool(
            "audit_write_failed",
            "the local audit log could not be written; retry the call",
        )
    }

    /// Local schema/validation failure; name the offending field.
    pub fn invalid_arguments(field: &str) -> Self {
        Self {
            code: "invalid_arguments",
            hint: format!("check the {field} argument; unknown fields are rejected"),
        }
    }

    /// Map a library error onto a stable tool error.
    pub fn from_upstream(error: &Error) -> Self {
        if error.is_tls_error() {
            return Self::tool(
                "tls_error",
                "check PLANNER_CA_FILE; certificate verification stays on",
            );
        }
        if error.is_upstream_unavailable() {
            return Self::tool(
                "upstream_unavailable",
                "planner-server is unavailable; retry later",
            );
        }
        match error {
            Error::Validation(_) => Self::invalid_arguments("title"),
            Error::Config(_) | Error::Decode(_) => Self::tool(
                "client_contract",
                "this client could not process the response",
            ),
            Error::InvalidTaskId(_) => Self::invalid_arguments("id"),
            Error::UnexpectedStatus { status, .. } if *status == 429 => Self::rate_limited(error),
            Error::UnexpectedStatus { .. } => Self::tool(
                "client_contract",
                "unexpected upstream response; report a bug",
            ),
            Error::Api { kind, .. } => match kind {
                ErrorKind::BadRequest => Self::tool(
                    "invalid_request",
                    "check arguments; unknown fields are rejected",
                ),
                ErrorKind::Unauthorized => Self::tool(
                    "upstream_auth",
                    "credential invalid or revoked — ask the operator",
                ),
                ErrorKind::Forbidden => {
                    Self::tool("upstream_forbidden", "key lacks the required scope")
                }
                ErrorKind::NotFound => {
                    Self::tool("task_not_found", "re-list tasks to get a valid id")
                }
                ErrorKind::Conflict => Self::tool("illegal_transition", &legal_transitions()),
                ErrorKind::PreconditionFailed => Self::tool(
                    "stale_etag",
                    "call planner_get_task, then retry with the fresh ETag",
                ),
                ErrorKind::UnsupportedMediaType => {
                    Self::tool("client_contract", "wrong media type — report a bug")
                }
                ErrorKind::TooManyRequests => Self::rate_limited(error),
                ErrorKind::Internal | ErrorKind::NotImplemented => Self::tool(
                    "upstream_unavailable",
                    "planner-server is unavailable; retry later",
                ),
            },
            Error::Transport(_) => Self::tool(
                "upstream_unavailable",
                "planner-server is unavailable; retry later",
            ),
        }
    }

    fn tool(code: &'static str, hint: &str) -> Self {
        Self {
            code,
            hint: hint.to_owned(),
        }
    }

    fn rate_limited(error: &Error) -> Self {
        match error.retry_after_secs() {
            Some(seconds) => Self::tool(
                "rate_limited",
                &format!("rate limited; retry after {seconds} seconds"),
            ),
            None => Self::tool("rate_limited", "rate limited; retry shortly"),
        }
    }
}

fn legal_transitions() -> String {
    let mut edges = Vec::new();
    for from in TaskStatus::all() {
        for to in TaskStatus::all() {
            if from.can_transition_to(to) {
                edges.push(format!("{} → {}", from.as_token(), to.as_token()));
            }
        }
    }
    format!("legal transitions: {}", edges.join(", "))
}
