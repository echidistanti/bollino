//! Reading and writing the tags of a file.
//!
//! A write never touches the original until the end: the tags go into a copy beside it, the copy is read back, and only
//! then takes the place of the original. On file systems that share blocks between copies (btrfs, XFS, APFS) the copy
//! costs next to nothing.
//!
//! Fields Bollino does not know are kept: the library carries them along from the read to the write.

use crate::field::{Field, Values};
use crate::fsx::temp_beside;
use crate::i18n::{Lang, tr};
use lofty::config::{ParseOptions, WriteOptions};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::*;
use lofty::probe::Probe;
use lofty::tag::{ItemValue, Tag, TagItem, TagType};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Between two values of the same field, as in Mp3tag.
pub const SEPARATOR: &str = "\\\\";

/// The extensions Bollino opens.
pub const EXTENSIONS: &[&str] = &[
    "aac", "aif", "aiff", "ape", "dff", "dsf", "flac", "m4a", "m4b", "m4p", "mp3", "mp4", "mpc", "oga", "ogg", "opus",
    "spx", "wav", "wave", "wv",
];

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The file is gone.
    Missing,
    /// So is its folder: a disk that is not there, most of the time.
    Away,
    ReadOnly,
    /// Not a file the library reads.
    Unreadable(String),
    /// A field this kind of file has no place for.
    NoPlace(String),
    BadYear(String),
    BadPicture,
    /// Something has that name already.
    Exists,
    Other(String),
}

impl Error {
    pub fn text(&self, l: Lang) -> String {
        let with = |key, detail: &str| format!("{}: {detail}", tr(l, key));
        match self {
            Error::Missing => tr(l, "err_missing").into(),
            Error::Away => tr(l, "err_away").into(),
            Error::ReadOnly => tr(l, "err_read_only").into(),
            Error::Unreadable(e) => with("err_unreadable", e),
            Error::NoPlace(k) => with("err_no_place", k),
            Error::BadYear(v) => with("err_bad_year", v),
            Error::BadPicture => tr(l, "err_bad_picture").into(),
            Error::Exists => tr(l, "err_exists").into(),
            Error::Other(e) => e.clone(),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        match e.kind() {
            std::io::ErrorKind::NotFound => Error::Missing,
            std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => Error::ReadOnly,
            _ => Error::Other(e.to_string()),
        }
    }
}

/// An error with what caused it, since the library puts the useful part there.
fn chain(e: &dyn std::error::Error) -> String {
    let mut out = e.to_string();
    let mut next = e.source();
    while let Some(e) = next {
        out.push_str(&format!(": {e}"));
        next = e.source();
    }
    out
}

/// One row of the list.
#[derive(Debug, Clone)]
pub struct Song {
    pub path: PathBuf,
    pub values: Values,
    /// "FLAC", "MP3".
    pub kind: String,
    pub duration: Duration,
    pub bitrate: u32,
    pub size: u64,
    pub read_only: bool,
    /// The file could not be read; it stays in the list to say so.
    pub error: Option<Error>,
}

/// A change to write in a file.
#[derive(Debug, Clone)]
pub struct Edit {
    pub path: PathBuf,
    pub sets: Vec<(ItemKey, Vec<String>)>,
    pub cover: Option<CoverEdit>,
    /// Empties every text field Bollino knows, in all the tags of the file, before the rest.
    pub clear: bool,
}

impl Edit {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            sets: Vec::new(),
            cover: None,
            clear: false,
        }
    }

    pub fn field(mut self, f: Field, value: &str) -> Self {
        self.sets.extend(field_sets(f, value));
        self
    }
}

/// Empties every text field Bollino knows, and the cover.
pub fn blank(path: &Path) -> Edit {
    Edit {
        cover: Some(CoverEdit::Remove),
        clear: true,
        ..Edit::new(path)
    }
}

#[derive(Debug, Clone)]
pub enum CoverEdit {
    Front(std::sync::Arc<Vec<u8>>),
    Remove,
}

