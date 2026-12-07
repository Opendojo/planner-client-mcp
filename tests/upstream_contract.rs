use std::sync::{Arc, Mutex};
use std::time::Duration;

use planner_client_mcp::client::{
    Client, ErrorKind, Method, Request, Response, Transport, TransportError,
};
use planner_client_mcp::domain::{
    ETag, ListOptions, Sort, TaskDraft, TaskId, TaskPatch, TaskStatus,
};

const BASE_URL: &str = "https://planner.example";
const ID: &str = "019963f0-1e4a-7d6b-8c12-2f5b6b7a9c01";
const KEY: &str = "planner_test_key";
const MEDIA_TYPE: &str = "application/vnd.api+json";

#[derive(Clone, Debug)]
struct FakeTransport {
    requests: Arc<Mutex<Vec<Request>>>,
    reply: Arc<Mutex<Response>>,
}

impl FakeTransport {
    fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        let body = body.into();
        Self {
            requests: Arc::new(Mutex::new(Vec::new())),
            reply: Arc::new(Mutex::new(Response {
                status,
                headers: vec![("Content-Type".to_owned(), MEDIA_TYPE.to_owned())],
                body,
            })),
        }
    }

    fn with_header(self, name: &str, value: &str) -> Self {
        self.reply
            .lock()
            .expect("lock")
            .headers
            .push((name.to_owned(), value.to_owned()));
        self
    }

    fn sent(&self) -> Vec<Request> {
        self.requests.lock().expect("lock").clone()
    }
}

impl Transport for FakeTransport {
    async fn send(&self, request: Request) -> Result<Response, TransportError> {
        self.requests.lock().expect("lock").push(request);
        Ok(self.reply.lock().expect("lock").clone())
    }
}

fn client(transport: &FakeTransport) -> Client<FakeTransport> {
    Client::new(transport.clone(), BASE_URL, KEY).expect("client")
}

fn header<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

fn task_body(version: u64) -> String {
    format!(
        r#"{{"data":{{"type":"tasks","id":"{ID}","attributes":{{"title":"Report","status":"PENDING","priority":5,"version":{version},"created_at":"2026-12-08T00:00:00Z","updated_at":"2026-12-08T00:00:00Z"}}}}}}"#
    )
}

fn id() -> TaskId {
    TaskId::parse(ID).expect("task id")
}

#[tokio::test]
async fn get_task_sends_exact_headers_and_derives_etag() {
    let transport = FakeTransport::new(200, task_body(3));
    let task = client(&transport).get_task(&id()).await.expect("task");

    let request = &transport.sent()[0];
    assert_eq!(request.method, Method::Get);
    assert_eq!(request.url, format!("{BASE_URL}/api/v1/tasks/{ID}"));
    assert_eq!(header(request, "accept"), Some(MEDIA_TYPE));
    assert_eq!(
        header(request, "authorization"),
        Some("Bearer planner_test_key")
    );
    assert!(header(request, "content-type").is_none());
    assert!(header(request, "if-match").is_none());
    assert_eq!(task.etag().as_str(), "\"v3\"");
    assert!(!format!("{task:?}").contains(KEY));
}

#[tokio::test]
async fn probes_are_unauthenticated() {
    let transport = FakeTransport::new(200, Vec::new());
    let client = client(&transport);
    client.health().await.expect("health");
    client.ready().await.expect("ready");

    for request in transport.sent() {
        assert!(header(&request, "authorization").is_none());
    }
}

