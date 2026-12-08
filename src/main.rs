//! Composition root: CLI, configuration, client construction and transport wiring.

use std::process::ExitCode;
use std::time::Duration;

use planner_client_mcp::audit::{AuditError, AuditWriter};
use planner_client_mcp::client::version_transport::VersionTransport;
use planner_client_mcp::client::{Client, Error as UpstreamError, ReqwestTransport};
use planner_client_mcp::config::{Config, ConfigError, Credential, CredentialError, McpTransport};
use planner_client_mcp::mcp::Server;
use planner_client_mcp::mcp::transport::{ServeError, TransportConfig};
use thiserror::Error;

#[derive(Debug, Error)]
enum StartupError {
    #[error("configuration: {0}")]
    Config(#[from] ConfigError),
    #[error("credential: {0}")]
    Credential(#[from] CredentialError),
    #[error("audit: {0}")]
    Audit(#[from] AuditError),
    #[error("upstream client: {0}")]
    Upstream(Box<UpstreamError>),
    #[error("MCP transport: {0}")]
    Serve(#[from] ServeError),
    #[error("unknown argument: {0}")]
    UnknownArgument(String),
}

impl From<UpstreamError> for StartupError {
    fn from(error: UpstreamError) -> Self {
        Self::Upstream(Box::new(error))
    }
}

impl From<Box<UpstreamError>> for StartupError {
    fn from(error: Box<UpstreamError>) -> Self {
        Self::Upstream(error)
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("planner-client-mcp: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), StartupError> {
    match std::env::args().nth(1).as_deref() {
        Some("--version") | Some("-V") => {
            println!("planner-client-mcp {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("doctor") => return doctor().await,
        Some(other) => return Err(StartupError::UnknownArgument(other.to_owned())),
        None => {}
    }

    let config = Config::from_env()?;
    planner_client_mcp::logging::init(&config.log_filter);
    let credential = Credential::from_env_and_config(&config)?;
    let client = build_client(&config, &credential)?;
    let audit = AuditWriter::new(&config.audit_file)?;
    let transport = match config.mcp_transport {
        McpTransport::Stdio => TransportConfig::Stdio,
        McpTransport::Http => TransportConfig::Http {
            addr: config.mcp_addr,
            allowed_hosts: config.mcp_allowed_hosts.clone(),
            allowed_origins: config.mcp_allowed_origins.clone(),
        },
    };
    let server = Server::new(client, config, audit);

    planner_client_mcp::mcp::transport::serve(server, transport).await?;
    Ok(())
}

fn build_client(
    config: &Config,
    credential: &Credential,
) -> Result<Client<VersionTransport<ReqwestTransport>>, Box<UpstreamError>> {
    let mut builder = reqwest::Client::builder().timeout(Duration::from_millis(config.timeout_ms));
    if let Some(ca_file) = config.ca_file.as_deref() {
        let pem = std::fs::read(ca_file).map_err(|error| {
            Box::new(UpstreamError::Config(format!(
                "cannot read CA file: {error}"
            )))
        })?;
        let certificate = reqwest::Certificate::from_pem(&pem).map_err(|error| {
            Box::new(UpstreamError::Config(format!(
                "invalid CA certificate: {error}"
            )))
        })?;
        builder = builder.add_root_certificate(certificate);
    }
    let inner = builder
        .build()
        .map_err(|error| Box::new(UpstreamError::Config(error.to_string())))?;
    let transport = VersionTransport::new(ReqwestTransport::with_client(inner));
    Client::new(transport, config.base_url.clone(), credential.as_str()).map_err(Box::new)
}

async fn doctor() -> Result<(), StartupError> {
    let config = Config::from_env()?;
    let credential = Credential::from_env_and_config(&config)?;
    let client = build_client(&config, &credential)?;
    client.ready().await?;
    println!(
        "config: ok ({} scope), credential: present ({}), upstream: ready",
        config.scope.as_str(),
        config.key_label
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config_with_ca(path: &str) -> Config {
        Config::from_vars([("PLANNER_CA_FILE".to_owned(), path.to_owned())]).expect("config")
    }

    fn credential() -> Credential {
        Credential::load(
            |name| (name == "PLANNER_API_KEY").then(|| "planner_test_secret".to_owned()),
            None,
        )
        .expect("credential")
    }

    #[test]
    fn ca_file_is_trusted_without_weakening_verification() {
        let pem = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../planner-client-rust/tests/fixtures/ca.pem"
        );
        let client = build_client(&config_with_ca(pem), &credential()).expect("client");
        assert!(!format!("{client:?}").contains("planner_test_secret"));
    }

    #[test]
    fn missing_ca_file_is_a_configuration_error() {
        let result = build_client(&config_with_ca("/no/such/ca.pem"), &credential());
        assert!(matches!(result, Err(error) if matches!(*error, UpstreamError::Config(_))));
    }
}
