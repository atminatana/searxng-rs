//! CLI entry point. Commands: `search`, `serve`, `mcp`, `engines`, `config`.

use std::sync::Arc;

use clap::Parser;
use tracing_subscriber::fmt::writer::BoxMakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::EnvFilter;

use searxng_rs::config::Config;
use searxng_rs::engine::http::HttpClient;
use searxng_rs::engine::EngineRegistry;
use searxng_rs::query::select_engine_refs;
use searxng_rs::search::{parse_query, SearchEngine, SearchQuery};

mod cli;

use cli::{Cli, Command, ConfigAction};

/// `is_stdio_mcp`: stdout is the MCP JSON-RPC channel, and the MCP spec
/// forbids anything else there, so console logs go to stderr without ANSI
/// colors (MCP clients capture stderr into their log files).
fn init_tracing(debug: bool, is_stdio_mcp: bool) -> anyhow::Result<()> {
    let level = if debug { "trace" } else { "info" };
    let filter = EnvFilter::new(format!("searxng_rs={level},reqwest=warn"));

    let console_writer = if is_stdio_mcp {
        BoxMakeWriter::new(std::io::stderr)
    } else {
        BoxMakeWriter::new(std::io::stdout)
    };
    let console_layer = tracing_subscriber::fmt::layer()
        .with_target(false)
        .with_ansi(!is_stdio_mcp)
        .with_level(true)
        .with_writer(console_writer);

    let subscriber = tracing_subscriber::registry().with(console_layer);
    #[cfg(debug_assertions)]
    let subscriber = {
        let file = std::fs::File::create("searxng-rs.log")?;
        let file_layer = tracing_subscriber::fmt::layer()
            .with_target(false)
            .with_ansi(false)
            .with_level(true)
            .with_writer(std::sync::Mutex::new(file));
        subscriber.with(file_layer)
    };
    subscriber.with(filter).init();

    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    let config = Arc::new(Config::load(cli.config.as_deref())?);
    let is_stdio_mcp = matches!(cli.command, Command::Mcp);
    init_tracing(config.general.debug, is_stdio_mcp)?;

    let client = HttpClient::from_config(&config)?;
    let registry = Arc::new(EngineRegistry::from_config(&config, &client));
    let search = Arc::new(SearchEngine::new(registry.clone(), client, config.clone()));

    match cli.command {
        Command::Search {
            query,
            engines,
            json,
            safesearch,
            pageno,
        } => {
            let safesearch = safesearch.unwrap_or(config.search.safe_search.min(2));
            let rq = parse_query(&registry, &query, safesearch, pageno);
            let mut sq = SearchQuery::simple(rq.get_query(), safesearch);
            sq.languages = rq.languages.clone();
            sq.pageno = pageno;
            sq.redirect_to_first_result = rq.redirect_to_first_result;
            sq.external_bang = rq.external_bang.clone();
            sq.timeout_limit = rq.timeout_limit;
            sq.enginerefs = select_engine_refs(engines.as_deref(), rq.enginerefs);

            let resp = search.search(&sq).await?;

            if let Some(url) = &resp.redirect_url {
                println!("redirect: {url}");
                return Ok(());
            }

            if json {
                println!("{}", serde_json::to_string_pretty(&resp)?);
                return Ok(());
            }

            for r in &resp.results {
                println!("{}", r.title);
                println!("  {}", r.url);
                if !r.content.is_empty() {
                    println!("  {}", r.content);
                }
                println!();
            }
            if !resp.unresponsive_engines.is_empty() {
                eprintln!(
                    "note: no answer from engines: {}",
                    resp.unresponsive_engines.join(", ")
                );
            }
            Ok(())
        }
        Command::Serve { bind, port } => {
            let bind = bind.unwrap_or_else(|| config.server.bind_address.clone());
            let port = port.unwrap_or(config.server.port);
            searxng_rs::api::serve(config, registry, search, &bind, port).await
        }
        Command::Mcp => searxng_rs::mcp::serve_stdio(search).await,
        Command::Engines => {
            println!("engine                enabled  categories");
            println!("--------------------- -------  --------------------");
            for spec in &registry.specs {
                let (name, enabled) = (&spec.name, spec.enabled);
                let stat = if enabled { "yes" } else { "no" };
                let cats = spec.categories.join(", ");
                println!("{name:<20} {stat:<7}  {cats}");
            }
            println!();
            println!("loaded via registry: {}", registry.names().len());
            Ok(())
        }
        Command::Config { action } => {
            let show = matches!(action, Some(ConfigAction::Show) | None);
            if show {
                println!("{}", toml::to_string_pretty(config.as_ref())?);
            }
            Ok(())
        }
    }
}
