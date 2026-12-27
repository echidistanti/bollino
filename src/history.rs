//! Writes the changes, remembers them and takes them back. The memory outlives the program.

use crate::fsx::{is_case_rename, temp_beside, write_atomic};
use crate::tags::{Delta, Edit, Error, Store, replay, write};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};

const MAX_STEPS: usize = 100;
/// How many times an undo may find the disk of its files away before it is given up.
const PATIENCE: u8 = 2;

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
    /// How many times its files were away.
    #[serde(default)]
    missed: u8,
}

impl Step {
    fn new(kind: Kind, changes: Vec<Change>) -> Self {
        Self {
            kind,
            changes,
            missed: 0,
        }
    }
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
    /// The history could not be written: what was done stays, but the next run will not know how to undo it.
    pub forgotten: bool,
}

/// The next step to undo or redo: what it is and how many files it touches.
pub type Peek = Option<(Kind, usize)>;

pub struct Keeper {
    log: Log,
    store: Store,
    /// Where all of this is kept.
    dir: PathBuf,
    /// Another Bollino is open and has the usual folder: this one has a folder of its own, which goes away with it.
    guest: bool,
    /// Held as long as the folder is in use.
    lock: Option<File>,
    /// What a job on many files has done so far, one change per line, in case it never gets to its end.
    journal: Option<File>,
    noted: usize,
    /// The history was there but could not be read.
    pub lost: bool,
    pub id3v23: bool,
}

/// Takes a folder for this run. `None` when another run has it.
fn hold(dir: &Path) -> Option<File> {
    let options = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("lock"));
    let file = options.ok()?;
    match file.try_lock() {
        Err(TryLockError::WouldBlock) => None,
        // Where there are no locks one has to trust that there is one run only.
        Ok(()) | Err(TryLockError::Error(_)) => Some(file),
    }
}

/// Puts a history that cannot be read aside, with its pictures, instead of writing over it.
fn put_aside(dir: &Path) {
    let _ = fs::rename(dir.join("history.json"), dir.join("history.bad.json"));
    let _ = fs::remove_dir_all(dir.join("pictures.bad"));
    let _ = fs::rename(dir.join("pictures"), dir.join("pictures.bad"));
}

impl Keeper {
    pub fn open(home: &Path) -> Keeper {
        let _ = fs::create_dir_all(home);
        let (dir, lock) = match hold(home) {
            Some(lock) => {
                // Folders left by second runs that did not end well.
                for e in fs::read_dir(home).into_iter().flatten().flatten() {
                    if e.file_name().to_string_lossy().starts_with(".bollino-") && e.path().is_dir() {
                        let free = hold(&e.path()).is_some();
                        if free {
                            let _ = fs::remove_dir_all(e.path());
                        }
                    }
                }
                (home.to_path_buf(), Some(lock))
            }
            None => {
                let own = temp_beside(&home.join("run"));
                let _ = fs::create_dir_all(&own);
                let lock = hold(&own);
                (own, lock)
            }
        };
        let (mut log, lost) = match fs::read(dir.join("history.json")) {
            Ok(b) => match serde_json::from_slice::<Log>(&b) {
                Ok(log) => (log, false),
                Err(_) => {
                    put_aside(&dir);
                    (Log::default(), true)
                }
            },
            Err(e) => (Log::default(), e.kind() != std::io::ErrorKind::NotFound),
        };
        log.done = log.done.min(log.steps.len());
        let mut keeper = Keeper {
            log,
            store: Store(dir.join("pictures")),
            guest: dir != home,
            dir,
            lock,
            journal: None,
            noted: 0,
            lost,
            id3v23: false,
        };
        keeper.recover();
        keeper
    }

    fn journal_path(&self) -> PathBuf {
        self.dir.join("unfinished.jsonl")
    }

    /// A job that was cut short becomes a step that can be undone.
    fn recover(&mut self) {
        let Ok(text) = fs::read_to_string(self.journal_path()) else {
            return;
        };
        // The last line may be half written.
        let changes: Vec<Change> = text.lines().map_while(|l| serde_json::from_str(l).ok()).collect();
        let known = self.log.steps.last().is_some_and(|s| s.changes == changes);
        let kind = match changes.first() {
            Some(Change::Name { .. }) => Kind::Names,
            _ => Kind::Tags,
        };
        if known {
            let _ = fs::remove_file(self.journal_path());
        } else {
            self.push(kind, changes);
        }
    }

