//! Config command implementation.

use aurora_core::Config;
use anyhow::Result;
use toml;

pub async fn run(cmd: crate::ConfigCmd, config: &Config) -> Result<()> {
    match cmd {
        crate::ConfigCmd::Get { key } => {
            if let Some(val) = config.get(&key) {
                println!("{}", val);
            } else {
                eprintln!("Config key not found: {}", key);
                std::process::exit(1);
            }
        }
        crate::ConfigCmd::Set { key, value } => {
            let mut cfg = config.clone();
            let toml_val: toml::Value = value.parse().unwrap_or_else(|_| value.clone().into());
            cfg.set(&key, toml_val)?;
            cfg.save(&aurora_core::config::config_path()?)?;
            println!("Set {} = {}", key, value);
        }
        crate::ConfigCmd::Show => {
            let path = aurora_core::config::config_path()?;
            if path.exists() {
                let text = std::fs::read_to_string(&path)?;
                println!("{}", text);
            } else {
                println!("# No config file found at {}", path.display());
                println!("# Using defaults:");
                let default = Config::default();
                for (k, v) in default.iter() {
                    println!("{} = {}", k, v);
                }
            }
        }
        crate::ConfigCmd::Path => {
            let path = aurora_core::config::config_path()?;
            println!("{}", path.display());
        }
    }
    Ok(())
}