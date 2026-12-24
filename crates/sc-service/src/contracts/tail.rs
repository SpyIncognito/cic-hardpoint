//! Follows `<install>/<channel>/Game.log` for every channel folder under the install folder
//! (LIVE, PTU, EPTU, ...), never assuming one. The game starts a new `Game.log` each session
//! (the old one moves to `logbackups`); a file that shrank or was made again is read from its
//! start.
//!
//! A file seen when the reader starts is read from its end, so contracts the player already
//! cleared are not brought back from an old session. A file that appears or is replaced while the
//! reader runs is a new session, read from its start.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const LOG_FILE: &str = "Game.log";
/// A longer line is no contract line; it is skipped unread.
const MAX_LINE: usize = 8 * 1024;
/// At most this much is read from one file per poll.
const MAX_READ: u64 = 4 * 1024 * 1024;

struct Followed {
    offset: u64,
    created: Option<SystemTime>,
    /// A line not yet ended by a newline.
    partial: Vec<u8>,
    skipping: bool,
}

#[derive(Default)]
pub struct Tail {
    files: HashMap<String, Followed>,
    started: bool,
}

/// The channel folders under `install` that hold a game log.
pub fn channels(install: &Path) -> Vec<(String, PathBuf)> {
    let Ok(dir) = fs::read_dir(install) else {
        return Vec::new();
    };
    let mut found: Vec<(String, PathBuf)> = dir
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let log = e.path().join(LOG_FILE);
            log.is_file()
                .then(|| (e.file_name().to_string_lossy().into_owned(), log))
        })
        .collect();
    found.sort();
    found
}

impl Tail {
    /// The channels being followed, by folder name.
    pub fn following(&self) -> Vec<String> {
        let mut names: Vec<String> = self.files.keys().cloned().collect();
        names.sort();
        names
    }

    /// Forgets every file: the next poll starts as the reader does (from the ends).
    pub fn reset(&mut self) {
        self.files.clear();
        self.started = false;
    }

    /// The complete new lines in every channel's log since the last poll, each handed to `line`
    /// and then dropped.
    pub fn poll(&mut self, install: &Path, mut line: impl FnMut(&str)) {
        let found = channels(install);
        self.files
            .retain(|name, _| found.iter().any(|(n, _)| n == name));
        for (name, path) in found {
            let first_run = !self.started;
            if let Err(e) = self.poll_file(&name, &path, first_run, &mut line) {
                tracing::debug!("[contracts] game log {name}: {}", e.kind());
            }
        }
        self.started = true;
    }

    fn poll_file(
        &mut self,
        name: &str,
        path: &Path,
        first_run: bool,
        line: &mut impl FnMut(&str),
    ) -> io::Result<()> {
        let meta = fs::metadata(path)?;
        let created = meta.created().ok();
        let len = meta.len();
        let f = self
            .files
            .entry(name.to_owned())
            .or_insert_with(|| Followed {
                offset: if first_run { len } else { 0 },
                created,
                partial: Vec::new(),
                skipping: false,
            });
        if len < f.offset || (created.is_some() && f.created.is_some() && created != f.created) {
            *f = Followed {
                offset: 0,
                created,
                partial: Vec::new(),
                skipping: false,
            };
        }
        if len == f.offset {
            return Ok(());
        }
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(f.offset))?;
        let mut chunk = Vec::new();
        file.take((len - f.offset).min(MAX_READ))
            .read_to_end(&mut chunk)?;
        f.offset += chunk.len() as u64;
        for piece in chunk.split_inclusive(|&b| b == b'\n') {
            let ended = piece.ends_with(b"\n");
            if !f.skipping {
                f.partial.extend_from_slice(piece);
                if f.partial.len() > MAX_LINE {
                    f.partial.clear();
                    f.skipping = !ended;
                    continue;
                }
            }
            if ended {
                if !f.skipping {
                    let text = String::from_utf8_lossy(&f.partial);
                    line(text.trim_end_matches(['\r', '\n']));
                }
                f.partial.clear();
                f.skipping = false;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn append(path: &Path, text: &str) {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }

    fn poll(tail: &mut Tail, install: &Path) -> Vec<String> {
        let mut lines = Vec::new();
        tail.poll(install, |l| lines.push(l.to_owned()));
        lines
    }

    #[test]
    fn follows_every_channel_from_the_end_then_new_lines() {
        let dir = tempfile::tempdir().unwrap();
        for ch in ["LIVE", "PTU"] {
            fs::create_dir_all(dir.path().join(ch)).unwrap();
            append(&dir.path().join(ch).join(LOG_FILE), "old line\n");
        }
        fs::create_dir_all(dir.path().join("Shaders")).unwrap();
        let mut tail = Tail::default();
        assert!(poll(&mut tail, dir.path()).is_empty());
        assert_eq!(tail.following(), ["LIVE", "PTU"]);
        append(&dir.path().join("PTU").join(LOG_FILE), "one\r\ntwo\npart");
        assert_eq!(poll(&mut tail, dir.path()), ["one", "two"]);
        append(&dir.path().join("PTU").join(LOG_FILE), "ial\n");
        assert_eq!(poll(&mut tail, dir.path()), ["partial"]);
    }

    #[test]
    fn a_new_session_is_read_from_its_start() {
        let dir = tempfile::tempdir().unwrap();
        let live = dir.path().join("LIVE");
        fs::create_dir_all(&live).unwrap();
        append(&live.join(LOG_FILE), "a long line from the last session\n");
        let mut tail = Tail::default();
        poll(&mut tail, dir.path());
        // The game moves the old log away and starts a shorter one.
        fs::remove_file(live.join(LOG_FILE)).unwrap();
        append(&live.join(LOG_FILE), "new\n");
        assert_eq!(poll(&mut tail, dir.path()), ["new"]);
        // A channel that appears while running is a new session too.
        let ptu = dir.path().join("PTU");
        fs::create_dir_all(&ptu).unwrap();
        append(&ptu.join(LOG_FILE), "first\n");
        assert_eq!(poll(&mut tail, dir.path()), ["first"]);
    }

    #[test]
    fn an_overlong_line_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let live = dir.path().join("LIVE");
        fs::create_dir_all(&live).unwrap();
        append(&live.join(LOG_FILE), "");
        let mut tail = Tail::default();
        poll(&mut tail, dir.path());
        append(
            &live.join(LOG_FILE),
            &format!("{}\nafter\n", "x".repeat(MAX_LINE + 10)),
        );
        assert_eq!(poll(&mut tail, dir.path()), ["after"]);
        assert!(poll(&mut tail, Path::new("/no/such/folder")).is_empty());
        assert!(tail.following().is_empty());
    }
}