    /// Takes note of a change as soon as it is made.
    fn note(&mut self, c: &Change) {
        if self.journal.is_none() {
            self.journal = File::create(self.journal_path()).ok();
            self.noted = 0;
        }
        if let (Some(f), Ok(mut line)) = (&mut self.journal, serde_json::to_vec(c)) {
            line.push(b'\n');
            let _ = f.write_all(&line);
            self.noted += 1;
            // Each one is safe from the program ending badly; from the power going, one in twenty is enough.
            if self.noted.is_multiple_of(20) {
                let _ = f.sync_data();
            }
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
                    let change = Change::Tags {
                        path: e.path.clone(),
                        delta,
                    };
                    if edits.len() > 1 {
                        self.note(&change);
                    }
                    changes.push(change);
                }
                Ok(None) => {}
                Err(err) => report.errors.push((e.path.clone(), err)),
            }
            progress(n + 1);
        }
        report.forgotten = !self.push(Kind::Tags, changes);
        report
    }

    pub fn rename(&mut self, moves: &[(PathBuf, PathBuf)], progress: &dyn Fn(usize)) -> Report {
        let mut report = Report::default();
        let mut changes = Vec::new();
        for (n, (from, to)) in moves.iter().enumerate() {
            match shift(from, to) {
                Ok(dirs) => {
                    report.changed.push((from.clone(), to.clone()));
                    let change = Change::Name {
                        from: from.clone(),
                        to: to.clone(),
                        dirs,
                    };
                    if moves.len() > 1 {
                        self.note(&change);
                    }
                    changes.push(change);
                }
                Err(err) => report.errors.push((from.clone(), err)),
            }
            progress(n + 1);
        }
        report.forgotten = !self.push(Kind::Names, changes);
        report
    }

    /// Says whether it is safe on the disk.
    fn push(&mut self, kind: Kind, changes: Vec<Change>) -> bool {
        if changes.is_empty() {
            return true;
        }
        self.log.steps.truncate(self.log.done);
        self.log.steps.push(Step::new(kind, changes));
        let extra = self.log.steps.len().saturating_sub(MAX_STEPS);
        if extra > 0 {
            self.log.steps.drain(..extra);
        }
        self.log.done = self.log.steps.len();
        self.save()
    }

    pub fn undo(&mut self, progress: &dyn Fn(usize)) -> Report {
        let Some(at) = self.log.done.checked_sub(1) else {
            return Report::default();
        };
        let mut step = self.log.steps[at].clone();
        step.changes.reverse();
        let (mut report, mut ok, mut failed) = self.run(&step, false, progress);
        ok.reverse();
        failed.reverse();
        // What could not go back stays to be tried again, unless the file is gone for good.
        let mut parts = Vec::new();
        if !failed.is_empty() {
            parts.push(Step {
                missed: step.missed.saturating_add(1),
                ..Step::new(step.kind, failed)
            });
        }
        self.log.done = at + parts.len();
        if !ok.is_empty() {
            parts.push(Step::new(step.kind, ok));
        }
        self.log.steps.splice(at..=at, parts);
        report.forgotten = !self.save();
        report
    }

    pub fn redo(&mut self, progress: &dyn Fn(usize)) -> Report {
        let at = self.log.done;
        let Some(step) = self.log.steps.get(at).cloned() else {
            return Report::default();
        };
        let (mut report, ok, failed) = self.run(&step, true, progress);
        let mut parts = Vec::new();
        if !ok.is_empty() {
            parts.push(Step::new(step.kind, ok));
        }
        self.log.done = at + parts.len();
        if !failed.is_empty() {
            parts.push(Step {
                missed: step.missed.saturating_add(1),
                ..Step::new(step.kind, failed)
            });
        }
        self.log.steps.splice(at..=at, parts);
        report.forgotten = !self.save();
        report
    }

    /// The report, the changes that went through and the ones that did not but might later.
    fn run(&self, step: &Step, forward: bool, progress: &dyn Fn(usize)) -> (Report, Vec<Change>, Vec<Change>) {
        let (mut report, mut ok, mut failed) = (Report::default(), Vec::new(), Vec::new());
        for (n, mut c) in step.changes.iter().cloned().enumerate() {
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
                    // With its folder gone too it may be on a disk that is not connected: that comes back.
                    let away = e == Error::Missing && path.parent().is_some_and(|d| !d.exists());
                    let e = if away { Error::Away } else { e };
                    if e != Error::Missing && (!away || step.missed < PATIENCE) {
                        failed.push(c);
                    }
                    report.errors.push((path, e));
                }
            }
            progress(n + 1);
        }
        (report, ok, failed)
    }

    /// Says whether it went well. Only then the pictures and the journal can go.
    fn save(&mut self) -> bool {
        let Ok(json) = serde_json::to_vec(&self.log) else {
            return false;
        };
        if write_atomic(&self.dir.join("history.json"), &json).is_err() {
            return false;
        }
        self.sweep();
        self.journal = None;
        let _ = fs::remove_file(self.journal_path());
        true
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

impl Drop for Keeper {
    fn drop(&mut self) {
        if self.guest {
            (self.lock, self.journal) = (None, None);
            let _ = fs::remove_dir_all(&self.dir);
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
    use crate::tags::{CoverEdit, cover, read};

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

        drop(k);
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

    fn title(p: &Path) -> String {
        read(p).values.get(Field::Title).to_string()
    }

    #[test]
    fn two_at_once_leave_each_other_alone() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let (a, b) = (song(d.path(), "a.flac"), song(d.path(), "b.flac"));
        let png = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/cover.png")).unwrap();
        let mut with = Edit::new(&a);
        with.cover = Some(CoverEdit::Front(std::sync::Arc::new(png.clone())));
        let mut without = Edit::new(&a);
        without.cover = Some(CoverEdit::Remove);

        let mut first = Keeper::open(&home);
        let mut second = Keeper::open(&home);
        first.write_tags(&[with], &quiet);
        first.write_tags(&[without], &quiet);
        assert!(cover(&a).is_none());
        second.write_tags(&[Edit::new(&b).field(Field::Title, "B")], &quiet);
        first.undo(&quiet);
        assert_eq!(cover(&a).unwrap().0, png, "the other one did not throw it away");
        second.undo(&quiet);
        assert_eq!(title(&b), "");
        drop(second);
        let left = fs::read_dir(&home).unwrap().flatten();
        assert_eq!(
            left.filter(|e| e.file_name().to_string_lossy().starts_with('.'))
                .count(),
            0
        );
        drop(first);
        assert_eq!(Keeper::open(&home).peek_undo(), Some((Kind::Tags, 1)));
    }

    #[test]
    fn a_disk_that_comes_back_can_still_be_undone() {
        let d = tempfile::tempdir().unwrap();
        let (disk, away) = (d.path().join("disk"), d.path().join("away"));
        fs::create_dir_all(&disk).unwrap();
        let a = song(&disk, "a.flac");
        let mut k = Keeper::open(&d.path().join("home"));
        k.write_tags(&[Edit::new(&a).field(Field::Title, "New")], &quiet);
        fs::rename(&disk, &away).unwrap();
        assert_eq!(k.undo(&quiet).errors, [(a.clone(), Error::Away)]);
        fs::rename(&away, &disk).unwrap();
        assert_eq!(k.undo(&quiet).changed.len(), 1);
        assert_eq!(title(&a), "");
        // One that never comes back does not block the older steps for good.
        k.redo(&quiet);
        fs::remove_dir_all(&disk).unwrap();
        for _ in 0..=PATIENCE {
            k.undo(&quiet);
        }
        assert_eq!(k.peek_undo(), None);
    }

    #[test]
    fn a_job_cut_short_can_be_undone() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let files = [
            song(d.path(), "a.flac"),
            song(d.path(), "b.flac"),
            song(d.path(), "c.flac"),
        ];
        let edits = files.clone().map(|f| Edit::new(f).field(Field::Title, "New"));
        let mut k = Keeper::open(&home);
        // The program ends after two files of three.
        let cut = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            k.write_tags(&edits, &|n| assert!(n < 2, "the end, on purpose"));
        }));
        assert!(cut.is_err());
        drop(k);
        assert_eq!(
            [title(&files[0]), title(&files[1]), title(&files[2])],
            ["New", "New", ""]
        );
        let mut k = Keeper::open(&home);
        assert_eq!(k.peek_undo(), Some((Kind::Tags, 2)));
        k.undo(&quiet);
        assert_eq!([title(&files[0]), title(&files[1])], ["", ""]);
        drop(k);
        assert_eq!(Keeper::open(&home).peek_undo(), None, "it is not found twice");
    }

    #[test]
    fn a_history_it_cannot_read_is_put_aside() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("history.json"), "{ not this").unwrap();
        fs::create_dir(d.path().join("pictures")).unwrap();
        fs::write(d.path().join("pictures/x"), "x").unwrap();
        let mut k = Keeper::open(d.path());
        assert!(k.lost);
        let a = song(d.path(), "a.flac");
        k.write_tags(&[Edit::new(&a).field(Field::Title, "1")], &quiet);
        assert!(d.path().join("history.bad.json").exists() && d.path().join("pictures.bad/x").exists());
    }
}
