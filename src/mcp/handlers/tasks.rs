//! The five task tools: argument conversion, retry, audit and framing.

use std::time::Instant;

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::audit::{AuditEvent, AuditWriter};
use crate::client::retry::RetryPolicy;
use crate::client::{Client, ETag, Error, TaskId, Transport};
use crate::domain::{ListOptions, Sort, Substate, Task, TaskDraft, TaskPatch, TaskStatus};
use crate::mcp::content::{frame_ack, frame_collection, frame_task};
use crate::mcp::error::ToolError;

/// Arguments of `planner_list_tasks`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListArgs {
    /// Canonical status token.
    pub status: Option<String>,
    /// Exact assignee to match.
    pub assignee: Option<String>,
    /// One-based page number.
    pub page: Option<u32>,
    /// Items per page.
    pub page_size: Option<u32>,
    /// `created_at` or `-created_at`.
    pub sort: Option<String>,
}

/// Arguments of `planner_get_task`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetArgs {
    /// Server-generated task id.
    pub id: String,
}

/// Arguments of `planner_create_task`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateArgs {
    /// Required title, 1–200 characters.
    pub title: String,
    /// Optional long description.
    pub description: Option<String>,
    /// Optional assignee.
    pub assignee: Option<String>,
    /// Optional RFC 3339 UTC due instant.
    pub due: Option<String>,
    /// Priority from 1 to 9.
    pub priority: Option<u8>,
    /// Optional ISO 8601 duration.
    pub estimated_duration: Option<String>,
    /// Initial status; `ACTED` is not allowed.
    pub status: Option<String>,
    /// Substate token.
    pub substate: Option<String>,
    /// Reason for a non-`OK` substate.
    pub reason: Option<String>,
}

/// Arguments of `planner_update_task`; `etag` is required.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateArgs {
    /// Server-generated task id.
    pub id: String,
    /// ETag of the version being replaced.
    pub etag: String,
    /// New title.
    pub title: Option<String>,
    /// New description.
    pub description: Option<String>,
    /// New assignee.
    pub assignee: Option<String>,
    /// New RFC 3339 UTC due instant.
    pub due: Option<String>,
    /// New priority from 1 to 9.
    pub priority: Option<u8>,
    /// New ISO 8601 duration.
    pub estimated_duration: Option<String>,
    /// New status.
    pub status: Option<String>,
    /// New substate.
    pub substate: Option<String>,
    /// New reason.
    pub reason: Option<String>,
}

/// Arguments of `planner_delete_task`; `etag` is required.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteArgs {
    /// Server-generated task id.
    pub id: String,
    /// ETag of the version being deleted.
    pub etag: String,
}

/// List tasks with filters and pagination.
pub async fn list<T: Transport + Clone>(
    client: &Client<T>,
    audit: &AuditWriter,
    label: &str,
    max_retries: u8,
    args: ListArgs,
) -> Result<String, ToolError> {
    let started = Instant::now();
    let mut options = ListOptions::default();
    if let Some(status) = args.status.as_deref() {
        let status =
            TaskStatus::parse(status).ok_or_else(|| ToolError::invalid_arguments("status"))?;
        options = options.status(status);
    }
    if let Some(assignee) = args.assignee {
        options = options.assignee(assignee);
    }
    if let Some(page) = args.page {
        options = options.page(page, args.page_size.unwrap_or(10));
    }
    if let Some(sort) = args.sort.as_deref() {
        let sort = match sort {
            "created_at" => Sort::OldestFirst,
            "-created_at" => Sort::NewestFirst,
            _ => return Err(ToolError::invalid_arguments("sort")),
        };
        options = options.sort(sort);
    }

    match RetryPolicy::new(max_retries)
        .run(|| async { client.list_tasks(&options).await })
        .await
    {
        Ok(page) => {
            let collection = json!({
                "data": page.tasks.iter().map(task_value).collect::<Vec<Value>>(),
                "meta": {
                    "total": page.meta.total,
                    "page": page.meta.page,
                    "page_size": page.meta.page_size
                }
            });
            record(audit, label, "planner_list_tasks", "ok", 200, started)?;
            Ok(frame_collection(&collection))
        }
        Err(error) => fail(audit, label, "planner_list_tasks", &error, started),
    }
}

/// Fetch one task and its ETag.
pub async fn get<T: Transport + Clone>(
    client: &Client<T>,
    audit: &AuditWriter,
    label: &str,
    max_retries: u8,
    args: GetArgs,
) -> Result<String, ToolError> {
    let started = Instant::now();
    let id = parse_id(&args.id)?;
    match RetryPolicy::new(max_retries)
        .run(|| async { client.get_task(&id).await })
        .await
    {
        Ok(task) => {
            let resource = json!({"data": task_value(&task)});
            record(audit, label, "planner_get_task", "ok", 200, started)?;
            Ok(frame_task(&resource, task.etag().as_str()))
        }
        Err(error) => fail(audit, label, "planner_get_task", &error, started),
    }
}

