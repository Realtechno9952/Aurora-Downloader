//! Core types for video information, formats, subtitles, chapters, and thumbnails.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Protocol {
    Http,
    HttpDASH,
    HLS,
    HLSNative,
    #[serde(rename = "m3u8")]
    M3U8,
    #[serde(rename = "m3u8_native")]
    M3U8Native,
    Dash,
    DashNative,
    Rtmp,
    Rtmpe,
    Rtmps,
    Rtmpte,
    Rtmpts,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Format {
    pub format_id: String,
    pub url: String,
    pub protocol: Protocol,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f32>,
    pub tbr: Option<f32>,
    pub filesize: Option<u64>,
    pub ext: String,
    pub quality: i32,
    #[serde(default)]
    pub http_headers: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subtitle {
    pub url: String,
    pub ext: String,
    pub name: Option<String>,
    #[serde(default)]
    pub http_headers: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chapter {
    pub start_time: f64,
    pub end_time: f64,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Thumbnail {
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    #[serde(default)]
    pub http_headers: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoInfo {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub uploader: Option<String>,
    pub uploader_id: Option<String>,
    pub uploader_url: Option<String>,
    pub upload_date: Option<String>,
    pub duration: Option<f64>,
    pub view_count: Option<u64>,
    pub like_count: Option<u64>,
    pub thumbnails: Vec<Thumbnail>,
    pub formats: Vec<Format>,
    #[serde(default)]
    pub subtitles: HashMap<String, Vec<Subtitle>>,
    #[serde(default)]
    pub automatic_captions: HashMap<String, Vec<Subtitle>>,
    #[serde(default)]
    pub chapters: Vec<Chapter>,
    pub heatmap: Option<Vec<f64>>,
    pub is_live: bool,
    pub webpage_url: String,
    pub original_url: String,
    #[serde(default)]
    pub http_headers: HashMap<String, String>,
}