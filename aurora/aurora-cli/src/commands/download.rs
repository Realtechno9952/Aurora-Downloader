//! Download command implementation.

use aurora_core::{global_registry, Downloader, DownloadSettings, ExtractOpts, VideoInfo, Format};
use anyhow::{Result, Context};
use std::path::PathBuf;
use std::collections::HashMap;

pub async fn run(urls: Vec<String>, args: crate::DownloadArgs) -> Result<()> {
    let registry = global_registry();
    let downloader = Downloader::new(DownloadSettings {
        connections: args.config.get_int("download.connections").unwrap_or(8) as usize,
        chunk_size: args.config.get_int("download.chunk_size_mib").unwrap_or(8) as u64 * 1024 * 1024,
        attempts: args.config.get_int("download.attempts").unwrap_or(5) as u32,
    });

    // Load cookies if provided
    let cookies = if let Some(path) = &args.cookies {
        Some(aurora_core::cookies::load_cookies(path)?)
    } else {
        None
    };

    let mut extract_opts = ExtractOpts::default();
    extract_opts.format = args.format;
    extract_opts.cookies_file = args.cookies.as_ref().map(|p| p.display().to_string());
    extract_opts.cookies_browser = args.cookies_from_browser;
    extract_opts.proxy = args.proxy;
    extract_opts.user_agent = args.user_agent;
    extract_opts.referer = args.referer;
    extract_opts.no_check_certificate = args.no_check_certificate;
    extract_opts.extract_audio = args.extract_audio;
    extract_opts.audio_format = args.audio_format;
    extract_opts.embed_thumbnail = args.embed_thumbnail;
    extract_opts.embed_subs = args.embed_subs;
    extract_opts.write_subs = args.write_subs;
    extract_opts.write_auto_subs = args.write_auto_subs;
    extract_opts.sub_langs = args.sub_langs;
    extract_opts.sponsorblock_remove = args.sponsorblock_remove;
    extract_opts.dry_run = args.dry_run;

    for url in urls {
        let extractor = registry.find(&url)
            .ok_or_else(|| anyhow::anyhow!("No extractor for URL: {}", url))?;

        tracing::info!("Extracting info from {}", url);
        let info = extractor.extract(&url, &extract_opts).await
            .with_context(|| format!("Failed to extract info from {}", url))?;

        if args.dry_run {
            println!("Would download: {} ({})", info.title, info.id);
            continue;
        }

        // Format selection (simplified: pick best video+audio for now)
        let (video_fmt, audio_fmt) = select_best_formats(&info.formats, &extract_opts)?;

        // Determine output path
        let output = determine_output_path(&info, &args.output, &args.paths, &video_fmt, &audio_fmt)?;

        // Build headers
        let mut headers = HashMap::new();
        if let Some(cookie_header) = cookies.as_ref().and_then(|c| aurora_core::cookies::cookie_header_for_url(&url, c)) {
            headers.insert("Cookie".to_string(), cookie_header);
        }
        for (k, v) in &info.http_headers {
            headers.insert(k.clone(), v.clone());
        }

        tracing::info!("Downloading {} to {}", info.title, output.display());
        let result = downloader.download(&video_fmt.url, &headers, &output, None).await
            .with_context(|| format!("Download failed for {}", url))?;

        println!("Downloaded: {} ({} bytes in {:.1}s)", output.display(), result.bytes, result.elapsed_secs);
    }

    Ok(())
}

fn select_best_formats(formats: &[Format], _opts: &ExtractOpts) -> Result<(Format, Option<Format>)> {
    // Simplified: find best video-only + best audio-only
    let mut best_video: Option<&Format> = None;
    let mut best_audio: Option<&Format> = None;
    let mut best_video_score = -1;
    let mut best_audio_score = -1;

    for fmt in formats {
        let has_video = fmt.vcodec.as_ref().map(|v| v != "none").unwrap_or(false);
        let has_audio = fmt.acodec.as_ref().map(|a| a != "none").unwrap_or(false);

        if has_video && !has_audio {
            let score = fmt.quality;
            if score > best_video_score {
                best_video_score = score;
                best_video = Some(fmt);
            }
        } else if has_audio && !has_video {
            let score = fmt.tbr.unwrap_or(0.0) as i32;
            if score > best_audio_score {
                best_audio_score = score;
                best_audio = Some(fmt);
            }
        }
    }

    let video = best_video.cloned().ok_or_else(|| anyhow::anyhow!("No video-only format found"))?;
    let audio = best_audio.cloned();

    Ok((video, audio))
}

fn determine_output_path(info: &VideoInfo, output_tmpl: &Option<String>, base_dir: &Option<PathBuf>, video_fmt: &Format, audio_fmt: &Option<Format>) -> Result<PathBuf> {
    let ext = if audio_fmt.is_some() { "mkv" } else { &video_fmt.ext };
    let filename = output_tmpl.as_deref().unwrap_or("%(title)s.%(ext)s")
        .replace("%(title)s", &sanitize_filename(&info.title))
        .replace("%(id)s", &info.id)
        .replace("%(ext)s", ext);

    let dir = base_dir.clone().unwrap_or_else(|| {
        dirs::download_dir().unwrap_or_else(|| std::env::current_dir().unwrap())
    });

    Ok(dir.join(filename))
}

fn sanitize_filename(s: &str) -> String {
    s.chars().map(|c| match c {
        '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
        c => c,
    }).collect()
}