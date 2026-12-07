//! Engine registry.
use std::collections::HashMap;
use std::sync::Arc;

use crate::config::Config;
use crate::engine::http::HttpClient;

use super::engines;
use super::json_engine;
use super::types::EngineSpec;
use super::xpath_engine;
use super::Engine;

/// Registry of all loaded engines, pre-built from the `Config`.
pub struct EngineRegistry {
    engines: HashMap<String, Arc<dyn Engine>>,
    /// engine name → engine shortcuts (`!g` → google).
    pub shortcuts: HashMap<String, String>,
    /// category → engine names.
    pub categories: HashMap<String, Vec<String>>,
    /// Specs in load order (enabled + disabled).
    pub specs: Vec<EngineSpec>,
}

impl EngineRegistry {
    /// Empty registry for tests.
    #[cfg(test)]
    pub(crate) fn empty() -> Self {
        Self {
            engines: HashMap::new(),
            shortcuts: HashMap::new(),
            categories: HashMap::new(),
            specs: vec![],
        }
    }

    /// Registry over the given engines for tests (category "general").
    #[cfg(test)]
    pub(crate) fn with_engines(engines: Vec<(&str, Arc<dyn Engine>)>) -> Self {
        let mut map: HashMap<String, Arc<dyn Engine>> = HashMap::new();
        let mut categories: HashMap<String, Vec<String>> = HashMap::new();
        let mut specs = Vec::new();
        for (name, engine) in engines {
            map.insert(name.to_string(), engine);
            categories
                .entry("general".to_string())
                .or_default()
                .push(name.to_string());
            specs.push(EngineSpec {
                name: name.to_string(),
                enabled: true,
                weight: 1.0,
                timeout: None,
                categories: vec!["general".to_string()],
                custom: None,
            });
        }
        Self {
            engines: map,
            shortcuts: default_shortcuts(),
            categories,
            specs,
        }
    }

    pub fn from_config(cfg: &Config, _client: &HttpClient) -> Self {
        let specs = EngineSpec::from_config(cfg);
        let mut engines: HashMap<String, Arc<dyn Engine>> = HashMap::new();
        let mut categories: HashMap<String, Vec<String>> = HashMap::new();
        let shortcuts = default_shortcuts();

        for spec in &specs {
            let engine: Option<Arc<dyn Engine>> = if let Some(custom) = &spec.custom {
                match custom.kind {
                    crate::config::CustomEngineKind::Xpath => {
                        Some(Arc::new(xpath_engine::XpathEngine::new(custom.clone())))
                    }
                    crate::config::CustomEngineKind::Json => {
                        Some(Arc::new(json_engine::JsonEngine::new(custom.clone())))
                    }
                }
            } else {
                engines::builtin(spec)
            };
            if let Some(engine) = engine {
                for cat in &spec.categories {
                    categories
                        .entry(cat.clone())
                        .or_default()
                        .push(spec.name.clone());
                }
                engines.insert(spec.name.clone(), engine);
            }
        }

        Self {
            engines,
            shortcuts,
            categories,
            specs,
        }
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn Engine>> {
        self.engines.get(name).cloned()
    }

    pub fn names(&self) -> Vec<String> {
        self.engines.keys().cloned().collect()
    }

    pub fn is_loaded(&self, name: &str) -> bool {
        self.engines.contains_key(name)
    }

    pub fn categories_for(&self, name: &str) -> Vec<String> {
        self.specs
            .iter()
            .find(|s| s.name == name)
            .map(|s| s.categories.clone())
            .unwrap_or_default()
    }
}

fn default_shortcuts() -> HashMap<String, String> {
    let mut m = HashMap::new();
    m.insert("g".to_string(), "google".to_string());
    m.insert("gg".to_string(), "google".to_string());
    m.insert("b".to_string(), "bing".to_string());
    m.insert("ddg".to_string(), "duckduckgo".to_string());
    m.insert("brave".to_string(), "brave".to_string());
    m.insert("wp".to_string(), "wikipedia".to_string());
    m.insert("wt".to_string(), "wikipedia".to_string());
    m.insert("wd".to_string(), "wikidata".to_string());
    m.insert("ya".to_string(), "yandex".to_string());
    m.insert("yh".to_string(), "yahoo".to_string());
    m.insert("gh".to_string(), "github".to_string());
    m.insert("gl".to_string(), "gitlab".to_string());
    m.insert("hn".to_string(), "hackernews".to_string());
    m.insert("sp".to_string(), "startpage".to_string());
    m.insert("dh".to_string(), "docker_hub".to_string());
    m
}
