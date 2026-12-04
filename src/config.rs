use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

mod application;
mod engines;
mod search;

pub use application::{DEFAULT_USER_AGENT, General, Mcp, Outgoing, Server};
pub use engines::{CustomEngine, CustomEngineKind, EngineConfig, EngineTuning};
pub use search::{Search, SuspendedTimes};

/// Complete, validated application configuration. All fields have defaults, so
/// a config file is optional.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub server: Server,
    pub search: Search,
    pub outgoing: Outgoing,
    pub mcp: Mcp,
    pub engines: EngineConfig,
}

impl Config {
    pub fn load(path: Option<&Path>) -> Result<Config> {
        let config_path = resolve_config_path(path)?;
        let mut cfg: Config = match &config_path {
            Some(p) => {
                let raw = std::fs::read_to_string(p)
                    .with_context(|| format!("failed to read config file {}", p.display()))?;
                toml::from_str(&raw).with_context(|| format!("failed to parse config {}", p.display()))?
            }
            None => Config::default(),
        };
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&mut self) -> Result<()> {
        self.engines.validate()?;
        Ok(())
    }

    /// Build the list of enabled engine names (both named and custom engines).
    pub fn enabled_engine_names(&self) -> Vec<String> {
        self.engines
            .enabled_names()
            .into_iter()
            .map(|s| s.to_string())
            .collect()
    }
}

/// Resolve the config path: `--config` flag, then $SEARXNG_RS_CONFIG,
/// then `./searxng-rs.toml` if present. Returns None to mean "defaults only".
fn resolve_config_path(explicit: Option<&Path>) -> Result<Option<std::path::PathBuf>> {
    if let Some(p) = explicit {
        return Ok(Some(p.to_path_buf()));
    }
    if let Ok(env) = std::env::var("SEARXNG_RS_CONFIG") {
        return Ok(Some(std::path::PathBuf::from(env)));
    }
    let local = Path::new("./searxng-rs.toml");
    if local.exists() {
        return Ok(Some(local.to_path_buf()));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_valid() {
        let mut cfg = Config::default();
        assert!(cfg.validate().is_ok());
        assert!(cfg.enabled_engine_names().iter().any(|n| n == "google"));
    }

    #[test]
    fn parses_toml() {
        let raw = r#"
[general]
instance_name = "Test"

[engines]
google = { enabled = false }
custom_pet = { enabled = true, timeout = 3.0 }

[[engines.custom]]
name = "my_site"
type = "xpath"
search_url = "https://e.com/s?q={query}"
results_xpath = "//div"
enabled = true
"#;
        let mut cfg: Config = toml::from_str(raw).unwrap();
        assert_eq!(cfg.general.instance_name, "Test");
        assert!(!cfg.engines.is_enabled("google"));
        assert!(cfg.engines.is_enabled("custom_pet"));
        assert!(cfg.engines.is_enabled("my_site"));
        cfg.validate().unwrap();
    }

    #[test]
    fn rejects_custom_named_collision() {
        let raw = r#"
[engines]
google = { enabled = true }

[[engines.custom]]
name = "google"
type = "xpath"
search_url = "x"
"#;
        let mut cfg: Config = toml::from_str(raw).unwrap();
        assert!(cfg.validate().is_err());
    }
}
