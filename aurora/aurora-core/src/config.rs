//! Configuration system with TOML file support.

use anyhow::{Result, Context};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Config {
    #[serde(flatten)]
    data: HashMap<String, toml::Value>,
}

impl Config {
    pub fn default() -> Self {
        let mut data = HashMap::new();
        data.insert("download.connections".into(), 8.into());
        data.insert("download.chunk_size_mib".into(), 8.into());
        data.insert("download.attempts".into(), 5.into());
        data.insert("network.verify_tls".into(), true.into());
        data.insert("youtube.use_engine".into(), true.into());
        Self { data }
    }

    pub fn load() -> Result<Self> {
        let path = config_path()?;
        if path.exists() {
            let text = fs::read_to_string(&path)
                .with_context(|| format!("reading config: {}", path.display()))?;
            let data: HashMap<String, toml::Value> = toml::from_str(&text)
                .with_context(|| format!("parsing config: {}", path.display()))?;
            Ok(Self { data })
        } else {
            Ok(Self::default())
        }
    }

    pub fn load_from(path: &PathBuf) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("reading config: {}", path.display()))?;
        let data: HashMap<String, toml::Value> = toml::from_str(&text)
            .with_context(|| format!("parsing config: {}", path.display()))?;
        Ok(Self { data })
    }

    pub fn save(&self, path: &PathBuf) -> Result<()> {
        let text = toml::to_string_pretty(&self.data)
            .context("serializing config")?;
        fs::write(path, text)
            .with_context(|| format!("writing config: {}", path.display()))?;
        Ok(())
    }

    pub fn get(&self, key: &str) -> Option<&toml::Value> {
        self.data.get(key)
    }

    pub fn get_string(&self, key: &str) -> Option<String> {
        self.data.get(key).and_then(|v| v.as_str()).map(|s| s.to_string())
    }

    pub fn get_int(&self, key: &str) -> Option<i64> {
        self.data.get(key).and_then(|v| v.as_integer())
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.data.get(key).and_then(|v| v.as_bool())
    }

    pub fn set(&mut self, key: &str, value: impl Into<toml::Value>) -> Result<()> {
        self.data.insert(key.to_string(), value.into());
        Ok(())
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &toml::Value)> {
        self.data.iter()
    }
}

pub fn config_path() -> Result<PathBuf> {
    let proj = ProjectDirs::from("com", "aurora", "aurora")
        .context("could not determine config directory")?;
    Ok(proj.config_dir().join("config.toml"))
}