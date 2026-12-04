use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum CustomEngineKind {
    #[default]
    Xpath,
    Json,
}

/// A configurable engine defined in TOML without any Rust code.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomEngine {
    pub name: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub weight: f32,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub kind: CustomEngineKind,
    /// URL template with `{query}` / `{pageno}` placeholders, e.g.
    /// `https://example.com/search?q={query}&page={pageno}`
    pub search_url: String,
    // XPath selectors (for type = "xpath")
    pub results_xpath: Option<String>,
    pub url_xpath: Option<String>,
    pub title_xpath: Option<String>,
    pub content_xpath: Option<String>,
    pub suggestion_xpath: Option<String>,
    // JSON selectors (for type = "json")
    pub results_query: Option<String>,
    pub url_query: Option<String>,
    pub title_query: Option<String>,
    pub content_query: Option<String>,
    pub suggestion_query: Option<String>,
}

impl CustomEngine {
    pub fn is_xpath(&self) -> bool {
        matches!(self.kind, CustomEngineKind::Xpath)
    }
}
