//! Saves files on a thread of its own, so a busy disk never holds up the island.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

enum Job {
    Write(PathBuf, Vec<u8>),
    Flush(Sender<()>),
}

/// Replaces a file, so a crash never leaves half of one.
fn write_now(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, path)
}

fn run(jobs: &Receiver<Job>) {
    while let Ok(first) = jobs.recv() {
        // Of several saves of one file only the last one counts
        let mut files: Vec<(PathBuf, Vec<u8>)> = Vec::new();
        let mut waiting = Vec::new();
        for job in std::iter::once(first).chain(jobs.try_iter()) {
            match job {
                Job::Write(path, bytes) => {
                    files.retain(|f| f.0 != path);
                    files.push((path, bytes));
                }
                Job::Flush(done) => waiting.push(done),
            }
        }
        for (path, bytes) in files {
            if let Err(e) = write_now(&path, &bytes) {
                log::warn!("{} not saved: {e}", path.display());
            }
        }
        for done in waiting {
            let _ = done.send(());
        }
    }
}

fn jobs() -> &'static Sender<Job> {
    static JOBS: OnceLock<Sender<Job>> = OnceLock::new();
    JOBS.get_or_init(|| {
        let (tx, rx) = channel();
        std::thread::Builder::new().name("hi-disk".into()).spawn(move || run(&rx)).expect("the disk thread starts");
        tx
    })
}

pub fn write(path: PathBuf, bytes: Vec<u8>) {
    let _ = jobs().send(Job::Write(path, bytes));
}

/// Waits until everything asked for so far is saved, for example before quitting.
pub fn flush() {
    let (tx, rx) = channel();
    if jobs().send(Job::Flush(tx)).is_ok() {
        let _ = rx.recv_timeout(Duration::from_secs(5));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_last_save_of_a_file_wins() {
        let dir = std::env::temp_dir().join(format!("hi-disk-{}", std::process::id()));
        for i in 0..200 {
            super::write(dir.join("a.json"), format!("{i}").into_bytes());
            super::write(dir.join("b.json"), format!("b{i}").into_bytes());
        }
        super::flush();
        assert_eq!(std::fs::read_to_string(dir.join("a.json")).unwrap(), "199");
        assert_eq!(std::fs::read_to_string(dir.join("b.json")).unwrap(), "b199");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
