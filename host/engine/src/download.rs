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

/// Virus scanners on Windows sometimes hold a freshly written file for a moment, which makes renaming it fail.
/// Trying again a few times gets past that.
fn rename_with_retry(from: &Path, to: &Path) -> io::Result<()> {
    let mut last = None;
    for attempt in 0..8u64 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = Some(e);
                thread::sleep(Duration::from_millis(250 * (attempt + 1)));
            }
        }
    }
    Err(last.unwrap())
}

/// Where the data goes while the download is unfinished.
/// Sanitize the output path to prevent path traversal attacks.
pub fn data_path_for(out: &Path) -> PathBuf {
    let mut name = out.as_os_str().to_owned();
    // Reject paths containing traversal sequences
    let name_str = name.to_string_lossy();
    if name_str.contains("..") || name_str.starts_with('/') || name_str.starts_with('\\') {
        // Fallback: use just the filename without any directory component
        if let Some(filename) = out.file_name() {
            name = filename.to_owned();
        } else {
            name = out.as_os_str().to_owned();
        }
    }
    name.push(".aurora-part");
    PathBuf::from(name)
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
    /// How many workers may run. It starts at the number asked for and goes down if the server pushes back.
    limit: AtomicUsize,
    stop: AtomicBool,
    error: Mutex<Option<String>>,
}

impl Shared<'_> {
    fn fail(&self, message: String) {
        let mut slot = self.error.lock().unwrap();
        if slot.is_none() {
            *slot = Some(message);
        }
        self.stop.store(true, Ordering::Relaxed);
    }

    /// The server said "too many requests" (or is overloaded). Use one connection fewer, but never fewer than two.
    fn slow_down(&self) {
        let _ = self.limit.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| if n > 2 { Some(n - 1) } else { None });
    }
}

fn chunk_len(index: u64, chunk: u64, total: u64) -> u64 {
    (index * chunk + chunk).min(total) - index * chunk
}

fn parallel(client: &Client, out: &Path, total: u64, settings: &Settings) -> Result<Summary, String> {
    let chunk = settings.chunk_size.max(64 * 1024);
    let chunks = (total + chunk - 1) / chunk;
    let data_path = data_path_for(out);
    let state_path = state::path_for(out);
    let progress = Progress::new(Some(total));

    let resumed = fetch_all(client, &data_path, &state_path, total, chunk, chunks, settings, &progress)?;

    // Now, and only now, the file gets its real name.
    rename_with_retry(&data_path, out).map_err(|e| format!("couldn't move the finished file into place: {}", e))?;
    State::remove(&state_path);
    progress.print_summary();
    Ok(Summary { bytes: total, resumed_bytes: resumed, seconds: 0.0 })
}

/// Fills the data file. The file is closed again before this returns (Windows won't rename an open file).
#[allow(clippy::too_many_arguments)]
fn fetch_all(
    client: &Client,
    data_path: &Path,
    state_path: &Path,
    total: u64,
    chunk: u64,
    chunks: u64,
    settings: &Settings,
    progress: &Progress,
) -> Result<u64, String> {
    let io_err = |what: &str, e: io::Error| format!("{}: {}", what, e);

    // An earlier, interrupted run can only be continued if its file is still here at the right size.
    let can_resume = fs::metadata(data_path).map(|m| m.len() == total).unwrap_or(false);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(data_path)
        .map_err(|e| io_err("couldn't create the file", e))?;
    if !can_resume {
        file.set_len(total).map_err(|e| io_err("couldn't make room for the file", e))?;
    }
    let mut state = State::open(state_path, total, chunk, chunks as usize, can_resume)
        .map_err(|e| io_err("couldn't write the progress file", e))?;

    // Chunks marked as finished are checked against their checksums. Anything damaged is fetched again.
    let mut resumed = 0;
    for i in 0..chunks {
        if let Some(expected) = state.crc(i as usize) {
            let len = chunk_len(i, chunk, total);
            if chunk_matches(&file, i * chunk, len, expected) {
                resumed += len;
            } else {
                state.forget(i as usize);
            }
        }
    }
    progress.add_resumed(resumed);

    let remaining = chunks as usize - state.done_count();
    let state = Mutex::new(state);
    let workers_wanted = settings.connections.clamp(1, remaining.max(1));
    let shared = Shared {
        client,
        file: &file,
        state: &state,
        progress,
        total,
        chunk,
        chunks,
        attempts: settings.attempts.max(1),
        next: AtomicU64::new(0),
        limit: AtomicUsize::new(workers_wanted),
        stop: AtomicBool::new(false),
        error: Mutex::new(None),
    };

    let finished = AtomicBool::new(false);
    let shared_ref = &shared;
    thread::scope(|scope| {
        scope.spawn(|| progress.print_until(&finished));
        let workers: Vec<_> = (0..workers_wanted).map(|id| scope.spawn(move || worker(shared_ref, id))).collect();
        for w in workers {
            if w.join().is_err() {
                shared.fail("a download thread crashed".to_string());
            }
        }
        finished.store(true, Ordering::Relaxed);
    });

    if let Some(message) = shared.error.lock().unwrap().take() {
        return Err(message); // the data and progress files stay, so running it again carries on from here
    }

    // Never say "done" without checking.
    if !state.lock().unwrap().all_done() {
        return Err("the download stopped before every part arrived".to_string());
    }
    let _ = file.sync_data();
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    if size != total {
        return Err(format!("the finished file is {} bytes but should be {}", size, total));
    }
    Ok(resumed)
}

