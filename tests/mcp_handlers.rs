use std::sync::{Arc, Mutex};

use planner_client_mcp::audit::AuditWriter;
use planner_client_mcp::client::{Client, Request, Response, Transport, TransportError};
use planner_client_mcp::config::Config;
use planner_client_mcp::mcp::handlers::{health, tasks};

const ID: &str = "019963f0-1e4a-7d6b-8c12-2f5b6b7a9c01";

#[derive(Clone, Debug)]
struct FakeTransport {
    reply: Arc<Mutex<Response>>,
    requests: Arc<Mutex<Vec<Request>>>,
}

impl FakeTransport {
    fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            reply: Arc::new(Mutex::new(Response {
                status,
                headers: vec![
                    (
                        "Content-Type".to_owned(),
                        "application/vnd.api+json".to_owned(),
                    ),
                    ("ETag".to_owned(), "\"v2\"".to_owned()),
                ],
                body: body.into(),
            })),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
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
    Client::new(
        transport.clone(),
        "https://planner.example",
        "planner_test_key",
    )
    .expect("client")
}

fn task(version: u64) -> serde_json::Value {
    serde_json::json!({
        "data": {
            "type": "tasks",
            "id": ID,
            "attributes": {
                "title": "Report",
                "status": "PENDING",
                "priority": 5,
                "version": version,
                "created_at": "2026-12-08T00:00:00Z",
                "updated_at": "2026-12-08T00:00:00Z"
            }
        }
    })
}

struct Env {
    _dir: tempfile::TempDir,
    audit: AuditWriter,
    config: Config,
}

fn env() -> Env {
    let dir = tempfile::tempdir().expect("tempdir");
    let config =
        Config::from_vars([("PLANNER_MAX_RETRIES".to_owned(), "0".to_owned())]).expect("config");
    let audit = AuditWriter::new(dir.path().join("audit.jsonl")).expect("audit");
    Env {
        _dir: dir,
        audit,
        config,
    }
}

#[tokio::test]
async fn list_with_all_filters_is_framed() {
    let transport = FakeTransport::new(
        200,
        serde_json::json!({
            "data": [task(1)["data"].clone()],
            "meta": {"total": 1, "page": 2, "page_size": 25}
        })
        .to_string(),
    );
    let env = env();
    let framed = tasks::list(
        &client(&transport),
        &env.audit,
        "agent",
        env.config.max_retries,
        tasks::ListArgs {
            status: Some("IN-PROCESS".to_owned()),
            assignee: Some("alice".to_owned()),
            page: Some(2),
            page_size: Some(25),
            sort: Some("-created_at".to_owned()),
        },
    )
    .await
    .expect("list");
    assert!(framed.starts_with("planner.tasks.v1"));
    assert!(framed.contains("\"total\":1"));
    assert!(transport.sent()[0].url.contains("page[number]=2"));
}