/// What a write changed in a file, enough to go back and forth.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Delta {
    pub items: Vec<ItemDelta>,
    /// The tags the file did not have before.
    #[serde(default)]
    pub created: Vec<String>,
    #[serde(default)]
    pub pictures: Vec<PictureDelta>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemDelta {
    pub tag: String,
    pub key: String,
    pub before: Vec<String>,
    pub after: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PictureDelta {
    pub tag: String,
    pub before: Vec<PictureRef>,
    pub after: Vec<PictureRef>,
}

/// A picture kept in the [`Store`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PictureRef {
    pub id: String,
    kind: u8,
    mime: Option<String>,
    description: Option<String>,
}

/// The folder with the pictures the undo needs, each kept once.
#[derive(Debug, Clone)]
pub struct Store(pub PathBuf);

impl Store {
    fn put(&self, p: &Picture) -> Result<PictureRef, Error> {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in p.data() {
            h = (h ^ u64::from(*b)).wrapping_mul(0x100000001b3);
        }
        let id = format!("{h:016x}-{}", p.data().len());
        let path = self.0.join(&id);
        if !path.exists() {
            crate::fsx::write_atomic(&path, p.data())?;
        }
        Ok(PictureRef {
            id,
            kind: p.pic_type().as_u8(),
            mime: p.mime_type().map(|m| m.as_str().to_string()),
            description: p.description().map(str::to_string),
        })
    }

    fn get(&self, r: &PictureRef) -> Result<Picture, Error> {
        let data = fs::read(self.0.join(&r.id))?;
        let mut b = Picture::unchecked(data).pic_type(PictureType::from_u8(r.kind));
        if let Some(m) = &r.mime {
            b = b.mime_type(MimeType::from_str(m));
        }
        if let Some(d) = &r.description {
            b = b.description(d.clone());
        }
        Ok(b.build())
    }
}

/// Runs a piece of work on one file. If the library trips on it, that is an error of that file: the thread goes on with
/// the others.
fn guard<T>(work: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err(Error::Unreadable("the library stopped on it".into())))
}

fn open(path: &Path, pictures: bool) -> Result<lofty::file::TaggedFile, Error> {
    guard(|| {
        let mut options = ParseOptions::new();
        let options = options.read_cover_art(pictures);
        Probe::open(path)
            .map_err(|e| Error::Unreadable(chain(&e)))?
            .options(options)
            .guess_file_type()?
            .read()
            .map_err(|e| Error::Unreadable(chain(&e)))
    })
}

/// Reads one file for the list. It always gives a row, with the error in it when there is one.
pub fn read(path: &Path) -> Song {
    let meta = fs::metadata(path);
    let mut song = Song {
        path: path.to_path_buf(),
        values: Values::default(),
        kind: path
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_default(),
        duration: Duration::ZERO,
        bitrate: 0,
        size: meta.as_ref().map_or(0, |m| m.len()),
        read_only: meta.as_ref().is_ok_and(|m| m.permissions().readonly()),
        error: None,
    };
    match open(path, false) {
        Ok(file) => {
            for f in Field::ALL {
                song.values.set(f, field_value(&file, f));
            }
            song.duration = file.properties().duration();
            song.bitrate = file
                .properties()
                .audio_bitrate()
                .or(file.properties().overall_bitrate())
                .unwrap_or(0);
        }
        Err(e) => song.error = Some(e),
    }
    song
}

/// The tags in the order they count: the one the format is made for, then the others.
fn ordered(file: &lofty::file::TaggedFile) -> impl Iterator<Item = &Tag> {
    let primary = file.primary_tag_type();
    file.primary_tag()
        .into_iter()
        .chain(file.tags().iter().filter(move |t| t.tag_type() != primary))
}

fn field_value(file: &lofty::file::TaggedFile, f: Field) -> String {
    ordered(file)
        .map(|t| tag_field(t, f))
        .find(|v| !v.is_empty())
        .unwrap_or_default()
}

fn tag_field(t: &Tag, f: Field) -> String {
    let one = |k| values(t, k).join(SEPARATOR);
    let pair = |n, total| {
        let (n, total) = (one(n), one(total));
        if total.is_empty() || total == "0" {
            n
        } else {
            format!("{n}/{total}")
        }
    };
    match f {
        Field::Year => {
            let date = one(ItemKey::RecordingDate);
            if date.is_empty() { one(ItemKey::Year) } else { date }
        }
        Field::Track => pair(ItemKey::TrackNumber, ItemKey::TrackTotal),
        Field::Disc => pair(ItemKey::DiscNumber, ItemKey::DiscTotal),
        f => one(single_key(f)),
    }
}

