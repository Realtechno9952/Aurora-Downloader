//! Extractor trait and options.

use crate::types::VideoInfo;
use anyhow::Result;
use std::collections::HashMap;
use async_trait::async_trait;

#[derive(Debug, Clone, Default)]
pub struct ExtractOpts {
    pub format: Option<String>,
    pub list_formats: bool,
    pub cookies_file: Option<String>,
    pub cookies_browser: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub proxy: Option<String>,
    pub user_agent: Option<String>,
    pub referer: Option<String>,
    pub headers: HashMap<String, String>,
    pub no_check_certificate: bool,
    pub geo_bypass: bool,
    pub geo_bypass_country: Option<String>,
    pub max_downloads: Option<usize>,
    pub playlist_start: Option<usize>,
    pub playlist_end: Option<usize>,
    pub playlist_items: Option<String>,
    pub write_subtitles: bool,
    pub write_auto_subs: bool,
    pub sub_langs: Vec<String>,
    pub embed_subs: bool,
    pub embed_thumbnail: bool,
    pub add_metadata: bool,
    pub sponsorblock_remove: Vec<String>,
    pub sponsorblock_chapters: Vec<String>,
    pub dry_run: bool,
    pub verbose: bool,
    pub quiet: bool,
    pub extract_audio: bool,
    pub audio_format: Option<String>,
    pub write_subs: bool,
}

#[async_trait]
pub trait Extractor: Send + Sync + 'static {
    fn suitable(&self, url: &str) -> bool;

    async fn extract(&self, url: &str, opts: &ExtractOpts) -> Result<VideoInfo>;

    async fn extract_playlist(&self, url: &str, opts: &ExtractOpts) -> Result<Vec<VideoInfo>> {
        let _ = (url, opts);
        Ok(vec![])
    }

    fn name(&self) -> &'static str {
        std::any::type_name::<Self>()
    }
}