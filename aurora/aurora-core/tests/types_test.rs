//! Tests for core types.

use aurora_core::{Format, Protocol, VideoInfo};

#[test]
fn format_serializes_to_json() {
    let fmt = Format {
        format_id: "137".into(),
        url: "https://example.com/video.mp4".into(),
        protocol: Protocol::HttpDASH,
        vcodec: Some("avc1.640028".into()),
        acodec: None,
        width: Some(1920),
        height: Some(1080),
        fps: Some(30.0),
        tbr: Some(4500.0),
        filesize: Some(50_000_000),
        ext: "mp4".into(),
        quality: 1080,
        http_headers: Default::default(),
    };
    let json = serde_json::to_string(&fmt).unwrap();
    assert!(json.contains("\"format_id\":\"137\""));
    assert!(json.contains("\"protocol\":\"HttpDASH\""));
}

#[test]
fn video_info_serializes_to_json() {
    let info = VideoInfo {
        id: "test123".into(),
        title: "Test Video".into(),
        description: Some("A test video".into()),
        uploader: Some("TestUploader".into()),
        uploader_id: Some("testid".into()),
        uploader_url: Some("https://example.com/user/test".into()),
        upload_date: Some("20240101".into()),
        duration: Some(120.5),
        view_count: Some(1000),
        like_count: Some(100),
        thumbnails: vec![],
        formats: vec![],
        subtitles: Default::default(),
        automatic_captions: Default::default(),
        chapters: vec![],
        heatmap: None,
        is_live: false,
        webpage_url: "https://example.com/watch?v=test123".into(),
        original_url: "https://example.com/watch?v=test123".into(),
        http_headers: Default::default(),
    };
    let json = serde_json::to_string(&info).unwrap();
    assert!(json.contains("\"id\":\"test123\""));
    assert!(json.contains("\"title\":\"Test Video\""));
}