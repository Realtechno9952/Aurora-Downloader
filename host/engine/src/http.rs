//! Talking to the server. A thin layer over `ureq` that knows about byte ranges.

use std::fmt;
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Where to download from, and how to ask for it.
pub struct Source {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub proxy: Option<String>,
    pub verify_tls: bool,
}

pub struct Client {
    agent: ureq::Agent,
    source: Source,
    /// Where the address really leads after redirects. Found once, then used for every chunk.
    resolved: Mutex<Option<String>>,
}

/// What the server told us before we started.
pub struct Probe {
    pub total: Option<u64>,
    pub ranges: bool,
}

#[derive(Debug)]
pub enum FetchError {
    Status(u16),
    Network(String),
    Wrong(String),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FetchError::Status(403) => write!(f, "the server refused the request (HTTP 403)"),
            FetchError::Status(404) | FetchError::Status(410) => {
                write!(f, "the download link is no longer valid (HTTP {})", self.code())
            }
            FetchError::Status(code) => write!(f, "the server answered HTTP {}", code),
            FetchError::Network(message) | FetchError::Wrong(message) => write!(f, "{}", message),
        }
    }
}

impl FetchError {
    fn code(&self) -> u16 {
        match self {
            FetchError::Status(code) => *code,
            _ => 0,
        }
    }
}

fn from_ureq(error: ureq::Error) -> FetchError {
    match error {
        ureq::Error::Status(code, _) => FetchError::Status(code),
        ureq::Error::Transport(t) => FetchError::Network(t.to_string()),
    }
}

impl Client {
    pub fn new(source: Source) -> Result<Client, String> {
        let tls = native_tls::TlsConnector::builder()
            .danger_accept_invalid_certs(!source.verify_tls)
            .build()
            .map_err(|e| format!("couldn't set up a secure connection: {}", e))?;

        let mut builder = ureq::AgentBuilder::new()
            .tls_connector(Arc::new(tls))
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(30))
            .timeout_write(Duration::from_secs(30))
            .max_idle_connections_per_host(16);

        builder = match &source.proxy {
            Some(url) => builder.proxy(ureq::Proxy::new(url).map_err(|e| format!("bad proxy address: {}", e))?),
            None => builder.try_proxy_from_env(true),
        };

        Ok(Client { agent: builder.build(), source, resolved: Mutex::new(None) })
    }

    fn request(&self) -> ureq::Request {
        let url = self.resolved.lock().unwrap().clone().unwrap_or_else(|| self.source.url.clone());
        let mut request = self.agent.get(&url);
        let mut has_user_agent = false;
        for (name, value) in &self.source.headers {
            if name.eq_ignore_ascii_case("user-agent") {
                has_user_agent = true;
            }
            request = request.set(name, value);
        }
        if !has_user_agent {
            request = request.set("User-Agent", &format!("Aurora-Engine/{}", crate::VERSION));
        }
        request
    }

    /// Asks for the first byte only. That tells us the file size and whether ranges work.
    pub fn probe(&self) -> Result<Probe, FetchError> {
        match self.request().set("Range", "bytes=0-0").call() {
            Ok(response) => {
                // If the address redirected us, ask the final place directly from now on. Otherwise
                // every single chunk would pay for the same redirect again.
                if response.get_url() != self.source.url {
                    *self.resolved.lock().unwrap() = Some(response.get_url().to_string());
                }
                if response.status() == 206 {
                    let total = response.header("Content-Range").and_then(total_from_content_range);
                    if let Some(total) = total {
                        return Ok(Probe { total: Some(total), ranges: true });
                    }
                }
                // The server ignored the range and is sending the whole file. We stop reading here.
                let total = response.header("Content-Length").and_then(|v| v.trim().parse().ok());
                Ok(Probe { total, ranges: false })
            }
            Err(ureq::Error::Status(416, _)) => Ok(Probe { total: Some(0), ranges: false }), // an empty file
            Err(e) => Err(from_ureq(e)),
        }
    }

    /// Downloads bytes `start..=end` into `out`. `on_bytes` is told about each piece as it arrives,
    /// so the progress bar moves smoothly. The result is only Ok if exactly the right number of bytes came.
    pub fn fetch_range(
        &self,
        start: u64,
        end: u64,
        out: &mut Vec<u8>,
        on_bytes: &mut dyn FnMut(usize),
    ) -> Result<(), FetchError> {
        let expected = (end - start + 1) as usize;
        let response = self
            .request()
            .set("Range", &format!("bytes={}-{}", start, end))
            .call()
            .map_err(from_ureq)?;

        if response.status() != 206 {
            return Err(FetchError::Wrong(format!(
                "the server ignored the byte range (HTTP {})",
                response.status()
            )));
        }
        if let Some(range) = response.header("Content-Range") {
            if !range.trim_start().starts_with(&format!("bytes {}-", start)) {
                return Err(FetchError::Wrong(format!("the server sent the wrong part of the file ({})", range)));
            }
        }

        out.clear();
        out.reserve(expected);
        // Read one byte more than expected, so a server that sends too much is noticed.
        let mut reader = response.into_reader().take(expected as u64 + 1);
        let mut piece = vec![0u8; 64 * 1024];
        loop {
            let n = reader.read(&mut piece).map_err(|e| FetchError::Network(e.to_string()))?;
            if n == 0 {
                break;
            }
            out.extend_from_slice(&piece[..n]);
            on_bytes(n);
            if out.len() > expected {
                break;
            }
        }
        if out.len() != expected {
            return Err(FetchError::Wrong(format!("got {} bytes instead of {}", out.len(), expected)));
        }
        Ok(())
    }

    /// For servers that can't do ranges: one plain request for the whole file.
    pub fn open_whole(&self) -> Result<(Option<u64>, Box<dyn Read + Send + Sync>), FetchError> {
        let response = self.request().call().map_err(from_ureq)?;
        let length = response.header("Content-Length").and_then(|v| v.trim().parse().ok());
        Ok((length, response.into_reader()))
    }
}

/// "bytes 0-0/12345" -> 12345
fn total_from_content_range(value: &str) -> Option<u64> {
    value.rsplit('/').next()?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_total_from_content_range() {
        assert_eq!(total_from_content_range("bytes 0-0/12345"), Some(12345));
        assert_eq!(total_from_content_range("bytes 0-0/*"), None);
    }
}
