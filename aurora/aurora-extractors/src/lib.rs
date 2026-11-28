//! Built-in extractors for Aurora.

use aurora_core::{ExtractorRegistry, Extractor, ExtractOpts, VideoInfo, Format, Protocol};
use anyhow::{anyhow, Result};
use async_trait::async_trait;
use scraper::{Html, Selector};
use url::Url;

// --- YouTube Stub ---
pub struct YouTubeExtractor;
#[async_trait]
impl Extractor for YouTubeExtractor {
    fn suitable(&self, url: &str) -> bool {
        url.contains("youtube.com") || url.contains("youtu.be") || url.contains("youtube-nocookie.com")
    }
    async fn extract(&self, _url: &str, _opts: &ExtractOpts) -> Result<VideoInfo> {
        Err(anyhow!("YouTube extractor not implemented yet"))
    }
    fn name(&self) -> &'static str { "YouTube" }
}

// --- Vimeo Stub ---
pub struct VimeoExtractor;
#[async_trait]
impl Extractor for VimeoExtractor {
    fn suitable(&self, url: &str) -> bool { url.contains("vimeo.com") }
    async fn extract(&self, _url: &str, _opts: &ExtractOpts) -> Result<VideoInfo> {
        Err(anyhow!("Vimeo extractor not implemented yet"))
    }
    fn name(&self) -> &'static str { "Vimeo" }
}

// --- Twitch Stub ---
pub struct TwitchExtractor;
#[async_trait]
impl Extractor for TwitchExtractor {
    fn suitable(&self, url: &str) -> bool { url.contains("twitch.tv") }
    async fn extract(&self, _url: &str, _opts: &ExtractOpts) -> Result<VideoInfo> {
        Err(anyhow!("Twitch extractor not implemented yet"))
    }
    fn name(&self) -> &'static str { "Twitch" }
}

// --- Twitter/X Stub ---
pub struct TwitterExtractor;
#[async_trait]
impl Extractor for TwitterExtractor {
    fn suitable(&self, url: &str) -> bool { url.contains("twitter.com") || url.contains("x.com") }
    async fn extract(&self, _url: &str, _opts: &ExtractOpts) -> Result<VideoInfo> {
        Err(anyhow!("Twitter extractor not implemented yet"))
    }
    fn name(&self) -> &'static str { "Twitter" }
}

// --- Reddit Stub ---
pub struct RedditExtractor;
#[async_trait]
impl Extractor for RedditExtractor {
    fn suitable(&self, url: &str) -> bool { url.contains("reddit.com") }
    async fn extract(&self, _url: &str, _opts: &ExtractOpts) -> Result<VideoInfo> {
        Err(anyhow!("Reddit extractor not implemented yet"))
    }
    fn name(&self) -> &'static str { "Reddit" }
}

// --- TikTok Stub ---
pub struct TikTokExtractor;
#[async_trait]
impl Extractor for TikTokExtractor {
    fn suitable(&self, url: &str) -> bool { url.contains("tiktok.com") }
    async fn extract(&self, _url: &str, _opts: &ExtractOpts) -> Result<VideoInfo> {
        Err(anyhow!("TikTok extractor not implemented yet"))
    }
    fn name(&self) -> &'static str { "TikTok" }
}

// --- Instagram Stub ---
pub struct InstagramExtractor;
#[async_trait]
impl Extractor for InstagramExtractor {
    fn suitable(&self, url: &str) -> bool { url.contains("instagram.com") }
    async fn extract(&self, _url: &str, _opts: &ExtractOpts) -> Result<VideoInfo> {
        Err(anyhow!("Instagram extractor not implemented yet"))
    }
    fn name(&self) -> &'static str { "Instagram" }
}

// --- Facebook Stub ---
pub struct FacebookExtractor;
#[async_trait]
impl Extractor for FacebookExtractor {
    fn suitable(&self, url: &str) -> bool { url.contains("facebook.com") || url.contains("fb.watch") }
    async fn extract(&self, _url: &str, _opts: &ExtractOpts) -> Result<VideoInfo> {
        Err(anyhow!("Facebook extractor not implemented yet"))
    }
    fn name(&self) -> &'static str { "Facebook" }
}

