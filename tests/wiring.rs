use planner_client_mcp::client::{Client, Request, Response, Transport, TransportError};
use planner_client_mcp::config::Config;
use planner_client_mcp::domain::{ETag, TaskStatus};
use planner_client_mcp::mcp::Server;

#[derive(Debug)]
struct FakeTransport;

impl Transport for FakeTransport {
    async fn send(&self, _request: Request) -> Result<Response, TransportError> {
        Ok(Response {
            status: 200,
            headers: Vec::new(),
            body: Vec::new(),
        })
    }
}

#[test]
fn facades_expose_the_library_model() {
    assert_eq!(TaskStatus::InProcess.as_token(), "IN-PROCESS");
    assert_eq!(ETag::from_version(3).as_str(), "\"v3\"");
    assert!(Config::from_vars(Vec::<(String, String)>::new()).is_ok());
}

#[test]
fn the_client_is_injected_without_exposing_the_key() {
    let client = Client::new(
        FakeTransport,
        "http://127.0.0.1:8080",
        "planner_test_secret",
    )
    .expect("client");
    let server = Server::new(client);

    let debug = format!("{server:?}");
    assert!(!debug.contains("planner_test_secret"));
    assert!(debug.contains("<redacted>"));
}
