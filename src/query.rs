//! Raw text query parsing: `!bang` (engine/category), `!!` (feeling lucky),
//! `!!bang` (external bang), `:lang`, `<timeout>`.
//!
//! Port of `searx/query.py` from SearXNG.

use serde::Serialize;

mod parsers;

pub use parsers::{is_valid_language_code, EXTERNAL_BANGS, KNOWN_LANGUAGE_CODES};

/// Reference to an engine, optionally restricted to a category.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct EngineRef {
    pub name: String,
    pub category: String,
}

/// Use a nonempty explicit engine list first, then the engines selected by bangs.
/// An empty result lets the search layer pick its default engines.
pub fn select_engine_refs(requested: Option<&str>, bang_refs: Vec<EngineRef>) -> Vec<EngineRef> {
    let requested_refs: Vec<EngineRef> = requested
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| EngineRef {
            name: name.to_string(),
            category: "none".to_string(),
        })
        .collect();
    if requested_refs.is_empty() {
        return bang_refs;
    }
    requested_refs
}

/// A parsed raw text query (port of `RawTextQuery`).
#[derive(Debug, Clone, Default)]
pub struct RawTextQuery {
    pub query: String,
    pub disabled_engines: Vec<(String, String)>,
    /// Engines that may be referenced by `!bang`.
    pub available_engines: Vec<String>,
    /// engine name → engine name (shortcut map).
    pub engine_shortcuts: std::collections::HashMap<String, String>,
    /// category name → engine names.
    pub categories: std::collections::HashMap<String, Vec<String>>,

    pub enginerefs: Vec<EngineRef>,
    pub languages: Vec<String>,
    pub timeout_limit: Option<f32>,
    pub external_bang: Option<String>,
    pub specific: bool,
    pub redirect_to_first_result: bool,

    query_parts: Vec<String>,
    user_query_parts: Vec<String>,
}

impl RawTextQuery {
    pub fn new(
        query: &str,
        disabled_engines: &[(String, String)],
        available_engines: &[String],
        engine_shortcuts: &std::collections::HashMap<String, String>,
        categories: &std::collections::HashMap<String, Vec<String>>,
    ) -> Self {
        let mut rq = RawTextQuery {
            query: query.to_string(),
            disabled_engines: disabled_engines.to_vec(),
            available_engines: available_engines.to_vec(),
            engine_shortcuts: engine_shortcuts.clone(),
            categories: categories.clone(),
            ..Default::default()
        };
        rq.parse_query_parts();
        tracing::trace!(target: "searxng_rs::query", query = ?rq.query, get_query = ?rq.get_query(), enginerefs = ?rq.enginerefs, languages = ?rq.languages, timeout_limit = ?rq.timeout_limit, external_bang = ?rq.external_bang, specific = ?rq.specific, redirect_to_first_result = ?rq.redirect_to_first_result, disabled_engines = ?rq.disabled_engines, "parsed query");
        rq
    }

    /// The pure user query without the special `!`, `:`, `<` parts.
    pub fn get_query(&self) -> String {
        self.user_query_parts.join(" ")
    }

    /// Full query including special parts (port of `getFullQuery`).
    pub fn get_full_query(&self) -> String {
        let mut parts = self.query_parts.clone();
        parts.push(self.get_query());
        parts.retain(|s| !s.is_empty());
        parts.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn test_rq(query: &str) -> RawTextQuery {
        let shortcuts: HashMap<String, String> = [("g".to_string(), "google".to_string())]
            .into_iter()
            .collect();
        let cats: HashMap<String, Vec<String>> = [(
            "general".to_string(),
            vec!["google".to_string(), "bing".to_string()],
        )]
        .into_iter()
        .collect();
        RawTextQuery::new(
            query,
            &[],
            &[
                "google".to_string(),
                "bing".to_string(),
                "duckduckgo".to_string(),
            ],
            &shortcuts,
            &cats,
        )
    }

    #[test]
    fn parses_plain_query() {
        let rq = test_rq("hello world");
        assert_eq!(rq.get_query(), "hello world");
        assert!(rq.enginerefs.is_empty());
        assert!(rq.languages.is_empty());
        assert!(rq.timeout_limit.is_none());
    }

    #[test]
    fn parses_engine_bang() {
        let rq = test_rq("!google rust");
        assert_eq!(rq.enginerefs.len(), 1);
        assert_eq!(rq.enginerefs[0].name, "google");
        assert!(rq.specific);
        assert_eq!(rq.get_query(), "rust");
    }

    #[test]
    fn parses_engine_shortcut() {
        let rq = test_rq("!g rust");
        assert_eq!(rq.enginerefs[0].name, "google");
    }

    #[test]
    fn parses_category_bang() {
        let rq = test_rq("!general rust");
        assert_eq!(rq.enginerefs.len(), 2);
    }

    #[test]
    fn parses_language() {
        let rq = test_rq(":fr bonjour");
        assert_eq!(rq.languages, vec!["fr"]);
        let rq = test_rq(":en_us hello");
        assert_eq!(rq.languages, vec!["en-US"]);
        let rq = test_rq(":all rust");
        assert_eq!(rq.languages, vec!["all"]);
        assert_eq!(rq.get_query(), "rust");
    }

    #[test]
    fn parses_timeout_seconds() {
        let rq = test_rq("<3 test");
        assert_eq!(rq.timeout_limit, Some(3.0));
    }

    #[test]
    fn parses_timeout_millis() {
        let rq = test_rq("<850 test");
        assert_eq!(rq.timeout_limit, Some(0.85));
    }

    #[test]
    fn parses_feeling_lucky() {
        let rq = test_rq("!! hello");
        assert!(rq.redirect_to_first_result);
    }

    #[test]
    fn parses_external_bang() {
        let rq = test_rq("!!ddg hello");
        assert_eq!(rq.external_bang.as_deref(), Some("ddg"));
    }

    #[test]
    fn full_query() {
        let rq = test_rq("!google :fr hello world");
        assert!(rq.get_full_query().contains("hello world"));
        assert!(rq.get_full_query().contains("google"));
        assert_eq!(rq.get_query(), "hello world");
    }
}
