//! Tests for Extractor trait.

use aurora_core::{Extractor, ExtractOpts, VideoInfo};
use async_trait::async_trait;

struct DummyExtractor;
#[async_trait]
impl Extractor for DummyExtractor {
    fn suitable(&self, url: &str) -> bool { url.contains("dummy") }
    async fn extract(&self, url: &str, _opts: &ExtractOpts) -> anyhow::Result<VideoInfo> {
        Ok(VideoInfo {
            id: "test".into(),
            title: "Test Video".into(),
            description: None,
            uploader: None,
            uploader_id: None,
            uploader_url: None,
            upload_date: None,
            duration: Some(120.0),
            view_count: None,
            like_count: None,
            thumbnails: vec![],
            formats: vec![],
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
    async fn extract_playlist(&self, _url: &str, _opts: &ExtractOpts) -> anyhow::Result<Vec<VideoInfo>> {
        Ok(vec![])
    }
}

#[tokio::test]
async fn dummy_extractor_works() {
    let ext = DummyExtractor;
    assert!(ext.suitable("https://example.com/dummy/video"));
    let info = ext.extract("https://example.com/dummy/video", &ExtractOpts::default()).await.unwrap();
    assert_eq!(info.id, "test");
}