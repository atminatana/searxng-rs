use std::sync::Arc;
use std::time::Duration;

use rmcp::transport::stdio;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::StreamableHttpServerConfig;
use rmcp::ServiceExt;

use crate::config::Mcp;
use crate::search::SearchEngine;

use super::server::SearchMcpServer;

/// Serve the MCP server over stdio until the client disconnects.
pub async fn serve_stdio(search: Arc<SearchEngine>) -> anyhow::Result<()> {
    let server = SearchMcpServer::new(search);
    tracing::info!(target: "searxng_rs::mcp", "MCP server started (stdio transport)");
    let service = server
        .serve(stdio())
        .await
        .map_err(|e| anyhow::anyhow!("failed to serve MCP: {e}"))?;
    service.waiting().await?;
    Ok(())
}

/// MCP Streamable HTTP endpoint (externally hosted) with session management.
pub fn mcp_router(search: Arc<SearchEngine>, mcp: &Mcp) -> axum::Router {
    use rmcp::transport::StreamableHttpService;
    use tower::ServiceBuilder;
    use tower_http::trace::{DefaultMakeSpan, DefaultOnRequest, DefaultOnResponse, TraceLayer};
    use tracing::Level;

    let mut config = StreamableHttpServerConfig::default()
        .with_sse_keep_alive(Some(Duration::from_secs(15)))
        .with_sse_retry(Some(Duration::from_secs(3)));
    if !mcp.allowed_hosts.is_empty() {
        config = config.with_allowed_hosts(mcp.allowed_hosts.clone());
    }

    let service: StreamableHttpService<SearchMcpServer, LocalSessionManager> =
        StreamableHttpService::new(
            move || Ok(SearchMcpServer::new(search.clone())),
            Default::default(),
            config,
        );

    let trace_layer = TraceLayer::new_for_http()
        .make_span_with(DefaultMakeSpan::new().include_headers(true))
        .on_request(DefaultOnRequest::new().level(Level::INFO))
        .on_response(
            DefaultOnResponse::new()
                .level(Level::INFO)
                .latency_unit(tower_http::LatencyUnit::Micros),
        );

    axum::Router::new().nest_service(
        "/mcp",
        ServiceBuilder::new().layer(trace_layer).service(service),
    )
}