fn single_key(f: Field) -> ItemKey {
    match f {
        Field::Title => ItemKey::TrackTitle,
        Field::Artist => ItemKey::TrackArtist,
        Field::Album => ItemKey::AlbumTitle,
        Field::AlbumArtist => ItemKey::AlbumArtist,
        Field::Year => ItemKey::RecordingDate,
        Field::Track => ItemKey::TrackNumber,
        Field::Disc => ItemKey::DiscNumber,
        Field::Genre => ItemKey::Genre,
        Field::Composer => ItemKey::Composer,
        Field::Comment => ItemKey::Comment,
    }
}

/// What a value of the panel means for the tags.
pub fn field_sets(f: Field, value: &str) -> Vec<(ItemKey, Vec<String>)> {
    let list = |v: &str| -> Vec<String> {
        v.split(SEPARATOR)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
            .collect()
    };
    let pair = |n, total| {
        let (a, b) = value.split_once('/').unwrap_or((value, ""));
        vec![(n, list(a)), (total, list(b))]
    };
    match f {
        Field::Year => vec![(ItemKey::RecordingDate, list(value)), (ItemKey::Year, Vec::new())],
        Field::Track => pair(ItemKey::TrackNumber, ItemKey::TrackTotal),
        Field::Disc => pair(ItemKey::DiscNumber, ItemKey::DiscTotal),
        f => vec![(single_key(f), list(value))],
    }
}

/// The plain values of a key. Items with a description of their own, like the comments iTunes hides its data in, are
/// left alone.
fn values(t: &Tag, key: ItemKey) -> Vec<String> {
    t.get_items(key)
        .filter(|i| i.description().is_empty())
        .filter_map(|i| i.value().text().or(i.value().locator()))
        .map(str::to_string)
        .collect()
}

fn put(t: &mut Tag, key: ItemKey, new: &[String]) -> bool {
    let locator = key_name(key).ends_with("Url");
    t.retain(|i| i.key() != key || !i.description().is_empty() || i.value().binary().is_some());
    new.iter().all(|v| {
        let value = if locator {
            ItemValue::Locator(v.clone())
        } else {
            ItemValue::Text(v.clone())
        };
        t.push(TagItem::new(key, value))
    })
}

pub fn key_name(key: ItemKey) -> String {
    format!("{key:?}")
}

pub fn key_from_name(name: &str) -> Option<ItemKey> {
    ItemKey::VARIANTS.iter().copied().find(|k| key_name(*k) == name)
}

const TAG_TYPES: [TagType; 9] = [
    TagType::Id3v2,
    TagType::Id3v1,
    TagType::Ape,
    TagType::Mp4Ilst,
    TagType::VorbisComments,
    TagType::RiffInfo,
    TagType::AiffText,
    TagType::DffText,
    TagType::Lyrics3v2,
];

fn type_from_name(name: &str) -> Option<TagType> {
    TAG_TYPES.into_iter().find(|t| format!("{t:?}") == name)
}

fn pictures(t: &Tag, store: &Store) -> Result<Vec<PictureRef>, Error> {
    t.pictures().iter().map(|p| store.put(p)).collect()
}

fn set_pictures(t: &mut Tag, new: Vec<Picture>) {
    while t.picture_count() > 0 {
        t.remove_picture(0);
    }
    for p in new {
        t.push_picture(p);
    }
}

/// The major version of the ID3v2 tag at the start of a file.
pub fn id3_version(path: &Path) -> Option<u8> {
    let mut head = [0u8; 4];
    fs::File::open(path).ok()?.read_exact(&mut head).ok()?;
    head.starts_with(b"ID3").then_some(head[3])
}

