use serde::{Deserialize, Serialize};

/// A current Firefox, as `gen_useragent()` in SearXNG builds it from
/// `searx/data/useragents.json` (no product suffix: engines block clients
/// that identify as scrapers).
pub const DEFAULT_USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64; rv:157.0) Gecko/20100101 Firefox/157.0";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub instance_name: String,
    pub default_lang: String,
    pub debug: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            instance_name: "SearXNG-rs".to_string(),
            default_lang: "auto".to_string(),
            debug: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Server {
    pub bind_address: String,
    pub port: u16,
    pub max_request_timeout: f32,
    pub allowed_formats: Vec<String>,
}

impl Default for Server {
    fn default() -> Self {
        Self {
            bind_address: "127.0.0.1".to_string(),
            port: 8888,
            max_request_timeout: 10.0,
            allowed_formats: vec!["json".to_string()],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Outgoing {
    pub user_agent: String,
    pub proxy: Option<String>,
    pub verify: bool,
    pub http2: bool,
    pub max_connections_per_host: usize,
}

impl Default for Outgoing {
    fn default() -> Self {
        Self {
            user_agent: DEFAULT_USER_AGENT.to_string(),
            proxy: None,
            verify: true,
            http2: true,
            max_connections_per_host: 8,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Mcp {
    pub enabled: bool,
    /// Allowed Host values for the Streamable HTTP MCP server (DNS-rebinding
    /// protection). Matches "host" or "host:port". Empty = allow any.
    #[serde(default)]
    pub allowed_hosts: Vec<String>,
}

impl Default for Mcp {
    fn default() -> Self {
        Self {
            enabled: false,
            allowed_hosts: vec![
                "localhost".to_string(),
                "127.0.0.1".to_string(),
                "::1".to_string(),
            ],
        }
    }
}
