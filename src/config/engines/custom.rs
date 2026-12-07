use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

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
    #[serde(
        flatten,
        deserialize_with = "deserialize_kind",
        serialize_with = "serialize_kind"
    )]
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

#[derive(Deserialize, Serialize)]
struct KindFields {
    kind: Option<CustomEngineKind>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    inline_type: Option<String>,
}

fn deserialize_kind<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<CustomEngineKind, D::Error> {
    let fields = KindFields::deserialize(deserializer)?;
    // Preserve the selection of existing configurations with an explicit kind.
    if let Some(kind) = fields.kind {
        return Ok(kind);
    }
    match fields.inline_type.as_deref() {
        None | Some("xpath") => Ok(CustomEngineKind::Xpath),
        Some("json") => Ok(CustomEngineKind::Json),
        Some(other) => Err(D::Error::unknown_variant(other, &["xpath", "json"])),
    }
}

fn serialize_kind<S: Serializer>(
    kind: &CustomEngineKind,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    KindFields {
        kind: Some(kind.clone()),
        inline_type: None,
    }
    .serialize(serializer)
}
