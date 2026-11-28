//! Integration test for end-to-end download against a mock server.

use aurora_core::{global_registry, Downloader, DownloadSettings, ExtractOpts};
use aurora_extractors::register_all;
use wiremock::{MockServer, Mock, ResponseTemplate};
use wiremock::matchers::{method, path};
use tempfile::tempdir;

#[tokio::test]
async fn download_from_mock_server() {
    // Initialize registry
    aurora_core::init_global_registry(register_all());

    // Start mock server
    let server = MockServer::start().await;
    let video_url = format!("{}/video.mp4", server.uri());

    // Mock video file
    let video_data = vec![0u8; 1024 * 1024]; // 1 MB
    Mock::given(method("GET"))
        .and(path("/video.mp4"))
        .respond_with(ResponseTemplate::new(200)
            .set_body_bytes(video_data.clone())
            .insert_header("Content-Length", video_data.len().to_string().as_str())
            .insert_header("Accept-Ranges", "bytes"))
        .mount(&server)
        .await;

    // Mock generic extractor HTML page (for generic extractor)
    Mock::given(method("GET"))
        .and(path("/watch"))
        .respond_with(ResponseTemplate::new(200)
            .set_body_string(r#"<html><meta property="og:video" content="/video.mp4"></html>"#))
        .mount(&server)
        .await;

    // Test: generic extractor finds the video
    let registry = global_registry();
    let ext = registry.find(&format!("{}/watch", server.uri())).unwrap();
    let info = ext.extract(&format!("{}/watch", server.uri()), &ExtractOpts::default()).await.unwrap();

    // Should have at least one format
    assert!(!info.formats.is_empty());

    // Download using downloader
    let dir = tempdir().unwrap();
    let output = dir.path().join("test.mp4");
    let downloader = Downloader::new(DownloadSettings::default());

    let result = downloader.download(&info.formats[0].url, &std::collections::HashMap::new(), &output, None).await.unwrap();
    assert_eq!(result.bytes, video_data.len() as u64);
    assert!(output.exists());
}