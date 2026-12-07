//! Find Wikidata items by label or alias through the Wikibase Action API.

use async_trait::async_trait;
use reqwest::header::HeaderValue;
use serde::Deserialize;
use url::Url;

use super::{ScrapeEngineBase, WIKIMEDIA_USER_AGENT};
use crate::engine::http::HttpClient;
use crate::engine::{Engine, EngineError, EngineParams, EngineResults, EngineSpec, SearchResult};

const ENDPOINT: &str = "https://www.wikidata.org/w/api.php";
const ENTITY_URL: &str = "https://www.wikidata.org/wiki/";
const PAGE_SIZE: u32 = 7;
const MAX_OFFSET: u32 = 10_000;

pub struct WikidataEngine {
    base: ScrapeEngineBase,
}

impl WikidataEngine {
    pub fn new(spec: &EngineSpec) -> Self {
        Self {
            base: ScrapeEngineBase {
                name: spec.name.clone(),
                weight: spec.weight,
                timeout: spec.timeout,
            },
        }
    }

    async fn search_at(
        &self,
        params: &EngineParams,
        client: &HttpClient,
        endpoint: &str,
    ) -> Result<EngineResults, EngineError> {
        let offset = params.pageno.saturating_sub(1).saturating_mul(PAGE_SIZE);
        if offset > MAX_OFFSET {
            return Err(EngineError::PaginationUnsupported);
        }

        let requested_language = params.language().unwrap_or("en").to_ascii_lowercase();
        let language = search_language(&requested_language);
        let mut url =
            Url::parse(endpoint).map_err(|error| EngineError::Parse(error.to_string()))?;
        url.query_pairs_mut()
            .append_pair("action", "wbsearchentities")
            .append_pair("format", "json")
            .append_pair("type", "item")
            .append_pair("search", &params.query)
            .append_pair("language", language)
            .append_pair("uselang", language)
            .append_pair("limit", &PAGE_SIZE.to_string())
            .append_pair("continue", &offset.to_string());

        let response = client
            .get_with_user_agent(
                url.as_str(),
                Some(language),
                HeaderValue::from_static(WIKIMEDIA_USER_AGENT),
            )
            .await
            .map_err(|error| EngineError::Request(error.to_string()))?;
        if let Some(error) = EngineError::from_status(response.status().as_u16()) {
            return Err(error);
        }

        let body = response
            .text()
            .await
            .map_err(|error| EngineError::Request(error.to_string()))?;
        parse_results(&body, &self.base.name)
    }
}

fn search_language(language: &str) -> &str {
    match language {
        "auto" => "en",
        // Regional tags from the query parser that wbsearchentities does not accept.
        "en-au" | "es-es" | "es-mx" | "es-ar" | "fr-fr" | "fr-ca" | "fr-be" | "de-de" | "it-it"
        | "pt-pt" | "ru-ru" | "ja-jp" | "ko-kr" | "nl-nl" | "sv-se" => {
            language.split('-').next().unwrap_or(language)
        }
        _ => language,
    }
}

#[async_trait]
impl Engine for WikidataEngine {
    fn name(&self) -> &str {
        &self.base.name
    }

    fn weight(&self) -> f32 {
        self.base.weight
    }

    fn timeout(&self) -> Option<f32> {
        self.base.timeout
    }

