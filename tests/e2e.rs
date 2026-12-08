//! Opt-in end-to-end test against a real planner-server binary.
//!
//! Run with: `cargo test --test e2e -- --ignored --nocapture`.
//! It spawns two loopback servers (normal and rate-limited) and a real stdio
//! MCP bridge; only synthetic keys are used.

use std::fs::File;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration as StdDuration;

use planner_client_mcp::client::Client;
use rmcp::ServiceExt;
use rmcp::model::CallToolRequestParams;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::TokioChildProcess;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde_json::{Value, json};
use tokio::process::Command as TokioCommand;

const KEY_NAME: &str = "e2e-local-agent";

fn binary() -> PathBuf {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planner-server/target/debug/planner-server");
    if !path.exists() {
        let status = Command::new("cargo")
            .args([
                "build",
                "--manifest-path",
                path.parent()
                    .expect("server dir")
                    .join("Cargo.toml")
                    .to_str()
                    .expect("path"),
            ])
            .status()
            .expect("build planner-server");
        assert!(status.success(), "planner-server build failed");
    }
    path
}

fn duckdb_library_dir() -> Option<PathBuf> {
    let build =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../planner-server/target/debug/build");
    let entries = std::fs::read_dir(&build).ok()?;
    for entry in entries.flatten() {
        let base = entry.path();
        let mut candidates = vec![base.clone()];
        if let Ok(children) = std::fs::read_dir(&base) {
            candidates.extend(children.flatten().map(|child| child.path()));
        }
        for candidate in candidates {
            let out = candidate.join("out");
            if out.join("libduckdb.dylib").exists() || out.join("libduckdb.so").exists() {
                return Some(out);
            }
        }
    }
    None
}

