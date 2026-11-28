//! List-formats command implementation.

use aurora_core::{global_registry, ExtractOpts};
use anyhow::{Result, Context};

pub async fn run(url: String, cookies: Option<std::path::PathBuf>, _config: &aurora_core::Config) -> Result<()> {
    let registry = global_registry();
    let extractor = registry.find(&url)
        .ok_or_else(|| anyhow::anyhow!("No extractor for URL: {}", url))?;

    let mut opts = ExtractOpts::default();
    opts.cookies_file = cookies.as_ref().map(|p| p.display().to_string());

    let info = extractor.extract(&url, &opts).await
        .with_context(|| format!("Failed to extract info from {}", url))?;

    if info.formats.is_empty() {
        println!("No formats found for {}", url);
        return Ok(());
    }

    println!("Available formats for {}:", info.title);
    println!("{:<10} {:<8} {:<8} {:<8} {:<12} {:<8} {}", "ID", "EXT", "RES", "FPS", "VCODEC", "ACODEC", "PROTOCOL");
    for fmt in &info.formats {
        let res = match (fmt.width, fmt.height) {
            (Some(w), Some(h)) => format!("{}x{}", w, h),
            _ => "audio".to_string(),
        };
        println!("{:<10} {:<8} {:<8} {:<8} {:<12} {:<8} {:?}",
            fmt.format_id, fmt.ext, res,
            fmt.fps.map(|f| f.to_string()).unwrap_or("-".into()),
            fmt.vcodec.as_deref().unwrap_or("-"),
            fmt.acodec.as_deref().unwrap_or("-"),
            fmt.protocol,
        );
    }
    Ok(())
}