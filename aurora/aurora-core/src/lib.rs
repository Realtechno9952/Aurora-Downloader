//! Aurora Core: types, traits, and downloader for the Aurora video downloader.

pub mod error;
pub mod types;
pub mod extractor;
pub mod registry;
pub mod downloader;
pub mod config;
pub mod cookies;
pub mod format;

pub use types::*;
pub use extractor::*;
pub use registry::*;
pub use downloader::*;
pub use config::*;
pub use cookies::*;