#[tokio::test]
async fn create_and_patch_use_exact_jsonapi_envelopes() {
    let transport = FakeTransport::new(201, task_body(1));
    let draft = TaskDraft::new("Report")
        .priority(1)
        .status(TaskStatus::NeedsAction);
    client(&transport)
        .create_task(&draft)
        .await
        .expect("create");

    let create = &transport.sent()[0];
    assert_eq!(create.method, Method::Post);
    assert_eq!(create.url, format!("{BASE_URL}/api/v1/tasks"));
    assert_eq!(header(create, "content-type"), Some(MEDIA_TYPE));
    assert!(header(create, "if-match").is_none());
    let body: serde_json::Value =
        serde_json::from_slice(create.body.as_ref().expect("body")).expect("json");
    assert_eq!(body["data"]["type"], "tasks");
    assert!(body["data"].get("id").is_none());
    assert_eq!(body["data"]["attributes"]["title"], "Report");
    assert_eq!(body["data"]["attributes"]["status"], "NEEDS-ACTION");
    assert_eq!(body["data"]["attributes"]["priority"], 1);
    assert!(body["data"]["attributes"].get("description").is_none());

    let patch = TaskPatch::new().status(TaskStatus::InProcess);
    client(&transport)
        .update_task(&id(), &patch, &ETag::from_version(3))
        .await
        .expect("update");
    let update = &transport.sent()[1];
    assert_eq!(update.method, Method::Patch);
    assert_eq!(update.url, format!("{BASE_URL}/api/v1/tasks/{ID}"));
    assert_eq!(header(update, "content-type"), Some(MEDIA_TYPE));
    assert_eq!(header(update, "if-match"), Some("\"v3\""));
    let body: serde_json::Value =
        serde_json::from_slice(update.body.as_ref().expect("body")).expect("json");
    assert_eq!(body["data"]["type"], "tasks");
    assert_eq!(body["data"]["id"], ID);
    assert_eq!(body["data"]["attributes"]["status"], "IN-PROCESS");
    assert_eq!(
        body["data"]["attributes"]
            .as_object()
            .expect("object")
            .len(),
        1
    );
}

#[tokio::test]
async fn list_uses_literal_bracket_query_keys() {
    let transport = FakeTransport::new(
        200,
        "{\"data\":[],\"meta\":{\"total\":0,\"page\":1,\"page_size\":25}}",
    );
    client(&transport)
        .list_tasks(
            &ListOptions::default()
                .status(TaskStatus::InProcess)
                .assignee("alice")
                .sort(Sort::NewestFirst)
                .page(2, 25),
        )
        .await
        .expect("list");

    assert_eq!(
        transport.sent()[0].url,
        format!(
            "{BASE_URL}/api/v1/tasks?status=IN-PROCESS&assignee=alice&sort=-created_at&page[number]=2&page[size]=25"
        )
    );
}

#[tokio::test]
async fn delete_carries_if_match_and_no_body() {
    let transport = FakeTransport::new(204, Vec::new());
    client(&transport)
        .delete_task(&id(), &ETag::from_version(7))
        .await
        .expect("delete");

    let request = &transport.sent()[0];
    assert_eq!(request.method, Method::Delete);
    assert_eq!(header(request, "if-match"), Some("\"v7\""));
    assert!(request.body.is_none());
}

#[tokio::test]
async fn numeric_problems_and_retry_after_are_parsed_without_leaking_the_key() {
    let problem = r#"{"errors":[{"type":"https://planner.example/errors/rate","title":"Slow down","status":429,"detail":"Rate limit exceeded","instance":"/api/v1/tasks"}]}"#;
    let transport = FakeTransport::new(429, problem).with_header("Retry-After", "2");
    let error = client(&transport)
        .list_tasks(&ListOptions::default())
        .await
        .expect_err("rate limited");

    assert_eq!(error.kind(), Some(ErrorKind::TooManyRequests));
    assert_eq!(error.retry_after(), Some(Duration::from_secs(2)));
    assert!(error.is_retryable());
    assert!(!error.to_string().contains(KEY));

    let stale = FakeTransport::new(412, "{\"errors\":[{\"status\":412,\"detail\":\"stale\"}]}");
    let error = client(&stale)
        .get_task(&id())
        .await
        .expect_err("stale etag");
    assert_eq!(error.kind(), Some(ErrorKind::PreconditionFailed));
    assert!(!error.is_retryable());

    let unavailable = FakeTransport::new(503, Vec::new());
    let error = client(&unavailable)
        .get_task(&id())
        .await
        .expect_err("unavailable");
    assert!(error.is_upstream_unavailable());
    assert!(error.is_retryable());
    assert!(!error.is_tls_error());
}

#[test]
fn vendored_openapi_matches_the_upstream_artifact() {
    let here = concat!(env!("CARGO_MANIFEST_DIR"), "/openapi/planner.openapi.yaml");
    let upstream = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../planner-server/openapi/planner.openapi.yaml"
    );
    let vendored = std::fs::read(here).expect("vendored spec");
    let source = std::fs::read(upstream).expect("upstream spec");
    assert_eq!(
        vendored, source,
        "vendored OpenAPI drifted from planner-server"
    );
}
