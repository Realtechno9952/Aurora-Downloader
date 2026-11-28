//! A tiny file next to the download that remembers which chunks are finished, so an interrupted
//! download can carry on instead of starting again.
//!
//! The first line says what the download looks like (size and chunk size). After that there is one
//! line per finished chunk. If the first line doesn't match, the old progress is thrown away.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub struct State {
    file: File,
    done: Vec<bool>,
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
        let header = format!("aurora-engine-state 1 {} {}", total, chunk);
        let mut done = vec![false; chunks];

        let mut reuse = false;
        if keep_old {
            if let Ok(text) = fs::read_to_string(path) {
                let mut lines = text.lines();
                if lines.next() == Some(header.as_str()) {
                    reuse = true;
                    for line in lines {
                        if let Ok(i) = line.trim().parse::<usize>() {
                            if i < chunks {
                                done[i] = true;
                            }
                        }
                    }
                }
            }
        }

        let file = if reuse {
            OpenOptions::new().append(true).open(path)?
        } else {
            done.iter_mut().for_each(|d| *d = false);
            let mut f = File::create(path)?;
            writeln!(f, "{}", header)?;
            f
        };
        Ok(State { file, done })
    }

    pub fn is_done(&self, chunk: usize) -> bool {
        self.done.get(chunk).copied().unwrap_or(false)
    }

    pub fn mark_done(&mut self, chunk: usize) -> io::Result<()> {
        if !self.is_done(chunk) {
            writeln!(self.file, "{}", chunk)?;
            self.file.flush()?;
            self.done[chunk] = true;
        }
        Ok(())
    }

    pub fn all_done(&self) -> bool {
        self.done.iter().all(|d| *d)
    }

    pub fn done_count(&self) -> usize {
        self.done.iter().filter(|d| **d).count()
    }

    pub fn remove(path: &Path) {
        let _ = fs::remove_file(path);
    }
}