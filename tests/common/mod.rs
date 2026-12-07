use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use axum::{extract::Query, http::StatusCode, routing::get, Json, Router};
use serde_json::json;
use tokio::{net::TcpListener, task::JoinHandle};

pub struct LoopbackServer {
    address: SocketAddr,
    task: JoinHandle<()>,
}

impl LoopbackServer {
    pub async fn start(router: Router) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback");
        let address = listener.local_addr().expect("read loopback address");
        let task = tokio::spawn(async move {
            axum::serve(listener, router)
                .await
                .expect("serve loopback router");
        });
        Self { address, task }
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.address)
    }
}

impl Drop for LoopbackServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub async fn start_json_fixture(work_dir: &Path) -> (LoopbackServer, PathBuf) {
    let router = Router::new()
        .route(
            "/search",
            get(|Query(params): Query<HashMap<String, String>>| async move {
                if params.get("q").map(String::as_str) != Some("rust") {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error": "expected q=rust"})),
                    );
                }
                (
                    StatusCode::OK,
                    Json(json!({
                        "items": [{
                            "title": "Fixture result",
                            "url": "https://example.com/result"
                        }]
                    })),
                )
            }),
        )
        .route("/blocked", get(|| async { StatusCode::FORBIDDEN }));
    let server = LoopbackServer::start(router).await;
    let config_path = work_dir.join("searxng-rs.toml");
    std::fs::write(
        &config_path,
        format!(
            r#"
[general]
debug = true

[[engines.custom]]
name = "fixture"
type = "json"
enabled = true
categories = ["it"]
search_url = "{}?q={{query}}"
results_query = "items"
title_query = "title"
url_query = "url"
"#,
            server.url("/search")
        ),
    )
    .expect("write fixture config");
    (server, config_path)
}
