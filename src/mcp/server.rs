//! stdio MCP server: six tools, annotations and structural scope gating.

use std::fmt;
use std::sync::Arc;

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};

use super::error::ToolError;
use super::handlers::{health, tasks};
use crate::audit::AuditWriter;
use crate::client::{Client, Transport};
use crate::config::{Config, Scope};

const WRITE_TOOLS: [&str; 3] = [
    "planner_create_task",
    "planner_update_task",
    "planner_delete_task",
];

/// MCP state and tool router, injected by the composition root.
#[derive(Clone)]
pub struct Server<T: Transport + Clone + Send + Sync + 'static> {
    client: Client<T>,
    config: Arc<Config>,
    audit: Arc<AuditWriter>,
    tool_router: ToolRouter<Self>,
}

impl<T: Transport + Clone + Send + Sync + fmt::Debug + 'static> fmt::Debug for Server<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Server")
            .field("client", &self.client)
            .field("scope", &self.config.scope)
            .finish_non_exhaustive()
    }
}

impl<T: Transport + Clone + Send + Sync + 'static> Server<T> {
    /// Build the server; a read-scoped key never registers write tools.
    pub fn new(client: Client<T>, config: Config, audit: AuditWriter) -> Self {
        let mut router = Self::tool_router();
        if !config.scope.permits_writes() {
            for name in WRITE_TOOLS {
                let _ = router.disable_route(name);
            }
        }
        Self {
            client,
            config: Arc::new(config),
            audit: Arc::new(audit),
            tool_router: router,
        }
    }

    /// Borrow the configured scope.
    pub fn scope(&self) -> Scope {
        self.config.scope
    }

    /// Borrow the tool router for schema/annotation assertions in tests.
    pub fn router(&self) -> &ToolRouter<Self> {
        &self.tool_router
    }
}

#[tool_router]
impl<T: Transport + Clone + Send + Sync + 'static> Server<T> {
    #[tool(
        name = "planner_list_tasks",
        description = "List planned tasks with filters and pagination",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn planner_list_tasks(
        &self,
        Parameters(args): Parameters<tasks::ListArgs>,
    ) -> CallToolResult {
        result(
            tasks::list(
                &self.client,
                &self.audit,
                &self.config.key_label,
                self.config.max_retries,
                args,
            )
            .await,
        )
    }

    #[tool(
        name = "planner_get_task",
        description = "Get one task and its ETag",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn planner_get_task(
        &self,
        Parameters(args): Parameters<tasks::GetArgs>,
    ) -> CallToolResult {
        result(
            tasks::get(
                &self.client,
                &self.audit,
                &self.config.key_label,
                self.config.max_retries,
                args,
            )
            .await,
        )
    }

    #[tool(
        name = "planner_create_task",
        description = "Create a task; any initial status except ACTED",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn planner_create_task(
        &self,
        Parameters(args): Parameters<tasks::CreateArgs>,
    ) -> CallToolResult {
        result(
            tasks::create(
                &self.client,
                &self.audit,
                &self.config.key_label,
                self.config.max_retries,
                args,
            )
            .await,
        )
    }

    #[tool(
        name = "planner_update_task",
        description = "Patch a task; etag is required and sent as If-Match",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn planner_update_task(
        &self,
        Parameters(args): Parameters<tasks::UpdateArgs>,
    ) -> CallToolResult {
        result(
            tasks::update(
                &self.client,
                &self.audit,
                &self.config.key_label,
                self.config.max_retries,
                args,
            )
            .await,
        )
    }

    #[tool(
        name = "planner_delete_task",
        description = "Delete a task; etag is required and sent as If-Match",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn planner_delete_task(
        &self,
        Parameters(args): Parameters<tasks::DeleteArgs>,
    ) -> CallToolResult {
        result(
            tasks::delete(
                &self.client,
                &self.audit,
                &self.config.key_label,
                self.config.max_retries,
                args,
            )
            .await,
        )
    }

    #[tool(
        name = "planner_health",
        description = "Liveness and readiness summary",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn planner_health(&self) -> CallToolResult {
        result(
            health::health(
                &self.client,
                &self.audit,
                &self.config.key_label,
                self.config.max_retries,
            )
            .await,
        )
    }
}

#[tool_handler(router = self.tool_router)]
impl<T: Transport + Clone + Send + Sync + 'static> ServerHandler for Server<T> {}

fn result(outcome: Result<String, ToolError>) -> CallToolResult {
    match outcome {
        Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
        Err(error) => CallToolResult::error(vec![ContentBlock::text(format!(
            "{}: {}",
            error.code, error.hint
        ))]),
    }
}
