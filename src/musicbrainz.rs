//! Asks a service for an album and its cover, and finds which of its tracks each file is. The answers read here are the
//! ones of MusicBrainz and the Cover Art Archive; `deezer` reads its own.

use crate::deezer;
use crate::field::{Field, Values};
use crate::i18n::{Lang, tr};
use crate::mask::first_number;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MUSICBRAINZ: &str = "https://musicbrainz.org";
const COVERS: &str = "https://coverartarchive.org";
const DEEZER: &str = "https://api.deezer.com";
/// How long a busy service is asked again, and the seconds between one time and the next.
pub const PATIENCE: Duration = Duration::from_secs(30);
const PAUSES: [u64; 5] = [2, 4, 6, 8, 10];
/// MusicBrainz wants to know who asks and where to complain.
const AGENT: &str = concat!(
    "Bollino/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/echidistanti/bollino)"
);

/// Who is asked about an album.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    #[default]
    Deezer,
    MusicBrainz,
}

impl Source {
    pub const ALL: [Source; 2] = [Source::Deezer, Source::MusicBrainz];

    pub fn name(self) -> &'static str {
        match self {
            Source::MusicBrainz => "MusicBrainz",
            Source::Deezer => "Deezer",
        }
    }
}

/// Called when the service is busy, with the time to let pass. It lets it pass, and says whether to ask again.
pub type Wait<'a> = &'a dyn Fn(Duration) -> bool;

#[derive(Debug, Clone, PartialEq)]
pub enum NetError {
    Offline,
    /// The service asks to slow down.
    Busy,
    NotFound,
    Other(String),
}

