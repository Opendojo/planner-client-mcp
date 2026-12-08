use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use planner_client_mcp::config::{Config, Credential, CredentialError, McpTransport, Scope};

fn vars(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

#[test]
fn defaults_are_read_only_loopback_with_bounded_retries() {
    let config = Config::from_vars(vars(&[])).expect("defaults");
    assert_eq!(config.base_url, "http://127.0.0.1:8080");
    assert_eq!(config.scope, Scope::Read);
    assert_eq!(config.key_label, "local-agent");
    assert_eq!(config.timeout_ms, 10_000);
    assert_eq!(config.max_retries, 2);
    assert_eq!(config.audit_file.to_string_lossy(), "./data/audit.jsonl");
    assert_eq!(config.log_filter, "info");
    assert!(config.key_file.is_none());
    assert!(config.ca_file.is_none());
}

#[test]
fn overrides_are_parsed() {
    let config = Config::from_vars(vars(&[
        ("PLANNER_BASE_URL", "https://planner.example/"),
        ("PLANNER_SCOPE", "write"),
        ("PLANNER_KEY_FILE", "/etc/planner/key"),
        ("PLANNER_KEY_LABEL", "agent-1"),
        ("PLANNER_CA_FILE", "/etc/planner/ca.pem"),
        ("PLANNER_TIMEOUT_MS", "2500"),
        ("PLANNER_MAX_RETRIES", "1"),
        ("PLANNER_AUDIT_FILE", "/var/log/planner/audit.jsonl"),
        ("RUST_LOG", "debug"),
    ]))
    .expect("overrides");
    assert_eq!(config.base_url, "https://planner.example");
    assert_eq!(config.scope, Scope::Write);
    assert_eq!(
        config.key_file,
        Some(Path::new("/etc/planner/key").to_path_buf())
    );
    assert_eq!(config.key_label, "agent-1");
    assert_eq!(
        config.ca_file,
        Some(Path::new("/etc/planner/ca.pem").to_path_buf())
    );
    assert_eq!(config.timeout_ms, 2_500);
    assert_eq!(config.max_retries, 1);
    assert_eq!(config.log_filter, "debug");
}

#[test]
fn plaintext_non_loopback_and_userinfo_urls_are_rejected() {
    let insecure = vars(&[("PLANNER_BASE_URL", "http://planner.example")]);
    assert!(Config::from_vars(insecure).is_err());

    let userinfo = vars(&[("PLANNER_BASE_URL", "https://user:pw@planner.example")]);
    assert!(Config::from_vars(userinfo).is_err());

    let loopback = vars(&[("PLANNER_BASE_URL", "http://[::1]:8080")]);
    assert!(Config::from_vars(loopback).is_ok());
}

#[test]
fn invalid_scope_label_and_numbers_are_rejected() {
    for bad in [
        ("PLANNER_SCOPE", "admin"),
        ("PLANNER_KEY_LABEL", "planner_secret"),
        ("PLANNER_TIMEOUT_MS", "0"),
        ("PLANNER_MAX_RETRIES", "3"),
    ] {
        assert!(
            Config::from_vars(vars(&[bad])).is_err(),
            "{bad:?} should fail"
        );
    }
}

#[test]
fn mcp_transport_defaults_to_stdio_with_loopback_http_options() {
    let config = Config::from_vars(vars(&[])).expect("defaults");
    assert_eq!(config.mcp_transport, McpTransport::Stdio);
    assert_eq!(config.mcp_addr.to_string(), "127.0.0.1:8081");
    assert!(
        config
            .mcp_allowed_hosts
            .iter()
            .any(|host| host == "127.0.0.1")
    );
    assert!(config.mcp_allowed_origins.is_empty());
}

#[test]
fn mcp_transport_parses_http_and_rejects_non_loopback_binds() {
    let config = Config::from_vars(vars(&[
        ("PLANNER_MCP_TRANSPORT", "http"),
        ("PLANNER_MCP_ADDR", "127.0.0.1:9000"),
        (
            "PLANNER_MCP_ALLOWED_ORIGINS",
            "http://localhost:*,http://127.0.0.1:9000",
        ),
    ]))
    .expect("http config");
    assert_eq!(config.mcp_transport, McpTransport::Http);
    assert_eq!(config.mcp_addr.to_string(), "127.0.0.1:9000");
    assert_eq!(config.mcp_allowed_origins.len(), 2);

    for addr in ["0.0.0.0:9000", "192.168.1.10:9000", "not-an-address"] {
        let bad = vars(&[
            ("PLANNER_MCP_TRANSPORT", "http"),
            ("PLANNER_MCP_ADDR", addr),
        ]);
        assert!(Config::from_vars(bad).is_err(), "{addr} should be rejected");
    }

    let bad_origin = vars(&[("PLANNER_MCP_ALLOWED_ORIGINS", "https://planner.example")]);
    assert!(Config::from_vars(bad_origin).is_err());
}

#[test]
fn credential_prefers_env_then_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("key");
    let mut file = std::fs::File::create(&path).expect("create key file");
    file.write_all(b"planner_from_file\n")
        .expect("write key file");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("chmod");

    let no_env = |_name: &str| None;
    let from_file = Credential::load(no_env, Some(&path)).expect("file credential");
    assert_eq!(from_file.as_str(), "planner_from_file");

    let with_env = |name: &str| (name == "PLANNER_API_KEY").then(|| "planner_from_env".to_string());
    let from_env = Credential::load(with_env, Some(&path)).expect("env credential");
    assert_eq!(from_env.as_str(), "planner_from_env");
}

#[test]
fn key_file_must_be_private_and_key_must_be_present() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("key");
    std::fs::write(&path, b"planner_secret\n").expect("write key file");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("chmod");

    let no_env = |_name: &str| None;
    assert!(matches!(
        Credential::load(no_env, Some(&path)),
        Err(CredentialError::InsecureFileMode(_))
    ));

    let missing = dir.path().join("absent");
    assert!(matches!(
        Credential::load(no_env, Some(&missing)),
        Err(CredentialError::Io(_))
    ));
    assert!(matches!(
        Credential::load(no_env, None),
        Err(CredentialError::NotFound)
    ));
}

#[test]
fn credential_debug_never_contains_the_key() {
    let get = |name: &str| (name == "PLANNER_API_KEY").then(|| "planner_test_secret".to_string());
    let credential = Credential::load(get, None).expect("credential");
    let debug = format!("{credential:?}");
    assert!(!debug.contains("planner_test_secret"));
    assert!(debug.contains("<redacted>"));
}