    async fn search(
        &self,
        params: &EngineParams,
        client: &HttpClient,
    ) -> Result<EngineResults, EngineError> {
        self.search_at(params, client, ENDPOINT).await
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ApiResponse {
    Error { error: ApiError },
    Matches { search: Vec<EntityMatch> },
}

#[derive(Deserialize)]
struct ApiError {
    code: String,
    info: String,
}

#[derive(Deserialize)]
struct EntityMatch {
    id: String,
    label: Option<String>,
    description: Option<String>,
}

fn parse_results(body: &str, engine_name: &str) -> Result<EngineResults, EngineError> {
    let parsed =
        serde_json::from_str(body).map_err(|error| EngineError::Parse(error.to_string()))?;
    let matches = match parsed {
        ApiResponse::Matches { search } => search,
        ApiResponse::Error { error } if error.code == "ratelimited" => {
            return Err(EngineError::TooManyRequests);
        }
        ApiResponse::Error { error } => {
            return Err(EngineError::Parse(format!(
                "Wikidata {}: {}",
                error.code, error.info
            )));
        }
    };
    let mut results = EngineResults::default();
    for item in matches {
        let Some(number) = item.id.strip_prefix('Q') else {
            continue;
        };
        if number.is_empty() || !number.bytes().all(|digit| digit.is_ascii_digit()) {
            continue;
        }
        let description = item.description.as_deref().unwrap_or_default().trim();
        let content = if description.is_empty() {
            item.id.clone()
        } else {
            format!("{} — {description}", item.id)
        };
        results.add(SearchResult {
            url: format!("{ENTITY_URL}{}", item.id),
            title: item
                .label
                .filter(|label| !label.trim().is_empty())
                .unwrap_or(item.id),
            content,
            engine: engine_name.to_string(),
            ..Default::default()
        });
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_entity_search_and_reports_api_errors() {
        let results = parse_results(
            r#"{"search":[{"id":"Q90","label":"Париж","description":"столица Франции"},{"id":"Q42"},{"id":"P31","label":"not an item"}]}"#,
            "wikidata",
        )
        .expect("entity results");
        assert_eq!(results.results.len(), 2);
        assert_eq!(results.results[0].title, "Париж");
        assert_eq!(results.results[0].url, "https://www.wikidata.org/wiki/Q90");
        assert_eq!(results.results[0].content, "Q90 — столица Франции");
        assert_eq!(results.results[1].title, "Q42");
        assert_eq!(results.results[1].content, "Q42");
        assert!(parse_results(r#"{"search":[]}"#, "wikidata")
            .unwrap()
            .results
            .is_empty());
        assert!(matches!(
            parse_results(
                r#"{"error":{"code":"ratelimited","info":"Slow down"}}"#,
                "wikidata"
            ),
            Err(EngineError::TooManyRequests)
        ));
        assert!(matches!(
            parse_results(r#"{"error":{"code":"badvalue","info":"Invalid language"}}"#, "wikidata"),
            Err(EngineError::Parse(reason)) if reason.contains("Invalid language")
        ));
    }

    #[tokio::test]
    async fn sends_language_offset_and_wikimedia_user_agent() {
        use std::collections::HashMap;
        use std::sync::Arc;

        use axum::{extract::Query, routing::get, Json, Router};
        use reqwest::header::{HeaderMap, USER_AGENT};
        use serde_json::json;

        let router = Router::new().route(
            "/w/api.php",
            get(
                |Query(params): Query<HashMap<String, String>>, headers: HeaderMap| async move {
                    let expected_language = match params["search"].as_str() {
                        "Париж & окрестности" => "ru",
                        "Paris" => "en-us",
                        "Lisboa" => "pt-br",
                        "Мінск" => "be-tarask",
                        _ => {
                            return Json(
                                json!({"error":{"code":"fixture","info":"Unexpected query"}}),
                            )
                        }
                    };
                    let valid = params["action"] == "wbsearchentities"
                        && params["type"] == "item"
                        && params["language"] == expected_language
                        && params["uselang"] == expected_language
                        && params["limit"] == "7"
                        && params["continue"] == "7"
                        && headers[USER_AGENT]
                            == format!(
                                "searxng-rs/{} (https://github.com/atminatana/searxng-rs)",
                                crate::VERSION
                            );
                    if valid {
                        Json(json!({"search":[{"id":"Q90","label":"Париж"}]}))
                    } else {
                        Json(json!({"error":{"code":"fixture","info":"Unexpected search request"}}))
                    }
                },
            ),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind fixture");
        let endpoint = format!(
            "http://{}/w/api.php",
            listener.local_addr().expect("fixture address")
        );
        let server = tokio::spawn(async move {
            axum::serve(listener, router).await.expect("serve fixture");
        });
        let mut client = HttpClient::new(&crate::config::Outgoing::default()).expect("http client");
        Arc::make_mut(&mut client).client = reqwest::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .expect("loopback client");
        let engine = WikidataEngine::new(&EngineSpec {
            name: "wikidata".to_string(),
            enabled: true,
            weight: 1.0,
            timeout: None,
            categories: vec!["general".to_string()],
            custom: None,
        });
        let mut params = EngineParams {
            query: "Париж & окрестности".to_string(),
            languages: vec!["ru-RU".to_string()],
            safesearch: 0,
            pageno: 2,
            category: "general".to_string(),
        };

        for (query, language) in [
            ("Париж & окрестности", "ru-RU"),
            ("Paris", "en-US"),
            ("Lisboa", "pt-BR"),
            ("Мінск", "be-tarask"),
        ] {
            params.query = query.to_string();
            params.languages = vec![language.to_string()];
            let results = engine
                .search_at(&params, &client, &endpoint)
                .await
                .unwrap_or_else(|error| panic!("fixture search for {language}: {error}"));
            assert_eq!(results.results[0].url, "https://www.wikidata.org/wiki/Q90");
        }
        params.pageno = u32::MAX;
        assert!(matches!(
            engine.search_at(&params, &client, &endpoint).await,
            Err(EngineError::PaginationUnsupported)
        ));
        server.abort();
    }
}
