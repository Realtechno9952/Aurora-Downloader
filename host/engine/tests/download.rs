//! Tests against a small web server running on this computer. It can behave like a good server
//! (byte ranges, parallel requests) and like a bad one (dropped connections, ignored ranges, expired links).

use aurora_engine::crc::crc32;
use aurora_engine::download::{self, data_path_for, Settings};
use aurora_engine::http::{Client, Source};
use aurora_engine::state::{self, State};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/* ---------- the test server ---------- */

// The file the server pretends to have. Every byte can be worked out from its position, so tests
// can check a downloaded file without keeping a copy.
fn byte_at(i: u64) -> u8 {
    ((i.wrapping_mul(31) + 7) % 251) as u8
}
fn content(start: u64, len: u64) -> Vec<u8> {
    (start..start + len).map(byte_at).collect()
}

#[derive(Clone, Default)]
struct Behaviour {
    size: u64,
    no_ranges: bool,        // ignore Range headers and always send the whole file
    drop_first: usize,      // hang up half way through the first N chunk requests
    short_body: bool,       // always send 10 bytes fewer than promised
    always_status: Option<u16>,
    delay_ms: u64,          // wait before answering, so parallel requests overlap
    redirect: bool,         // "/start" redirects to the real file
    max_parallel: usize,    // answer 429 ("too many requests") above this many at once (0 = no limit)
    fail_after: Option<u64>, // refuse (403) any chunk that starts at or after this byte
}

struct Seen {
    path: String,
    range: Option<(u64, u64)>,
    headers: Vec<(String, String)>,
}

struct Server {
    port: u16,
    seen: Arc<Mutex<Vec<Seen>>>,
    max_at_once: Arc<AtomicUsize>,
}

impl Server {
    fn start(behaviour: Behaviour) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let at_once = Arc::new(AtomicUsize::new(0));
        let max_at_once = Arc::new(AtomicUsize::new(0));
        let chunk_requests = Arc::new(AtomicUsize::new(0));
        let (s, a, m, c) = (seen.clone(), at_once.clone(), max_at_once.clone(), chunk_requests.clone());
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (b, s, a, m, c) = (behaviour.clone(), s.clone(), a.clone(), m.clone(), c.clone());
                thread::spawn(move || handle(stream, &b, &s, &a, &m, &c));
            }
        });
        Server { port, seen, max_at_once }
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}/video.mp4", self.port)
    }

    fn url_at(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{}", self.port, path)
    }

    /// Range requests other than the first-byte probe.
    fn chunk_requests(&self) -> Vec<(u64, u64)> {
        self.seen.lock().unwrap().iter().filter_map(|r| r.range).filter(|r| *r != (0, 0)).collect()
    }
}

