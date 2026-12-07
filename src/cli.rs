use std::path::PathBuf;

use clap::{Parser, Subcommand};

/// Metasearch engine (Rust port of SearXNG).
///
/// Queries several web search engines in parallel, merges and ranks their
/// results. Usable from the command line, as an HTTP JSON API compatible with
/// SearXNG, and as an MCP server for LLM clients.
///
/// Logs go to the console. Debug builds also write ./searxng-rs.log.
#[derive(Parser)]
#[command(
    name = "searxng-rs",
    version = searxng_rs::VERSION,
    after_help = "Examples:\n  \
        searxng-rs search \"rust programming\" -e bing,duckduckgo\n  \
        searxng-rs search \"!wp rust :de\" --json\n  \
        searxng-rs serve --bind 0.0.0.0 --port 8080\n  \
        searxng-rs mcp --config /path/to/searxng-rs.toml"
)]
pub(crate) struct Cli {
    /// Path to the TOML config file.
    ///
    /// Default: $SEARXNG_RS_CONFIG, then ./searxng-rs.toml if it exists,
    /// otherwise built-in defaults. Note: an [engines] section replaces the
    /// built-in engine list entirely.
    #[arg(long, global = true, value_name = "FILE")]
    pub(crate) config: Option<PathBuf>,

    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// Run one search and print the results to stdout.
    ///
    /// Prints title, URL and snippet per result, or `redirect: <url>` for a
    /// redirecting !bang. Engines that did not answer are listed on stderr.
    Search {
        /// Search query. Supports `!bang` (engine or category selection,
        /// external redirects), `:lang` (e.g. `:de`, `:all`) and `<timeout`
        /// (e.g. `<3` seconds).
        query: String,
        /// Query only these engines (comma-separated names, see `engines`).
        /// Overrides !bang selection when the list contains at least one name.
        /// Default: !bang selection or the enabled `general` engines.
        #[arg(short = 'e', long, value_name = "NAMES")]
        engines: Option<String>,
        /// Print the full response as JSON instead of plain text.
        #[arg(long)]
        json: bool,
        /// Safe search level: 0 = off, 1 = moderate, 2 = strict. Default: config.
        #[arg(long, value_name = "LEVEL")]
        safesearch: Option<u8>,
        /// Result page number, starting at 1.
        #[arg(long, default_value_t = 1, value_name = "N")]
        pageno: u32,
    },
    /// Run the HTTP server: JSON API and MCP over Streamable HTTP.
    ///
    /// Routes: GET /healthz, GET /search?q=... (SearXNG-compatible JSON),
    /// GET /config and /mcp (MCP Streamable HTTP endpoint for networked MCP
    /// clients). Runs until interrupted.
    Serve {
        /// Address to listen on. Default: config `server.bind_address` (127.0.0.1).
        #[arg(long, value_name = "ADDR")]
        bind: Option<String>,
        /// Port to listen on. Default: config `server.port` (8888).
        #[arg(short, long, value_name = "PORT")]
        port: Option<u16>,
    },
    /// Run the MCP server over stdio (for MCP clients that spawn the process).
    ///
    /// stdout carries only MCP JSON-RPC; console logs go to stderr. Tools:
    /// `search` and `engine_status`. For an MCP server reachable over the
    /// network use `serve` (endpoint /mcp).
    Mcp,
    /// List the registered engines, whether they are enabled, and their categories.
    Engines,
    /// Print the effective configuration (config file merged with defaults) as TOML.
    Config {
        #[command(subcommand)]
        action: Option<ConfigAction>,
    },
}

#[derive(Subcommand)]
pub(crate) enum ConfigAction {
    /// Print the effective configuration (the default action).
    Show,
}
