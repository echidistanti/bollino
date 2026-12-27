//! Finds an album on Deezer. It answers more readily than MusicBrainz, but knows albums as they are streamed, and not
//! the discs they were on when they came out.

use crate::musicbrainz::{Album, NetError, Release, Track, encode, list, text};
use serde_json::Value;
use std::time::Duration;

/// The questions to ask, one after the other until there is an answer: by field first, then with loose words.
pub fn questions(artist: &str, album: &str) -> Vec<String> {
    let (artist, album) = (artist.replace('"', " "), album.replace('"', " "));
    let (artist, album) = (artist.trim(), album.trim());
    let by_field = [("artist", artist), ("album", album)]
        .into_iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!("{k}:\"{v}\""))
        .collect::<Vec<_>>()
        .join(" ");
    [by_field, format!("{artist} {album}").trim().to_string()]
        .iter()
        .map(|q| format!("/search/album?limit=25&q={}", encode(q)))
        .collect()
}

/// Deezer says what went wrong inside an answer that looks fine.
pub fn refusal(v: &Value) -> Option<NetError> {
    let e = v.get("error").filter(|e| e.is_object())?;
    Some(match e["code"].as_u64() {
        // Too many questions, and service busy.
        Some(4 | 700) => NetError::Busy,
        Some(800) => NetError::NotFound,
        _ => NetError::Other(text(&e["message"])),
    })
}

pub fn releases(v: &Value) -> Vec<Release> {
    list(&v["data"])
        .iter()
        .filter_map(|r| {
            let kind = text(&r["record_type"]);
            Some(Release {
                id: r["id"].as_u64()?.to_string(),
                title: text(&r["title"]),
                artist: text(&r["artist"]["name"]),
                format: match kind.as_str() {
                    "ep" => "EP".into(),
                    "compile" => "Compilation".into(),
                    kind => crate::mask::title_case(kind),
                },
                tracks: r["nb_tracks"].as_u64().unwrap_or(0) as usize,
                cover: Some(text(&r["cover_xl"])),
                ..Release::default()
            })
        })
        .collect()
}

/// `about` is the album, `songs` its tracks.
pub fn album(about: &Value, songs: &Value) -> Album {
    let artist = text(&about["artist"]["name"]);
    let mut tracks: Vec<Track> = list(&songs["data"])
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let by = text(&t["artist"]["name"]);
            Track {
                title: text(&t["title"]),
                artist: if by.is_empty() { artist.clone() } else { by },
                disc: t["disk_number"].as_u64().map_or(1, |n| n as usize),
                number: t["track_position"].as_u64().map_or(i + 1, |n| n as usize),
                total: 0,
                length: t["duration"].as_u64().map(Duration::from_secs),
            }
        })
        .collect();
    for i in 0..tracks.len() {
        tracks[i].total = tracks.iter().filter(|t| t.disc == tracks[i].disc).count();
    }
    let date = text(&about["release_date"]);
    Album {
        id: about["id"].as_u64().map(|n| n.to_string()).unwrap_or_default(),
        title: text(&about["title"]),
        artist,
        date: if date.starts_with("0000") { String::new() } else { date },
        genre: text(&about["genres"]["data"][0]["name"]),
        discs: tracks.iter().map(|t| t.disc).max().unwrap_or(0),
        tracks,
    }
}

/// Where an album has no cover, the address has nothing where its number should be.
pub fn has_cover(url: &str) -> bool {
    !url.is_empty() && !url.contains("/cover//")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_answers() {
        let q = questions("AC/DC", "Who \"Made\" Who");
        assert_eq!(
            q[0],
            "/search/album?limit=25&q=artist%3A%22AC%2FDC%22%20album%3A%22Who%20%20Made%20%20Who%22"
        );
        assert!(questions("", "Low")[1].ends_with("q=Low"));

        let found = releases(&json!({"data":[{"id":7,"title":"Low","record_type":"ep","nb_tracks":11,
            "cover_xl":"https://x/cover/a/1.jpg","artist":{"name":"David Bowie"}}, {"title":"no id"}]}));
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].id.as_str(), found[0].format.as_str()), ("7", "EP"));

        // Two discs: each counts its own tracks.
        let a = album(
            &json!({"id":7,"title":"Duets","release_date":"0000-00-00","artist":{"name":"A"},
                "genres":{"data":[{"name":"Pop"}]}}),
            &json!({"data":[
                {"title":"One","duration":61,"track_position":1,"disk_number":1,"artist":{"name":"B"}},
                {"title":"Two","duration":5,"track_position":2,"disk_number":1},
                {"title":"Three","duration":5,"track_position":1,"disk_number":2}]}),
        );
        assert_eq!((a.date.as_str(), a.genre.as_str(), a.discs), ("", "Pop", 2));
        assert_eq!((a.tracks[0].artist.as_str(), a.tracks[0].total), ("B", 2));
        assert_eq!((a.tracks[2].artist.as_str(), a.tracks[2].total), ("A", 1));

        assert!(has_cover("https://x/images/cover/ab/1000x1000.jpg"));
        assert!(!has_cover("https://x/images/cover//1000x1000.jpg"));
    }

    #[test]
    fn a_refusal_is_not_an_empty_answer() {
        assert_eq!(
            refusal(&json!({"error":{"code":4,"message":"Quota"}})),
            Some(NetError::Busy)
        );
        assert_eq!(refusal(&json!({"error":{"code":800}})), Some(NetError::NotFound));
        assert_eq!(refusal(&json!({"data":[]})), None);
    }
}
