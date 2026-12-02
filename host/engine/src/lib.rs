//! Aurora Engine: a fast parallel downloader.
//!
//! It splits a file into chunks, downloads several chunks at once, can pick up a half-finished download
//! where it stopped, and checks that every byte arrived before it says "done".
//!
//! It is started by the Aurora Downloader helper, usually through yt-dlp (see `cli::parse_aria2c`).

pub mod cli;
pub mod cookies;
pub mod crc;
pub mod download;
pub mod format;
pub mod http;
pub mod progress;
pub mod state;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