// --- Dailymotion Stub ---
pub struct DailymotionExtractor;
#[async_trait]
impl Extractor for DailymotionExtractor {
    fn suitable(&self, url: &str) -> bool { url.contains("dailymotion.com") }
    async fn extract(&self, _url: &str, _opts: &ExtractOpts) -> Result<VideoInfo> {
        Err(anyhow!("Dailymotion extractor not implemented yet"))
    }
    fn name(&self) -> &'static str { "Dailymotion" }
}

// --- SoundCloud Stub ---
pub struct SoundCloudExtractor;
#[async_trait]
impl Extractor for SoundCloudExtractor {
    fn suitable(&self, url: &str) -> bool { url.contains("soundcloud.com") }
    async fn extract(&self, _url: &str, _opts: &ExtractOpts) -> Result<VideoInfo> {
        Err(anyhow!("SoundCloud extractor not implemented yet"))
    }
    fn name(&self) -> &'static str { "SoundCloud" }
}

// --- Bandcamp Stub ---
pub struct BandcampExtractor;
#[async_trait]
impl Extractor for BandcampExtractor {
    fn suitable(&self, url: &str) -> bool { url.contains("bandcamp.com") }
    async fn extract(&self, _url: &str, _opts: &ExtractOpts) -> Result<VideoInfo> {
        Err(anyhow!("Bandcamp extractor not implemented yet"))
    }
    fn name(&self) -> &'static str { "Bandcamp" }
}

// --- Generic HTML Extractor (og:video, m3u8, mp4) ---
pub struct GenericExtractor;
#[async_trait]
impl Extractor for GenericExtractor {
    fn suitable(&self, _url: &str) -> bool { true } // matches everything as fallback
    async fn extract(&self, url: &str, _opts: &ExtractOpts) -> Result<VideoInfo> {
        let client = reqwest::Client::new();
        let resp = client.get(url).send().await?;
        let html = resp.text().await?;
        let doc = Html::parse_document(&html);
        
        // Try og:video first
        let selector = Selector::parse("meta[property='og:video'], meta[name='twitter:player:stream']").unwrap();
        let video_url = doc.select(&selector).next()
            .and_then(|el| el.value().attr("content"))
            .ok_or_else(|| anyhow::anyhow!("No video found in page"))?;

        let absolute_url = Url::parse(url)?.join(video_url)?.to_string();

        Ok(VideoInfo {
            id: "generic".into(),
            title: "Generic Video".into(),
            description: None,
            uploader: None,
            uploader_id: None,
            uploader_url: None,
            upload_date: None,
            duration: None,
            view_count: None,
            like_count: None,
            thumbnails: vec![],
            formats: vec![Format {
                format_id: "generic".into(),
                url: absolute_url,
                protocol: Protocol::Http,
                vcodec: Some("unknown".into()),
                acodec: Some("unknown".into()),
                width: None,
                height: None,
                fps: None,
                tbr: None,
                filesize: None,
                ext: "mp4".into(),
                quality: 720,
                http_headers: Default::default(),
            }],
            subtitles: Default::default(),
            automatic_captions: Default::default(),
            chapters: vec![],
            heatmap: None,
            is_live: false,
            webpage_url: url.into(),
            original_url: url.into(),
            http_headers: Default::default(),
        })
    }
    fn name(&self) -> &'static str { "Generic" }
}

pub fn register_all() -> ExtractorRegistry {
    ExtractorRegistry::new()
        .register(YouTubeExtractor)
        .register(VimeoExtractor)
        .register(TwitchExtractor)
        .register(TwitterExtractor)
        .register(RedditExtractor)
        .register(TikTokExtractor)
        .register(InstagramExtractor)
        .register(FacebookExtractor)
        .register(DailymotionExtractor)
        .register(SoundCloudExtractor)
        .register(BandcampExtractor)
        .register(GenericExtractor)
}