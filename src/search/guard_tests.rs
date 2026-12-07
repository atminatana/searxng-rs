use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use async_trait::async_trait;

use super::*;
use crate::engine::SearchResult;

const ENGINE: &str = "scripted";

/// Engine that replays scripted outcomes and counts real calls.
struct ScriptedEngine {
    calls: AtomicU32,
    script: Mutex<VecDeque<Result<EngineResults, EngineError>>>,
}

#[async_trait]
impl Engine for ScriptedEngine {
    fn name(&self) -> &str {
        ENGINE
    }

    async fn search(&self, _: &EngineParams, _: &HttpClient) -> Result<EngineResults, EngineError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.script
            .lock()
            .expect("script")
            .pop_front()
            .expect("script exhausted")
    }
}

impl ScriptedEngine {
    fn calls(&self) -> u32 {
        self.calls.load(Ordering::SeqCst)
    }
}

fn one_result() -> Result<EngineResults, EngineError> {
    let mut results = EngineResults::default();
    results.add(SearchResult {
        url: "https://example.com/".to_string(),
        title: "Example".to_string(),
        engine: ENGINE.to_string(),
        ..Default::default()
    });
    Ok(results)
}

/// Guards off unless a test turns one on.
fn quiet_config() -> Config {
    let mut config = Config::default();
    config.search.cache_ttl = 0.0;
    config.search.engine_min_interval = 0.0;
    config
}

fn search_engine(
    script: Vec<Result<EngineResults, EngineError>>,
    config: Config,
) -> (Arc<ScriptedEngine>, SearchEngine) {
    let engine = Arc::new(ScriptedEngine {
        calls: AtomicU32::new(0),
        script: Mutex::new(script.into()),
    });
    let registry = Arc::new(EngineRegistry::with_engines(vec![(ENGINE, engine.clone())]));
    let client = HttpClient::new(&config.outgoing).expect("http client");
    (
        engine,
        SearchEngine::new(registry, client, Arc::new(config)),
    )
}

fn query() -> SearchQuery {
    let mut query = SearchQuery::simple("rust", 0);
    query.enginerefs = vec![EngineRef {
        name: ENGINE.to_string(),
        category: "none".to_string(),
    }];
    query
}

#[tokio::test]
async fn rejects_out_of_range_pages_before_calling_engines() {
    let mut config = quiet_config();
    config.search.max_page = 2;
    let (engine, search) = search_engine(vec![one_result(), one_result()], config);
    let mut query = query();

    for pageno in [0, 3] {
        query.pageno = pageno;
        let response = search.search(&query).await;
        assert_eq!(engine.calls(), 0, "page {pageno} reached the engine");
        let error = response.expect_err("out-of-range page was accepted");
        assert_eq!(error.to_string(), "pageno must be between 1 and 2");
    }

    for pageno in [1, 2] {
        query.pageno = pageno;
        let response = search.search(&query).await.expect("valid page");
        assert_eq!(response.results.len(), 1);
    }
    assert_eq!(engine.calls(), 2);
}

#[tokio::test]
async fn failed_engine_is_suspended_and_not_queried_again() {
    let (engine, search) = search_engine(
        vec![Err(EngineError::Captcha), one_result()],
        quiet_config(),
    );

    let first = search.search(&query()).await.expect("search");
    assert!(matches!(
        first.outcomes[0].error,
        Some(EngineError::Captcha)
    ));

    let second = search.search(&query()).await.expect("search");
    let error = second.outcomes[0].error.as_ref().expect("suspended error");
    assert!(matches!(error, EngineError::Suspended { .. }), "{error:?}");
    assert_eq!(
        error.to_string(),
        "engine suspended: CAPTCHA required; 3600s left"
    );
    assert_eq!(second.unresponsive_engines, vec![ENGINE]);
    assert_eq!(engine.calls(), 1, "suspended engine must not be queried");
}

