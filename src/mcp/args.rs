use rmcp::schemars;
use serde::{Deserialize, Serialize};

/// Arguments of the `search` MCP tool.
#[derive(Debug, Clone, Deserialize, schemars::JsonSchema, Serialize)]
pub(super) struct SearchToolArgs {
    /// The search query text.
    pub(super) query: String,
    /// Comma-separated engine names to query (e.g. "bing,duckduckgo"); valid
    /// names and their categories are listed by `engine_status`. Named engines
    /// of any category (general, it, news, images) can be requested; unknown
    /// names are reported when nothing is found or diagnostics are requested.
    /// Empty names (stray commas) are ignored. Omitted, empty or no names
    /// left: engines picked by `!bang` shortcuts in `query`, otherwise the
    /// enabled "general" engines.
    #[serde(default)]
    pub(super) engines: Option<String>,
    /// Safe search level: 0 off, 1 moderate, 2 strict. Omitted = server config.
    #[serde(default)]
    pub(super) safesearch: Option<u8>,
    /// Language tag such as "en" or "de-DE".
    #[serde(default)]
    pub(super) language: Option<String>,
    /// Result page number (1 through the server's configured maximum).
    #[serde(default)]
    pub(super) pageno: Option<u32>,
    /// Return a JSON object with results, engine errors and unknown names,
    /// including when some engines succeeded. Default: false (legacy response).
    #[serde(default)]
    pub(super) include_diagnostics: bool,
}

/// Arguments of the `engine_status` MCP tool.
#[derive(Debug, Clone, Deserialize, schemars::JsonSchema, Serialize)]
pub(super) struct EngineStatusArgs {
    /// If given, only show details for this engine name.
    #[serde(default)]
    pub(super) engine: Option<String>,
}
