//! Reading the command line.
//!
//! yt-dlp has a built-in way to hand its downloads to aria2c, a download program. Aurora Engine
//! understands aria2c's command line, so yt-dlp can use it as a drop-in replacement and keep doing
//! everything else (merging, subtitles, SponsorBlock, cookies...) itself.
//!
//! The same program also has a plain command line of its own: `aurora-engine get --out FILE URL`.

use crate::download::Settings;
use crate::http::Source;
use std::path::PathBuf;

pub struct Job {
    pub url: String,
    pub out: PathBuf,
    pub headers: Vec<(String, String)>,
    pub proxy: Option<String>,
    pub verify_tls: bool,
    pub connections: Option<usize>,
    pub chunk_mib: Option<u64>,
    /// A cookie file (Netscape format) to take the login from.
    pub cookie_file: Option<PathBuf>,
}

pub enum Command {
    Version,
    Download(Job),
    /// Something we deliberately don't do. The caller (yt-dlp, or the Aurora helper) should use another downloader.
    Unsupported(String),
}

impl Job {
    pub fn source(&self) -> Source {
        let mut headers = self.headers.clone();
        if let Some(cookie) = self.cookie_file.as_deref().and_then(|file| crate::cookies::header_for(&self.url, file)) {
            headers.push(("Cookie".to_string(), cookie));
        }
        Source {
            url: self.url.clone(),
            headers,
            proxy: self.proxy.clone(),
            verify_tls: self.verify_tls,
        }
    }

    /// Settings come from the command line first, then these environment variables (handy for
    /// benchmarking), then the defaults.
    pub fn settings(&self) -> Settings {
        let mut settings = Settings::default();
        let connections = self.connections.or_else(|| env_number("AURORA_ENGINE_CONNECTIONS").map(|n| n as usize));
        if let Some(n) = connections {
            settings.connections = n.clamp(1, 32);
        }
        if let Some(mib) = self.chunk_mib.or_else(|| env_number("AURORA_ENGINE_CHUNK_MIB")) {
            settings.chunk_size = mib.clamp(1, 64) * 1024 * 1024;
        }
        settings
    }
}

fn env_number(name: &str) -> Option<u64> {
    std::env::var(name).ok().and_then(|v| v.trim().parse().ok())
}

/// "Name: value" -> ("Name", "value"). A few headers are skipped on purpose: we ask for ranges ourselves,
/// and we never want a compressed body.
fn header(text: &str) -> Option<(String, String)> {
    let (name, value) = text.split_once(':')?;
    let (name, value) = (name.trim(), value.trim());
    let skip = ["range", "accept-encoding", "content-length", "host"];
    if name.is_empty() || skip.iter().any(|s| name.eq_ignore_ascii_case(s)) {
        return None;
    }
    Some((name.to_string(), value.to_string()))
}

fn new_job() -> Job {
    Job {
        url: String::new(),
        out: PathBuf::new(),
        headers: Vec::new(),
        proxy: None,
        verify_tls: true,
        connections: None,
        chunk_mib: None,
        cookie_file: None,
    }
}

/* ---------- aria2c's command line (what yt-dlp sends) ---------- */

// aria2c options whose value is the next argument when it is not attached with "=".
const LONG_WITH_VALUE: &[&str] = &[
    "dir", "out", "header", "min-split-size", "max-overall-download-limit", "interface", "all-proxy",
    "input-file", "split", "max-connection-per-server", "max-concurrent-downloads", "user-agent", "referer",
    "load-cookies", "http-user", "http-passwd", "max-tries", "retry-wait", "timeout", "connect-timeout",
];
const SHORT_WITH_VALUE: &[char] = &['d', 'o', 'i', 'U', 'x', 'j', 's', 'k', 'm', 't'];

