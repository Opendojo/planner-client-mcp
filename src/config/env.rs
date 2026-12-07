//! Environment parsing and validation for the MCP bridge.

use std::collections::HashMap;
use std::path::PathBuf;

use thiserror::Error;

const DEFAULT_BASE_URL: &str = "http://127.0.0.1:8080";
const DEFAULT_AUDIT_FILE: &str = "./data/audit.jsonl";
const MAX_LABEL_LEN: usize = 64;
const MAX_RETRIES: u8 = 2;

/// Declared intent; `write` implies `read` (same as the upstream API).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Lookups only; write tools must not be registered.
    Read,
    /// Reads and writes; still requires a write-scoped upstream key.
    Write,
}

impl Scope {
    /// Canonical lowercase token.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
        }
    }

    /// Whether write tools may be registered.
    pub fn permits_writes(self) -> bool {
        matches!(self, Self::Write)
    }
}

/// Validated process configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Upstream base URL; plaintext is confined to loopback targets.
    pub base_url: String,
    /// Tool-registration scope.
    pub scope: Scope,
    /// Non-secret credential label recorded in audit lines.
    pub key_label: String,
    /// Source for the Bearer credential; the value never lives here.
    pub key_file: Option<PathBuf>,
    /// PEM CA for a self-signed local upstream; no insecure fallback.
    pub ca_file: Option<PathBuf>,
    /// Per-request timeout in milliseconds.
    pub timeout_ms: u64,
    /// Maximum number of retries for a single tool call.
    pub max_retries: u8,
    /// Append-only audit log path.
    pub audit_file: PathBuf,
    /// Structured log filter.
    pub log_filter: String,
}

/// Configuration validation failure. Never contains a credential value.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigError {
    /// A named variable had an unusable value.
    #[error("invalid {name}: {value}")]
    InvalidValue {
        /// Environment variable name.
        name: &'static str,
        /// Rejected value (never a credential).
        value: String,
    },
    /// A non-loopback plaintext URL would expose the Bearer key.
    #[error("non-loopback base URL must use https")]
    InsecureBaseUrl,
    /// URL userinfo could smuggle a secret into logs.
    #[error("base URL must not contain userinfo")]
    BaseUrlUserInfo,
}

impl Config {
    /// Parse the real process environment.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_vars(std::env::vars())
    }

    /// Parse from an injected iterator, so tests need no process environment.
    pub fn from_vars<I, K, V>(vars: I) -> Result<Self, ConfigError>
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let map: HashMap<String, String> = vars
            .into_iter()
            .map(|(key, value)| (key.as_ref().to_owned(), value.as_ref().to_owned()))
            .collect();
        let get = |name: &str| map.get(name).cloned();

        Ok(Self {
            base_url: parse_base_url(get("PLANNER_BASE_URL"))?,
            scope: parse_scope(get("PLANNER_SCOPE"))?,
            key_label: parse_label(get("PLANNER_KEY_LABEL"))?,
            key_file: optional_path(get("PLANNER_KEY_FILE")),
            ca_file: optional_path(get("PLANNER_CA_FILE")),
            timeout_ms: parse_number("PLANNER_TIMEOUT_MS", get("PLANNER_TIMEOUT_MS"), 10_000)?,
            max_retries: parse_retries(get("PLANNER_MAX_RETRIES"))?,
            audit_file: get("PLANNER_AUDIT_FILE")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(DEFAULT_AUDIT_FILE)),
            log_filter: get("RUST_LOG")
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "info".to_owned()),
        })
    }
}

fn invalid(name: &'static str, value: &str) -> ConfigError {
    ConfigError::InvalidValue {
        name,
        value: value.to_owned(),
    }
}

fn optional_path(value: Option<String>) -> Option<PathBuf> {
    value
        .map(|raw| raw.trim().to_owned())
        .filter(|raw| !raw.is_empty())
        .map(PathBuf::from)
}

fn parse_base_url(value: Option<String>) -> Result<String, ConfigError> {
    let raw = value.unwrap_or_else(|| DEFAULT_BASE_URL.to_owned());
    let trimmed = raw.trim().trim_end_matches('/');
    let (scheme, rest) = trimmed
        .split_once("://")
        .ok_or_else(|| invalid("PLANNER_BASE_URL", &raw))?;
    if !matches!(scheme, "http" | "https") || rest.is_empty() {
        return Err(invalid("PLANNER_BASE_URL", &raw));
    }
    let authority = rest.split('/').next().unwrap_or(rest);
    if authority.contains('@') {
        return Err(ConfigError::BaseUrlUserInfo);
    }
    let host = authority_host(authority);
    if scheme == "http" && !is_loopback(host) {
        return Err(ConfigError::InsecureBaseUrl);
    }
    Ok(trimmed.to_owned())
}

fn authority_host(authority: &str) -> &str {
    if let Some(after_bracket) = authority.strip_prefix('[') {
        after_bracket
            .split_once(']')
            .map_or(after_bracket, |(host, _)| host)
    } else {
        authority
            .split_once(':')
            .map_or(authority, |(host, _)| host)
    }
}

fn is_loopback(host: &str) -> bool {
    matches!(
        host.to_ascii_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "::1"
    )
}

fn parse_scope(value: Option<String>) -> Result<Scope, ConfigError> {
    match value
        .as_deref()
        .unwrap_or("read")
        .to_ascii_lowercase()
        .as_str()
    {
        "read" => Ok(Scope::Read),
        "write" => Ok(Scope::Write),
        _ => Err(invalid("PLANNER_SCOPE", value.as_deref().unwrap_or(""))),
    }
}

fn parse_label(value: Option<String>) -> Result<String, ConfigError> {
    let label = value.unwrap_or_else(|| "local-agent".to_owned());
    if label.is_empty()
        || label.len() > MAX_LABEL_LEN
        || label.chars().any(char::is_control)
        || label.to_ascii_lowercase().starts_with("planner_")
    {
        return Err(invalid("PLANNER_KEY_LABEL", &label));
    }
    Ok(label)
}

fn parse_number(
    name: &'static str,
    value: Option<String>,
    default: u64,
) -> Result<u64, ConfigError> {
    match value {
        None => Ok(default),
        Some(raw) => match raw.parse::<u64>() {
            Ok(number) if number > 0 => Ok(number),
            _ => Err(invalid(name, &raw)),
        },
    }
}

fn parse_retries(value: Option<String>) -> Result<u8, ConfigError> {
    match value {
        None => Ok(MAX_RETRIES),
        Some(raw) => match raw.parse::<u8>() {
            Ok(number) if number <= MAX_RETRIES => Ok(number),
            _ => Err(invalid("PLANNER_MAX_RETRIES", &raw)),
        },
    }
}