#[tokio::test]
async fn duckduckgo_pagination_error_does_not_suspend_engine() {
    let config = Arc::new(quiet_config());
    let client = HttpClient::new(&config.outgoing).expect("http client");
    let registry = Arc::new(EngineRegistry::from_config(&config, &client));
    let search = SearchEngine::new(registry, client, config);
    let mut query = SearchQuery::simple("rust", 0);
    query.enginerefs.push(EngineRef {
        name: "duckduckgo".to_string(),
        category: "general".to_string(),
    });
    query.pageno = 2;

    let response = search.search(&query).await.expect("search");
    let error = response.outcomes[0]
        .error
        .as_ref()
        .expect("pagination error");

    assert_eq!(search.suspensions.continuous_errors("duckduckgo"), 0);
    assert_eq!(error.to_string(), "pagination is not supported");
}

#[tokio::test]
async fn success_resets_the_error_count() {
    let mut config = quiet_config();
    config.search.suspended_times.captcha = 0;
    let (engine, search) = search_engine(vec![Err(EngineError::Captcha), one_result()], config);

    search.search(&query()).await.expect("search");
    assert_eq!(search.suspensions.continuous_errors(ENGINE), 1);

    let second = search.search(&query()).await.expect("search");
    assert_eq!(second.results.len(), 1);
    assert_eq!(engine.calls(), 2);
    assert_eq!(search.suspensions.continuous_errors(ENGINE), 0);
}

#[tokio::test]
async fn repeated_query_is_served_from_the_cache() {
    let mut config = quiet_config();
    config.search.cache_ttl = 300.0;
    let (engine, search) = search_engine(vec![one_result()], config);

    let first = search.search(&query()).await.expect("search");
    let second = search.search(&query()).await.expect("search");

    assert_eq!(first.results.len(), 1);
    assert_eq!(second.results.len(), 1);
    assert_eq!(second.results[0].url, "https://example.com/");
    assert_eq!(engine.calls(), 1, "second search must hit the cache");
}

#[tokio::test]
async fn errors_are_not_cached() {
    let mut config = quiet_config();
    config.search.cache_ttl = 300.0;
    config.search.suspended_times.captcha = 0;
    let (engine, search) = search_engine(vec![Err(EngineError::Captcha), one_result()], config);

    let first = search.search(&query()).await.expect("search");
    assert!(first.results.is_empty());
    let second = search.search(&query()).await.expect("search");

    assert_eq!(second.results.len(), 1);
    assert_eq!(engine.calls(), 2);
}

#[tokio::test(start_paused = true)]
async fn configured_default_timeout_limits_rate_limit_wait() {
    let mut config = quiet_config();
    config.search.default_timeout = 1.0;
    config.search.engine_min_interval = 2.0;
    let (engine, search) = search_engine(vec![one_result(), one_result()], config);

    let first = search.search(&query()).await.expect("first search");
    assert_eq!(first.results.len(), 1);
    let second = search.search(&query()).await.expect("second search");
    assert!(matches!(
        second.outcomes[0].error,
        Some(EngineError::RateLimited(_))
    ));
    assert_eq!(
        engine.calls(),
        1,
        "the second call cannot wait for its slot"
    );
}

#[tokio::test(start_paused = true)]
async fn requests_to_one_engine_are_spaced_by_the_interval() {
    let mut config = quiet_config();
    config.search.engine_min_interval = 1.0;
    let (engine, search) = search_engine(vec![one_result(), one_result()], config);

    let started = Instant::now();
    search.search(&query()).await.expect("search");
    search.search(&query()).await.expect("search");

    assert!(
        started.elapsed() >= Duration::from_secs(1),
        "second request waited for its slot"
    );
    assert_eq!(engine.calls(), 2);
}

#[tokio::test(start_paused = true)]
async fn wait_longer_than_the_timeout_is_refused() {
    let mut config = quiet_config();
    config.search.engine_min_interval = 1.0;
    let (engine, search) = search_engine(vec![one_result()], config);
    let mut query = query();
    query.timeout_limit = Some(0.5);

    search.search(&query).await.expect("search");
    let second = search.search(&query).await.expect("search");

    let error = second.outcomes[0]
        .error
        .as_ref()
        .expect("rate limited error");
    assert!(matches!(error, EngineError::RateLimited(_)), "{error:?}");
    assert_eq!(engine.calls(), 1);
}
