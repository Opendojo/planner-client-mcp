use planner_client_mcp::client::{Error, ErrorKind, Problem, TransportError, TransportErrorKind};
use planner_client_mcp::mcp::error::ToolError;

fn api(status: u16, kind: ErrorKind) -> Error {
    Error::Api {
        status,
        kind,
        problem: Problem {
            status,
            detail: "planner_secret internal detail".to_owned(),
            ..Problem::default()
        },
    }
}

#[test]
fn upstream_statuses_map_to_stable_tool_codes() {
    let cases = [
        (api(400, ErrorKind::BadRequest), "invalid_request"),
        (api(401, ErrorKind::Unauthorized), "upstream_auth"),
        (api(403, ErrorKind::Forbidden), "upstream_forbidden"),
        (api(404, ErrorKind::NotFound), "task_not_found"),
        (api(409, ErrorKind::Conflict), "illegal_transition"),
        (api(412, ErrorKind::PreconditionFailed), "stale_etag"),
        (api(415, ErrorKind::UnsupportedMediaType), "client_contract"),
        (api(500, ErrorKind::Internal), "upstream_unavailable"),
        (api(503, ErrorKind::Internal), "upstream_unavailable"),
    ];
    for (error, code) in cases {
        let mapped = ToolError::from_upstream(&error);
        assert_eq!(mapped.code, code, "{error:?}");
        assert!(!mapped.hint.contains("planner_secret"));
    }
}

#[test]
fn conflicts_include_legal_transitions_and_rate_limit_includes_retry_after() {
    let conflict = ToolError::from_upstream(&api(409, ErrorKind::Conflict));
    assert!(conflict.hint.contains("NEEDS-ACTION"));
    assert!(conflict.hint.contains("IN-PROCESS"));

    let mut rate_limited = api(429, ErrorKind::TooManyRequests);
    if let Error::Api { problem, .. } = &mut rate_limited {
        problem.retry_after_secs = Some(2);
    }
    let mapped = ToolError::from_upstream(&rate_limited);
    assert_eq!(mapped.code, "rate_limited");
    assert!(mapped.hint.contains('2'));
}

#[test]
fn transport_and_local_errors_are_safe() {
    let timeout = Error::Transport(TransportError::with_kind(
        TransportErrorKind::Timeout,
        "connection to planner_secret refused",
    ));
    let mapped = ToolError::from_upstream(&timeout);
    assert_eq!(mapped.code, "upstream_unavailable");
    assert!(!mapped.hint.contains("planner_secret"));

    let tls = Error::Transport(TransportError::with_kind(
        TransportErrorKind::Tls,
        "bad certificate planner_secret",
    ));
    let mapped = ToolError::from_upstream(&tls);
    assert_eq!(mapped.code, "tls_error");
    assert!(mapped.hint.contains("PLANNER_CA_FILE"));
    assert!(!mapped.hint.contains("planner_secret"));

    let validation = ToolError::invalid_arguments("etag");
    assert_eq!(validation.code, "invalid_arguments");
    assert!(validation.hint.contains("etag"));
}
