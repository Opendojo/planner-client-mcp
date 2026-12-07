//! Append-only, redacted audit log (a leaf module).
//!
//! Each line records a label, tool, outcome, HTTP status and duration only —
//! never a credential or task free text. A failed append fails the tool call.

use std::fs::{self, OpenOptions};
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde::Serialize;
use thiserror::Error;

/// One redacted audit record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuditEvent<'a> {
    /// Non-secret key label from configuration.
    pub label: &'a str,
    /// MCP tool name.
    pub tool: &'a str,
    /// Stable outcome token, e.g. `ok` or a tool error code.
    pub outcome: &'a str,
    /// Upstream HTTP status, if a request was made.
    pub status: u16,
    /// Tool duration in milliseconds.
    pub duration_ms: u64,
}

/// Audit failure; a failed write is propagated to the caller.
#[derive(Debug, Error)]
pub enum AuditError {
    /// A field was empty, contained control characters or looked like a key.
    #[error("audit field {0} is invalid")]
    InvalidField(&'static str),
    /// An existing audit file was group- or world-accessible.
    #[cfg(unix)]
    #[error("audit file mode {0:o} is too permissive; require 0600")]
    InsecureFileMode(u32),
    /// The audit file could not be created or appended.
    #[error("audit I/O failed: {0}")]
    Io(#[from] std::io::Error),
    /// The record could not be serialized.
    #[error("audit serialization failed: {0}")]
    Json(#[from] serde_json::Error),
}

/// Writer for the redacted JSONL audit log.
#[derive(Clone, Debug)]
pub struct AuditWriter {
    path: PathBuf,
}

impl AuditWriter {
    /// Bind a writer to an audit file path; directories are created on append.
    pub fn new(path: impl Into<PathBuf>) -> Result<Self, AuditError> {
        Ok(Self { path: path.into() })
    }

    /// Append one newline-terminated JSON record.
    pub fn append(&self, event: &AuditEvent<'_>) -> Result<(), AuditError> {
        check_field(event.label, "label")?;
        check_field(event.tool, "tool")?;
        check_field(event.outcome, "outcome")?;

        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        #[cfg(unix)]
        if self.path.exists() {
            let mode = fs::metadata(&self.path)?.mode() & 0o777;
            if mode & 0o077 != 0 {
                return Err(AuditError::InsecureFileMode(mode));
            }
        }

        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options.open(&self.path)?;

        let mut line = serde_json::to_vec(event)?;
        line.push(b'\n');
        file.write_all(&line)?;
        Ok(())
    }

    /// Path of the bound audit file.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn check_field(value: &str, name: &'static str) -> Result<(), AuditError> {
    if value.is_empty() || value.chars().any(char::is_control) {
        return Err(AuditError::InvalidField(name));
    }
    if name == "label" && value.to_ascii_lowercase().starts_with("planner_") {
        return Err(AuditError::InvalidField(name));
    }
    Ok(())
}
