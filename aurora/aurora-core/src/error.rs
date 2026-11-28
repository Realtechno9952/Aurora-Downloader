//! Error types for Aurora Core.

use thiserror::Error;

#[derive(Error, Debug)]
pub enum AuroraError {
    #[error("No extractor found for URL: {0}")]
    NoExtractor(String),

    #[error("Extractor error: {0}")]
    Extractor(#[from] anyhow::Error),

    #[error("Download error: {0}")]
    Download(#[from] std::io::Error),

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("Cookie error: {0}")]
    Cookie(String),

    #[error("Format selection error: {0}")]
    FormatSelection(String),

    #[error("FFmpeg error: {0}")]
    Ffmpeg(String),
}

pub type Result<T> = std::result::Result<T, AuroraError>;