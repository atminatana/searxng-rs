//! Engine results, request parameters, and configuration specifications.

use serde::Serialize;

use crate::config::{Config, CustomEngine, EngineTuning};

/// A single search result as produced by an engine. Mirrors SearXNG's
/// `MainResult` (title, content, url, engines, score, positions, ...).
#[derive(Debug, Clone, Default, Serialize)]
pub struct SearchResult {
    pub url: String,
    pub title: String,
    pub content: String,
    pub engine: String,
    #[serde(default)]
    pub engines: Vec<String>,
    #[serde(default)]
    pub positions: Vec<u32>,
    pub score: f32,
    pub category: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub img_src: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published_date: Option<String>,
}

impl SearchResult {
    pub fn empty(engine: &str) -> Self {
        Self {
            engine: engine.to_string(),
            ..Default::default()
        }
    }
}

/// Everything an engine returns besides plain results.
#[derive(Debug, Clone, Default)]
pub struct EngineResults {
    pub results: Vec<SearchResult>,
    pub suggestions: Vec<String>,
    pub corrections: Vec<String>,
    pub answers: Vec<String>,
}

impl EngineResults {
    pub fn add(&mut self, r: SearchResult) {
        self.results.push(r);
    }
    pub fn push(&mut self, r: SearchResult) {
        self.results.push(r);
    }
}

/// Parameters passed to every engine search. Built from a `SearchQuery`.
#[derive(Debug, Clone)]
pub struct EngineParams {
    pub query: String,
    pub languages: Vec<String>,
    pub safesearch: u8,
    pub pageno: u32,
    pub category: String,
}

/// SearXNG's "all languages" tag: the same as no language at all.
const ALL_LANGUAGES: &str = "all";

impl EngineParams {
    /// The requested language, or `None` when none is set, it is blank or
    /// it is `ALL_LANGUAGES` (case-insensitive).
    pub fn language(&self) -> Option<&str> {
        let language = self.languages.first()?;
        if language.trim().is_empty() || language.eq_ignore_ascii_case(ALL_LANGUAGES) {
            return None;
        }
        Some(language.as_str())
    }
}

/// How one engine is parametrisated in the config.
#[derive(Debug, Clone)]
pub struct EngineSpec {
    pub name: String,
    pub enabled: bool,
    pub weight: f32,
    pub timeout: Option<f32>,
    pub categories: Vec<String>,
    pub custom: Option<CustomEngine>,
}

impl EngineSpec {
    pub fn from_config(cfg: &Config) -> Vec<EngineSpec> {
        let mut specs = Vec::new();

        for (name, tuning) in &cfg.engines.named {
            let (weight, timeout) = real_tuning(tuning);
            let categories = engine_categories(name);
            specs.push(EngineSpec {
                name: name.clone(),
                enabled: tuning.enabled,
                weight,
                timeout,
                categories,
                custom: None,
            });
        }

        for custom in &cfg.engines.custom {
            specs.push(EngineSpec {
                name: custom.name.clone(),
                enabled: custom.enabled,
                weight: if custom.weight > 0.0 {
                    custom.weight
                } else {
                    1.0
                },
                timeout: None,
                categories: if custom.categories.is_empty() {
                    vec!["general".to_string()]
                } else {
                    custom.categories.clone()
                },
                custom: Some(custom.clone()),
            });
        }
        specs
    }
}

fn real_tuning(t: &EngineTuning) -> (f32, Option<f32>) {
    let weight = if t.weight > 0.0 { t.weight } else { 1.0 };
    (weight, t.timeout)
}

fn engine_categories(name: &str) -> Vec<String> {
    // Default categories for built-in engines. Custom engines declare their
    // own. Kept small — mirrors the `categories` attribute of each engine
    // module in SearXNG.
    let cat = match name {
        "google" | "bing" | "brave" | "yandex" | "duckduckgo" | "startpage" | "qwant" | "yahoo" => {
            "general"
        }
        "baidu" | "naver" => "general",
        "wikipedia" | "wikidata" => "general",
        "wikcommons" => "images",
        "google_news" | "bing_news" => "news",
        "google_images" | "bing_images" => "images",
        "github" | "gitlab" => "it",
        "npm" | "pypi" | "docker_hub" | "crates" => "it",
        "hackernews" => "it",
        _ => "general",
    };
    vec![cat.to_string()]
}
