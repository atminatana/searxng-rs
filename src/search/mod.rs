//! Search orchestration. Port of `searx/search/__init__.py` from SearXNG:
//! builds per-engine requests, runs them in parallel with a shared timeout,
//! then merges results into a `ResultContainer`.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use futures::stream::{FuturesUnordered, StreamExt};
use tokio::time::Instant;

use crate::config::Config;
use crate::engine::http::HttpClient;
use crate::engine::{Engine, EngineError, EngineParams, EngineRegistry, EngineResults};
use crate::query::{EngineRef, RawTextQuery};
use crate::search::cache::{CacheKey, ResultCache};
use crate::search::rate_limit::RateLimiter;
use crate::search::suspension::{suspension_time, SuspensionRegistry};

pub mod cache;
pub mod models;
pub mod rate_limit;
mod response;
pub mod results;
pub mod suspension;

pub use models::SearchQuery;
pub use response::{EngineOutcome, SearchResponse};
pub use results::ResultContainer;

#[derive(Debug, thiserror::Error)]
#[error("pageno must be between 1 and {max_page}")]
pub(crate) struct InvalidPage {
    max_page: u32,
}

/// The unified search entry point (analogous to `SearchWithPlugins.search()`).
pub struct SearchEngine {
    registry: Arc<EngineRegistry>,
    client: Arc<HttpClient>,
    pub config: Arc<Config>,
    suspensions: SuspensionRegistry,
    cache: ResultCache,
    rate_limiter: RateLimiter,
}

impl SearchEngine {
    pub fn new(
        registry: Arc<EngineRegistry>,
        client: Arc<HttpClient>,
        config: Arc<Config>,
    ) -> Self {
        let search = &config.search;
        let cache = ResultCache::new(
            Duration::from_secs_f32(search.cache_ttl.max(0.0)),
            search.cache_max_entries,
        );
        let rate_limiter =
            RateLimiter::new(Duration::from_secs_f32(search.engine_min_interval.max(0.0)));
        Self {
            registry,
            client,
            config,
            suspensions: SuspensionRegistry::default(),
            cache,
            rate_limiter,
        }
    }

    /// One engine request behind the trust guards: a suspended engine is not
    /// queried, a fresh cached result is reused, requests to one engine are
    /// spaced out, and a failure suspends the engine (see `suspension`).
    async fn run_engine(
        &self,
        engine: Arc<dyn Engine>,
        engine_name: &str,
        params: &EngineParams,
        timeout: Duration,
    ) -> Result<EngineResults, EngineError> {
        let now = Instant::now().into_std();
        if let Some((reason, remaining)) = self.suspensions.active(engine_name, now) {
            return Err(EngineError::Suspended {
                reason,
                remaining_secs: remaining.as_secs_f64().ceil() as u64,
            });
        }
        let key = CacheKey::new(engine_name, params);
        if let Some(results) = self.cache.get(&key, now) {
            tracing::trace!(target: "searxng_rs::search", engine = engine_name, results = results.results.len(), "cached results");
            return Ok(results);
        }
        let wait = self
            .rate_limiter
            .reserve(engine_name, now, timeout)
            .map_err(|limited| EngineError::RateLimited(limited.wait.as_secs_f32()))?;
        if !wait.is_zero() {
            tracing::trace!(target: "searxng_rs::search", engine = engine_name, wait_s = wait.as_secs_f32(), "rate limit wait");
            tokio::time::sleep(wait).await;
        }

        let result = tokio::time::timeout(
            timeout.saturating_sub(wait),
            engine.search(params, &self.client),
        )
        .await
        .unwrap_or(Err(EngineError::Timeout));

        let now = Instant::now().into_std();
        match &result {
            Ok(results) => {
                self.suspensions.resume(engine_name);
                self.cache.insert(key, results.clone(), now);
            }
            Err(error) => {
                if let Some(duration) = suspension_time(error, &self.config.search) {
                    self.suspensions
                        .suspend(engine_name, now, duration, &error.to_string());
                }
            }
        }
        result
    }

    pub fn registry(&self) -> &Arc<EngineRegistry> {
        &self.registry
    }

