//! Tests for cookie handling.

use aurora_core::cookies::{load_cookies, cookie_header_for_url};
use std::fs;
use tempfile::tempdir;

#[test]
fn loads_netscape_cookies_and_filters_by_domain() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("cookies.txt");
    fs::write(&file, r#"# Netscape HTTP Cookie File
.youtube.com	TRUE	/	TRUE	0	SID	abc123
#HttpOnly_.youtube.com	TRUE	/	TRUE	4102444800	HSID	def456
.google.com	TRUE	/	FALSE	0	NID	xyz789
"#).unwrap();

    let cookies = load_cookies(&file).unwrap();
    assert_eq!(cookies.get("SID"), Some(&"abc123".to_string()));
    assert_eq!(cookies.get("HSID"), Some(&"def456".to_string()));
    assert_eq!(cookies.get("NID"), Some(&"xyz789".to_string()));

    let header = cookie_header_for_url("https://www.youtube.com/watch?v=test", &cookies).unwrap();
    assert!(header.contains("SID=abc123"));
    assert!(header.contains("HSID=def456"));
    assert!(!header.contains("NID=xyz789")); // wrong domain

    let header2 = cookie_header_for_url("https://www.google.com/", &cookies).unwrap();
    assert!(header2.contains("NID=xyz789"));
}