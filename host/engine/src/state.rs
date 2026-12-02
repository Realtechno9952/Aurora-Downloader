//! A small file next to the download that remembers which chunks are finished (and their checksums),
//! so an interrupted download can carry on instead of starting again.
//!
//! The first line says what the download looks like (size and chunk size). After that there is one line
//! per finished chunk: its number and checksum. If the first line doesn't match, old progress is thrown
//! away. A last line that was cut off (the program was killed mid-write) is ignored.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub struct State {
    file: File,
    done: Vec<Option<u32>>, // the checksum of each finished chunk
}

pub fn path_for(output: &Path) -> PathBuf {
    let mut name = output.as_os_str().to_owned();
    name.push(".aurora");
    PathBuf::from(name)
}

impl State {
    /// Opens the progress file. With `keep_old` set, chunks recorded by an earlier run are remembered
    /// (as long as the file describes the same download); otherwise it starts empty.
    pub fn open(path: &Path, total: u64, chunk: u64, chunks: usize, keep_old: bool) -> io::Result<State> {
        let header = format!("aurora-engine-state 2 {} {}", total, chunk);
        let mut done: Vec<Option<u32>> = vec![None; chunks];

        let mut reuse = false;
        if keep_old {
            if let Ok(text) = fs::read_to_string(path) {
                // Only lines that end with a newline were written completely.
                let complete = match text.rfind('\n') {
                    Some(end) => &text[..end],
                    None => "",
                };
                let mut lines = complete.lines();
                if lines.next() == Some(header.as_str()) {
                    reuse = true;
                    for line in lines {
                        let mut parts = line.split_whitespace();
                        let index = parts.next().and_then(|v| v.parse::<usize>().ok());
                        let crc = parts.next().and_then(|v| u32::from_str_radix(v, 16).ok());
                        if let (Some(i), Some(crc)) = (index, crc) {
                            if i < chunks {
                                done[i] = Some(crc); // a later line for the same chunk wins
                            }
                        }
                    }
                }
            }
        }

        let file = if reuse {
            OpenOptions::new().append(true).open(path)?
        } else {
            done.iter_mut().for_each(|d| *d = None);
            let mut f = File::create(path)?;
            writeln!(f, "{}", header)?;
            f
        };
        Ok(State { file, done })
    }

    pub fn is_done(&self, chunk: usize) -> bool {
        self.done.get(chunk).map(|d| d.is_some()).unwrap_or(false)
    }

    pub fn crc(&self, chunk: usize) -> Option<u32> {
        self.done.get(chunk).copied().flatten()
    }

    pub fn mark_done(&mut self, chunk: usize, crc: u32) -> io::Result<()> {
        writeln!(self.file, "{} {:08x}", chunk, crc)?;
        self.file.flush()?;
        self.done[chunk] = Some(crc);
        Ok(())
    }

    /// A chunk that was recorded but turned out to be damaged: it must be downloaded again.
    pub fn forget(&mut self, chunk: usize) {
        if let Some(slot) = self.done.get_mut(chunk) {
            *slot = None;
        }
    }

    pub fn all_done(&self) -> bool {
        self.done.iter().all(|d| d.is_some())
    }

    pub fn done_count(&self) -> usize {
        self.done.iter().filter(|d| d.is_some()).count()
    }

    pub fn remove(path: &Path) {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aurora-state-test-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("video.part.aurora")
    }

    #[test]
    fn a_cut_off_last_line_is_ignored() {
        let path = temp("cut");
        fs::write(&path, "aurora-engine-state 2 5000 1000\n0 deadbeef\n1 12").unwrap(); // no newline after "12"
        let state = State::open(&path, 5000, 1000, 5, true).unwrap();
        assert_eq!(state.crc(0), Some(0xdeadbeef));
        assert!(!state.is_done(1), "the half-written line must not count");
    }

    #[test]
    fn progress_for_another_download_is_thrown_away() {
        let path = temp("other");
        fs::write(&path, "aurora-engine-state 2 5000 1000\n0 deadbeef\n").unwrap();
        let state = State::open(&path, 6000, 1000, 6, true).unwrap();
        assert_eq!(state.done_count(), 0);
    }

    #[test]
    fn later_lines_win() {
        let path = temp("later");
        fs::write(&path, "aurora-engine-state 2 5000 1000\n0 00000001\n0 00000002\n").unwrap();
        let state = State::open(&path, 5000, 1000, 5, true).unwrap();
        assert_eq!(state.crc(0), Some(2));
    }
}
