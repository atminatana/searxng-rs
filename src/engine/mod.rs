//! Engine framework: the `Engine` trait, typed results, errors, and the
//! engine registry. Port of `searx/enginelib` + `searx/result_types` from
//! SearXNG.

use self::http::HttpClient;

pub mod engines;
mod error;
pub mod http;
pub mod json_engine;
mod registry;
mod types;
pub mod xpath_engine;

pub use error::EngineError;
pub use registry::EngineRegistry;
pub use types::{EngineParams, EngineResults, EngineSpec, SearchResult};

/// A concrete, runnable engine.
#[async_trait::async_trait]
pub trait Engine: Send + Sync {
    fn name(&self) -> &str;
    fn weight(&self) -> f32 {
        1.0
    }
    fn timeout(&self) -> Option<f32> {
        None
    }
    async fn search(
        &self,
        params: &EngineParams,
        client: &HttpClient,
    ) -> Result<EngineResults, EngineError>;
}

/// Normalize whitespace like SearXNG's `WHITESPACE_REGEX` (collapse runs of
/// whitespace to a single space and trim).
pub fn normalize_text(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::engine::http::HttpClient;

    fn params_with_languages(languages: &[&str]) -> EngineParams {
        EngineParams {
            query: "rust".to_string(),
            languages: languages.iter().map(|l| l.to_string()).collect(),
            safesearch: 0,
            pageno: 1,
            category: "general".to_string(),
        }
    }

    #[test]
    fn language_all_means_no_language() {
        assert_eq!(params_with_languages(&[]).language(), None);
        assert_eq!(params_with_languages(&["all"]).language(), None);
        assert_eq!(params_with_languages(&["ALL"]).language(), None);
        assert_eq!(params_with_languages(&[""]).language(), None);
        assert_eq!(params_with_languages(&["de-DE"]).language(), Some("de-DE"));
    }

    #[test]
    fn wikidata_is_available_in_the_default_and_shipped_configs() {
        let shipped =
            toml::from_str(include_str!("../../searxng-rs.toml")).expect("shipped config");
        for config in [Config::default(), shipped] {
            let client = HttpClient::from_config(&config).expect("http client");
            let registry = EngineRegistry::from_config(&config, &client);
            assert!(config.engines.is_enabled("wikidata"));
            assert_eq!(
                registry
                    .get("wikidata")
                    .expect("wikidata registered")
                    .name(),
                "wikidata"
            );
            let query = crate::search::parse_query(&registry, "!wd Paris", 0, 1);
            assert_eq!(query.get_query(), "Paris");
            assert_eq!(query.enginerefs[0].name, "wikidata");
        }
    }

    #[test]
    fn normalize_whitespace() {
        assert_eq!(normalize_text("  a   b\nc\t "), "a b c");
    }
}