fn handle(
    mut stream: TcpStream,
    b: &Behaviour,
    seen: &Mutex<Vec<Seen>>,
    at_once: &AtomicUsize,
    max_at_once: &AtomicUsize,
    chunk_requests: &AtomicUsize,
) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    if reader.read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).unwrap_or(0) == 0 {
            return;
        }
        let h = h.trim_end().to_string();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let range = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("range"))
        .and_then(|(_, v)| v.strip_prefix("bytes="))
        .and_then(|v| v.split_once('-'))
        .and_then(|(a, z)| Some((a.parse::<u64>().ok()?, z.parse::<u64>().ok()?)));
    let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
    seen.lock().unwrap().push(Seen { path: path.clone(), range, headers });

    let now = at_once.fetch_add(1, Ordering::SeqCst) + 1;
    max_at_once.fetch_max(now, Ordering::SeqCst);
    if b.delay_ms > 0 {
        thread::sleep(Duration::from_millis(b.delay_ms));
    }
    if b.redirect && path == "/start" {
        let _ = write!(stream, "HTTP/1.1 302 Found\r\nLocation: /video.mp4\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    } else if b.max_parallel > 0 && now > b.max_parallel && range != Some((0, 0)) {
        let _ = write!(stream, "HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    } else {
        respond(&mut stream, b, range, chunk_requests);
    }
    at_once.fetch_sub(1, Ordering::SeqCst);
}

fn respond(stream: &mut TcpStream, b: &Behaviour, range: Option<(u64, u64)>, chunk_requests: &AtomicUsize) {
    if let Some(code) = b.always_status {
        let _ = write!(stream, "HTTP/1.1 {} Nope\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", code);
        return;
    }
    match range {
        Some((start, _)) if b.fail_after.map(|limit| start >= limit).unwrap_or(false) => {
            let _ = write!(stream, "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
        Some((start, end)) if !b.no_ranges => {
            let end = end.min(b.size - 1);
            if start >= b.size {
                let _ = write!(stream, "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                return;
            }
            let len = end - start + 1;
            let _ = write!(
                stream,
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                start, end, b.size, len
            );
            let body = content(start, len);
            let is_chunk = (start, end) != (0, 0);
            if is_chunk && chunk_requests.fetch_add(1, Ordering::SeqCst) < b.drop_first {
                let _ = stream.write_all(&body[..body.len() / 2]); // then hang up
                return;
            }
            if b.short_body && is_chunk {
                let _ = stream.write_all(&body[..body.len() - 10]);
                return;
            }
            let _ = stream.write_all(&body);
        }
        _ => {
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.size);
            let mut sent = 0;
            while sent < b.size {
                let n = (b.size - sent).min(256 * 1024);
                if stream.write_all(&content(sent, n)).is_err() {
                    return;
                }
                sent += n;
            }
        }
    }
}

/* ---------- helpers ---------- */

const MIB: u64 = 1024 * 1024;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aurora-engine-tests-{}-{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn client_for(server: &Server, extra: Vec<(String, String)>) -> Client {
    Client::new(Source { url: server.url(), headers: extra, proxy: None, verify_tls: true }).unwrap()
}

fn small_settings() -> Settings {
    Settings { connections: 4, chunk_size: MIB, attempts: 3 }
}

fn assert_file_is_right(path: &PathBuf, size: u64) {
    let data = fs::read(path).unwrap();
    assert_eq!(data.len() as u64, size, "file size");
    assert!(data == content(0, size), "file contents do not match what the server has");
}

/* ---------- the tests ---------- */

#[test]
fn downloads_in_parallel_and_the_file_is_exact() {
    let size = 10 * MIB + 123;
    let server = Server::start(Behaviour { size, delay_ms: 30, ..Default::default() });
    let out = folder("parallel").join("video.mp4");

    let summary = download::run(&client_for(&server, vec![]), &out, &small_settings()).unwrap();

    assert_eq!(summary.bytes, size);
    assert_file_is_right(&out, size);
    assert!(!state::path_for(&out).exists(), "the progress file should be removed when done");
    assert!(!data_path_for(&out).exists(), "the temporary file should be gone once the real one exists");
    assert_eq!(server.chunk_requests().len(), 11, "10 full chunks and one small one");
    assert!(server.max_at_once.load(Ordering::SeqCst) >= 2, "chunks should download at the same time");
}

#[test]
fn continues_an_interrupted_download() {
    let size = 6 * MIB;
    let server = Server::start(Behaviour { size, ..Default::default() });
    let dir = folder("resume");
    let out = dir.join("video.mp4");

    // Pretend an earlier run finished the first three chunks and then was stopped.
    let mut half = vec![0u8; size as usize];
    half[..3 * MIB as usize].copy_from_slice(&content(0, 3 * MIB));
    fs::write(data_path_for(&out), &half).unwrap();
    let mut earlier = State::open(&state::path_for(&out), size, MIB, 6, false).unwrap();
    for chunk in 0..3u64 {
        earlier.mark_done(chunk as usize, crc32(&content(chunk * MIB, MIB))).unwrap();
    }
    drop(earlier);

    let summary = download::run(&client_for(&server, vec![]), &out, &small_settings()).unwrap();

    assert_eq!(summary.resumed_bytes, 3 * MIB);
    assert_file_is_right(&out, size);
    let mut asked = server.chunk_requests();
    asked.sort();
    assert_eq!(asked.len(), 3, "only the missing chunks should be downloaded again");
    assert_eq!(asked[0].0, 3 * MIB);
}

#[test]
fn a_stale_progress_file_for_a_different_download_is_ignored() {
    let size = 4 * MIB;
    let server = Server::start(Behaviour { size, ..Default::default() });
    let out = folder("stale").join("video.mp4");

    // Progress that claims chunks are done, but for a file of another size.
    fs::write(data_path_for(&out), vec![0u8; size as usize]).unwrap();
    let mut other = State::open(&state::path_for(&out), size + 1, MIB, 5, false).unwrap();
    other.mark_done(0, 1).unwrap();
    other.mark_done(1, 2).unwrap();
    drop(other);

    download::run(&client_for(&server, vec![]), &out, &small_settings()).unwrap();
    assert_file_is_right(&out, size);
}

#[test]
fn survives_dropped_connections() {
    let size = 8 * MIB;
    let server = Server::start(Behaviour { size, drop_first: 3, ..Default::default() });
    let out = folder("drops").join("video.mp4");
    let settings = Settings { attempts: 5, ..small_settings() };

    download::run(&client_for(&server, vec![]), &out, &settings).unwrap();
    assert_file_is_right(&out, size);
}

#[test]
fn falls_back_to_one_stream_when_the_server_ignores_ranges() {
    let size = 3 * MIB + 5;
    let server = Server::start(Behaviour { size, no_ranges: true, ..Default::default() });
    let out = folder("noranges").join("video.mp4");

    download::run(&client_for(&server, vec![]), &out, &small_settings()).unwrap();
    assert_file_is_right(&out, size);
}

#[test]
fn does_not_say_done_when_bytes_are_missing() {
    let server = Server::start(Behaviour { size: 4 * MIB, short_body: true, ..Default::default() });
    let out = folder("short").join("video.mp4");
    let settings = Settings { attempts: 2, ..small_settings() };

    let error = download::run(&client_for(&server, vec![]), &out, &settings).err().expect("should fail");
    assert!(error.contains("bytes"), "message was: {}", error);
    assert!(state::path_for(&out).exists(), "the progress file stays so the download can be continued");
    assert!(!out.exists(), "a failed download must not leave a file that looks finished");
}

#[test]
fn an_expired_link_fails_straight_away() {
    let server = Server::start(Behaviour { size: 4 * MIB, always_status: Some(410), ..Default::default() });
    let out = folder("expired").join("video.mp4");

    let error = download::run(&client_for(&server, vec![]), &out, &small_settings()).err().expect("should fail");
    assert!(error.contains("no longer valid"), "message was: {}", error);
    assert_eq!(server.seen.lock().unwrap().len(), 1, "no point asking again");
}

#[test]
fn sends_the_headers_it_was_given_and_never_asks_for_compression() {
    let size = 3 * MIB;
    let server = Server::start(Behaviour { size, ..Default::default() });
    let out = folder("headers").join("video.mp4");
    let extra = vec![
        ("Cookie".to_string(), "SID=abc".to_string()),
        ("X-Test".to_string(), "hello".to_string()),
    ];

    download::run(&client_for(&server, extra), &out, &small_settings()).unwrap();

    for request in server.seen.lock().unwrap().iter() {
        let has = |name: &str, value: &str| request.headers.iter().any(|(k, v)| k.eq_ignore_ascii_case(name) && v == value);
        assert!(has("Cookie", "SID=abc"));
        assert!(has("X-Test", "hello"));
        assert!(!request.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("accept-encoding")), "must not ask for compression");
    }
}

#[test]
fn a_file_smaller_than_one_chunk_still_works() {
    let size = 300_000;
    let server = Server::start(Behaviour { size, ..Default::default() });
    let out = folder("tiny").join("video.mp4");

    download::run(&client_for(&server, vec![]), &out, &small_settings()).unwrap();
    assert_file_is_right(&out, size);
}

/* ---------- the fixes for problems found in review ---------- */

#[test]
fn a_failed_download_never_leaves_a_finished_looking_file_and_can_be_continued() {
    let size = 8 * MIB;
    let out = folder("midway").join("video.mp4");

    // A server that stops serving after the first 4 MiB.
    let flaky = Server::start(Behaviour { size, fail_after: Some(4 * MIB), ..Default::default() });
    let error = download::run(&client_for(&flaky, vec![]), &out, &small_settings()).err().expect("should fail");
    assert!(error.contains("refused"), "message was: {}", error);
    assert!(!out.exists(), "nothing may exist under the real name yet (yt-dlp would take it for a finished file)");
    assert!(data_path_for(&out).exists() && state::path_for(&out).exists(), "the partial data is kept for later");

    // Later, with a working server, it carries on and finishes.
    let good = Server::start(Behaviour { size, ..Default::default() });
    let summary = download::run(&client_for(&good, vec![]), &out, &small_settings()).unwrap();
    assert!(summary.resumed_bytes >= MIB, "it should reuse what it already had");
    assert_file_is_right(&out, size);
    assert!(!data_path_for(&out).exists() && !state::path_for(&out).exists(), "no leftovers");
}

#[test]
fn damaged_data_in_a_finished_chunk_is_noticed_and_fetched_again() {
    let size = 8 * MIB;
    let out = folder("damaged").join("video.mp4");

    let flaky = Server::start(Behaviour { size, fail_after: Some(4 * MIB), ..Default::default() });
    let _ = download::run(&client_for(&flaky, vec![]), &out, &small_settings());

    // Chunk 1 (bytes 1 MiB to 2 MiB) was finished. Now pretend a crash left garbage there.
    let mut bytes = fs::read(data_path_for(&out)).unwrap();
    for b in &mut bytes[(MIB as usize + 100)..(MIB as usize + 200)] {
        *b = !*b;
    }
    fs::write(data_path_for(&out), &bytes).unwrap();

    let good = Server::start(Behaviour { size, ..Default::default() });
    download::run(&client_for(&good, vec![]), &out, &small_settings()).unwrap();
    assert_file_is_right(&out, size);
    assert!(good.chunk_requests().iter().any(|r| r.0 == MIB), "the damaged chunk must have been downloaded again");
}

#[test]
fn a_redirect_is_followed_once_not_for_every_chunk() {
    let size = 6 * MIB;
    let server = Server::start(Behaviour { size, redirect: true, ..Default::default() });
    let out = folder("redirect").join("video.mp4");
    let client = Client::new(Source { url: server.url_at("/start"), headers: vec![], proxy: None, verify_tls: true }).unwrap();

    download::run(&client, &out, &small_settings()).unwrap();

    assert_file_is_right(&out, size);
    let seen = server.seen.lock().unwrap();
    let through_the_redirect = seen.iter().filter(|r| r.path == "/start").count();
    assert_eq!(through_the_redirect, 1, "only the first request should go through the redirect");
}

#[test]
fn eases_off_when_the_server_says_too_many_requests() {
    let size = 12 * MIB;
    let server = Server::start(Behaviour { size, max_parallel: 2, delay_ms: 40, ..Default::default() });
    let out = folder("toomany").join("video.mp4");
    let settings = Settings { connections: 6, attempts: 8, ..small_settings() };

    download::run(&client_for(&server, vec![]), &out, &settings).unwrap();
    assert_file_is_right(&out, size);
}
