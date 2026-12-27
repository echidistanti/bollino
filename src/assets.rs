//! The icons of Bollino, and the ones the component library asks for by name, drawn with the same hand.

use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub struct Assets;

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        fn icon(name: &str) -> Option<&'static [u8]> {
            match name {
                $($name => Some(include_bytes!(concat!("../assets/icons/", $name, ".svg")).as_slice()),)*
                _ => None,
            }
        }

        #[cfg(test)]
        pub const NAMES: &[&str] = &[$($name),*];
    };
}

icons!(
    "add",
    "case",
    "chevron-down",
    "chevron-right",
    "clear-tags",
    "close",
    "columns",
    "cover",
    "cover-load",
    "covers",
    "done",
    "extended",
    "filter",
    "from-name",
    "more",
    "number",
    "online",
    "open",
    "play",
    "redo",
    "reload",
    "remove",
    "rename",
    "replace",
    "reveal",
    "save",
    "settings",
    "sort",
    "sort-down",
    "sort-up",
    "undo",
    "warning",
);

/// The picture of the program in small, in its colours.
pub const MARK: &str = "bollino/mark.png";

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == MARK {
            return Ok(Some(Cow::Borrowed(include_bytes!("../assets/mark-64.png").as_slice())));
        }
        let ours = match path {
            "icons/chevron-down.svg" => icon("chevron-down"),
            "icons/chevron-right.svg" => icon("chevron-right"),
            "icons/chevrons-up-down.svg" => icon("sort"),
            "icons/sort-ascending.svg" => icon("sort-up"),
            "icons/sort-descending.svg" => icon("sort-down"),
            "icons/check.svg" => icon("done"),
            "icons/close.svg" => icon("close"),
            "icons/search.svg" => icon("filter"),
            path => path
                .strip_prefix("bollino/")
                .and_then(|p| p.strip_suffix(".svg"))
                .and_then(icon),
        };
        match ours {
            Some(bytes) => Ok(Some(Cow::Borrowed(bytes))),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_file_is_in() {
        for e in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icons"))
            .unwrap()
            .flatten()
        {
            let name = e.path().file_stem().unwrap().to_string_lossy().into_owned();
            assert!(name == "mark" || NAMES.contains(&name.as_str()), "{name}");
        }
        assert!(Assets.load("icons/check.svg").unwrap().is_some());
    }
}