/// Changes the tags of a file through a copy of it. `change` says which tags it touched; none means there is nothing to
/// write.
fn rewrite(
    path: &Path,
    id3v23: bool,
    change: impl FnOnce(&mut lofty::file::TaggedFile) -> Result<Vec<TagType>, Error>,
) -> Result<bool, Error> {
    // A link stays a link: what changes is the file it points to.
    let real = fs::canonicalize(path)?;
    if fs::metadata(&real)?.permissions().readonly() {
        return Err(Error::ReadOnly);
    }
    let mut file = open(&real, true)?;
    let touched = change(&mut file)?;
    if touched.is_empty() {
        return Ok(false);
    }
    // The tag keeps the version it had: old players read 2.3 only.
    let old = id3v23 || id3_version(&real).is_some_and(|v| v < 4);
    let tmp = temp_beside(&real);
    let result = guard(|| {
        fs::copy(&real, &tmp)?;
        for tt in &touched {
            let Some(tag) = file.tag(*tt) else { continue };
            // ID3v1 has 30 letters of Latin text at most: there the library cuts. Anywhere else a character that
            // cannot be written is an error, never a question mark.
            let mut options = WriteOptions::new();
            options.use_id3v23(old);
            options.lossy_text_encoding(*tt == TagType::Id3v1);
            let wrote = if tag.is_empty() && !tag.has_format_specific_items() {
                tt.remove_from_path(&tmp, options)
            } else {
                tag.save_to_path(&tmp, options)
            };
            wrote.map_err(|e| Error::Other(chain(&e)))?;
        }
        check(&file, &tmp, &touched)?;
        // Windows only does this for a file opened to write.
        fs::OpenOptions::new().write(true).open(&tmp)?.sync_data()?;
        fs::rename(&tmp, &real)?;
        Ok(true)
    });
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Reads the copy back: the music has to be as long as before and no field may have been lost on the way.
fn check(want: &lofty::file::TaggedFile, copy: &Path, touched: &[TagType]) -> Result<(), Error> {
    let got = open(copy, true)?;
    let (a, b) = (want.properties().duration(), got.properties().duration());
    if a.abs_diff(b) > Duration::from_millis(500) {
        return Err(Error::Other(format!("the copy lasts {b:?} and not {a:?}")));
    }
    for tt in touched.iter().filter(|t| **t != TagType::Id3v1) {
        let Some(tag) = want.tag(*tt) else { continue };
        for f in Field::ALL {
            let kept = got.tag(*tt).map(|t| tag_field(t, f)).unwrap_or_default();
            if !tag_field(tag, f).is_empty() && kept.is_empty() {
                return Err(Error::NoPlace(f.key().into()));
            }
        }
        let count = got.tag(*tt).map_or(0, |t| t.picture_count());
        if count < tag.picture_count() {
            return Err(Error::BadPicture);
        }
    }
    Ok(())
}

fn good_year(v: &str) -> bool {
    let b = v.as_bytes();
    v.is_empty()
        || (b.len() >= 4 && b[..4].iter().all(u8::is_ascii_digit) && (b.len() == 4 || b[4] == b'-') && b.len() != 5)
}

/// Writes an edit. `None` when the file already says so.
pub fn write(edit: &Edit, store: &Store, id3v23: bool) -> Result<Option<Delta>, Error> {
    if let Some((_, v)) = edit.sets.iter().find(|(k, _)| *k == ItemKey::RecordingDate)
        && let Some(bad) = v.iter().find(|v| !good_year(v))
    {
        return Err(Error::BadYear(bad.clone()));
    }
    let front = match &edit.cover {
        Some(CoverEdit::Front(data)) => {
            let mut p = Picture::from_reader(&mut Cursor::new(data.as_slice())).map_err(|_| Error::BadPicture)?;
            p.set_pic_type(PictureType::CoverFront);
            Some(p)
        }
        _ => None,
    };
    let mut delta = Delta::default();
    let wrote = rewrite(&edit.path, id3v23, |file| {
        let primary = file.primary_tag_type();
        let kind = file.file_type();
        if file.tag(primary).is_none() && !edit.clear {
            // A file with only an old ID3v1, say: what it knows goes into the new tag as well.
            let mut tag = file.first_tag().cloned().unwrap_or_else(|| Tag::new(primary));
            tag.re_map(primary);
            for f in Field::ALL {
                for (key, new) in field_sets(f, &tag_field(&tag, f)) {
                    if !new.is_empty() {
                        delta.items.push(ItemDelta {
                            tag: format!("{primary:?}"),
                            key: key_name(key),
                            before: Vec::new(),
                            after: new,
                        });
                    }
                }
            }
            file.insert_tag(tag);
            delta.created.push(format!("{primary:?}"));
        }
        let types: Vec<TagType> = file
            .tags()
            .iter()
            .map(Tag::tag_type)
            .filter(|t| *t == primary || (kind.tag_support(*t).is_writable() && TAG_TYPES.contains(t)))
            .collect();
        let mut touched = Vec::new();
        for tt in types {
            let Some(tag) = file.tag_mut(tt) else { continue };
            let mut changed = false;
            let mut emptied: Vec<ItemKey> = Vec::new();
            if edit.clear {
                emptied = tag.items().map(TagItem::key).collect();
                emptied.sort_by_key(|k| key_name(*k));
                emptied.dedup();
                emptied.retain(|k| *k != ItemKey::Popularimeter);
            }
            let emptied: Vec<_> = emptied.into_iter().map(|k| (k, Vec::new())).collect();
            for (key, new) in emptied.iter().chain(&edit.sets) {
                let before = values(tag, *key);
                if before == *new {
                    continue;
                }
                if !put(tag, *key, new) {
                    if tt == primary {
                        return Err(Error::NoPlace(key_name(*key)));
                    }
                    // The other tags have fewer fields: there it just is not written.
                    continue;
                }
                changed = true;
                delta.items.push(ItemDelta {
                    tag: format!("{tt:?}"),
                    key: key_name(*key),
                    before,
                    after: new.clone(),
                });
            }
            let new_pictures = match (&edit.cover, &front) {
                (Some(CoverEdit::Remove), _) if tag.picture_count() > 0 => Some(Vec::new()),
                (Some(CoverEdit::Front(_)), Some(p)) if tt == primary => {
                    let rest = tag
                        .pictures()
                        .iter()
                        .filter(|p| !matches!(p.pic_type(), PictureType::CoverFront | PictureType::Other))
                        .cloned();
                    Some(std::iter::once(p.clone()).chain(rest).collect::<Vec<_>>())
                }
                _ => None,
            };
            if let Some(new) = new_pictures {
                let before = pictures(tag, store)?;
                set_pictures(tag, new);
                let after = pictures(tag, store)?;
                if before != after {
                    changed = true;
                    delta.pictures.push(PictureDelta {
                        tag: format!("{tt:?}"),
                        before,
                        after,
                    });
                }
            }
            if changed {
                touched.push(tt);
            }
        }
        Ok(touched)
    })?;
    Ok(wrote.then_some(delta))
}

/// Puts a file back as it was before a write, or forward again.
pub fn replay(path: &Path, delta: &Delta, forward: bool, store: &Store, id3v23: bool) -> Result<(), Error> {
    rewrite(path, id3v23, |file| {
        let mut touched = Vec::new();
        let mut names: Vec<&String> = delta.items.iter().map(|i| &i.tag).collect();
        names.extend(delta.pictures.iter().map(|p| &p.tag));
        names.extend(&delta.created);
        for name in names {
            let Some(tt) = type_from_name(name) else { continue };
            if touched.contains(&tt) {
                continue;
            }
            if file.tag(tt).is_none() {
                file.insert_tag(Tag::new(tt));
            }
            let Some(tag) = file.tag_mut(tt) else { continue };
            // Backwards when going back, so a key written twice ends as it began.
            let mut items: Vec<&ItemDelta> = delta.items.iter().filter(|i| i.tag == *name).collect();
            if !forward {
                items.reverse();
            }
            for i in items {
                if let Some(key) = key_from_name(&i.key) {
                    put(tag, key, if forward { &i.after } else { &i.before });
                }
            }
            for p in delta.pictures.iter().filter(|p| p.tag == *name) {
                let refs = if forward { &p.after } else { &p.before };
                let new = refs.iter().map(|r| store.get(r)).collect::<Result<Vec<_>, _>>()?;
                set_pictures(tag, new);
            }
            touched.push(tt);
        }
        Ok(touched)
    })
    .map(|_| ())
}

/// Every text field of a file, for "Extended tags": the name of the key and its value.
pub fn extended(path: &Path) -> Result<Vec<(String, String)>, Error> {
    let file = open(path, false)?;
    let mut out: Vec<(String, String)> = Vec::new();
    for item in ordered(&file).next().into_iter().flat_map(|t| t.items()) {
        let Some(v) = item.value().text().or(item.value().locator()) else {
            continue;
        };
        if !item.description().is_empty() || item.key() == ItemKey::Popularimeter {
            continue;
        }
        let key = key_name(item.key());
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some((_, all)) => {
                all.push_str(SEPARATOR);
                all.push_str(v);
            }
            None => out.push((key, v.to_string())),
        }
    }
    Ok(out)
}

