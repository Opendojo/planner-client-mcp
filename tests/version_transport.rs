use planner_client_mcp::client::version_transport::VersionTransport;
use planner_client_mcp::client::{Method, Request, Response, Transport, TransportError};

#[derive(Clone, Debug)]
struct FakeTransport {
    etag: Option<&'static str>,
    body: String,
}

impl Transport for FakeTransport {
    async fn send(&self, _request: Request) -> Result<Response, TransportError> {
        let mut headers = vec![(
            "Content-Type".to_owned(),
            "application/vnd.api+json".to_owned(),
        )];
        if let Some(etag) = self.etag {
            headers.push(("ETag".to_owned(), etag.to_owned()));
        }
        Ok(Response {
            status: 200,
            headers,
            body: self.body.clone().into_bytes(),
        })
    }
}

fn request() -> Request {
    Request {
        method: Method::Get,
        url: "https://planner.example/api/v1/tasks".to_owned(),
        headers: Vec::new(),
        body: None,
    }
}

#[tokio::test]
async fn injects_version_from_the_etag_header() {
    let body = r#"{"data":{"type":"tasks","id":"x","attributes":{"title":"t"}}}"#;
    let transport = VersionTransport::new(FakeTransport {
        etag: Some("\"v7\""),
        body: body.to_owned(),
    });
    let response = transport.send(request()).await.expect("response");
    let value: serde_json::Value = serde_json::from_slice(&response.body).expect("json");
    assert_eq!(value["data"]["attributes"]["version"], 7);
    assert_eq!(value["data"]["attributes"]["title"], "t");
}

#[tokio::test]
async fn leaves_responses_without_etag_or_existing_version_alone() {
    let body = r#"{"data":[{"type":"tasks","id":"x","attributes":{"version":3}}]}"#;
    let transport = VersionTransport::new(FakeTransport {
        etag: None,
        body: body.to_owned(),
    });
    let response = transport.send(request()).await.expect("response");
    assert_eq!(response.body, body.as_bytes());

    let transport = VersionTransport::new(FakeTransport {
        etag: Some("\"v9\""),
        body: body.to_owned(),
    });
    let response = transport.send(request()).await.expect("response");
    let value: serde_json::Value = serde_json::from_slice(&response.body).expect("json");
    assert_eq!(value["data"][0]["attributes"]["version"], 3);
}