/// Create a task.
pub async fn create<T: Transport + Clone>(
    client: &Client<T>,
    audit: &AuditWriter,
    label: &str,
    max_retries: u8,
    args: CreateArgs,
) -> Result<String, ToolError> {
    let started = Instant::now();
    let mut draft = TaskDraft::new(args.title);
    if let Some(value) = args.description {
        draft = draft.description(value);
    }
    if let Some(value) = args.assignee {
        draft = draft.assignee(value);
    }
    if let Some(value) = args.due {
        draft = draft.due(parse_due(&value)?);
    }
    if let Some(value) = args.priority {
        check_priority(value)?;
        draft = draft.priority(value);
    }
    if let Some(value) = args.estimated_duration {
        draft = draft.estimated_duration(value);
    }
    if let Some(value) = args.status.as_deref() {
        draft = draft.status(parse_status(value)?);
    }
    if let Some(value) = args.substate.as_deref() {
        draft = draft.substate(parse_substate(value)?);
    }
    if let Some(value) = args.reason {
        draft = draft.reason(value);
    }

    match RetryPolicy::new(max_retries)
        .run(|| async { client.create_task(&draft).await })
        .await
    {
        Ok(task) => {
            let resource = json!({"data": task_value(&task)});
            record(audit, label, "planner_create_task", "ok", 201, started)?;
            Ok(frame_task(&resource, task.etag().as_str()))
        }
        Err(error) => fail(audit, label, "planner_create_task", &error, started),
    }
}

/// Patch a task with the ETag of the version being replaced.
pub async fn update<T: Transport + Clone>(
    client: &Client<T>,
    audit: &AuditWriter,
    label: &str,
    max_retries: u8,
    args: UpdateArgs,
) -> Result<String, ToolError> {
    let started = Instant::now();
    let id = parse_id(&args.id)?;
    let etag = ETag::parse(&args.etag).map_err(|_| ToolError::invalid_arguments("etag"))?;
    let mut patch = TaskPatch::new();
    if let Some(value) = args.title {
        patch = patch.title(value);
    }
    if let Some(value) = args.description {
        patch = patch.description(value);
    }
    if let Some(value) = args.assignee {
        patch = patch.assignee(value);
    }
    if let Some(value) = args.due {
        patch = patch.due(parse_due(&value)?);
    }
    if let Some(value) = args.priority {
        check_priority(value)?;
        patch = patch.priority(value);
    }
    if let Some(value) = args.estimated_duration {
        patch = patch.estimated_duration(value);
    }
    if let Some(value) = args.status.as_deref() {
        patch = patch.status(parse_status(value)?);
    }
    if let Some(value) = args.substate.as_deref() {
        patch = patch.substate(parse_substate(value)?);
    }
    if let Some(value) = args.reason {
        patch = patch.reason(value);
    }

    match RetryPolicy::new(max_retries)
        .run(|| async { client.update_task(&id, &patch, &etag).await })
        .await
    {
        Ok(task) => {
            let resource = json!({"data": task_value(&task)});
            record(audit, label, "planner_update_task", "ok", 200, started)?;
            Ok(frame_task(&resource, task.etag().as_str()))
        }
        Err(error) => fail(audit, label, "planner_update_task", &error, started),
    }
}

/// Delete a task with the ETag of the version being deleted.
pub async fn delete<T: Transport + Clone>(
    client: &Client<T>,
    audit: &AuditWriter,
    label: &str,
    max_retries: u8,
    args: DeleteArgs,
) -> Result<String, ToolError> {
    let started = Instant::now();
    let id = parse_id(&args.id)?;
    let etag = ETag::parse(&args.etag).map_err(|_| ToolError::invalid_arguments("etag"))?;
    match RetryPolicy::new(max_retries)
        .run(|| async { client.delete_task(&id, &etag).await })
        .await
    {
        Ok(()) => {
            record(audit, label, "planner_delete_task", "ok", 204, started)?;
            Ok(frame_ack(
                &json!({"deleted": id.to_string(), "etag": etag.as_str()}),
            ))
        }
        Err(error) => fail(audit, label, "planner_delete_task", &error, started),
    }
}

fn parse_id(raw: &str) -> Result<TaskId, ToolError> {
    TaskId::parse(raw).map_err(|_| ToolError::invalid_arguments("id"))
}

fn parse_status(raw: &str) -> Result<TaskStatus, ToolError> {
    TaskStatus::parse(raw).ok_or_else(|| ToolError::invalid_arguments("status"))
}

fn parse_substate(raw: &str) -> Result<Substate, ToolError> {
    Substate::parse(raw).ok_or_else(|| ToolError::invalid_arguments("substate"))
}

fn parse_due(raw: &str) -> Result<DateTime<Utc>, ToolError> {
    DateTime::parse_from_rfc3339(raw)
        .map(|value| value.with_timezone(&Utc))
        .map_err(|_| ToolError::invalid_arguments("due"))
}

fn check_priority(value: u8) -> Result<(), ToolError> {
    if (1..=9).contains(&value) {
        Ok(())
    } else {
        Err(ToolError::invalid_arguments("priority"))
    }
}

fn task_value(task: &Task) -> Value {
    let attributes: &crate::domain::TaskAttributes = std::ops::Deref::deref(task);
    json!({
        "type": "tasks",
        "id": task.id().to_string(),
        "attributes": attributes
    })
}

fn status_of(error: &Error) -> u16 {
    match error {
        Error::Api { status, .. } | Error::UnexpectedStatus { status, .. } => *status,
        _ => 0,
    }
}

fn record(
    audit: &AuditWriter,
    label: &str,
    tool: &str,
    outcome: &str,
    status: u16,
    started: Instant,
) -> Result<(), ToolError> {
    audit
        .append(&AuditEvent {
            label,
            tool,
            outcome,
            status,
            duration_ms: started.elapsed().as_millis() as u64,
        })
        .map_err(|_| ToolError::audit_failed())
}

fn fail(
    audit: &AuditWriter,
    label: &str,
    tool: &str,
    error: &Error,
    started: Instant,
) -> Result<String, ToolError> {
    let mapped = ToolError::from_upstream(error);
    record(audit, label, tool, mapped.code, status_of(error), started)?;
    Err(mapped)
}