    /// Run a search for a parsed query + resolved engine refs.
    pub async fn search(&self, query: &SearchQuery) -> Result<SearchResponse, anyhow::Error> {
        let max_page = self.config.search.max_page;
        if !(1..=max_page).contains(&query.pageno) {
            return Err(InvalidPage { max_page }.into());
        }

        let start = Instant::now();
        tracing::trace!(target: "searxng_rs::search", query = ?query.query, engines = ?query.enginerefs, safesearch = query.safe_search, pageno = query.pageno, languages = ?query.languages, timeout_limit = ?query.timeout_limit, redirect_to_first_result = query.redirect_to_first_result, external_bang = ?query.external_bang, disabled_engines = ?query.disabled_engines, "search request");
        // 1. External bang (!!ddg ...) → redirect, no engine queries.
        if let Some(bang) = query.external_bang.as_deref() {
            if let Some((_, tmpl)) = crate::query::EXTERNAL_BANGS
                .iter()
                .find(|(name, _)| *name == bang)
            {
                let url = tmpl.replace("{query}", &urlencode(&query.query));
                tracing::trace!(target: "searxng_rs::search", external_bang = bang, redirect_url = ?url, "external bang redirect");
                let resp = SearchResponse {
                    redirect_url: Some(url),
                    ..Default::default()
                };
                tracing::trace!(target: "searxng_rs::search", redirect_url = ?resp.redirect_url, results = 0, time = ?start.elapsed().as_secs_f64(), "search response");
                return Ok(resp);
            }
        }

        // 2. Resolve engines: from explicit !bangs if set, else default selection.
        let mut outcomes = Vec::new();
        let now = Instant::now();

        let engine_refs = if query.enginerefs.is_empty() {
            self.default_engines(query)
        } else {
            query.enginerefs.clone()
        };
        tracing::trace!(target: "searxng_rs::search", engine_refs = ?engine_refs, "resolved engine refs");

        let timeout = resolve_timeout(
            &engine_refs,
            &self.registry,
            query.timeout_limit,
            self.config.search.default_timeout,
            self.config.server.max_request_timeout,
        );
        tracing::trace!(target: "searxng_rs::search", timeout_s = timeout, max_request_timeout = self.config.server.max_request_timeout, "resolved timeout");
        let timeout =
            Duration::try_from_secs_f32(timeout.max(0.1)).context("invalid search timeout")?;

        // 3. Fire all engine requests in parallel.
        let mut tasks = FuturesUnordered::new();
        for engineref in engine_refs {
            let Some(engine) = self.registry.get(&engineref.name) else {
                continue;
            };
            if query
                .disabled_engines
                .contains(&(engineref.name.clone(), engineref.category.clone()))
            {
                continue;
            }
            let cat = if engineref.category == "none" {
                self.registry
                    .categories_for(&engineref.name)
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "general".to_string())
            } else {
                engineref.category.clone()
            };
            let eparams = EngineParams {
                query: query.query.clone(),
                languages: query.languages.clone(),
                safesearch: query.safe_search,
                pageno: query.pageno,
                category: cat.clone(),
            };
            let engine_name = engineref.name.clone();
            tasks.push(async move {
                let start = Instant::now();
                let result = self.run_engine(engine, &engine_name, &eparams, timeout).await;
                let mut input = EngineOutcome {
                    engine: engine_name,
                    category: cat,
                    results: Vec::new(),
                    suggestions: Vec::new(),
                    corrections: Vec::new(),
                    answers: Vec::new(),
                    error: None,
                    elapsed: start.elapsed(),
                };
                input.hydrate(result);
                tracing::trace!(target: "searxng_rs::search", engine = input.engine, category = input.category, results = input.results.len(), error = ?input.error, elapsed = ?input.elapsed.as_secs_f64(), "engine outcome");
                for result in &input.results {
                    tracing::trace!(target: "searxng_rs::search", engine = input.engine, url = ?result.url, title = ?result.title, content_len = result.content.len(), "engine result");
                }
                input
            });
        }

        while let Some(outcome) = tasks.next().await {
            outcomes.push(outcome);
        }

        // 4. Merge into a container.
        let container = merge_outcomes(&outcomes);

        // 5. Feeling lucky: redirect to the first result.
        if query.redirect_to_first_result {
            if let Some(first) = container.results.iter().find(|r| !r.url.is_empty()) {
                let resp = SearchResponse {
                    redirect_url: Some(first.url.clone()),
                    results: container.results.clone(),
                    outcomes,
                    ..Default::default()
                };
                tracing::trace!(target: "searxng_rs::search", redirect_url = ?resp.redirect_url, results = resp.results.len(), time = ?start.elapsed().as_secs_f64(), "search response (feeling lucky)");
                return Ok(resp);
            }
        }

        let resp = SearchResponse {
            redirect_url: None,
            results: container.results,
            suggestions: container.suggestions,
            corrections: container.corrections,
            answers: container.answers,
            unresponsive_engines: outcomes
                .iter()
                .filter(|o| o.error.is_some())
                .map(|o| o.engine.clone())
                .collect(),
            total_time: now.elapsed(),
            outcomes,
        };
        tracing::trace!(target: "searxng_rs::search", results = resp.results.len(), unresponsive = ?resp.unresponsive_engines, suggestions = resp.suggestions.len(), corrections = resp.corrections.len(), answers = resp.answers.len(), time = ?start.elapsed().as_secs_f64(), "search response");
        Ok(resp)
    }

    fn default_engines(&self, query: &SearchQuery) -> Vec<EngineRef> {
        // Select enabled, non-suspended engines in the "general" category.
        self.registry
            .categories
            .get("general")
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|name| {
                let enabled = self.config.engines.is_enabled(name);
                let not_disabled = !query.disabled_engines.iter().any(|(n, _)| n == name);
                enabled && not_disabled
            })
            .map(|name| EngineRef {
                name,
                category: "general".to_string(),
            })
            .collect()
    }
}