/// The keys that can be added to a file of this kind.
pub fn known_keys(path: &Path) -> Vec<String> {
    let Ok(file) = open(path, false) else { return Vec::new() };
    let mut keys: Vec<String> = ItemKey::supported_keys(file.primary_tag_type())
        .iter()
        .filter(|k| **k != ItemKey::Popularimeter)
        .map(|k| key_name(*k))
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// Width and height of a picture, when they can be told.
pub fn picture_size(data: &[u8]) -> Option<(u32, u32)> {
    use lofty::picture::PictureInformation;
    PictureInformation::from_png(data)
        .or_else(|_| PictureInformation::from_jpeg(data))
        .ok()
        .map(|i| (i.width, i.height))
}

/// The cover to show: the front one, or the first there is. With its MIME type.
pub fn cover(path: &Path) -> Option<(Vec<u8>, String)> {
    let file = open(path, true).ok()?;
    let all: Vec<&Picture> = ordered(&file).flat_map(|t| t.pictures()).collect();
    let p = all
        .iter()
        .find(|p| p.pic_type() == PictureType::CoverFront)
        .or(all.first())?;
    let mime = p.mime_type().map(|m| m.as_str().to_string()).unwrap_or_default();
    Some((p.data().to_vec(), mime))
}

/// Whether these files have covers that are not the same. Stops as soon as it knows, or when `go_on` says no.
pub fn covers_differ<'a>(paths: impl IntoIterator<Item = &'a Path>, go_on: impl Fn() -> bool) -> bool {
    let mut first = None;
    for path in paths {
        if !go_on() {
            return false;
        }
        let this = cover(path).map(|(data, _)| data);
        match &first {
            None => first = Some(this),
            Some(first) if *first != this => return true,
            Some(_) => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: &[&str] = &["s.mp3", "s.flac", "s.ogg", "s.opus", "s.m4a", "s.wav", "s.aiff"];

    struct Desk {
        dir: tempfile::TempDir,
        store: Store,
    }

    fn data(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
    }

    fn desk() -> Desk {
        let dir = tempfile::tempdir().unwrap();
        let store = Store(dir.path().join("pictures"));
        Desk { dir, store }
    }

    impl Desk {
        fn file(&self, name: &str) -> PathBuf {
            let to = self.dir.path().join(name);
            fs::copy(data(name), &to).unwrap();
            to
        }
    }

    fn full(path: &Path) -> Edit {
        Edit::new(path)
            .field(Field::Title, "Perché no? 音楽")
            .field(Field::Artist, "Satie")
            .field(Field::Album, "Gymnopédies")
            .field(Field::AlbumArtist, "Erik Satie")
            .field(Field::Year, "1888")
            .field(Field::Track, "2/3")
            .field(Field::Disc, "1")
            .field(Field::Genre, "Classica")
            .field(Field::Composer, "Satie")
            .field(Field::Comment, "prova")
    }

    #[test]
    fn writes_reads_and_goes_back() {
        for name in FILES {
            let d = desk();
            let p = d.file(name);
            let before = read(&p);
            assert_eq!(before.error, None, "{name}");
            let delta = write(&full(&p), &d.store, false).unwrap().unwrap();
            let song = read(&p);
            let v = |f| song.values.get(f).to_string();
            assert_eq!(v(Field::Title), "Perché no? 音楽", "{name}");
            assert_eq!(v(Field::Track), "2/3", "{name}");
            assert_eq!(v(Field::Year), "1888", "{name}");
            assert_eq!(v(Field::AlbumArtist), "Erik Satie", "{name}");
            assert_eq!(v(Field::Comment), "prova", "{name}");
            assert_eq!(song.duration, before.duration, "{name}");
            assert!(
                write(&full(&p), &d.store, false).unwrap().is_none(),
                "{name}: nothing to change"
            );
            replay(&p, &delta, false, &d.store, false).unwrap();
            assert_eq!(read(&p).values, before.values, "{name}");
            replay(&p, &delta, true, &d.store, false).unwrap();
            assert_eq!(read(&p).values, song.values, "{name}");
            let left = fs::read_dir(d.dir.path()).unwrap().flatten();
            assert_eq!(
                left.filter(|e| e.file_name().to_string_lossy().starts_with(".bollino"))
                    .count(),
                0
            );
        }
    }

    #[test]
    fn covers_come_and_go() {
        let png = std::sync::Arc::new(fs::read(data("cover.png")).unwrap());
        for name in ["s.mp3", "s.flac", "s.ogg", "s.m4a"] {
            let d = desk();
            let p = d.file(name);
            let mut e = Edit::new(&p);
            e.cover = Some(CoverEdit::Front(png.clone()));
            let put = write(&e, &d.store, false).unwrap().unwrap();
            assert_eq!(cover(&p).unwrap(), (png.to_vec(), "image/png".into()), "{name}");
            e.cover = Some(CoverEdit::Remove);
            let removed = write(&e, &d.store, false).unwrap().unwrap();
            assert!(cover(&p).is_none(), "{name}");
            replay(&p, &removed, false, &d.store, false).unwrap();
            assert_eq!(cover(&p).unwrap().0, *png, "{name}");
            replay(&p, &put, false, &d.store, false).unwrap();
            assert!(cover(&p).is_none(), "{name}");
        }
        let d = desk();
        let mut e = Edit::new(d.file("s.mp3"));
        e.cover = Some(CoverEdit::Front(std::sync::Arc::new(b"no picture".to_vec())));
        assert_eq!(write(&e, &d.store, false).unwrap_err(), Error::BadPicture);
    }

    #[test]
    fn empties_every_tag_there_is() {
        let d = desk();
        let p = d.file("s.mp3");
        // A comment that only the second tag of the file has.
        let mut ape = Tag::new(TagType::Ape);
        ape.insert_text(ItemKey::Comment, "only here".into());
        ape.save_to_path(&p, WriteOptions::new()).unwrap();
        write(&Edit::new(&p).field(Field::Title, "One"), &d.store, false).unwrap();
        let before = read(&p).values;
        assert_eq!(before.get(Field::Comment), "only here");
        let delta = write(&blank(&p), &d.store, false).unwrap().unwrap();
        assert_eq!(read(&p).values, Values::default());
        replay(&p, &delta, false, &d.store, false).unwrap();
        assert_eq!(read(&p).values, before);
    }

    #[test]
    fn a_library_that_trips_is_an_error_of_that_file() {
        assert!(matches!(
            guard::<()>(|| panic!("on purpose")),
            Err(Error::Unreadable(_))
        ));
    }

    #[test]
    fn tells_covers_apart() {
        let dir = tempfile::tempdir().unwrap();
        let png = std::sync::Arc::new(fs::read(data("cover.png")).unwrap());
        let store = Store(dir.path().join("store"));
        let files: Vec<PathBuf> = ["a.mp3", "b.mp3", "c.flac"].map(|n| dir.path().join(n)).into();
        for (from, to) in ["s.mp3", "s.mp3", "s.flac"].iter().zip(&files) {
            fs::copy(data(from), to).unwrap();
        }
        let differ = |n: usize| covers_differ(files[..n].iter().map(PathBuf::as_path), || true);
        assert!(!differ(3), "none has one");
        for (n, file) in files.iter().enumerate() {
            let mut e = Edit::new(file);
            e.cover = Some(CoverEdit::Front(png.clone()));
            write(&e, &store, false).unwrap();
            assert_eq!(differ(3), n < 2, "after {}", n + 1);
        }
        assert!(!covers_differ(files.iter().map(PathBuf::as_path), || false));
    }

    #[test]
    fn keeps_the_id3_version_and_the_unknown() {
        use lofty::id3::v2::{ExtendedTextFrame, Frame, Id3v2Tag};
        let d = desk();
        let p = d.file("s.mp3");
        let mut tag = Id3v2Tag::new();
        tag.insert(Frame::UserText(ExtendedTextFrame::new(
            lofty::TextEncoding::UTF16,
            "MY_OWN_FIELD".to_string(),
            "kept".to_string(),
        )));
        let mut v23 = WriteOptions::new();
        v23.use_id3v23(true);
        tag.save_to_path(&p, v23).unwrap();
        assert_eq!(id3_version(&p), Some(3));
        write(&Edit::new(&p).field(Field::Title, "x"), &d.store, false).unwrap();
        assert_eq!(id3_version(&p), Some(3));
        let bytes = fs::read(&p).unwrap();
        let wide: Vec<u8> = "MY_OWN_FIELD".bytes().flat_map(|b| [b, 0]).collect();
        let plain = b"MY_OWN_FIELD";
        assert!(bytes.windows(wide.len()).any(|w| w == wide) || bytes.windows(plain.len()).any(|w| w == plain));

        let fresh = d.dir.path().join("fresh.mp3");
        fs::copy(data("s.mp3"), &fresh).unwrap();
        write(&Edit::new(&fresh).field(Field::Title, "x"), &d.store, false).unwrap();
        assert_eq!(id3_version(&fresh), Some(4));
        write(&Edit::new(&fresh).field(Field::Title, "y"), &d.store, true).unwrap();
        assert_eq!(id3_version(&fresh), Some(3));
    }

    #[test]
    fn follows_an_old_id3v1() {
        let d = desk();
        let p = d.file("s.mp3");
        let mut old = Tag::new(TagType::Id3v1);
        old.insert_text(ItemKey::TrackTitle, "Old".into());
        old.insert_text(ItemKey::TrackArtist, "Someone".into());
        old.save_to_path(&p, WriteOptions::new()).unwrap();
        write(&Edit::new(&p).field(Field::Title, "New"), &d.store, false).unwrap();
        let file = open(&p, false).unwrap();
        for tt in [TagType::Id3v1, TagType::Id3v2] {
            let t = file.tag(tt).unwrap();
            assert_eq!(values(t, ItemKey::TrackTitle), ["New"]);
            assert_eq!(values(t, ItemKey::TrackArtist), ["Someone"]);
        }
    }

    #[test]
    fn refuses_without_touching() {
        let d = desk();
        let p = d.file("s.flac");
        let bytes = fs::read(&p).unwrap();
        let bad = Edit::new(&p).field(Field::Year, "last year");
        assert!(matches!(write(&bad, &d.store, false), Err(Error::BadYear(_))));
        assert_eq!(fs::read(&p).unwrap(), bytes);
        fs::write(d.dir.path().join("fake.mp3"), b"hello").unwrap();
        assert!(read(&d.dir.path().join("fake.mp3")).error.is_some());
        let gone = Edit::new(d.dir.path().join("gone.mp3")).field(Field::Title, "x");
        assert_eq!(write(&gone, &d.store, false).unwrap_err(), Error::Missing);
        let mut perms = fs::metadata(&p).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&p, perms).unwrap();
        let e = write(&Edit::new(&p).field(Field::Title, "x"), &d.store, false);
        assert_eq!(e.unwrap_err(), Error::ReadOnly);
    }

    #[test]
    fn more_values_in_one_field() {
        let d = desk();
        let p = d.file("s.flac");
        write(&Edit::new(&p).field(Field::Artist, r"A\\B"), &d.store, false).unwrap();
        assert_eq!(read(&p).values.get(Field::Artist), r"A\\B");
        let all = extended(&p).unwrap();
        assert!(all.contains(&("TrackArtist".into(), r"A\\B".into())));
        assert!(known_keys(&p).contains(&"Isrc".to_string()));
    }
}
