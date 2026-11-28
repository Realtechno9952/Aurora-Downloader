//! Tests for built-in extractors.

use aurora_extractors::register_all;
use aurora_core::{ExtractOpts};

#[tokio::test]
async fn all_stub_extractors_registered() {
    let reg = register_all();
    let names = reg.list();
    assert!(names.contains(&"YouTube"));
    assert!(names.contains(&"Vimeo"));
    assert!(names.contains(&"Twitch"));
    assert!(names.contains(&"Twitter"));
    assert!(names.contains(&"Reddit"));
    assert!(names.contains(&"TikTok"));
    assert!(names.contains(&"Instagram"));
    assert!(names.contains(&"Facebook"));
    assert!(names.contains(&"Dailymotion"));
    assert!(names.contains(&"SoundCloud"));
    assert!(names.contains(&"Bandcamp"));
    assert!(names.contains(&"Generic"));
    assert_eq!(names.len(), 12);
}

#[tokio::test]
async fn youtube_stub_returns_not_implemented() {
    let reg = register_all();
    let ext = reg.find("https://www.youtube.com/watch?v=dQw4w9WgXcQ").unwrap();
    let result = ext.extract("https://www.youtube.com/watch?v=dQw4w9WgXcQ", &ExtractOpts::default()).await;
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("not implemented"));
}