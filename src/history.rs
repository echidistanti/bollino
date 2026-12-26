//! Writes the changes, remembers them and takes them back. The memory outlives the program.

use crate::fsx::{is_case_rename, write_atomic};
use crate::tags::{Delta, Edit, Error, Store, replay, write};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_STEPS: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Tags,
    Names,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
enum Change {
    Tags {
        path: PathBuf,
        delta: Delta,
    },
    Name {
        from: PathBuf,
        to: PathBuf,
        /// The folders made for it, removed when it goes back if nothing else is in them.
        dirs: Vec<PathBuf>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Step {
    kind: Kind,
    changes: Vec<Change>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Log {
    steps: Vec<Step>,
    /// How many steps are in effect; the ones after can be done again.
    done: usize,
}

/// What came of a job.
#[derive(Debug, Default)]
pub struct Report {
    /// The files that changed: the path each had and the one it has now.
    pub changed: Vec<(PathBuf, PathBuf)>,
    pub errors: Vec<(PathBuf, Error)>,
}

/// The next step to undo or redo: what it is and how many files it touches.
pub type Peek = Option<(Kind, usize)>;

pub struct Keeper {
    log: Log,
    store: Store,
    file: PathBuf,
    pub id3v23: bool,
}

impl Keeper {
    pub fn open(home: &Path) -> Keeper {
        let file = home.join("history.json");
        let mut log: Log = fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        log.done = log.done.min(log.steps.len());
        Keeper {
            log,
            store: Store(home.join("pictures")),
            file,
            id3v23: false,
        }
    }

    pub fn peek_undo(&self) -> Peek {
        let s = self.log.steps.get(self.log.done.checked_sub(1)?)?;
        Some((s.kind, s.changes.len()))
    }

    pub fn peek_redo(&self) -> Peek {
        let s = self.log.steps.get(self.log.done)?;
        Some((s.kind, s.changes.len()))
    }

    pub fn write_tags(&mut self, edits: &[Edit], progress: &dyn Fn(usize)) -> Report {
        let mut report = Report::default();
        let mut changes = Vec::new();
        for (n, e) in edits.iter().enumerate() {
            match write(e, &self.store, self.id3v23) {
                Ok(Some(delta)) => {
                    report.changed.push((e.path.clone(), e.path.clone()));
                    changes.push(Change::Tags {
                        path: e.path.clone(),
                        delta,
                    });
                }
                Ok(None) => {}
                Err(err) => report.errors.push((e.path.clone(), err)),
            }
            progress(n + 1);
        }
        self.push(Kind::Tags, changes);
        report
    }

    pub fn rename(&mut self, moves: &[(PathBuf, PathBuf)], progress: &dyn Fn(usize)) -> Report {
        let mut report = Report::default();
        let mut changes = Vec::new();
        for (n, (from, to)) in moves.iter().enumerate() {
            match shift(from, to) {
                Ok(dirs) => {
                    report.changed.push((from.clone(), to.clone()));
                    changes.push(Change::Name {
                        from: from.clone(),
                        to: to.clone(),
                        dirs,
                    });
                }
                Err(err) => report.errors.push((from.clone(), err)),
            }
            progress(n + 1);
        }
        self.push(Kind::Names, changes);
        report
    }

    fn push(&mut self, kind: Kind, changes: Vec<Change>) {
        if changes.is_empty() {
            return;
        }
        self.log.steps.truncate(self.log.done);
        self.log.steps.push(Step { kind, changes });
        let extra = self.log.steps.len().saturating_sub(MAX_STEPS);
        if extra > 0 {
            self.log.steps.drain(..extra);
        }
        self.log.done = self.log.steps.len();
        self.save();
    }

    pub fn undo(&mut self, progress: &dyn Fn(usize)) -> Report {
        let Some(at) = self.log.done.checked_sub(1) else {
            return Report::default();
        };
        let mut step = self.log.steps[at].clone();
        step.changes.reverse();
        let (report, mut ok, mut failed) = self.run(step.changes, false, progress);
        ok.reverse();
        failed.reverse();
        // What could not go back stays to be tried again, unless the file is gone for good.
        let mut parts = Vec::new();
        if !failed.is_empty() {
            parts.push(Step {
                kind: step.kind,
                changes: failed,
            });
        }
        self.log.done = at + parts.len();
        if !ok.is_empty() {
            parts.push(Step {
                kind: step.kind,
                changes: ok,
            });
        }
        self.log.steps.splice(at..=at, parts);
        self.save();
        report
    }

    pub fn redo(&mut self, progress: &dyn Fn(usize)) -> Report {
        let at = self.log.done;
        let Some(step) = self.log.steps.get(at).cloned() else {
            return Report::default();
        };
        let (report, ok, failed) = self.run(step.changes, true, progress);
        let mut parts = Vec::new();
        if !ok.is_empty() {
            parts.push(Step {
                kind: step.kind,
                changes: ok,
            });
        }
        self.log.done = at + parts.len();
        if !failed.is_empty() {
            parts.push(Step {
                kind: step.kind,
                changes: failed,
            });
        }
        self.log.steps.splice(at..=at, parts);
        self.save();
        report
    }

    /// The report, the changes that went through and the ones that did not but might later.
    fn run(&self, changes: Vec<Change>, forward: bool, progress: &dyn Fn(usize)) -> (Report, Vec<Change>, Vec<Change>) {
        let (mut report, mut ok, mut failed) = (Report::default(), Vec::new(), Vec::new());
        for (n, mut c) in changes.into_iter().enumerate() {
            let (path, now, result) = match &mut c {
                Change::Tags { path, delta } => {
                    let r = replay(path, delta, forward, &self.store, self.id3v23);
                    (path.clone(), path.clone(), r)
                }
                Change::Name { from, to, dirs } => {
                    let (a, b) = if forward { (&*from, &*to) } else { (&*to, &*from) };
                    let (a, b) = (a.clone(), b.clone());
                    let r = shift(&a, &b).map(|made| {
                        if forward {
                            *dirs = made;
                        } else {
                            // The deepest first; one with something in it stays.
                            for d in dirs.iter().rev() {
                                let _ = fs::remove_dir(d);
                            }
                        }
                    });
                    (a, b, r)
                }
            };
            match result {
                Ok(()) => {
                    report.changed.push((path, now));
                    ok.push(c);
                }
                Err(e) => {
                    if e != Error::Missing {
                        failed.push(c);
                    }
                    report.errors.push((path, e));
                }
            }
            progress(n + 1);
        }
        (report, ok, failed)
    }

    fn save(&self) {
        if let Ok(json) = serde_json::to_vec(&self.log)
            && write_atomic(&self.file, &json).is_ok()
        {
            self.sweep();
        }
    }

    /// Throws away the pictures no step needs any more.
    fn sweep(&self) {
        let Ok(entries) = fs::read_dir(&self.store.0) else {
            return;
        };
        let used: HashSet<&str> = self
            .log
            .steps
            .iter()
            .flat_map(|s| &s.changes)
            .filter_map(|c| match c {
                Change::Tags { delta, .. } => Some(&delta.pictures),
                Change::Name { .. } => None,
            })
            .flatten()
            .flat_map(|p| p.before.iter().chain(&p.after))
            .map(|r| r.id.as_str())
            .collect();
        for e in entries.flatten() {
            if !used.contains(&*e.file_name().to_string_lossy()) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

/// Moves a file without ever taking the place of another. Gives the folders it had to make.
fn shift(from: &Path, to: &Path) -> Result<Vec<PathBuf>, Error> {
    if !from.exists() {
        return Err(Error::Missing);
    }
    if to.exists() && !is_case_rename(from, to) {
        return Err(Error::Exists);
    }
    let mut made = Vec::new();
    let mut dir = to.parent();
    while let Some(d) = dir.filter(|d| !d.exists()) {
        made.push(d.to_path_buf());
        dir = d.parent();
    }
    made.reverse();
    let result = to
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::rename(from, to));
    if let Err(e) = result {
        for d in made.iter().rev() {
            let _ = fs::remove_dir(d);
        }
        return Err(e.into());
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::Field;
    use crate::tags::read;

    fn quiet(_: usize) {}

    fn song(dir: &Path, name: &str) -> PathBuf {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/s.flac");
        fs::copy(from, dir.join(name)).unwrap();
        dir.join(name)
    }

    #[test]
    fn back_and_forth_even_after_a_restart() {
        let d = tempfile::tempdir().unwrap();
        let (home, music) = (d.path().join("home"), d.path().join("music"));
        fs::create_dir_all(&music).unwrap();
        let a = song(&music, "a.flac");
        let to = music.join("Satie/Lent.flac");
        let mut k = Keeper::open(&home);
        assert_eq!(k.peek_undo(), None);
        let r = k.write_tags(&[Edit::new(&a).field(Field::Title, "Lent")], &quiet);
        assert_eq!((r.changed.len(), r.errors.len()), (1, 0));
        let r = k.rename(&[(a.clone(), to.clone())], &quiet);
        assert_eq!(r.changed, [(a.clone(), to.clone())]);

        let mut k = Keeper::open(&home);
        assert_eq!(k.peek_undo(), Some((Kind::Names, 1)));
        assert_eq!(k.undo(&quiet).changed, [(to.clone(), a.clone())]);
        assert!(a.exists() && !music.join("Satie").exists());
        k.undo(&quiet);
        assert_eq!(read(&a).values.get(Field::Title), "");
        assert_eq!(k.peek_undo(), None);
        k.redo(&quiet);
        k.redo(&quiet);
        assert_eq!(read(&to).values.get(Field::Title), "Lent");
        assert_eq!(k.peek_redo(), None);
    }

    #[test]
    fn never_over_another_file() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (song(d.path(), "a.flac"), song(d.path(), "b.flac"));
        let mut k = Keeper::open(&d.path().join("home"));
        let r = k.rename(&[(a.clone(), b.clone())], &quiet);
        assert_eq!(r.errors, [(a.clone(), Error::Exists)]);
        assert_eq!(k.peek_undo(), None, "nothing happened, nothing to undo");

        // The old name is taken in the meantime: the undo waits.
        let c = d.path().join("c.flac");
        k.rename(&[(a.clone(), c.clone())], &quiet);
        song(d.path(), "a.flac");
        assert_eq!(k.undo(&quiet).errors, [(c.clone(), Error::Exists)]);
        assert_eq!(k.peek_undo(), Some((Kind::Names, 1)));
        fs::remove_file(&a).unwrap();
        assert_eq!(k.undo(&quiet).changed, [(c, a)]);
    }

    #[test]
    fn a_new_change_drops_the_redo() {
        let d = tempfile::tempdir().unwrap();
        let a = song(d.path(), "a.flac");
        let mut k = Keeper::open(&d.path().join("home"));
        k.write_tags(&[Edit::new(&a).field(Field::Title, "1")], &quiet);
        k.undo(&quiet);
        assert_eq!(k.peek_redo(), Some((Kind::Tags, 1)));
        k.write_tags(&[Edit::new(&a).field(Field::Title, "2")], &quiet);
        assert_eq!(k.peek_redo(), None);
        fs::remove_file(&a).unwrap();
        assert_eq!(k.undo(&quiet).errors, [(a, Error::Missing)]);
        assert_eq!(k.peek_undo(), None, "a file that is gone does not block the undo");
    }
}
