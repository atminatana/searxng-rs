use std::collections::HashMap;

use anyhow::Result;
use serde::{Deserialize, Serialize};

mod custom;
mod defaults;

pub use custom::{CustomEngine, CustomEngineKind};

/// Named engines are configured by a map `name -> EngineTuning`.
/// Whether they are built-in (google, bing, ...) or custom xpath/json engines
/// depends on the `custom` list.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineConfig {
    pub custom: Vec<CustomEngine>,
    #[serde(flatten)]
    pub named: HashMap<String, EngineTuning>,
}

impl EngineConfig {
    pub fn validate(&self) -> Result<()> {
        if self.named.contains_key("custom") {
            anyhow::bail!("'custom' is a reserved engine name");
        }
        // Ensure custom engine names are unique and don't collide with named ones.
        for custom in &self.custom {
            if self.named.contains_key(&custom.name) {
                anyhow::bail!(
                    "custom engine '{}' conflicts with a named engine",
                    custom.name
                );
            }
            if custom.name.is_empty() {
                anyhow::bail!("custom engine name must not be empty");
            }
        }
        Ok(())
    }

    pub fn enabled_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self
            .named
            .iter()
            .filter(|(_, t)| t.enabled)
            .map(|(k, _)| k.as_str())
            .collect();
        names.extend(
            self.custom
                .iter()
                .filter(|c| c.enabled)
                .map(|c| c.name.as_str()),
        );
        names
    }

    pub fn tuning(&self, name: &str) -> EngineTuning {
        self.named
            .get(name)
            .map(EngineTuning::enabled_checked)
            .unwrap_or_default()
    }

    pub fn is_enabled(&self, name: &str) -> bool {
        if let Some(t) = self.named.get(name) {
            return t.enabled;
        }
        self.custom.iter().any(|c| c.enabled && c.name == name)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineTuning {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub weight: f32,
    #[serde(default)]
    pub timeout: Option<f32>,
}

impl EngineTuning {
    fn enabled_checked(&self) -> EngineTuning {
        Self {
            enabled: true,
            ..self.clone()
        }
    }
}

impl Default for EngineTuning {
    fn default() -> Self {
        Self {
            enabled: true,
            weight: 1.0,
            timeout: None,
        }
    }
}
