//! The download itself: split into chunks, fetch several at once, retry what fails,
//! remember what is finished, and check everything arrived.
//!
//! The data is written to a temporary file next to the real one ("video.mp4.part.aurora-part"). Only
//! when every chunk has arrived and been checked does it get its real name. That way a download that
//! stopped half way can never be mistaken for a finished file by anything else (yt-dlp included).

use crate::crc::crc32;
use crate::http::{Client, FetchError};
use crate::progress::Progress;
use crate::state::{self, State};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

pub struct Settings {
    /// How many chunks are downloaded at the same time.
    pub connections: usize,
    /// How big each chunk is. Around 8 MiB suits YouTube's servers: much bigger and they start refusing.
    pub chunk_size: u64,
    /// How many times one chunk is tried before the whole download gives up.
    pub attempts: u32,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { connections: 8, chunk_size: 8 * 1024 * 1024, attempts: 5 }
    }
}

pub struct Summary {
    pub bytes: u64,
    pub resumed_bytes: u64,
    pub seconds: f64,
}

/// Downloads to `out`. If it returns Ok, the file is complete and has the size the server promised.
pub fn run(client: &Client, out: &Path, settings: &Settings) -> Result<Summary, String> {
    let started = Instant::now();
    let probe = client.probe().map_err(|e| format!("couldn't start the download: {}", e))?;

    let summary = match probe.total {
        Some(total) if probe.ranges && total > settings.chunk_size => parallel(client, out, total, settings)?,
        _ => single(client, out)?,
    };
    Ok(Summary { seconds: started.elapsed().as_secs_f64(), ..summary })
}

/* ---------- the fast way: many chunks at once ---------- */

struct Shared<'a> {
    client: &'a Client,
    file: &'a File,
    state: &'a Mutex<State>,
    progress: &'a Progress,
    total: u64,
    chunk: u64,
    chunks: u64,
    attempts: u32,
    next: AtomicU64,
    stop: AtomicBool,
    error: Mutex<Option<String>>,
    limit: AtomicUsize,
}

impl Shared<'_> {
    fn fail(&self, message: String) {
        let mut slot = self.error.lock().unwrap();
        if slot.is_none() {
            *slot = Some(message);
        }
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn chunk_len(index: u64, chunk: u64, total: u64) -> u64 {
    (index * chunk + chunk).min(total) - index * chunk
}

fn parallel(client: &Client, out: &Path, total: u64, settings: &Settings) -> Result<Summary, String> {
    let chunk = settings.chunk_size.max(64 * 1024);
    let chunks = (total + chunk - 1) / chunk;
    let state_path = state::path_for(out);
    let io_err = |what: &str, e: io::Error| format!("{}: {}", what, e);

    // An earlier, interrupted run can only be continued if its file is still here at the right size.
    let can_resume = fs::metadata(out).map(|m| m.len() == total).unwrap_or(false);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(out)
        .map_err(|e| io_err("couldn't create the file", e))?;
    if !can_resume {
        file.set_len(total).map_err(|e| io_err("couldn't make room for the file", e))?;
    }
    let state = State::open(&state_path, total, chunk, chunks as usize, can_resume)
        .map_err(|e| io_err("couldn't write the progress file", e))?;

    let progress = Progress::new(Some(total));
    let mut resumed = 0;
    for i in 0..chunks {
        if state.is_done(i as usize) {
            resumed += chunk_len(i, chunk, total);
        }
    }
    progress.add_resumed(resumed);

    let remaining = chunks as usize - state.done_count();
    let state = Mutex::new(state);
    let shared = Shared {
        client,
        file: &file,
        state: &state,
        progress: &progress,
        total,
        chunk,
        chunks,
        attempts: settings.attempts.max(1),
        next: AtomicU64::new(0),
        stop: AtomicBool::new(false),
        error: Mutex::new(None),
        limit: AtomicUsize::new(settings.connections.clamp(1, remaining.max(1))),
    };

    let finished = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| progress.print_until(&finished));
        let workers: Vec<_> = (0..settings.connections.clamp(1, remaining.max(1)))
            .map(|_| scope.spawn(|| worker(&shared)))
            .collect();
        for w in workers {
            if w.join().is_err() {
                shared.fail("a download thread crashed".to_string());
            }
        }
        finished.store(true, Ordering::Relaxed);
    });

    if let Some(message) = shared.error.lock().unwrap().take() {
        return Err(message); // the progress file stays, so running it again carries on from here
    }

    // Never say "done" without checking.
    if !state.lock().unwrap().all_done() {
        return Err("the download stopped before every part arrived".to_string());
    }
    let _ = file.sync_data();
    let size = fs::metadata(out).map(|m| m.len()).unwrap_or(0);
    if size != total {
        return Err(format!("the finished file is {} bytes but should be {}", size, total));
    }
    State::remove(&state_path);
    progress.print_summary();
    Ok(Summary { bytes: total, resumed_bytes: resumed, seconds: 0.0 })
}

