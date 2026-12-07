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
    let search = Arc::new(SearchEngine::new(
        registry.clone(),
        engine_client,
        config.clone(),
    ));
    let api = common::LoopbackServer::start(api::router(AppState {
        config,
        registry,
        search,
    }))
    .await;

    let response = client
        .get(api.url("/search?q=%21fixture+rust&format=json&engines=%2C"))
        .send()
        .await
        .expect("request HTTP search");
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let payload: Value = response.json().await.expect("decode search response");
    assert_eq!(payload["query"], "rust");
    let results = payload["results"].as_array().expect("results array");
    assert_eq!(results.len(), 1, "{payload}");
    assert_eq!(results[0]["title"], "Fixture result");
    assert_eq!(results[0]["url"], "https://example.com/result");

    let response = client
        .get(api.url("/search?q=no+matches+%3Aen&format=json&engines=unknown_engine"))
        .send()
        .await
        .expect("request HTTP search with no results");
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let payload: Value = response.json().await.expect("decode empty search response");
    assert_eq!(payload["query"], "no matches");
    assert!(payload["results"]
        .as_array()
        .expect("results array")
        .is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn cli_explicit_engines_override_bang_and_empty_list_falls_back() {
    let work_dir = tempfile::tempdir().expect("temp dir");
    let (_fixture, config_path) = common::start_json_fixture(work_dir.path()).await;

    for (engines, expected_results) in [(",unknown_engine,", 0), (", ,", 1)] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_searxng-rs"))
            .arg("--config")
            .arg(&config_path)
            .args(["search", "!fixture rust", "--engines", engines, "--json"])
            .current_dir(work_dir.path())
            .env("no_proxy", "127.0.0.1")
            .env("NO_PROXY", "127.0.0.1")
            .output()
            .expect("run CLI search");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).expect("UTF-8 CLI output");
        let json = stdout
            .lines()
            .skip_while(|line| *line != "{")
            .collect::<Vec<_>>()
            .join("\n");
        let payload: Value = serde_json::from_str(&json).expect("decode CLI search");
        let results = payload["results"].as_array().expect("results array");
        assert_eq!(
            results.len(),
            expected_results,
            "engines={engines:?}: {payload}"
        );
    }
}
