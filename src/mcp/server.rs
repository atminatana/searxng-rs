use std::cmp::Ordering;
use std::sync::Arc;
use std::time::Instant;

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{tool, tool_router, ErrorData};

use crate::engine::{EngineRegistry, EngineSpec};
use crate::query::select_engine_refs;
use crate::search::{parse_query, SearchEngine, SearchQuery};

use super::args::{EngineStatusArgs, SearchToolArgs};
use super::search_diagnostics::{describe_empty_search, detailed_response};

#[derive(Clone)]
pub struct SearchMcpServer {
    search: Arc<SearchEngine>,
}

impl SearchMcpServer {
    pub fn new(search: Arc<SearchEngine>) -> Self {
        Self { search }
    }
}

#[tool_router(server_handler)]
impl SearchMcpServer {
    /// Metasearch across multiple search engines in parallel. Returns results
    /// with title, url and content snippet for each hit.
    #[tool(
        description = "Run a web meta-search across multiple engines. Set include_diagnostics to true to see partial engine failures alongside results."
    )]
    async fn search(
        &self,
        Parameters(args): Parameters<SearchToolArgs>,
    ) -> Result<String, ErrorData> {
        let start = Instant::now();
        tracing::info!(target: "searxng_rs::mcp", "[CALL] mcp::search(query={:?}, engines={:?}, safesearch={:?}, language={:?}, pageno={:?})",
            args.query, args.engines, args.safesearch, args.language, args.pageno);
        let safesearch = args
            .safesearch
            .unwrap_or(self.search.config.search.safe_search)
            .min(2);
        let pageno = args.pageno.unwrap_or(1);

        let rq = parse_query(self.search.registry(), &args.query, safesearch, pageno);
        let mut sq = SearchQuery::simple(rq.get_query(), safesearch);
        sq.languages = rq.languages.clone();
        sq.pageno = pageno;
        sq.redirect_to_first_result = rq.redirect_to_first_result;
        sq.external_bang = rq.external_bang.clone();
        sq.timeout_limit = rq.timeout_limit;

        sq.enginerefs = select_engine_refs(args.engines.as_deref(), rq.enginerefs);
        if let Some(lang) = args.language {
            sq.languages = vec![lang];
        }
        // The search orchestrator silently skips names missing from the
        // registry; collect them here to tell the client.
        let unknown_engines = find_unknown_engines(&sq, self.search.registry());

        let resp = self.search.search(&sq).await;
        let resp = match resp {
            Ok(r) => r,
            Err(e) => {
                let err = if e.is::<crate::search::InvalidPage>() {
                    ErrorData::invalid_params(e.to_string(), None)
                } else {
                    ErrorData::internal_error(e.to_string(), None)
                };
                tracing::warn!(
                    target: "searxng_rs::mcp", "[RESP] mcp::search -> error={}, time={:.3}s",
                    e,
                    start.elapsed().as_secs_f64()
                );
                return Err(err);
            }
        };

        if args.include_diagnostics {
            let json = detailed_response(&resp, &unknown_engines)
                .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
            tracing::info!(
                target: "searxng_rs::mcp", "[RESP] mcp::search -> results={}, diagnostics=true, time={:.3}s",
                resp.results.len(),
                start.elapsed().as_secs_f64()
            );
            return Ok(json);
        }

        if let Some(url) = resp.redirect_url {
            let r = Ok(format!("redirect: {url}"));
            tracing::info!(
                target: "searxng_rs::mcp", "[RESP] mcp::search -> redirect={}, time={:.3}s",
                url,
                start.elapsed().as_secs_f64()
            );
            return r;
        }

        if resp.results.is_empty() {
            let message = describe_empty_search(&unknown_engines, &resp.outcomes);
            tracing::info!(
                target: "searxng_rs::mcp", "[RESP] mcp::search -> {}, time={:.3}s",
                message,
                start.elapsed().as_secs_f64()
            );
            return Ok(message);
        }

        let json = serde_json::to_string(&resp.results)
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        tracing::info!(
            target: "searxng_rs::mcp", "[RESP] mcp::search -> results={}, time={:.3}s",
            resp.results.len(),
            start.elapsed().as_secs_f64()
        );
        Ok(json)
    }

    /// List the engines registered from the config `[engines]` section. Only
    /// these names are usable in `search`; the list is not hard-coded here
    /// because it depends on the config.
    #[tool(
        description = "List the search engines available on this server, as registered from its configuration (built-in and custom), one per line: \"<name>: enabled|disabled (<categories>)\". Only engine names from this list can be passed to `search`; any other name is reported as \"unknown engine\". Engines in the \"general\" category are queried by default when `search` gets no `engines`; others (it, news, images) only when requested explicitly."
    )]
    fn engine_status(
        &self,
        Parameters(args): Parameters<EngineStatusArgs>,
    ) -> Result<String, ErrorData> {
        tracing::info!(target: "searxng_rs::mcp", "[CALL] mcp::engine_status(engine={:?})", args.engine);
        let registry = self.search.registry();
        let mut specs: Vec<&EngineSpec> = registry.specs.iter().collect();
        specs.sort_by(|a, b| compare_by_popularity(&a.name, &b.name));
        let mut lines = Vec::new();
        for spec in specs {
            if let Some(filter) = &args.engine {
                if &spec.name != filter {
                    continue;
                }
            }
            let status = if spec.enabled { "enabled" } else { "disabled" };
            lines.push(format!(
                "{}: {} ({})",
                spec.name,
                status,
                spec.categories.join(",")
            ));
        }
        if lines.is_empty() {
            let r = Ok("no engines".to_string());
            tracing::info!(target: "searxng_rs::mcp", "[RESP] mcp::engine_status -> 0 engines");
            return r;
        }
        let r = Ok(lines.join("\n"));
        tracing::info!(target: "searxng_rs::mcp", "[RESP] mcp::engine_status -> {} engines", lines.len());
        r
    }
}

/// Built-in engines from most to least popular, by the approximate worldwide
/// popularity of the underlying service (web search: market share; others:
/// site traffic). Used only to order the `engine_status` output.
const ENGINES_BY_POPULARITY: [&str; 22] = [
    "google",
    "bing",
    "yandex",
    "yahoo",
    "baidu",
    "duckduckgo",
    "wikipedia",
    "wikidata",
    "naver",
    "brave",
    "startpage",
    "google_news",
    "google_images",
    "bing_news",
    "bing_images",
    "github",
    "npm",
    "pypi",
    "docker_hub",
    "gitlab",
    "crates",
    "hackernews",
];

/// Most popular first; engines missing from `ENGINES_BY_POPULARITY` (custom
/// engines) go last, alphabetically.
fn compare_by_popularity(a: &str, b: &str) -> Ordering {
    let rank = |name: &str| {
        ENGINES_BY_POPULARITY
            .iter()
            .position(|known| *known == name)
            .unwrap_or(ENGINES_BY_POPULARITY.len())
    };
    (rank(a), a).cmp(&(rank(b), b))
}

/// Requested engine names that are not in the registry (not configured in
/// `[engines]` or misspelled), in request order, without duplicates.
fn find_unknown_engines(query: &SearchQuery, registry: &EngineRegistry) -> Vec<String> {
    let mut unknown: Vec<String> = Vec::new();
    for engine_ref in &query.enginerefs {
        let name = &engine_ref.name;
        let is_unknown = !name.is_empty() && !registry.is_loaded(name);
        if is_unknown && !unknown.contains(name) {
            unknown.push(name.clone());
        }
    }
    unknown
}

#[cfg(test)]
mod tests;