fn with_library_path(command: &mut Command) {
    if let Some(dir) = duckdb_library_dir() {
        #[cfg(target_os = "macos")]
        command.env("DYLD_LIBRARY_PATH", &dir);
        #[cfg(not(target_os = "macos"))]
        command.env("LD_LIBRARY_PATH", dir);
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("listener")
        .local_addr()
        .expect("addr")
        .port()
}

fn generate_key(dir: &Path) -> String {
    let keys_file = dir.join("keys.json");
    let mut command = Command::new(binary());
    command.env("PLANNER_KEYS_FILE", &keys_file).args([
        "keys",
        "generate",
        &format!("--name={KEY_NAME}"),
        "--scopes=read,write",
    ]);
    with_library_path(&mut command);
    let output = command.output().expect("generate key");
    assert!(
        output.status.success(),
        "key generation failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("key utf8")
        .trim()
        .to_owned()
}

struct Server {
    child: std::process::Child,
    _dir: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn spawn_server(dir: &Path, port: u16, low_limits: bool) -> Server {
    let stdout = File::create(dir.join("server.stdout")).expect("stdout file");
    let stderr = File::create(dir.join("server.stderr")).expect("stderr file");
    let mut command = Command::new(binary());
    command
        .env("PLANNER_KEYS_FILE", dir.join("keys.json"))
        .env("PLANNER_DATA_DIR", dir.join("data"))
        .env("PLANNER_ADDR", format!("127.0.0.1:{port}"))
        .env("PLANNER_DSN", "duckdb:tasks.parquet")
        .env("PLANNER_ENV", "test")
        .env("PLANNER_EXPOSURE", "direct")
        .env("RUST_LOG", "warn")
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr));
    if low_limits {
        command
            .env("PLANNER_RATE_LIMIT_RPS", "1")
            .env("PLANNER_RATE_LIMIT_BURST", "2");
    }
    with_library_path(&mut command);
    let child = command.spawn().expect("spawn planner-server");
    Server {
        child,
        _dir: dir.to_path_buf(),
    }
}

async fn wait_ready(base_url: &str, key: &str) {
    let client = Client::builder(base_url, key)
        .expect("client")
        .build()
        .expect("built client");
    for _ in 0..80 {
        if client.ready().await.is_ok() {
            return;
        }
        tokio::time::sleep(StdDuration::from_millis(100)).await;
    }
    panic!("planner-server did not become ready at {base_url}");
}

fn args(value: Value) -> serde_json::Map<String, Value> {
    value.as_object().expect("object").clone()
}

fn text(result: &rmcp::model::CallToolResult) -> String {
    result
        .content
        .first()
        .and_then(|block| block.as_text())
        .map(|block| block.text.clone())
        .unwrap_or_default()
}

fn framed_json(framed: &str) -> Value {
    serde_json::from_str(framed.lines().nth(1).expect("json line")).expect("framed json")
}

fn etag_of(framed: &str) -> String {
    framed
        .lines()
        .find(|line| line.starts_with("etag: "))
        .expect("etag line")
        .trim_start_matches("etag: ")
        .to_owned()
}

#[tokio::test]
#[ignore = "requires the sibling planner-server binary"]
async fn full_walkthrough_against_real_server() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    let key = generate_key(root);
    let port = free_port();
    let server = spawn_server(root, port, false);
    let base_url = format!("http://127.0.0.1:{port}");
    wait_ready(&base_url, &key).await;

    let audit_path = root.join("audit.jsonl");
    let mut command = TokioCommand::new(env!("CARGO_BIN_EXE_planner-client-mcp"));
    command
        .env("PLANNER_BASE_URL", &base_url)
        .env("PLANNER_API_KEY", &key)
        .env("PLANNER_SCOPE", "write")
        .env("PLANNER_KEY_LABEL", "e2e-agent")
        .env("PLANNER_AUDIT_FILE", &audit_path)
        .env("RUST_LOG", "warn");
    let transport = TokioChildProcess::new(command).expect("bridge transport");
    let bridge = ().serve(transport).await.expect("mcp client");

    let created = bridge
        .call_tool(
            CallToolRequestParams::new("planner_create_task")
                .with_arguments(args(json!({"title": "e2e walkthrough", "priority": 1}))),
        )
        .await
        .expect("create");
    assert_eq!(created.is_error, Some(false), "{}", text(&created));
    let created_text = text(&created);
    let id = framed_json(&created_text)["data"]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let etag = etag_of(&created_text);
    assert_eq!(etag, "\"v1\"");

    let fetched = bridge
        .call_tool(
            CallToolRequestParams::new("planner_get_task").with_arguments(args(json!({"id": id}))),
        )
        .await
        .expect("get");
    assert_eq!(fetched.is_error, Some(false));
    assert_eq!(etag_of(&text(&fetched)), "\"v1\"");

    let stale = bridge
        .call_tool(
            CallToolRequestParams::new("planner_update_task").with_arguments(args(json!({
                "id": id, "etag": "\"v1\"", "status": "NEEDS-ACTION"
            }))),
        )
        .await
        .expect("update");
    assert_eq!(stale.is_error, Some(false), "{}", text(&stale));
    let updated_etag = etag_of(&text(&stale));
    assert_eq!(updated_etag, "\"v2\"");

    let repeated = bridge
        .call_tool(
            CallToolRequestParams::new("planner_update_task").with_arguments(args(json!({
                "id": id, "etag": "\"v1\"", "status": "IN-PROCESS"
            }))),
        )
        .await
        .expect("stale update");
    assert_eq!(repeated.is_error, Some(true));
    assert!(text(&repeated).contains("stale_etag"));

    let illegal = bridge
        .call_tool(
            CallToolRequestParams::new("planner_update_task").with_arguments(args(json!({
                "id": id, "etag": updated_etag, "status": "COMPLETED"
            }))),
        )
        .await
        .expect("illegal update");
    assert_eq!(illegal.is_error, Some(true));
    assert!(text(&illegal).contains("illegal_transition"));

    let deleted = bridge
        .call_tool(
            CallToolRequestParams::new("planner_delete_task")
                .with_arguments(args(json!({"id": id, "etag": updated_etag}))),
        )
        .await
        .expect("delete");
    assert_eq!(deleted.is_error, Some(false), "{}", text(&deleted));

    let missing = bridge
        .call_tool(
            CallToolRequestParams::new("planner_get_task").with_arguments(args(json!({"id": id}))),
        )
        .await
        .expect("missing get");
    assert_eq!(missing.is_error, Some(true));
    assert!(text(&missing).contains("task_not_found"));

    let listed = bridge
        .call_tool(CallToolRequestParams::new("planner_list_tasks"))
        .await
        .expect("list");
    assert_eq!(listed.is_error, Some(false));
    assert!(text(&listed).starts_with("planner.tasks.v1"));

    let audit = std::fs::read_to_string(&audit_path).expect("audit");
    assert!(!audit.contains(&key));
    for line in audit.lines() {
        let event: Value = serde_json::from_str(line).expect("audit line");
        assert!(event.get("description").is_none());
        assert!(event.get("reason").is_none());
    }
    for file in ["server.stdout", "server.stderr"] {
        let output = std::fs::read_to_string(root.join(file)).expect("server output");
        assert!(!output.contains(&key), "{file} leaked the key");
    }

    drop(bridge);
    drop(server);
}