impl NetError {
    pub fn text(&self, l: Lang, source: Source) -> String {
        match self {
            NetError::Offline => tr(l, "net_offline").replace("{}", source.name()),
            NetError::Busy => tr(l, "net_busy").replace("{}", source.name()),
            NetError::NotFound => tr(l, "net_not_found").into(),
            NetError::Other(e) => format!("{}: {e}", tr(l, "net_other")),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Release {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub date: String,
    pub country: String,
    pub format: String,
    pub label: String,
    pub tracks: usize,
    /// The address of the cover, when the service has already told it.
    pub cover: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Album {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub date: String,
    pub genre: String,
    pub discs: usize,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub disc: usize,
    pub number: usize,
    /// How many tracks its disc has.
    pub total: usize,
    pub length: Option<Duration>,
}

pub struct Client {
    agent: ureq::Agent,
    /// When the last question left: MusicBrainz takes one per second.
    last: Mutex<Option<Instant>>,
    api: String,
    covers: String,
    deezer: String,
}

/// A mirror of the service, or the one the tests put up, can stand in for the usual server.
fn server(variable: &str, usual: &str) -> String {
    std::env::var(variable).unwrap_or_else(|_| usual.to_string())
}

impl Default for Client {
    fn default() -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .user_agent(AGENT)
            .build()
            .into();
        Self {
            agent,
            last: Mutex::new(None),
            api: format!("{}/ws/2", server("BOLLINO_MUSICBRAINZ", MUSICBRAINZ)),
            covers: format!("{}/release", server("BOLLINO_COVERS", COVERS)),
            deezer: server("BOLLINO_DEEZER", DEEZER),
        }
    }
}

impl Client {
    fn get(&self, url: &str) -> Result<Vec<u8>, NetError> {
        let mut response = self.agent.get(url).call().map_err(|e| match e {
            ureq::Error::StatusCode(404) => NetError::NotFound,
            ureq::Error::StatusCode(429 | 503) => NetError::Busy,
            ureq::Error::StatusCode(n) => NetError::Other(n.to_string()),
            ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Timeout(_) => NetError::Offline,
            e => NetError::Other(e.to_string()),
        })?;
        response
            .body_mut()
            .with_config()
            .limit(40 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| NetError::Other(e.to_string()))
    }

    /// MusicBrainz takes one question per second.
    fn pace(&self) {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(wait) = last.and_then(|t| Duration::from_millis(1100).checked_sub(t.elapsed())) {
            std::thread::sleep(wait);
        }
        *last = Some(Instant::now());
    }

    fn ask(&self, source: Source, path: &str, wait: Wait) -> Result<Value, NetError> {
        let url = match source {
            Source::MusicBrainz => format!("{}{path}", self.api),
            Source::Deezer => format!("{}{path}", self.deezer),
        };
        patiently(wait, || {
            if source == Source::MusicBrainz {
                self.pace();
            }
            let v = serde_json::from_slice(&self.get(&url)?).map_err(|e| NetError::Other(e.to_string()))?;
            match deezer::refusal(&v) {
                Some(e) if source == Source::Deezer => Err(e),
                _ => Ok(v),
            }
        })
    }

    pub fn search(&self, source: Source, artist: &str, album: &str, wait: Wait) -> Result<Vec<Release>, NetError> {
        if source == Source::MusicBrainz {
            let search = encode(&query(artist, album));
            let path = format!("/release/?fmt=json&limit=25&query={search}");
            return Ok(releases(&self.ask(source, &path, wait)?));
        }
        for path in deezer::questions(artist, album) {
            let found = deezer::releases(&self.ask(source, &path, wait)?);
            if !found.is_empty() {
                return Ok(found);
            }
        }
        Ok(Vec::new())
    }

    pub fn album(&self, source: Source, id: &str, wait: Wait) -> Result<Album, NetError> {
        if source == Source::MusicBrainz {
            let path = format!("/release/{id}?fmt=json&inc=recordings+artist-credits+release-groups+genres");
            return Ok(album(&self.ask(source, &path, wait)?));
        }
        let about = self.ask(source, &format!("/album/{id}"), wait)?;
        let songs = self.ask(source, &format!("/album/{id}/tracks?limit=500"), wait)?;
        Ok(deezer::album(&about, &songs))
    }

    /// The front cover, about 1000 pixels wide when there is one that big.
    pub fn cover(&self, r: &Release) -> Result<Vec<u8>, NetError> {
        if let Some(url) = &r.cover {
            return if deezer::has_cover(url) {
                self.get(url)
            } else {
                Err(NetError::NotFound)
            };
        }
        let id = &r.id;
        self.get(&format!("{}/{id}/front-1200", self.covers))
            .or_else(|e| match e {
                NetError::NotFound => self.get(&format!("{}/{id}/front", self.covers)),
                e => Err(e),
            })
    }
}

/// Asks again while the service is busy, until it answers, the patience is over or nobody waits for the answer.
fn patiently<T>(wait: Wait, ask: impl Fn() -> Result<T, NetError>) -> Result<T, NetError> {
    for seconds in PAUSES {
        match ask() {
            Err(NetError::Busy) if wait(Duration::from_secs(seconds)) => {}
            answer => return answer,
        }
    }
    ask()
}

fn query(artist: &str, album: &str) -> String {
    let quoted = |field: &str, v: &str| {
        let v = v.trim().replace(['\\', '"'], " ");
        (!v.trim().is_empty()).then(|| format!("{field}:({})", escape(&v)))
    };
    [quoted("artist", artist), quoted("release", album)]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" AND ")
}

/// The signs that mean something to the search become plain letters.
fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if "+-&|!(){}[]^~*?:/".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

pub(crate) fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub(crate) fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn credit(v: &Value) -> String {
    let parts = v.as_array().map(Vec::as_slice).unwrap_or_default();
    parts
        .iter()
        .map(|a| format!("{}{}", text(&a["name"]), text(&a["joinphrase"])))
        .collect()
}

pub(crate) fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn releases(v: &Value) -> Vec<Release> {
    list(&v["releases"])
        .iter()
        .map(|r| {
            let media = list(&r["media"]);
            let mut formats: Vec<String> = media
                .iter()
                .map(|m| text(&m["format"]))
                .filter(|f| !f.is_empty())
                .collect();
            formats.dedup();
            Release {
                id: text(&r["id"]),
                title: text(&r["title"]),
                artist: credit(&r["artist-credit"]),
                date: text(&r["date"]),
                country: text(&r["country"]),
                format: formats.join(" + "),
                label: text(&r["label-info"][0]["label"]["name"]),
                tracks: r["track-count"].as_u64().unwrap_or(0) as usize,
                cover: None,
            }
        })
        .filter(|r| !r.id.is_empty())
        .collect()
}

fn album(v: &Value) -> Album {
    let media = list(&v["media"]);
    let genres = |v: &Value| {
        list(&v["genres"])
            .iter()
            .max_by_key(|g| g["count"].as_i64().unwrap_or(0))
            .map(|g| crate::mask::title_case(&text(&g["name"])))
    };
    let artist = credit(&v["artist-credit"]);
    let mut tracks = Vec::new();
    for (n, m) in media.iter().enumerate() {
        let on_disc = list(&m["tracks"]);
        for (i, t) in on_disc.iter().enumerate() {
            let by = credit(&t["artist-credit"]);
            tracks.push(Track {
                title: text(&t["title"]),
                artist: if by.is_empty() { artist.clone() } else { by },
                disc: m["position"].as_u64().map_or(n + 1, |p| p as usize),
                number: t["position"].as_u64().map_or(i + 1, |p| p as usize),
                total: m["track-count"].as_u64().map_or(on_disc.len(), |p| p as usize),
                length: t["length"]
                    .as_u64()
                    .or(t["recording"]["length"].as_u64())
                    .map(Duration::from_millis),
            });
        }
    }
    Album {
        id: text(&v["id"]),
        title: text(&v["title"]),
        artist,
        date: text(&v["date"]),
        genre: genres(v).or_else(|| genres(&v["release-group"])).unwrap_or_default(),
        discs: media.len(),
        tracks,
    }
}

impl Album {
    /// The fields a track gives to its file. An empty one is left out, so it never erases what is there.
    pub fn fields(&self, track: &Track) -> Vec<(Field, String)> {
        let all = [
            (Field::Title, track.title.clone()),
            (Field::Artist, track.artist.clone()),
            (Field::Album, self.title.clone()),
            (Field::AlbumArtist, self.artist.clone()),
            // The services often know the day too: the field is for the year.
            (Field::Year, self.date.chars().take(4).collect()),
            (Field::Track, format!("{}/{}", track.number, track.total)),
            (Field::Disc, format!("{}/{}", track.disc, self.discs)),
            (Field::Genre, self.genre.clone()),
        ];
        all.into_iter().filter(|(_, v)| !v.is_empty()).collect()
    }
}

/// What the pairing looks at in a file.
pub struct Clue<'a> {
    pub values: &'a Values,
    pub name: &'a str,
    pub length: Duration,
}

/// Pairs each file with a track, the surest pairs first. A track goes to one file only.
pub fn pair(files: &[Clue], tracks: &[Track]) -> Vec<Option<usize>> {
    let mut scores: Vec<(i32, usize, usize)> = Vec::new();
    for (f, file) in files.iter().enumerate() {
        for (t, track) in tracks.iter().enumerate() {
            let s = score(file, track);
            if s >= 30 {
                scores.push((s, f, t));
            }
        }
    }
    // Equal scores go in the order of the list.
    scores.sort_by_key(|(s, f, t)| (-s, *f, *t));
    let mut out = vec![None; files.len()];
    let mut used = vec![false; tracks.len()];
    for (_, f, t) in scores {
        if out[f].is_none() && !used[t] {
            out[f] = Some(t);
            used[t] = true;
        }
    }
    out
}

fn score(file: &Clue, track: &Track) -> i32 {
    let number = |f| first_number(file.values.get(f)).parse::<usize>().ok();
    let mut s = 0;
    let from_name = || {
        let digits: String = file
            .name
            .trim_start()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        (digits.len() <= 2).then(|| digits.parse().ok()).flatten()
    };
    if number(Field::Track).or_else(from_name) == Some(track.number) {
        s += 25;
        if number(Field::Disc).unwrap_or(1) == track.disc {
            s += 10;
        }
    }
    if let Some(length) = track.length.filter(|_| !file.length.is_zero()) {
        s += match length.abs_diff(file.length).as_secs() {
            0..=2 => 35,
            3..=6 => 22,
            7..=15 => 5,
            _ => -25,
        };
    }
    let title = file.values.get(Field::Title);
    let title = if title.is_empty() { file.name } else { title };
    s + (alike(title, &track.title) * 40.0) as i32
}

/// How much two titles have in common, by pairs of letters: 0 nothing, 1 the same.
fn alike(a: &str, b: &str) -> f32 {
    let pairs = |s: &str| {
        let letters: Vec<char> = s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        letters.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()
    };
    let (a, mut b) = (pairs(a), pairs(b));
    let total = a.len() + b.len();
    if total == 0 {
        return 0.0;
    }
    let mut same = 0;
    for p in &a {
        if let Some(i) = b.iter().position(|q| q == p) {
            b.swap_remove(i);
            same += 1;
        }
    }
    2.0 * same as f32 / total as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn asks_the_right_question() {
        assert_eq!(
            query("AC/DC", "Who \"Made\" Who?"),
            r"artist:(AC\/DC) AND release:(Who  Made  Who\?)"
        );
        assert_eq!(query("", "Low"), "release:(Low)");
        assert_eq!(encode("a:(è)"), "a%3A%28%C3%A8%29");
    }

    #[test]
    fn asks_again_while_it_is_busy() {
        use std::cell::Cell;
        let asked = Cell::new(0);
        let busy_until = |n: usize| {
            asked.set(0);
            let asked = &asked;
            move || {
                asked.set(asked.get() + 1);
                if asked.get() < n {
                    Err(NetError::Busy)
                } else {
                    Ok(asked.get())
                }
            }
        };
        let waited = Cell::new(0);
        let wait = |d: Duration| {
            waited.set(waited.get() + d.as_secs());
            true
        };
        assert_eq!(patiently(&wait, busy_until(4)), Ok(4));
        waited.set(0);
        assert_eq!(patiently(&wait, busy_until(100)), Err(NetError::Busy));
        assert_eq!((asked.get(), waited.get()), (6, PATIENCE.as_secs()));
        // Nobody waits any more: it stops at once.
        assert_eq!(patiently(&|_| false, busy_until(100)), Err(NetError::Busy));
        assert_eq!(asked.get(), 1);
        // Other troubles do not go away by asking again.
        assert_eq!(
            patiently::<()>(&wait, || Err(NetError::Offline)),
            Err(NetError::Offline)
        );
    }

    /// The real one, by hand: `cargo test real_deezer -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the network"]
    fn real_deezer() {
        let client = Client::default();
        let found = client
            .search(Source::Deezer, "Ligabue", "Radiofreccia", &|_| true)
            .unwrap();
        for r in &found {
            println!("{r:?}");
        }
        let a = client.album(Source::Deezer, &found[0].id, &|_| true).unwrap();
        println!(
            "{} / {} / {} / {} / {} discs",
            a.title, a.artist, a.date, a.genre, a.discs
        );
        for t in &a.tracks {
            println!(
                "{}.{:02}/{} {} - {} {:?}",
                t.disc, t.number, t.total, t.artist, t.title, t.length
            );
        }
        println!("cover: {} bytes", client.cover(&found[0]).unwrap().len());
        assert!(!a.tracks.is_empty());
    }

    #[test]
    fn reads_the_answers() {
        let found = releases(&json!({"releases":[{
            "id":"x","title":"Low","date":"1977-01-14","country":"GB","track-count":11,
            "artist-credit":[{"name":"David Bowie"}],
            "label-info":[{"label":{"name":"RCA"}}],
            "media":[{"format":"12\" Vinyl"}]}, {"title":"no id"}]}));
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].artist.as_str(), found[0].label.as_str()),
            ("David Bowie", "RCA")
        );

        let a = album(&json!({"id":"x","title":"Duets","date":"1990",
            "artist-credit":[{"name":"A","joinphrase":" & "},{"name":"B"}],
            "genres":[], "release-group":{"genres":[{"name":"art rock","count":3},{"name":"pop","count":1}]},
            "media":[{"position":1,"track-count":1,"tracks":[
                {"position":1,"title":"One","length":61000,"artist-credit":[{"name":"C"}]}]},
              {"position":2,"track-count":1,"tracks":[{"position":1,"title":"Two","recording":{"length":5000}}]}]}));
        assert_eq!((a.artist.as_str(), a.genre.as_str(), a.discs), ("A & B", "Art Rock", 2));
        assert_eq!(a.tracks[0].artist, "C");
        assert_eq!((a.tracks[1].artist.as_str(), a.tracks[1].disc), ("A & B", 2));
        assert_eq!(a.tracks[1].length, Some(Duration::from_secs(5)));
        let f = a.fields(&a.tracks[1]);
        assert!(f.contains(&(Field::Disc, "2/2".into())));
        let dated = Album {
            date: "1998-10-08".into(),
            ..a.clone()
        };
        assert!(dated.fields(&a.tracks[0]).contains(&(Field::Year, "1998".into())));
        assert!(
            album(&json!({}))
                .fields(&Track::default())
                .iter()
                .all(|(f, _)| *f != Field::Title)
        );
    }

    fn track(n: usize, title: &str, secs: u64) -> Track {
        Track {
            title: title.into(),
            disc: 1,
            number: n,
            length: Some(Duration::from_secs(secs)),
            ..Default::default()
        }
    }

    #[test]
    fn pairs_files_and_tracks() {
        let tracks = [
            track(1, "Allegro", 211),
            track(2, "Largo", 158),
            track(3, "Allegro", 247),
        ];
        let mut tagged = Values::default();
        tagged.set(Field::Title, "largo");
        let none = Values::default();
        let clue = |values, name, secs| Clue {
            values,
            name,
            length: Duration::from_secs(secs),
        };
        // Out of order, one known by its length, one by its title, one by nothing.
        let files = [
            clue(&none, "rip c", 248),
            clue(&tagged, "rip b", 160),
            clue(&none, "speech", 900),
            clue(&none, "01 primavera", 211),
        ];
        assert_eq!(pair(&files, &tracks), [Some(2), Some(1), None, Some(0)]);
    }
}
