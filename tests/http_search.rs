mod common;

use std::sync::Arc;
use std::time::Duration;

use searxng_rs::api::{self, AppState};
use searxng_rs::config::Config;
use searxng_rs::engine::{http::HttpClient, EngineRegistry};
use searxng_rs::search::SearchEngine;
use serde_json::Value;

#[tokio::test]
async fn http_search_returns_local_json_result() {
    let work_dir = tempfile::tempdir().expect("temp dir");
    let (_fixture, config_path) = common::start_json_fixture(work_dir.path()).await;
    let config = Arc::new(Config::load(Some(&config_path)).expect("load fixture config"));
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(15))
        .build()
        .expect("create loopback HTTP client");
    let mut engine_client = HttpClient::from_config(&config).expect("create engine HTTP client");
    Arc::make_mut(&mut engine_client).client = client.clone();
    let registry = Arc::new(EngineRegistry::from_config(&config, &engine_client));
    let search = Arc::new(SearchEngine::new(registry.clone(), engine_client, config.clone()));
    let api = common::LoopbackServer::start(api::router(AppState {
        config,
        registry,
        search,
    }))
    .await;

    let response = client
        .get(api.url("/search?q=rust&format=json"))
        .send()
        .await
        .expect("request HTTP search");
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let payload: Value = response.json().await.expect("decode search response");
    let results = payload["results"].as_array().expect("results array");
    assert_eq!(results.len(), 1, "{payload}");
    assert_eq!(results[0]["title"], "Fixture result");
    assert_eq!(results[0]["url"], "https://example.com/result");
}
