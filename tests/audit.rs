use std::os::unix::fs::PermissionsExt;

use planner_client_mcp::audit::{AuditError, AuditEvent, AuditWriter};

#[test]
fn appends_redacted_jsonl_with_private_mode() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("nested").join("audit.jsonl");
    let writer = AuditWriter::new(&path).expect("writer");

    writer
        .append(&AuditEvent {
            label: "local-agent",
            tool: "planner_get_task",
            outcome: "ok",
            status: 200,
            duration_ms: 12,
        })
        .expect("first append");
    writer
        .append(&AuditEvent {
            label: "local-agent",
            tool: "planner_delete_task",
            outcome: "error",
            status: 412,
            duration_ms: 3,
        })
        .expect("second append");

    let bytes = std::fs::read(&path).expect("read audit");
    let text = String::from_utf8(bytes).expect("utf8 audit");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2);

    let first: serde_json::Value = serde_json::from_str(lines[0]).expect("json line");
    assert_eq!(first["label"], "local-agent");
    assert_eq!(first["tool"], "planner_get_task");
    assert_eq!(first["outcome"], "ok");
    assert_eq!(first["status"], 200);
    assert_eq!(first["duration_ms"], 12);
    assert_eq!(
        serde_json::to_string(&first).expect("serialize"),
        "{\"duration_ms\":12,\"label\":\"local-agent\",\"outcome\":\"ok\",\"status\":200,\"tool\":\"planner_get_task\"}"
    );

    let mode = std::fs::metadata(&path)
        .expect("metadata")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn refuses_key_like_labels_and_empty_tool_names() {
    let dir = tempfile::tempdir().expect("tempdir");
    let writer = AuditWriter::new(dir.path().join("audit.jsonl")).expect("writer");

    let secret_label = AuditEvent {
        label: "planner_secret",
        tool: "planner_get_task",
        outcome: "ok",
        status: 200,
        duration_ms: 1,
    };
    assert!(matches!(
        writer.append(&secret_label),
        Err(AuditError::InvalidField("label"))
    ));

    let empty_tool = AuditEvent {
        label: "local-agent",
        tool: "",
        outcome: "ok",
        status: 200,
        duration_ms: 1,
    };
    assert!(matches!(
        writer.append(&empty_tool),
        Err(AuditError::InvalidField("tool"))
    ));
}

#[test]
fn an_existing_world_readable_audit_file_is_rejected() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("audit.jsonl");
    std::fs::write(&path, b"").expect("create audit file");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("chmod");

    let writer = AuditWriter::new(&path).expect("writer");
    let event = AuditEvent {
        label: "local-agent",
        tool: "planner_health",
        outcome: "ok",
        status: 200,
        duration_ms: 1,
    };
    assert!(matches!(
        writer.append(&event),
        Err(AuditError::InsecureFileMode(_))
    ));
}