struct HttpBridge {
    child: std::process::Child,
}

impl Drop for HttpBridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[tokio::test]
#[ignore = "requires the sibling planner-server binary"]
async fn http_transport_against_real_server() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    let key = generate_key(root);
    let port = free_port();
    let server = spawn_server(root, port, false);
    let base_url = format!("http://127.0.0.1:{port}");
    wait_ready(&base_url, &key).await;

    let bridge_port = free_port();
    let mut command = Command::new(env!("CARGO_BIN_EXE_planner-client-mcp"));
    command
        .env("PLANNER_MCP_TRANSPORT", "http")
        .env("PLANNER_MCP_ADDR", format!("127.0.0.1:{bridge_port}"))
        .env("PLANNER_BASE_URL", &base_url)
        .env("PLANNER_API_KEY", &key)
        .env("PLANNER_SCOPE", "write")
        .env("PLANNER_AUDIT_FILE", root.join("http-audit.jsonl"))
        .env("RUST_LOG", "warn")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = command.spawn().expect("spawn HTTP bridge");
    let bridge = HttpBridge { child };
    for _ in 0..80 {
        if tokio::net::TcpStream::connect(("127.0.0.1", bridge_port))
            .await
            .is_ok()
        {
            break;
        }
        tokio::time::sleep(StdDuration::from_millis(100)).await;
    }

    let transport = StreamableHttpClientTransport::with_client(
        reqwest::Client::new(),
        StreamableHttpClientTransportConfig::with_uri(format!(
            "http://127.0.0.1:{bridge_port}/mcp"
        )),
    );
    let client = ().serve(transport).await.expect("http mcp client");
    let health = client
        .call_tool(CallToolRequestParams::new("planner_health"))
        .await
        .expect("health");
    assert_eq!(health.is_error, Some(false), "{}", text(&health));
    assert!(text(&health).contains("planner.health.v1"));
    let listed = client
        .call_tool(CallToolRequestParams::new("planner_list_tasks"))
        .await
        .expect("list");
    assert_eq!(listed.is_error, Some(false));
    assert!(text(&listed).starts_with("planner.tasks.v1"));

    let audit = std::fs::read_to_string(root.join("http-audit.jsonl")).expect("audit");
    assert!(!audit.contains(&key));
    client.cancel().await.expect("cancel");
    drop(bridge);
    drop(server);
}

#[tokio::test]
#[ignore = "requires the sibling planner-server binary"]
async fn rate_limit_surfaces_retry_after() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    let key = generate_key(root);
    let port = free_port();
    let server = spawn_server(root, port, true);
    let base_url = format!("http://127.0.0.1:{port}");
    wait_ready(&base_url, &key).await;

    let mut command = TokioCommand::new(env!("CARGO_BIN_EXE_planner-client-mcp"));
    command
        .env("PLANNER_BASE_URL", &base_url)
        .env("PLANNER_API_KEY", &key)
        .env("PLANNER_SCOPE", "write")
        .env("PLANNER_AUDIT_FILE", root.join("rate-audit.jsonl"))
        .env("PLANNER_MAX_RETRIES", "0")
        .env("RUST_LOG", "warn");
    let transport = TokioChildProcess::new(command).expect("bridge transport");
    let bridge = ().serve(transport).await.expect("mcp client");

    let mut limited = String::new();
    for _ in 0..8 {
        let result = bridge
            .call_tool(CallToolRequestParams::new("planner_list_tasks"))
            .await
            .expect("list");
        if result.is_error == Some(true) {
            limited = text(&result);
            break;
        }
    }
    assert!(limited.contains("rate_limited"), "{limited}");
    assert!(limited.contains("retry after"), "{limited}");

    let audit = std::fs::read_to_string(root.join("rate-audit.jsonl")).expect("audit");
    assert!(!audit.contains(&key));

    drop(bridge);
    drop(server);
}
