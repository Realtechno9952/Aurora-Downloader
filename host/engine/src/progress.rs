//! Counts bytes as they arrive and prints progress lines in yt-dlp's own format, so the Aurora helper
//! (which already reads yt-dlp's output) can show them without knowing the engine exists.

use crate::format;
use std::io::Write;

/// Prints one line for the program that started us. If that program has gone away (the pipe is closed)
/// there is no point carrying on, so we stop instead of downloading into the void.
fn say(line: &str) {
    let mut out = std::io::stdout();
    if writeln!(out, "{}", line).is_err() || out.flush().is_err() {
        std::process::exit(1);
    }
}
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

pub struct Progress {
    done: AtomicU64,
    total: AtomicU64, // 0 means "not known yet"
    started: Instant,
    already_had: AtomicU64, // bytes that were on disk before this run (a resumed download)
}

impl Progress {
    pub fn new(total: Option<u64>) -> Progress {
        Progress {
            done: AtomicU64::new(0),
            total: AtomicU64::new(total.unwrap_or(0)),
            started: Instant::now(),
            already_had: AtomicU64::new(0),
        }
    }

    pub fn add(&self, n: u64) {
        self.done.fetch_add(n, Ordering::Relaxed);
    }

    /// Takes back bytes that were counted for an attempt that then failed and will be retried.
    pub fn sub(&self, n: u64) {
        self.done.fetch_sub(n.min(self.done.load(Ordering::Relaxed)), Ordering::Relaxed);
    }

    pub fn set_total(&self, n: u64) {
        self.total.store(n, Ordering::Relaxed);
    }

    /// Counts bytes from an earlier run, so the percentage is right but they don't inflate the speed.
    pub fn add_resumed(&self, n: u64) {
        self.already_had.fetch_add(n, Ordering::Relaxed);
        self.add(n);
    }

    pub fn done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }

    /// Prints a line about twice a second until `finished` is set.
    pub fn print_until(&self, finished: &AtomicBool) {
        let mut last_time = Instant::now();
        let mut last_done = self.done();
        let mut speed = 0.0_f64;
        loop {
            for _ in 0..10 {
                if finished.load(Ordering::Relaxed) {
                    return;
                }
                thread::sleep(Duration::from_millis(50));
            }
            let now = Instant::now();
            let done = self.done();
            let seconds = now.duration_since(last_time).as_secs_f64().max(0.001);
            let instant = done.saturating_sub(last_done) as f64 / seconds;
            // Smooth it a little so the number does not jump about.
            speed = if speed == 0.0 { instant } else { 0.7 * speed + 0.3 * instant };
            last_time = now;
            last_done = done;

            let total = self.total.load(Ordering::Relaxed);
            if total == 0 {
                continue; // without a total there is no percentage, and the helper wants one
            }
            let percent = done as f64 * 100.0 / total as f64;
            let eta = if speed > 1.0 { ((total.saturating_sub(done)) as f64 / speed) as u64 } else { 0 };
            say(&format!(
                "[download] {:5.1}% of {} at {} ETA {}",
                percent.min(100.0),
                format::bytes(total as f64),
                format::speed(speed),
                format::duration(eta)
            ));
        }
    }

    /// The closing line, like yt-dlp's "[download] 100% of ... in ... at ...".
    pub fn print_summary(&self) {
        let total = self.total.load(Ordering::Relaxed).max(self.done());
        let seconds = self.started.elapsed().as_secs_f64().max(0.001);
        let fetched = self.done().saturating_sub(self.already_had.load(Ordering::Relaxed));
        say(&format!(
            "[download] 100% of {} in {} at {}",
            format::bytes(total as f64),
            format::duration(seconds as u64),
            format::speed(fetched as f64 / seconds)
        ));
    }
}