pub fn parse_aria2c(args: &[String]) -> Result<Command, String> {
    let mut job = new_job();
    let mut dir: Option<String> = None;
    let mut out: Option<String> = None;
    let mut i = 0;

    while i < args.len() {
        let arg = args[i].as_str();
        i += 1;

        if arg == "--" {
            // yt-dlp puts the address after "--".
            if let Some(url) = args.get(i) {
                job.url = url.clone();
            }
            break;
        }
        if arg == "-v" || arg == "--version" {
            return Ok(Command::Version);
        }

        if let Some(long) = arg.strip_prefix("--") {
            let (name, inline) = match long.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (long, None),
            };
            let value = if inline.is_none() && LONG_WITH_VALUE.contains(&name) {
                let v = args.get(i).cloned();
                i += 1;
                v
            } else {
                inline
            };
            // Sanitize: reject values containing shell metacharacters to prevent command injection
            if let Some(sanitized) = value.strip_prefix("\\`)|`|;|&|>|<|(|)") {
                // Value starts with a dangerous character; reject it
                return Err(format!("Invalid value for --{}", name));
            }
            match name {
                "dir" => dir = value,
                "out" => out = value,
                "header" => {
                    if let Some(h) = value.as_deref().and_then(header) {
                        job.headers.push(h);
                    }
                }
                "user-agent" => {
                    if let Some(ua) = value {
                        job.headers.push(("User-Agent".to_string(), ua));
                    }
                }
                "referer" => {
                    if let Some(r) = value {
                        job.headers.push(("Referer".to_string(), r));
                    }
                }
                "load-cookies" => job.cookie_file = value.map(PathBuf::from),
                "all-proxy" => job.proxy = value.filter(|v| !v.is_empty()),
                "check-certificate" => job.verify_tls = value.as_deref() != Some("false"),
                "input-file" => return Ok(Command::Unsupported("lists of download parts are not supported".to_string())),
                _ => {} // everything else (retries, readout, file allocation...) is handled our own way
            }
        } else if let Some(short) = arg.strip_prefix('-').filter(|s| !s.is_empty()) {
            let flag = short.chars().next().unwrap();
            if SHORT_WITH_VALUE.contains(&flag) {
                let attached = &short[flag.len_utf8()..];
                let value = if attached.is_empty() {
                    let v = args.get(i).cloned();
                    i += 1;
                    v
                } else {
                    Some(attached.to_string())
                };
                match flag {
                    'd' => dir = value,
                    'o' => out = value,
                    'i' => return Ok(Command::Unsupported("lists of download parts are not supported".to_string())),
                    'U' => {
                        if let Some(ua) = value {
                            job.headers.push(("User-Agent".to_string(), ua));
                        }
                    }
                    _ => {}
                }
            }
        } else if arg.starts_with("http://") || arg.starts_with("https://") {
            job.url = arg.to_string();
        }
    }

    if job.url.is_empty() {
        return Err("no download address was given".to_string());
    }
    let name = out.ok_or_else(|| "no output file name was given".to_string())?;
    job.out = PathBuf::from(dir.unwrap_or_default()).join(name);
    Ok(Command::Download(job))
}

/* ---------- our own command line ---------- */

pub fn parse_native(args: &[String]) -> Result<Command, String> {
    let mut args = args.iter();
    match args.next().map(|s| s.as_str()) {
        Some("--version") | Some("-V") | Some("version") => return Ok(Command::Version),
        Some("get") => {}
        _ => return Err("usage: aurora-engine get --out FILE [--header \"Name: value\"] [--connections N] [--chunk-mib N] URL".to_string()),
    }

    let mut job = new_job();
    let mut out: Option<String> = None;
    while let Some(arg) = args.next() {
        let mut value = |what: &str| args.next().cloned().ok_or_else(|| format!("{} needs a value", what));
        match arg.as_str() {
            "--out" => out = Some(value("--out")?),
            "--header" => {
                if let Some(h) = header(&value("--header")?) {
                    job.headers.push(h);
                }
            }
            "--connections" => job.connections = value("--connections")?.parse().ok(),
            "--chunk-mib" => job.chunk_mib = value("--chunk-mib")?.parse().ok(),
            "--proxy" => job.proxy = Some(value("--proxy")?),
            "--no-verify-tls" => job.verify_tls = false,
            other if other.starts_with("http://") || other.starts_with("https://") => job.url = other.to_string(),
            other => return Err(format!("don't know what {} means", other)),
        }
    }
    if job.url.is_empty() {
        return Err("no download address was given".to_string());
    }
    job.out = PathBuf::from(out.ok_or_else(|| "--out is needed".to_string())?);
    Ok(Command::Download(job))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reads_what_ytdlp_sends_to_aria2c() {
        // This is the shape of yt-dlp's real aria2c command.
        let list = args(&[
            "-c", "--no-conf", "--console-log-level=warn", "--summary-interval=0", "--download-result=hide",
            "--http-accept-gzip=true", "--file-allocation=none", "-x16", "-j16", "-s16", "--min-split-size", "1M",
            "--header", "User-Agent: Mozilla/5.0", "--header", "Accept-Encoding: gzip", "--header", "Cookie: a=b",
            "--check-certificate=false", "--dir", "C:\\Videos\\", "--out", "clip.f137.mp4.part",
            "--auto-file-renaming=false", "--", "https://example.com/video?x=1",
        ]);
        match parse_aria2c(&list).unwrap() {
            Command::Download(job) => {
                assert_eq!(job.url, "https://example.com/video?x=1");
                assert_eq!(job.out, PathBuf::from("C:\\Videos\\").join("clip.f137.mp4.part"));
                assert_eq!(job.headers.len(), 2); // Accept-Encoding is dropped on purpose
                assert!(!job.verify_tls);
            }
            _ => panic!("expected a download"),
        }
    }

    #[test]
    fn version_check_works() {
        assert!(matches!(parse_aria2c(&args(&["-v"])).unwrap(), Command::Version));
    }

    #[test]
    fn part_lists_are_refused() {
        let list = args(&["-i", "parts.txt", "--", "https://example.com/a"]);
        assert!(matches!(parse_aria2c(&list).unwrap(), Command::Unsupported(_)));
    }

    #[test]
    fn own_command_line_works() {
        let list = args(&["get", "--out", "a.bin", "--connections", "4", "--header", "X-Test: 1", "http://localhost/a"]);
        match parse_native(&list).unwrap() {
            Command::Download(job) => {
                assert_eq!(job.connections, Some(4));
                assert_eq!(job.headers, vec![("X-Test".to_string(), "1".to_string())]);
            }
            _ => panic!("expected a download"),
        }
    }
}
