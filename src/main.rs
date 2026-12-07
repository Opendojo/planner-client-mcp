//! Composition root: CLI, configuration, client construction and injection.

use std::process::ExitCode;
use std::time::Duration;

use planner_client_mcp::client::{Client, Error as UpstreamError, ReqwestTransport};
use planner_client_mcp::config::{Config, ConfigError, Credential, CredentialError};
use planner_client_mcp::mcp::Server;
use thiserror::Error;

#[derive(Debug, Error)]
enum StartupError {
    #[error("configuration: {0}")]
    Config(#[from] ConfigError),
    #[error("credential: {0}")]
    Credential(#[from] CredentialError),
    #[error("upstream client: {0}")]
    Upstream(Box<UpstreamError>),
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

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("planner-client-mcp: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), StartupError> {
    match std::env::args().nth(1).as_deref() {
        Some("--version") | Some("-V") => {
            println!("planner-client-mcp {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("doctor") => return doctor(),
        Some(other) => return Err(StartupError::UnknownArgument(other.to_owned())),
        None => {}
    }

    let config = Config::from_env()?;
    let credential = Credential::from_env_and_config(&config)?;
    let client = build_client(&config, &credential)?;
    let _server = Server::new(client);

    eprintln!("planner-client-mcp: G0 wiring complete; stdio tools arrive in G2");
    Ok(())
}

fn build_client(
    config: &Config,
    credential: &Credential,
) -> Result<Client<ReqwestTransport>, Box<UpstreamError>> {
    let mut builder = Client::builder(config.base_url.clone(), credential.as_str())
        .map_err(Box::new)?
        .timeout(Duration::from_millis(config.timeout_ms));
    if let Some(ca_file) = config.ca_file.as_deref() {
        builder = builder.ca_file(ca_file).map_err(Box::new)?;
    }
    builder.build().map_err(Box::new)
}

fn doctor() -> Result<(), StartupError> {
    let config = Config::from_env()?;
    let credential = Credential::from_env_and_config(&config)?;
    println!(
        "config: ok ({} scope), credential: present ({})",
        config.scope.as_str(),
        {
            let _ = credential.as_str();
            config.key_label
        }
    );
    println!("upstream probe: arrives in G3");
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
