//! Aurora CLI - yt-dlp compatible video downloader.

use clap::{Parser, Subcommand};
use aurora_core::{Config};
use anyhow::Result;
use std::path::PathBuf;

mod commands;
mod progress;

#[derive(Parser)]
#[command(name = "aurora", version, about = "Fast video downloader - yt-dlp compatible")]
pub struct Cli {
    #[command(subcommand)]
    command: Commands,

    #[arg(short, long, global = true)]
    verbose: bool,

    #[arg(short, long, global = true)]
    quiet: bool,

    #[arg(long, global = true)]
    config: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Commands {
    /// Download video(s) from URL(s)
    Download {
        #[arg(required = true)]
        urls: Vec<String>,

        #[arg(short = 'f', long)]
        format: Option<String>,

        #[arg(short = 'o', long)]
        output: Option<String>,

        #[arg(short = 'P', long)]
        paths: Option<PathBuf>,

        #[arg(long)]
        cookies: Option<PathBuf>,

        #[arg(long)]
        cookies_from_browser: Option<String>,

        #[arg(long)]
        proxy: Option<String>,

        #[arg(long)]
        user_agent: Option<String>,

        #[arg(long)]
        referer: Option<String>,

        #[arg(long = "no-check-certificate")]
        no_check_certificate: bool,

        #[arg(long)]
        extract_audio: bool,

        #[arg(long)]
        audio_format: Option<String>,

        #[arg(long)]
        embed_thumbnail: bool,

        #[arg(long)]
        embed_subs: bool,

        #[arg(long)]
        write_subs: bool,

        #[arg(long)]
        write_auto_subs: bool,

        #[arg(long)]
        sub_langs: Vec<String>,

        #[arg(long)]
        sponsorblock_remove: Vec<String>,

        #[arg(long)]
        dry_run: bool,
    },

    /// List available formats for a URL
    #[command(name = "list-formats")]
    ListFormats {
        #[arg(required = true)]
        url: String,

        #[arg(long)]
        cookies: Option<PathBuf>,
    },

    /// Manage configuration
    #[command(subcommand)]
    Config(ConfigCmd),

    /// Show version
    Version,
}

#[derive(Subcommand)]
enum ConfigCmd {
    Get { key: String },
    Set { key: String, value: String },
    Show,
    Path,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    // Initialize tracing
    let filter = if cli.verbose { "debug" } else if cli.quiet { "error" } else { "info" };
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();

    // Initialize global extractor registry
    aurora_core::init_global_registry(aurora_extractors::register_all());

    // Load config
    let config = if let Some(path) = cli.config {
        Config::load_from(&path)?
    } else {
        Config::load()?
    };

    match cli.command {
        Commands::Download { urls, format, output, paths, cookies, cookies_from_browser, proxy, user_agent, referer, no_check_certificate, extract_audio, audio_format, embed_thumbnail, embed_subs, write_subs, write_auto_subs, sub_langs, sponsorblock_remove, dry_run } => {
            commands::download::run(urls, DownloadArgs {
                format, output, paths, cookies, cookies_from_browser, proxy, user_agent, referer,
                no_check_certificate, extract_audio, audio_format, embed_thumbnail, embed_subs,
                write_subs, write_auto_subs, sub_langs, sponsorblock_remove, dry_run, config,
            }).await
        }
        Commands::ListFormats { url, cookies } => {
            commands::list_formats::run(url, cookies, &config).await
        }
        Commands::Config(cmd) => {
            commands::config::run(cmd, &config).await
        }
        Commands::Version => {
            println!("aurora {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
    }
}

struct DownloadArgs {
    format: Option<String>,
    output: Option<String>,
    paths: Option<PathBuf>,
    cookies: Option<PathBuf>,
    cookies_from_browser: Option<String>,
    proxy: Option<String>,
    user_agent: Option<String>,
    referer: Option<String>,
    no_check_certificate: bool,
    extract_audio: bool,
    audio_format: Option<String>,
    embed_thumbnail: bool,
    embed_subs: bool,
    write_subs: bool,
    write_auto_subs: bool,
    sub_langs: Vec<String>,
    sponsorblock_remove: Vec<String>,
    dry_run: bool,
    config: Config,
}

#[cfg(test)]
mod cli {
    pub use super::Cli;
}