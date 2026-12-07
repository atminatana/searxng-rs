//! MCP (Model Context Protocol) server on top of the search engine.
//!
//! Exposes the metasearch as MCP tools so LLM clients (Claude, opencode, ...)
//! can run web searches. Transports: stdio (`mcp` command) and Streamable HTTP
//! (mounted at `/mcp` by the `serve` command).

mod args;
mod search_diagnostics;
mod server;
mod transport;

pub use server::SearchMcpServer;
pub use transport::{mcp_router, serve_stdio};
