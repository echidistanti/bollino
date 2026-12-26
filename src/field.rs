//! The fields of the tag panel. Every other field of a file is reached through "Extended tags".

use crate::i18n::{Lang, tr};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Field {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Year,
    Track,
    Disc,
    Genre,
    Composer,
    Comment,
}

pub const COUNT: usize = 10;

impl Field {
    pub const ALL: [Field; COUNT] = [
        Field::Title,
        Field::Artist,
        Field::Album,
        Field::AlbumArtist,
        Field::Year,
        Field::Track,
        Field::Disc,
        Field::Genre,
        Field::Composer,
        Field::Comment,
    ];

    /// The name between percent signs in a mask, the same Mp3tag uses.
    pub fn key(self) -> &'static str {
        match self {
            Field::Title => "title",
            Field::Artist => "artist",
            Field::Album => "album",
            Field::AlbumArtist => "albumartist",
            Field::Year => "year",
            Field::Track => "track",
            Field::Disc => "discnumber",
            Field::Genre => "genre",
            Field::Composer => "composer",
            Field::Comment => "comment",
        }
    }

    pub fn from_key(key: &str) -> Option<Field> {
        let key = key.to_ascii_lowercase();
        Field::ALL.into_iter().find(|f| f.key() == key)
    }

    pub fn label(self, l: Lang) -> &'static str {
        tr(l, self.key())
    }
}

/// The values of the panel fields for one file, in the order of [`Field::ALL`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Values([String; COUNT]);

impl Values {
    pub fn get(&self, f: Field) -> &str {
        &self.0[f as usize]
    }

    pub fn set(&mut self, f: Field, value: impl Into<String>) {
        self.0[f as usize] = value.into();
    }
}
