//! Tests for ExtractorRegistry.

use aurora_core::{ExtractorRegistry, Extractor, ExtractOpts, VideoInfo};
use async_trait::async_trait;
use anyhow::Result;

struct FooExtractor;
#[async_trait]
impl Extractor for FooExtractor {
    fn suitable(&self, url: &str) -> bool { url.contains("foo.example") }
    async fn extract(&self, _: &str, _: &ExtractOpts) -> Result<VideoInfo> { unimplemented!() }
}

struct BarExtractor;
#[async_trait]
impl Extractor for BarExtractor {
    fn suitable(&self, url: &str) -> bool { url.contains("bar.example") }
    async fn extract(&self, _: &str, _: &ExtractOpts) -> Result<VideoInfo> { unimplemented!() }
}

#[test]
fn registry_finds_correct_extractor() {
    let reg = ExtractorRegistry::new()
        .register(FooExtractor)
        .register(BarExtractor);
    let ext = reg.find("https://foo.example/video").unwrap();
    assert!(ext.suitable("https://foo.example/video"));
    assert!(!ext.suitable("https://bar.example/video"));
    let names = reg.list();
    // name() returns the full type path, so check for the struct name
    assert!(names.iter().any(|n| n.contains("FooExtractor")));
    assert!(names.iter().any(|n| n.contains("BarExtractor")));
}

#[test]
fn registry_returns_none_for_unknown() {
    let reg = ExtractorRegistry::new().register(FooExtractor);
    assert!(reg.find("https://unknown.example/video").is_none());
}