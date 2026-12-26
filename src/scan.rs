//! Finds the music in the folders one opens and reads it, several files at a time.

use crate::tags::{EXTENSIONS, Song, read};
use std::cmp::Ordering as Order;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub fn is_audio(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// The audio files among `paths` and inside the folders among them, in reading order.
pub fn collect(paths: &[PathBuf], stop: &AtomicBool) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for p in paths {
        if p.is_dir() {
            walk(p, &mut found, 0, stop);
        } else if is_audio(p) && p.is_file() {
            found.push(p.clone());
        }
    }
    found.sort_by(|a, b| natural(&a.to_string_lossy(), &b.to_string_lossy()));
    found.dedup();
    found
}

fn walk(dir: &Path, found: &mut Vec<PathBuf>, depth: usize, stop: &AtomicBool) {
    // The depth is a guard against links that go round in circles.
    if depth > 32 || stop.load(Ordering::Relaxed) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() => walk(&p, found, depth + 1, stop),
            // A linked file is music as well; a linked folder is left out.
            Ok(t) if is_audio(&p) && (t.is_file() || p.is_file()) => found.push(p),
            _ => {}
        }
    }
}

/// Compares names as people do: "2" before "10", capitals apart.
pub fn natural(a: &str, b: &str) -> Order {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Order::Equal,
            (None, _) => return Order::Less,
            (_, None) => return Order::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = it.next_if(char::is_ascii_digit) {
                        s.push(c);
                    }
                    let t = s.trim_start_matches('0').to_string();
                    (t.len(), t)
                };
                let order = number(&mut a).cmp(&number(&mut b));
                if order != Order::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != Order::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

/// Reads `files` with a few threads and hands the songs over in lots, each with its place in the list.
pub fn read_all(files: Vec<PathBuf>, stop: Arc<AtomicBool>, give: impl Fn(Vec<(usize, Song)>) + Send + Sync) {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    let (next, give) = (AtomicUsize::new(0), Mutex::new(give));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                loop {
                    let from = next.fetch_add(64, Ordering::Relaxed);
                    if from >= files.len() || stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let to = (from + 64).min(files.len());
                    let lot = (from..to).map(|i| (i, read(&files[i]))).collect();
                    let give = give.lock().unwrap_or_else(|e| e.into_inner());
                    give(lot);
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_people_expect() {
        let mut v = ["b", "Track 10", "track 2", "A", "track 02b"];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(v, ["A", "b", "track 2", "track 02b", "Track 10"]);
    }

    #[test]
    fn finds_and_reads() {
        let d = tempfile::tempdir().unwrap();
        let sub = d.path().join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        for n in ["a.mp3", "note.txt", ".hidden.mp3", "sub/b.flac"] {
            std::fs::write(d.path().join(n), b"").unwrap();
        }
        let stop = Arc::new(AtomicBool::new(false));
        let files = collect(&[d.path().into(), d.path().join("a.mp3")], &stop);
        assert_eq!(files, [d.path().join("a.mp3"), sub.join("b.flac")]);
        let got = Mutex::new(Vec::new());
        read_all(files, stop, |lot| got.lock().unwrap().extend(lot));
        assert_eq!(got.lock().unwrap().len(), 2);
    }
}
