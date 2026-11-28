//! Downloader wrapper around the existing aurora-engine.

use aurora_engine::{download, http, download::Settings as EngineSettings};
use anyhow::{Result, Context};
use std::path::Path;
use std::collections::HashMap;

pub struct DownloadSettings {
    pub connections: usize,
    pub chunk_size: u64,
    pub attempts: u32,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self { connections: 8, chunk_size: 8 * 1024 * 1024, attempts: 5 }
    }
}

impl Clone for DownloadSettings {
    fn clone(&self) -> Self {
        Self {
            connections: self.connections,
            chunk_size: self.chunk_size,
            attempts: self.attempts,
        }
    }
}

pub struct DownloadResult {
    pub path: std::path::PathBuf,
    pub bytes: u64,
    pub elapsed_secs: f64,
}

pub type ProgressCallback = Box<dyn Fn(u64, u64) + Send + Sync>;

pub struct Downloader {
    settings: DownloadSettings,
}

impl Downloader {
    pub fn new(settings: DownloadSettings) -> Self {
        Self { settings }
    }

    pub async fn download(
        &self,
        url: &str,
        headers: &HashMap<String, String>,
        output_path: &Path,
        _progress_cb: Option<ProgressCallback>,
    ) -> Result<DownloadResult> {
        let url = url.to_string();
        let headers = headers.clone();
        let output_path = output_path.to_path_buf();
        let settings = self.settings.clone();

        let handle = tokio::task::spawn_blocking(move || {
            let source = http::Source {
                url,
                headers: headers.into_iter().collect(),
                proxy: None,
                verify_tls: true,
            };
            let client = http::Client::new(source)
                .map_err(|e| anyhow::anyhow!("failed to create HTTP client: {}", e))?;

            let engine_settings = EngineSettings {
                connections: settings.connections,
                chunk_size: settings.chunk_size,
                attempts: settings.attempts,
            };

            let started = std::time::Instant::now();
            let summary = download::run(&client, &output_path, &engine_settings)
                .map_err(|e| anyhow::anyhow!("download failed: {}", e))?;

            Ok::<_, anyhow::Error>(DownloadResult {
                path: output_path,
                bytes: summary.bytes,
                elapsed_secs: started.elapsed().as_secs_f64(),
            })
        });

        let result = handle.await.context("download task panicked")??;
        Ok(result)
    }
}