/// Timeout resolution copied from `searx/search/__init__.py::_get_requests`.
fn resolve_timeout(
    engine_refs: &[EngineRef],
    registry: &EngineRegistry,
    query_timeout: Option<f32>,
    configured_default_timeout: f32,
    max_request_timeout: f32,
) -> f32 {
    let mut default_timeout = configured_default_timeout;
    for engineref in engine_refs {
        if let Some(timeout) = registry
            .get(&engineref.name)
            .and_then(|engine| engine.timeout())
        {
            default_timeout = default_timeout.max(timeout);
        }
    }
    let resolved = match (max_request_timeout.is_finite(), query_timeout) {
        (false, None) => default_timeout,
        (false, Some(q)) => default_timeout.min(q),
        (true, None) => default_timeout.min(max_request_timeout),
        (true, Some(q)) => q.min(max_request_timeout),
    };
    tracing::trace!(target: "searxng_rs::search", engine_refs = ?engine_refs.iter().map(|e| e.name.clone()).collect::<Vec<_>>(), default_timeout, max_request_timeout, query_timeout = ?query_timeout, resolved_timeout = resolved, "resolved timeout");
    resolved
}

fn urlencode(s: &str) -> String {
    const SET: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'~');
    percent_encoding::utf8_percent_encode(s, SET).to_string()
}

fn merge_outcomes(outcomes: &[EngineOutcome]) -> ResultContainer {
    let mut container = ResultContainer::default();
    let mut seq: u32 = 1;
    for outcome in outcomes {
        let weight = 1.0;
        let pos0 = seq;
        for (i, mut r) in outcome.results.clone().into_iter().enumerate() {
            r.engines = vec![outcome.engine.clone()];
            r.positions = vec![pos0 + i as u32];
            r.score = weight * (pos0 + i as u32) as f32;
            r.category = outcome.category.clone();
            seq += 1;
            container.add(r);
        }
        container.suggestions.extend(outcome.suggestions.clone());
        container.corrections.extend(outcome.corrections.clone());
        container.answers.extend(outcome.answers.clone());
    }
    tracing::trace!(target: "searxng_rs::search", total_results = container.results.len(), total_suggestions = container.suggestions.len(), total_corrections = container.corrections.len(), total_answers = container.answers.len(), "merged outcomes");
    container
}

/// Inputs a `RawTextQuery` parser needs: engine names, shortcuts, categories.
type QueryContext = (
    Vec<String>,
    std::collections::HashMap<String, String>,
    std::collections::HashMap<String, Vec<String>>,
);

/// Build a `RawTextQuery` registry-backed context for query parsing.
fn build_query_context(registry: &EngineRegistry) -> QueryContext {
    let engines: Vec<String> = registry.names();
    let shortcuts = registry.shortcuts.clone();
    let categories = registry.categories.clone();
    (engines, shortcuts, categories)
}

/// Convenience: parse raw `!`/`:`/`<` syntax into a `SearchQuery`.
pub fn parse_query(
    registry: &EngineRegistry,
    raw: &str,
    _safe_search: u8,
    _pageno: u32,
) -> RawTextQuery {
    let (engines, shortcuts, categories) = build_query_context(registry);
    RawTextQuery::new(raw, &[], &engines, &shortcuts, &categories)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_resolution() {
        let empty_registry = EngineRegistry::empty();
        assert_eq!(resolve_timeout(&[], &empty_registry, None, 2.0, 10.0), 2.0);

        let config = Config::default();
        let client = HttpClient::from_config(&config).expect("http client");
        let registry = EngineRegistry::from_config(&config, &client);
        let engines = [EngineRef {
            name: "google".to_string(),
            category: "none".to_string(),
        }];

        assert_eq!(resolve_timeout(&engines, &registry, None, 2.0, 10.0), 6.0);
        assert_eq!(resolve_timeout(&engines, &registry, None, 7.0, 10.0), 7.0);
        assert_eq!(resolve_timeout(&engines, &registry, None, 2.0, 4.0), 4.0);
        assert_eq!(
            resolve_timeout(&engines, &registry, Some(1.0), 2.0, 10.0),
            1.0
        );
        assert_eq!(
            resolve_timeout(&engines, &registry, Some(8.0), 2.0, 10.0),
            8.0
        );
        assert_eq!(
            resolve_timeout(&engines, &registry, Some(12.0), 2.0, 10.0),
            10.0
        );
        assert_eq!(
            resolve_timeout(&engines, &registry, Some(8.0), 2.0, f32::INFINITY),
            6.0
        );
    }
}

#[cfg(test)]
mod guard_tests;
