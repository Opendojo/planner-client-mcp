//! Bearer credential loading: env first, then a private key file.
//!
//! The value is wrapped in [`Credential`] whose `Debug` is always redacted.
//! Only the composition root may pass it to the upstream client builder.

use std::fmt;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use thiserror::Error;

use super::env::Config;

const ENV_KEY: &str = "PLANNER_API_KEY";

/// Credential loading failure; never includes the key value.
#[derive(Debug, Error)]
pub enum CredentialError {
    /// Neither the environment nor a key file provided a credential.
    #[error("no credential configured")]
    NotFound,
    /// The value was blank or contained control characters.
    #[error("credential must be non-blank and free of control characters")]
    InvalidKey,
    /// The key file was readable by group or others.
    #[cfg(unix)]
    #[error("credential file mode {0:o} is too permissive; require 0600")]
    InsecureFileMode(u32),
    /// Reading the credential file failed.
    #[error("credential I/O failed: {0}")]
    Io(#[from] std::io::Error),
}

/// A Bearer credential loaded once at startup.
pub struct Credential(String);

impl fmt::Debug for Credential {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Credential(<redacted>)")
    }
}

impl Credential {
    /// Load using the real environment and the configured key file.
    pub fn from_env_and_config(config: &Config) -> Result<Self, CredentialError> {
        Self::load(|name| std::env::var(name).ok(), config.key_file.as_deref())
    }

    /// Load from an injected env getter, falling back to a `0600` key file.
    pub fn load<F>(get: F, key_file: Option<&Path>) -> Result<Self, CredentialError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let raw = match get(ENV_KEY).filter(|value| !value.trim().is_empty()) {
            Some(value) => value,
            None => match key_file {
                Some(path) => read_key_file(path)?,
                None => return Err(CredentialError::NotFound),
            },
        };
        let trimmed = raw.trim().to_owned();
        if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
            return Err(CredentialError::InvalidKey);
        }
        Ok(Self(trimmed))
    }

    /// The plaintext, for the composition root only. Never log or surface it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn read_key_file(path: &Path) -> Result<String, CredentialError> {
    #[cfg(unix)]
    {
        let mode = fs::metadata(path)?.mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(CredentialError::InsecureFileMode(mode));
        }
    }
    Ok(fs::read_to_string(path)?)
}