#[tokio::test]
async fn get_create_update_delete_and_health_all_succeed() {
    let env = env();
    let get_transport = FakeTransport::new(200, task(2).to_string());
    let framed = tasks::get(
        &client(&get_transport),
        &env.audit,
        "agent",
        env.config.max_retries,
        tasks::GetArgs { id: ID.to_owned() },
    )
    .await
    .expect("get");
    assert!(framed.contains("etag: \"v2\""));

    let create_transport = FakeTransport::new(201, task(1).to_string());
    let framed = tasks::create(
        &client(&create_transport),
        &env.audit,
        "agent",
        env.config.max_retries,
        tasks::CreateArgs {
            title: "Report".to_owned(),
            description: Some("detail".to_owned()),
            assignee: Some("alice".to_owned()),
            due: Some("2026-12-09T00:00:00Z".to_owned()),
            priority: Some(3),
            estimated_duration: Some("PT1H".to_owned()),
            status: Some("NEEDS-ACTION".to_owned()),
            substate: Some("OK".to_owned()),
            reason: Some("none".to_owned()),
        },
    )
    .await
    .expect("create");
    assert!(framed.contains("etag: \"v1\""));

    let update_transport = FakeTransport::new(200, task(2).to_string());
    let framed = tasks::update(
        &client(&update_transport),
        &env.audit,
        "agent",
        env.config.max_retries,
        tasks::UpdateArgs {
            id: ID.to_owned(),
            etag: "\"v1\"".to_owned(),
            title: Some("New title".to_owned()),
            description: Some("new detail".to_owned()),
            assignee: Some("bob".to_owned()),
            due: Some("2026-12-10T00:00:00Z".to_owned()),
            priority: Some(4),
            estimated_duration: Some("PT2H".to_owned()),
            status: Some("IN-PROCESS".to_owned()),
            substate: Some("ERROR".to_owned()),
            reason: Some("blocked".to_owned()),
        },
    )
    .await
    .expect("update");
    assert!(framed.contains("etag: \"v2\""));
    let requests = update_transport.sent();
    let header = requests[0]
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("if-match"))
        .map(|(_, value)| value.clone());
    assert_eq!(header.as_deref(), Some("\"v1\""));

    let delete_transport = FakeTransport::new(204, Vec::new());
    let framed = tasks::delete(
        &client(&delete_transport),
        &env.audit,
        "agent",
        env.config.max_retries,
        tasks::DeleteArgs {
            id: ID.to_owned(),
            etag: "\"v2\"".to_owned(),
        },
    )
    .await
    .expect("delete");
    assert!(framed.starts_with("planner.ack.v1"));

    let health_transport = FakeTransport::new(200, Vec::new());
    let framed = health::health(
        &client(&health_transport),
        &env.audit,
        "agent",
        env.config.max_retries,
    )
    .await
    .expect("health");
    assert!(framed.contains("planner.health.v1"));
}

#[tokio::test]
async fn invalid_arguments_are_rejected_locally() {
    let env = env();
    let transport = FakeTransport::new(200, task(1).to_string());
    let cli = client(&transport);

    assert!(
        tasks::get(
            &cli,
            &env.audit,
            "agent",
            0,
            tasks::GetArgs {
                id: "not-a-uuid".to_owned()
            }
        )
        .await
        .is_err()
    );

    assert!(
        tasks::list(
            &cli,
            &env.audit,
            "agent",
            0,
            tasks::ListArgs {
                status: Some("BOGUS".to_owned()),
                assignee: None,
                page: None,
                page_size: None,
                sort: None,
            }
        )
        .await
        .is_err()
    );

    assert!(
        tasks::update(
            &cli,
            &env.audit,
            "agent",
            0,
            tasks::UpdateArgs {
                id: ID.to_owned(),
                etag: "nope".to_owned(),
                title: None,
                description: None,
                assignee: None,
                due: None,
                priority: None,
                estimated_duration: None,
                status: None,
                substate: None,
                reason: None,
            }
        )
        .await
        .is_err()
    );

    assert!(
        tasks::create(
            &cli,
            &env.audit,
            "agent",
            0,
            tasks::CreateArgs {
                title: "Report".to_owned(),
                description: None,
                assignee: None,
                due: Some("yesterday".to_owned()),
                priority: Some(99),
                estimated_duration: None,
                status: None,
                substate: None,
                reason: None,
            }
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn upstream_failures_become_safe_tool_errors() {
    let env = env();
    let stale = FakeTransport::new(
        412,
        r#"{"errors":[{"status":412,"detail":"planner_test_secret stale"}]}"#,
    );
    let error = tasks::update(
        &client(&stale),
        &env.audit,
        "agent",
        0,
        tasks::UpdateArgs {
            id: ID.to_owned(),
            etag: "\"v1\"".to_owned(),
            title: None,
            description: None,
            assignee: None,
            due: None,
            priority: None,
            estimated_duration: None,
            status: None,
            substate: None,
            reason: None,
        },
    )
    .await
    .expect_err("stale");
    assert_eq!(error.code, "stale_etag");
    assert!(!error.hint.contains("planner_test_secret"));

    let limited = FakeTransport::new(429, r#"{"errors":[{"status":429,"detail":"slow down"}]}"#);
    let error = tasks::list(
        &client(&limited),
        &env.audit,
        "agent",
        0,
        tasks::ListArgs {
            status: None,
            assignee: None,
            page: None,
            page_size: None,
            sort: None,
        },
    )
    .await
    .expect_err("limited");
    assert_eq!(error.code, "rate_limited");
}
