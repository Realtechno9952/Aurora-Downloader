//! The Aurora Engine program. See lib.rs for what it does.
//!
//! Exit codes: 0 = finished, 1 = the download failed, 2 = bad command line or something it won't do.

use aurora_engine::{cli, download, http, VERSION};
use std::fs;
use std::process::exit;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();

    // yt-dlp calls whatever it believes is aria2c. If we were started under that name (or asked to
    // act like it), read the command line the way aria2c does.
    let started_as = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    let mut aria2c_style = started_as.starts_with("aria2c");
    if args.first().map(|a| a == "--aria2c-compat").unwrap_or(false) {
        aria2c_style = true;
        args.remove(0);
    }

    let parsed = if aria2c_style { cli::parse_aria2c(&args) } else { cli::parse_native(&args) };
    match parsed {
        Ok(cli::Command::Version) => println!("aurora-engine {} (understands aria2c's command line)", VERSION),
        Ok(cli::Command::Download(job)) => exit(run(job)),
        Ok(cli::Command::Unsupported(why)) => {
            eprintln!("aurora-engine: {}", why);
            exit(2);
        }
        Err(message) => {
            eprintln!("aurora-engine: {}", message);
            exit(2);
        }
    }
}

fn run(job: cli::Job) -> i32 {
    let client = match http::Client::new(job.source()) {
        Ok(client) => client,
        Err(message) => {
            eprintln!("aurora-engine: {}", message);
            return 1;
        }
    };
    if let Some(folder) = job.out.parent() {
        if !folder.as_os_str().is_empty() {
            let _ = fs::create_dir_all(folder);
        }
    }
    match download::run(&client, &job.out, &job.settings()) {
        Ok(_) => 0,
        Err(message) => {
            eprintln!("aurora-engine: {}", message);
            1
        }
    }
}