fn worker(s: &Shared) {
    let mut buffer = Vec::new();
    while !s.stop.load(Ordering::Relaxed) {
        // Acquire a permit
        let permit = loop {
            if s.stop.load(Ordering::Relaxed) {
                return;
            }
            let current = s.limit.load(Ordering::Relaxed);
            if current > 0 {
                match s.limit.compare_exchange(current, current - 1, Ordering::Relaxed, Ordering::Relaxed) {
                    Ok(_) => break,
                    Err(_) => continue,
                }
            }
            thread::sleep(Duration::from_millis(10));
        };

        let index = s.next.fetch_add(1, Ordering::Relaxed);
        if index >= s.chunks {
            // Release permit
            let _ = s.limit.fetch_add(1, Ordering::Relaxed);
            break;
        }
        if s.state.lock().unwrap().is_done(index as usize) {
            // Release permit
            let _ = s.limit.fetch_add(1, Ordering::Relaxed);
            continue;
        }
        let start = index * s.chunk;
        let end = start + chunk_len(index, s.chunk, s.total) - 1;

        let result = fetch_chunk(s, start, end, &mut buffer);

        // Release permit
        let _ = s.limit.fetch_add(1, Ordering::Relaxed);

        if let Err(message) = result {
            s.fail(message);
            return;
        }
        if let Err(e) = write_all_at(s.file, &buffer, start) {
            s.fail(format!("couldn't write to the file: {}", e));
            return;
        }
        if let Err(e) = s.state.lock().unwrap().mark_done(index as usize) {
            s.fail(format!("couldn't write the progress file: {}", e));
            return;
        }
    }
}

/// One chunk, with retries. Network hiccups are normal on long downloads, so a few failures are fine.
fn fetch_chunk(s: &Shared, start: u64, end: u64, buffer: &mut Vec<u8>) -> Result<(), String> {
    let mut last_problem = String::new();
    for attempt in 1..=s.attempts {
        if s.stop.load(Ordering::Relaxed) {
            return Err("stopped".to_string());
        }
        let mut counted = 0u64;
        let result = s.client.fetch_range(start, end, buffer, &mut |n| {
            counted += n as u64;
            s.progress.add(n as u64);
        });
        match result {
            Ok(()) => return Ok(()),
            Err(error) => {
                s.progress.sub(counted); // this attempt didn't count after all
                match error {
                    // An expired link will not fix itself, so don't keep trying.
                    FetchError::Status(404) | FetchError::Status(410) => return Err(error.to_string()),
                    // A refusal is worth one more go (some servers hiccup), but not five.
                    FetchError::Status(403) if attempt >= 2 => return Err(error.to_string()),
                    _ => last_problem = error.to_string(),
                }
                if attempt < s.attempts {
                    thread::sleep(Duration::from_millis(400 * attempt as u64));
                }
            }
        }
    }
    Err(format!("part {}-{} failed {} times: {}", start, end, s.attempts, last_problem))
}

/// Writes at a given position without moving a shared "current position", so threads don't get in each other's way.
fn write_all_at(file: &File, data: &[u8], offset: u64) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        file.write_all_at(data, offset)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt;
        let (mut data, mut offset) = (data, offset);
        while !data.is_empty() {
            let n = file.seek_write(data, offset)?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::WriteZero, "wrote nothing"));
            }
            data = &data[n..];
            offset += n as u64;
        }
        Ok(())
    }
}

/* ---------- the plain way, for servers that can't do ranges (or small files) ---------- */

fn single(client: &Client, out: &Path) -> Result<Summary, String> {
    let (length, mut reader) = client.open_whole().map_err(|e| format!("couldn't start the download: {}", e))?;
    let progress = Progress::new(length);
    let mut file = File::create(out).map_err(|e| format!("couldn't create the file: {}", e))?;
    // A plain download can't be continued later, so an old progress file would only mislead.
    State::remove(&state::path_for(out));

    let finished = AtomicBool::new(false);
    let mut written = 0u64;
    let outcome: Result<(), String> = thread::scope(|scope| {
        scope.spawn(|| progress.print_until(&finished));
        let result = (|| {
            let mut piece = vec![0u8; 64 * 1024];
            loop {
                let n = reader.read(&mut piece).map_err(|e| format!("the connection dropped: {}", e))?;
                if n == 0 {
                    return Ok(());
                }
                file.write_all(&piece[..n]).map_err(|e| format!("couldn't write to the file: {}", e))?;
                written += n as u64;
                progress.add(n as u64);
            }
        })();
        finished.store(true, Ordering::Relaxed);
        result
    });
    outcome?;

    if let Some(expected) = length {
        if written != expected {
            return Err(format!("got {} bytes but the server promised {}", written, expected));
        }
    }
    progress.set_total(written);
    progress.print_summary();
    Ok(Summary { bytes: written, resumed_bytes: 0, seconds: 0.0 })
}