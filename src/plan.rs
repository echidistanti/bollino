//! What a batch operation would do, worked out before anything is written. The window shows it row by row.

use crate::field::{Field, Values};
use crate::fsx::is_case_rename;
use crate::mask::{Mask, Reader, title_case};
use regex::{Regex, RegexBuilder};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ready,
    Unchanged,
    /// A file with that name is already there.
    Exists,
    /// Two files would take the same name.
    Duplicate,
    /// The mask does not fit this name.
    NoMatch,
    /// A field the name needs is empty.
    NoName,
}

/// One row of the preview: the values before and after, as text to show.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub path: PathBuf,
    pub before: String,
    pub after: String,
    pub status: Status,
    pub sets: Vec<(Field, String)>,
    pub target: Option<PathBuf>,
}

pub struct Item<'a> {
    pub path: &'a Path,
    pub values: &'a Values,
}

fn name_of(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Tag to file name. Whether a name is free takes a look at the disk, which can be slow: that is for [`taken`].
pub fn rename(items: &[Item], mask: &Mask) -> Vec<Row> {
    let mut taken: HashSet<String> = HashSet::new();
    items
        .iter()
        .map(|i| {
            let mut row = Row {
                path: i.path.into(),
                before: name_of(i.path),
                after: String::new(),
                status: Status::NoName,
                sets: Vec::new(),
                target: None,
            };
            let Some(name) = mask.render(i.values, i.path) else {
                return row;
            };
            let name = match i.path.extension() {
                Some(e) => format!("{name}.{}", e.to_string_lossy()),
                None => name,
            };
            let to = i.path.with_file_name("").join(&name);
            row.after = name;
            // Capitals do not tell two names apart on every system.
            let first = taken.insert(to.to_string_lossy().to_lowercase());
            row.status = if to == i.path {
                Status::Unchanged
            } else if !first {
                Status::Duplicate
            } else {
                Status::Ready
            };
            row.target = Some(to);
            row
        })
        .collect()
}

/// Which of these moves would find something in their place. Gives up when `go_on` says no.
pub fn taken(moves: &[(usize, PathBuf, PathBuf)], go_on: impl Fn() -> bool) -> Vec<usize> {
    moves
        .iter()
        .take_while(|_| go_on())
        .filter(|(_, from, to)| to.exists() && !is_case_rename(from, to))
        .map(|(n, _, _)| *n)
        .collect()
}

fn tag_row(i: &Item, before: String, sets: Vec<(Field, String)>) -> Row {
    let sets: Vec<_> = sets.into_iter().filter(|(f, v)| i.values.get(*f) != v).collect();
    let after = sets.iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>().join(" · ");
    Row {
        path: i.path.into(),
        before,
        after,
        status: if sets.is_empty() {
            Status::Unchanged
        } else {
            Status::Ready
        },
        sets,
        target: None,
    }
}

/// What a set of changes replaces, to show beside what comes in.
fn old(i: &Item, sets: &[(Field, String)]) -> String {
    sets.iter()
        .filter(|(f, v)| i.values.get(*f) != v)
        .map(|(f, _)| i.values.get(*f))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// File name to tag.
pub fn from_name(items: &[Item], reader: &Reader) -> Vec<Row> {
    items
        .iter()
        .map(|i| match reader.read(i.path) {
            Some(sets) => {
                // Shown whole, so one sees which piece went where.
                let after = sets
                    .iter()
                    .map(|(f, v)| format!("{}: {v}", f.key()))
                    .collect::<Vec<_>>()
                    .join(" · ");
                Row {
                    after,
                    ..tag_row(i, name_of(i.path), sets)
                }
            }
            None => Row {
                path: i.path.into(),
                before: name_of(i.path),
                after: String::new(),
                status: Status::NoMatch,
                sets: Vec::new(),
                target: None,
            },
        })
        .collect()
}

/// The regular expression of a search; plain text unless `regex`.
pub fn pattern(find: &str, regex: bool, match_case: bool) -> Result<Regex, String> {
    let source = if regex { find.to_string() } else { regex::escape(find) };
    RegexBuilder::new(&source)
        .case_insensitive(!match_case)
        .build()
        .map_err(|e| e.to_string().lines().last().unwrap_or("").to_string())
}

/// Find and replace, in one field or in all of them.
pub fn replace(items: &[Item], field: Option<Field>, find: &Regex, with: &str, regex: bool) -> Vec<Row> {
    let fields: Vec<Field> = field.map_or(Field::ALL.to_vec(), |f| vec![f]);
    items
        .iter()
        .map(|i| {
            let sets: Vec<_> = fields
                .iter()
                .map(|f| {
                    let v = i.values.get(*f);
                    let new = if regex {
                        find.replace_all(v, with)
                    } else {
                        // A dollar sign is only a dollar sign here.
                        find.replace_all(v, regex::NoExpand(with))
                    };
                    (*f, new.into_owned())
                })
                .collect();
            tag_row(i, old(i, &sets), sets)
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    Title,
    Sentence,
    Upper,
    Lower,
}

pub fn change_case(s: &str, case: Case) -> String {
    match case {
        Case::Title => title_case(s),
        Case::Upper => s.to_uppercase(),
        Case::Lower => s.to_lowercase(),
        Case::Sentence => {
            let mut c = s.chars();
            c.next()
                .map(|first| first.to_uppercase().chain(c.as_str().to_lowercase().chars()).collect())
                .unwrap_or_default()
        }
    }
}

pub fn case(items: &[Item], fields: &[Field], case: Case) -> Vec<Row> {
    items
        .iter()
        .map(|i| {
            let sets: Vec<_> = fields
                .iter()
                .map(|f| (*f, change_case(i.values.get(*f), case)))
                .collect();
            tag_row(i, old(i, &sets), sets)
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Numbering {
    pub start: u32,
    /// "3/12" and not only "3".
    pub total: bool,
    /// Starts again in every folder.
    pub per_folder: bool,
    /// "03" and not "3".
    pub zero: bool,
}

/// Numbers the tracks in the order of the list.
pub fn number(items: &[Item], n: Numbering) -> Vec<Row> {
    let dir = |i: &Item| {
        if n.per_folder {
            i.path.parent().map(Path::to_path_buf)
        } else {
            None
        }
    };
    let mut counts: std::collections::HashMap<Option<PathBuf>, u32> = Default::default();
    for i in items {
        *counts.entry(dir(i)).or_default() += 1;
    }
    let mut at: std::collections::HashMap<Option<PathBuf>, u32> = Default::default();
    items
        .iter()
        .map(|i| {
            let d = dir(i);
            let last = n.start.saturating_add(counts[&d]).saturating_sub(1);
            let here = at.entry(d).or_insert(n.start);
            let digits = if n.zero { last.to_string().len().max(2) } else { 1 };
            let mut v = format!("{here:0digits$}");
            if n.total {
                v.push_str(&format!("/{last:0digits$}"));
            }
            *here = here.saturating_add(1);
            let sets = vec![(Field::Track, v)];
            tag_row(i, i.values.get(Field::Track).to_string(), sets)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn songs(dir: &Path) -> Vec<(PathBuf, Values)> {
        ["Allegro", "Largo", "largo"]
            .iter()
            .enumerate()
            .map(|(n, t)| {
                let mut v = Values::default();
                v.set(Field::Title, *t);
                v.set(Field::Artist, "a$b");
                (dir.join(format!("{n}.mp3")), v)
            })
            .collect()
    }

    fn items(s: &[(PathBuf, Values)]) -> Vec<Item<'_>> {
        s.iter().map(|(p, v)| Item { path: p, values: v }).collect()
    }

    #[test]
    fn names_that_clash() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("Allegro.mp3"), b"").unwrap();
        let s = songs(d.path());
        let rows = rename(&items(&s), &Mask::parse("%title%").unwrap());
        let got: Vec<_> = rows.iter().map(|r| r.status).collect();
        assert_eq!(got, [Status::Ready, Status::Ready, Status::Duplicate]);
        let moves: Vec<_> = rows[..2]
            .iter()
            .enumerate()
            .map(|(n, r)| (n, r.path.clone(), r.target.clone().unwrap()))
            .collect();
        assert_eq!(taken(&moves, || true), [0]);
        assert!(taken(&moves, || false).is_empty());
        assert_eq!(rows[1].target.as_deref(), Some(&*d.path().join("Largo.mp3")));
        let rows = rename(&items(&s), &Mask::parse("%genre%").unwrap());
        assert!(rows.iter().all(|r| r.status == Status::NoName));
        let rows = rename(&items(&s), &Mask::parse("%_filename%").unwrap());
        assert!(rows.iter().all(|r| r.status == Status::Unchanged));
    }

    #[test]
    fn replaces_text() {
        let s = songs(Path::new("/m"));
        let p = pattern("$", false, false).unwrap();
        let rows = replace(&items(&s), None, &p, "$1", false);
        assert_eq!(rows[0].sets, [(Field::Artist, "a$1b".into())]);
        let p = pattern("(l)argo", true, true).unwrap();
        let rows = replace(&items(&s), Some(Field::Title), &p, "${1}ento", true);
        assert_eq!(rows[1].status, Status::Unchanged);
        assert_eq!((rows[2].before.as_str(), rows[2].after.as_str()), ("largo", "lento"));
        assert!(pattern("(", true, true).is_err());
    }

    #[test]
    fn numbers_and_capitals() {
        let s = songs(Path::new("/m"));
        let n = Numbering {
            start: 9,
            total: true,
            per_folder: true,
            zero: true,
        };
        let rows = number(&items(&s), n);
        let got: Vec<_> = rows.iter().map(|r| r.after.as_str()).collect();
        assert_eq!(got, ["09/11", "10/11", "11/11"]);
        assert_eq!(
            change_case("LE QUATTRO stagioni", Case::Sentence),
            "Le quattro stagioni"
        );
        let rows = case(&items(&s), &[Field::Title], Case::Upper);
        assert_eq!(rows[0].after, "ALLEGRO");
    }
}
