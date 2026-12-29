//! Explicit, stateless MCP tools. The SDK owns the protocol and transport.
use std::sync::Arc;

use axum::routing::post_service;
use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    handler::server::{common::reject_cursor, router::tool::ToolRouter, tool::ToolCallContext},
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
        ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    },
    service::RequestContext,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager,
    },
};

use super::{FastRust, static_path};

/// A set of explicitly registered MCP tools at one HTTP path.
///
/// By default the endpoint accepts loopback hosts and requests without a
/// browser Origin. Host and Origin checks are not authentication. To authorize
/// both HTTP operations and tools, apply middleware to the finished axum router.
pub struct Mcp<S> {
    path: String,
    state: S,
    tools: ToolRouter<S>,
    config: StreamableHttpServerConfig,
}

impl<S> Mcp<S> {
    /// Serve the tools from `#[rmcp::tool_router]` using shared application state.
    pub fn new(state: S, tools: ToolRouter<S>) -> Self {
        Self {
            path: "/mcp".into(),
            state,
            tools,
            config: StreamableHttpServerConfig::default()
                .with_legacy_session_mode(false)
                .with_json_response(true)
                .enforce_origin_validation(),
        }
    }

    /// Replace `/mcp` with a static absolute path, for example `/assistant`.
    pub fn path(mut self, path: &str) -> Self {
        self.path = static_path(path);
        self
    }

    /// Replace the loopback host list with permitted hostnames or host:port values.
    pub fn allowed_hosts(mut self, hosts: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.config = self.config.with_allowed_hosts(hosts);
        assert!(
            !self.config.allowed_hosts.is_empty(),
            "MCP requires at least one host"
        );
        self
    }

    /// Allow requests carrying these browser origins. Include an explicit port
    /// such as `https://console.example.com:443`. Requests without Origin still pass.
    pub fn allowed_origins(mut self, origins: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.config = self.config.with_allowed_origins(origins);
        self
    }
}

impl FastRust {
    /// Mount a stateless Streamable HTTP endpoint outside OpenAPI. No REST
    /// handler becomes a tool. REST dependencies do not run on this endpoint.
    /// Use a Tower layer on [`Self::into_router`] for shared authentication.
    pub fn mcp<S: Send + Sync + 'static>(mut self, endpoint: Mcp<S>) -> Self {
        let server = Arc::new(ToolServer {
            state: endpoint.state,
            tools: endpoint.tools,
            info: ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
                .with_server_info(Implementation::new(
                    self.title.clone(),
                    self.version.clone(),
                )),
        });
        let service = StreamableHttpService::new(
            move || Ok(server.clone()),
            Arc::new(NeverSessionManager::default()),
            endpoint.config,
        );
        self.mcp_routes.push((endpoint.path, post_service(service)));
        self
    }
}

struct ToolServer<S> {
    state: S,
    tools: ToolRouter<S>,
    info: ServerConfig,
}

impl<S: Send + Sync + 'static> ServerHandler for ToolServer<S> {
    fn get_info(&self) -> ServerConfig {
        self.info.clone()
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.tools.get(name).cloned()
    }

    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        reject_cursor(request.as_ref())?;
        Ok(ListToolsResult::with_all_items(self.tools.list_all()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        if self.tools.get(&request.name).is_none() {
            return Err(ErrorData::invalid_params("Unknown tool", None));
        }
        let call = ToolCallContext::new(&self.state, request, context);
        // Error strings and structured error data can contain application details.
        let result = self.tools.call(call).await;
        match result {
            Ok(CallToolResponse::Complete(ref result)) if result.is_error == Some(true) => {}
            Ok(response) => return Ok(response),
            Err(_) => {}
        }
        Ok(CallToolResult::error(vec![ContentBlock::text("Tool call failed")]).into())
    }
}
