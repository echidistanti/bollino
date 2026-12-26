//! Atomic writes, and the paths pasted with Ctrl+V.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);

/// A name for a temporary file next to `path`, with the same extension.
pub fn temp_beside(path: &Path) -> PathBuf {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let name = format!(".bollino-{}-{seq}", std::process::id());
    match path.extension() {
        Some(ext) => path.with_file_name(format!("{name}.{}", ext.to_string_lossy())),
        None => path.with_file_name(name),
    }
}

/// Writes a whole file through a temporary one, so an interruption never leaves half of it.
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = temp_beside(path);
    let result = fs::File::create_new(&tmp)
        .and_then(|mut f| {
            f.write_all(data)?;
            f.sync_all()
        })
        .and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Whether `a` and `b` are one file whose name only changes between capitals and small letters, which happens where
/// the file system does not tell them apart.
pub fn is_case_rename(a: &Path, b: &Path) -> bool {
    a != b
        && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
        && matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}

/// The files named in a pasted text: one per line, with or without quotes, or as file:// addresses, which is what file
/// managers copy on Linux.
pub fn pasted_paths(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(|l| l.trim().trim_matches('"').trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| match l.strip_prefix("file://") {
            // file:///home/x or file://localhost/home/x
            Some(rest) => percent_decode(rest.strip_prefix("localhost").unwrap_or(rest)).into(),
            None => l.into(),
        })
        .collect()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_text_becomes_paths() {
        let got = pasted_paths("\"/a/Uno.mp3\"\r\nfile:///home/e/Le%20mie/Due%20%C3%A8.flac\n\n# x\n  /b.ogg ");
        let want: Vec<PathBuf> = ["/a/Uno.mp3", "/home/e/Le mie/Due è.flac", "/b.ogg"]
            .iter()
            .map(PathBuf::from)
            .collect();
        assert_eq!(got, want);
    }

    #[test]
    fn replaces_a_file_and_leaves_nothing_behind() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("sub/x.json");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "two");
        assert_eq!(fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
    }
}
