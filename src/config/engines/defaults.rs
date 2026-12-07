use std::collections::HashMap;

use super::{EngineConfig, EngineTuning};

impl Default for EngineConfig {
    fn default() -> Self {
        let mut named: HashMap<_, _> = [
            "bing",
            "duckduckgo",
            "wikidata",
            "yandex",
            "brave",
            "yahoo",
            "baidu",
            "naver",
            "startpage",
            "google_news",
            "bing_news",
            "google_images",
            "bing_images",
            "github",
            "gitlab",
            "npm",
            "pypi",
            "docker_hub",
            "crates",
            "hackernews",
        ]
        .into_iter()
        .map(|name| (name.to_string(), EngineTuning::default()))
        .collect();

        named.insert(
            "google".to_string(),
            EngineTuning {
                timeout: Some(6.0),
                ..EngineTuning::default()
            },
        );

        Self {
            custom: vec![],
            named,
        }
    }
}