fn worker(s: &Shared, id: usize) {
    let mut buffer = Vec::new();
    while !s.stop.load(Ordering::Relaxed) {
        if id >= s.limit.load(Ordering::Relaxed) {
            return; // the server wants fewer connections, so this one steps aside
        }
        let index = s.next.fetch_add(1, Ordering::Relaxed);
        if index >= s.chunks {
            break;
        }
        if s.state.lock().unwrap().is_done(index as usize) {
            continue;
        }
        let start = index * s.chunk;
        let end = start + chunk_len(index, s.chunk, s.total) - 1;

        if let Err(message) = fetch_chunk(s, start, end, &mut buffer) {
            s.fail(message);
            return;
        }
        let crc = crc32(&buffer);
        if let Err(e) = write_all_at(s.file, &buffer, start) {
            s.fail(format!("couldn't write to the file: {}", e));
            return;
        }
        if let Err(e) = s.state.lock().unwrap().mark_done(index as usize, crc) {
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
                    // The server is struggling with how many connections we use: ease off.
                    FetchError::Status(429) | FetchError::Status(503) => {
                        s.slow_down();
                        last_problem = error.to_string();
                    }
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

/// Does what is in the file at this place still match the checksum we recorded?
fn chunk_matches(file: &File, start: u64, len: u64, expected: u32) -> bool {
    let mut data = vec![0u8; len as usize];
    read_exact_at(file, &mut data, start).is_ok() && crc32(&data) == expected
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

fn read_exact_at(file: &File, buffer: &mut [u8], offset: u64) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        file.read_exact_at(buffer, offset)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt;
        let (mut done, mut offset) = (0usize, offset);
        while done < buffer.len() {
            let n = file.seek_read(&mut buffer[done..], offset)?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the file is shorter than expected"));
            }
            done += n;
            offset += n as u64;
        }
        Ok(())
    }
}

/* ---------- the plain way, for servers that can't do ranges (or small files) ---------- */

fn single(client: &Client, out: &Path) -> Result<Summary, String> {
    let (length, mut reader) = client.open_whole().map_err(|e| format!("couldn't start the download: {}", e))?;
    let progress = Progress::new(length);
    let data_path = data_path_for(out);
    let mut file = File::create(&data_path).map_err(|e| format!("couldn't create the file: {}", e))?;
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
    drop(file);

    let checked = outcome.and_then(|_| match length {
        Some(expected) if written != expected => Err(format!("got {} bytes but the server promised {}", written, expected)),
        _ => Ok(()),
    });
    if let Err(message) = checked {
        let _ = fs::remove_file(&data_path); // a plain download can't be continued, so don't leave junk behind
        return Err(message);
    }
    rename_with_retry(&data_path, out).map_err(|e| format!("couldn't move the finished file into place: {}", e))?;
    progress.set_total(written);
    progress.print_summary();
    Ok(Summary { bytes: written, resumed_bytes: 0, seconds: 0.0 })
}
