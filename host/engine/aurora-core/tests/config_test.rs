//! Tests for config system.

use aurora_core::config::Config;
use tempfile::tempdir;

#[test]
fn config_load_save_roundtrip() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");

    let mut cfg = Config::default();
    cfg.set("download.directory", "/custom/path").unwrap();
    cfg.set("network.proxy", "http://proxy:8080").unwrap();
    cfg.save(&path).unwrap();

    let loaded = Config::load_from(&path).unwrap();
    assert_eq!(loaded.get("download.directory"), Some(&"/custom/path".into()));
    assert_eq!(loaded.get("network.proxy"), Some(&"http://proxy:8080".into()));
}

#[test]
fn config_defaults_exist() {
    let cfg = Config::default();
    assert!(cfg.get("download.connections").is_some());
    assert!(cfg.get("download.chunk_size_mib").is_some());
}