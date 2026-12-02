//! yt-dlp gives its downloader your login as a cookie file (the Netscape format, one cookie per line).
//! This turns that file into the `Cookie:` header for one address, so a login keeps working when the
//! engine does the downloading.

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn header_for(url: &str, file: &Path) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    header_from_text(url, &text, now)
}

fn header_from_text(url: &str, text: &str, now: u64) -> Option<String> {
    let (secure_page, host, path) = split_url(url)?;
    let mut pairs = Vec::new();

    for line in text.lines() {
        // Cookies the page can't read from JavaScript are marked with this prefix. They still count.
        let line = line.strip_prefix("#HttpOnly_").unwrap_or(line);
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 7 {
            continue;
        }
        let (domain, subdomains, cookie_path, secure, expires, name, value) =
            (fields[0], fields[1], fields[2], fields[3], fields[4], fields[5], fields[6]);

        if secure.eq_ignore_ascii_case("TRUE") && !secure_page {
            continue;
        }
        if let Ok(expires) = expires.trim().parse::<u64>() {
            if expires != 0 && expires < now {
                continue; // already expired
            }
        }
        if !domain_matches(&host, domain, subdomains.eq_ignore_ascii_case("TRUE")) {
            continue;
        }
        if !path_matches(&path, cookie_path) {
            continue;
        }
        pairs.push(format!("{}={}", name, value.trim_end()));
    }

    if pairs.is_empty() {
        None
    } else {
        Some(pairs.join("; "))
    }
}

/// "https://www.example.com:8080/a/b?x=1" -> (true, "www.example.com", "/a/b")
fn split_url(url: &str) -> Option<(bool, String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let end = rest.find(|c| c == '/' || c == '?' || c == '#').unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let host = authority.rsplit('@').next()?.split(':').next()?.to_lowercase();
    let path = tail.split(|c| c == '?' || c == '#').next().unwrap_or("");
    let path = if path.is_empty() { "/" } else { path };
    Some((scheme.eq_ignore_ascii_case("https"), host, path.to_string()))
}

fn domain_matches(host: &str, domain: &str, subdomains: bool) -> bool {
    let wanted = domain.trim_start_matches('.').to_lowercase();
    if host == wanted {
        return true;
    }
    (subdomains || domain.starts_with('.')) && host.ends_with(&format!(".{}", wanted))
}

fn path_matches(path: &str, cookie_path: &str) -> bool {
    if path == cookie_path || cookie_path == "/" {
        return true;
    }
    path.starts_with(cookie_path) && (cookie_path.ends_with('/') || path[cookie_path.len()..].starts_with('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "# Netscape HTTP Cookie File\n\
        .youtube.com\tTRUE\t/\tTRUE\t0\tSID\tabc\n\
        #HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t4102444800\tHSID\tdef\n\
        .youtube.com\tTRUE\t/\tFALSE\t100\tOLD\texpired\n\
        www.example.com\tFALSE\t/private\tFALSE\t0\tONLY\there\n\
        .other.com\tTRUE\t/\tFALSE\t0\tNOPE\tx\n";

    #[test]
    fn picks_the_cookies_for_one_address() {
        assert!(header_from_text("https://rr3---sn-abc.googlevideo.com/x", FILE, 50).is_none(), "other sites get nothing");

        // At time 50 the "OLD" cookie (which expires at 100) is still good.
        let header = header_from_text("https://www.youtube.com/watch?v=1", FILE, 50).unwrap();
        assert_eq!(header, "SID=abc; HSID=def; OLD=expired");
    }

    #[test]
    fn skips_expired_secure_and_wrong_path_cookies() {
        let later = header_from_text("https://www.youtube.com/", FILE, 5_000).unwrap();
        assert_eq!(later, "SID=abc; HSID=def"); // OLD expired at 100

        let plain_page = header_from_text("http://www.youtube.com/", FILE, 5_000);
        assert!(plain_page.is_none(), "secure cookies never go over plain http");

        assert!(header_from_text("http://www.example.com/", FILE, 5_000).is_none(), "wrong path");
        assert_eq!(header_from_text("http://www.example.com/private/a", FILE, 5_000).unwrap(), "ONLY=here");
        assert!(header_from_text("http://sub.www.example.com/private", FILE, 5_000).is_none(), "host-only cookie");
    }
}
