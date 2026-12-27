//! Every command of the window: its key and its place in the menus. The toolbar is a shortcut to some of them.

use super::{App, Keyboard};
use bollino::field::Field;
use bollino::history::Kind;
use bollino::i18n::{Lang, tr};
use gpui_kit::component::input::{Copy, Cut, Paste};
use gpui_kit::{App as Cx, KeyBinding, Menu, MenuItem, SharedString};

gpui_kit::actions!(
    bollino,
    [
        OpenFolder,
        OpenFiles,
        Save,
        Reload,
        Play,
        Reveal,
        RemoveFromList,
        ClearList,
        Settings,
        Quit,
        Undo,
        Redo,
        SelectAllFiles,
        Find,
        TogglePanel,
        ToggleToolbar,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        FullScreen,
        Extended,
        CoverSet,
        CoverRemove,
        ClearTags,
        Online,
        Rename,
        FromName,
        Replace,
        ChangeCase,
        Number,
        Shortcuts,
        Website,
        About,
        Dismiss,
        Confirm,
        Hide,
        HideOthers,
        ShowAll,
    ]
);

/// Shows or hides a column of the list.
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = bollino, no_json)]
pub struct ToggleColumn {
    pub key: SharedString,
}

/// The whole window, a dialog, and the buttons at its foot.
pub const WINDOW: &str = "Bollino";
pub const DIALOG: &str = "BollinoDialog";
/// The cover, when it is the one selected.
pub const COVER: &str = "BollinoCover";

macro_rules! command {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

pub fn bind(cx: &mut Cx) {
    cx.bind_keys(bindings());
}

fn bindings() -> Vec<KeyBinding> {
    let w = Some(WINDOW);
    let redo = if cfg!(target_os = "macos") {
        "cmd-shift-z"
    } else {
        "ctrl-y"
    };
    vec![
        KeyBinding::new(command!("o"), OpenFolder, w),
        KeyBinding::new(command!("shift-o"), OpenFiles, w),
        KeyBinding::new(command!("v"), Paste, w),
        KeyBinding::new(command!("s"), Save, w),
        KeyBinding::new("f5", Reload, w),
        KeyBinding::new(command!("p"), Play, w),
        KeyBinding::new("delete", RemoveFromList, w),
        KeyBinding::new(command!(","), Settings, w),
        KeyBinding::new(command!("q"), Quit, w),
        KeyBinding::new(command!("z"), Undo, w),
        KeyBinding::new(redo, Redo, w),
        KeyBinding::new(command!("a"), SelectAllFiles, w),
        KeyBinding::new(command!("f"), Find, w),
        KeyBinding::new(command!("="), ZoomIn, w),
        KeyBinding::new(command!("+"), ZoomIn, w),
        KeyBinding::new(command!("-"), ZoomOut, w),
        KeyBinding::new(command!("0"), ZoomReset, w),
        KeyBinding::new(
            if cfg!(target_os = "macos") { "ctrl-cmd-f" } else { "f11" },
            FullScreen,
            w,
        ),
        KeyBinding::new(command!("x"), Cut, Some(COVER)),
        KeyBinding::new(command!("c"), Copy, Some(COVER)),
        KeyBinding::new("backspace", CoverRemove, Some(COVER)),
        KeyBinding::new("delete", CoverRemove, Some(COVER)),
        KeyBinding::new("alt-t", Extended, w),
        KeyBinding::new(command!("m"), Online, w),
        KeyBinding::new("alt-1", Rename, w),
        KeyBinding::new("alt-2", FromName, w),
        KeyBinding::new("alt-3", Replace, w),
        KeyBinding::new("alt-4", ChangeCase, w),
        KeyBinding::new("alt-5", Number, w),
        KeyBinding::new("f1", Shortcuts, w),
        KeyBinding::new("escape", Dismiss, w),
        KeyBinding::new("enter", Confirm, Some(DIALOG)),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-h", Hide, None),
        #[cfg(target_os = "macos")]
        KeyBinding::new("alt-cmd-h", HideOthers, None),
    ]
}

/// What the menus depend on: while it stays the same they do not have to be made again.
#[derive(Clone, PartialEq)]
pub struct MenuState {
    pub lang: Lang,
    /// A dialog is open: only what does not get in its way stays on.
    pub blocked: bool,
    pub files: bool,
    pub selected: usize,
    pub undo: Option<Kind>,
    pub redo: Option<Kind>,
    /// There is something to cut and copy where the keyboard is.
    pub copy: bool,
    /// The keyboard is in a text field.
    pub typing: bool,
    pub full_screen: bool,
    pub panel: bool,
    pub toolbar: bool,
    pub columns: Vec<String>,
}

/// The keys of the columns there are, in the order the menu lists them.
pub fn column_keys() -> Vec<&'static str> {
    let mut keys = vec!["_file", "_folder"];
    keys.extend(Field::ALL.map(Field::key));
    keys.extend(["_kind", "_length", "_bitrate", "_size"]);
    keys
}

pub fn undo_label(l: Lang, k: Option<Kind>) -> &'static str {
    match k {
        Some(Kind::Tags) => tr(l, "undo_tags"),
        Some(Kind::Names) => tr(l, "undo_names"),
        None => tr(l, "undo"),
    }
}

fn redo_label(l: Lang, k: Option<Kind>) -> &'static str {
    match k {
        Some(Kind::Tags) => tr(l, "redo_tags"),
        Some(Kind::Names) => tr(l, "redo_names"),
        None => tr(l, "redo"),
    }
}

pub fn menus(s: &MenuState) -> Vec<Menu> {
    let l = s.lang;
    let free = !s.blocked;
    let some = free && s.selected > 0;
    let any = free && s.files;
    let sep = MenuItem::separator;
    let columns = column_keys().into_iter().map(|key| {
        let on = s.columns.iter().any(|c| c == key);
        // The name of the file is what tells the rows apart: it stays.
        MenuItem::action(tr(l, key), ToggleColumn { key: key.into() })
            .checked(on)
            .disabled(key == "_file" || !free)
    });
    let mut file = vec![
        MenuItem::action(tr(l, "open_folder"), OpenFolder).disabled(!free),
        MenuItem::action(tr(l, "open_files"), OpenFiles).disabled(!free),
        sep(),
        MenuItem::action(tr(l, "save"), Save).disabled(!some),
        MenuItem::action(tr(l, "reload"), Reload).disabled(!any),
        sep(),
        MenuItem::action(tr(l, "play"), Play).disabled(!some),
        MenuItem::action(tr(l, "reveal"), Reveal).disabled(!some),
        sep(),
        MenuItem::action(tr(l, "remove_from_list"), RemoveFromList).disabled(!some),
        MenuItem::action(tr(l, "clear_list"), ClearList).disabled(!any),
    ];
    if !cfg!(target_os = "macos") {
        file.extend([
            sep(),
            MenuItem::action(tr(l, "settings"), Settings).disabled(!free),
            sep(),
            MenuItem::action(tr(l, "quit"), Quit),
        ]);
    }
    let mut help = vec![
        MenuItem::action(tr(l, "shortcuts"), Shortcuts).disabled(!free),
        MenuItem::action(tr(l, "website"), Website),
    ];
    if !cfg!(target_os = "macos") {
        help.extend([sep(), MenuItem::action(tr(l, "about"), About).disabled(!free)]);
    }
    let mut all = Vec::new();
    #[cfg(target_os = "macos")]
    all.push(Menu::new("Bollino").items([
        MenuItem::action(tr(l, "about"), About),
        sep(),
        MenuItem::action(tr(l, "settings"), Settings).disabled(!free),
        sep(),
        MenuItem::os_submenu("Services", gpui_kit::SystemMenuType::Services),
        sep(),
        MenuItem::action(tr(l, "hide_app"), Hide),
        MenuItem::action(tr(l, "hide_others"), HideOthers),
        MenuItem::action(tr(l, "show_all"), ShowAll),
        sep(),
        MenuItem::action(tr(l, "quit"), Quit),
    ]));
    all.extend([
        Menu::new(tr(l, "menu_file")).items(file),
        Menu::new(tr(l, "menu_edit")).items([
            MenuItem::action(undo_label(l, s.undo), Undo).disabled(!free || s.undo.is_none()),
            MenuItem::action(redo_label(l, s.redo), Redo).disabled(!free || s.redo.is_none()),
            sep(),
            MenuItem::action(tr(l, "cut"), Cut).disabled(!s.copy),
            MenuItem::action(tr(l, "copy"), Copy).disabled(!s.copy),
            MenuItem::action(tr(l, "paste"), Paste).disabled(!free && !s.typing),
            sep(),
            MenuItem::action(tr(l, "select_all"), SelectAllFiles).disabled(!any),
            MenuItem::action(tr(l, "find"), Find).disabled(!any),
        ]),
        Menu::new(tr(l, "menu_view")).items([
            MenuItem::action(
                if s.toolbar {
                    tr(l, "hide_toolbar")
                } else {
                    tr(l, "show_toolbar")
                },
                ToggleToolbar,
            ),
            MenuItem::action(
                if s.panel {
                    tr(l, "hide_panel")
                } else {
                    tr(l, "show_panel")
                },
                TogglePanel,
            ),
            MenuItem::submenu(Menu::new(tr(l, "columns")).items(columns)),
            sep(),
            MenuItem::action(tr(l, "zoom_in"), ZoomIn),
            MenuItem::action(tr(l, "zoom_out"), ZoomOut),
            MenuItem::action(tr(l, "zoom_reset"), ZoomReset),
            sep(),
            MenuItem::action(
                if s.full_screen {
                    tr(l, "full_screen_exit")
                } else {
                    tr(l, "full_screen")
                },
                FullScreen,
            ),
        ]),
        Menu::new(tr(l, "menu_tag")).items([
            MenuItem::action(tr(l, "extended"), Extended).disabled(!some),
            sep(),
            MenuItem::action(tr(l, "cover_set"), CoverSet).disabled(!some),
            MenuItem::action(tr(l, "cover_remove"), CoverRemove).disabled(!some),
            sep(),
            MenuItem::action(tr(l, "online"), Online).disabled(!any),
            sep(),
            MenuItem::action(tr(l, "clear_tags"), ClearTags).disabled(!some),
        ]),
        Menu::new(tr(l, "menu_convert")).items([
            MenuItem::action(tr(l, "rename"), Rename).disabled(!any),
            MenuItem::action(tr(l, "from_name"), FromName).disabled(!any),
            sep(),
            MenuItem::action(tr(l, "replace"), Replace).disabled(!any),
            MenuItem::action(tr(l, "case"), ChangeCase).disabled(!any),
            MenuItem::action(tr(l, "number"), Number).disabled(!any),
        ]),
        Menu::new(tr(l, "menu_help")).items(help),
    ]);
    all
}

/// The keys to show in "Keyboard shortcuts": the text of the command and how it is pressed.
pub fn shortcuts() -> Vec<(&'static str, String)> {
    let c = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" };
    let k = |s: &str| format!("{c}{s}");
    vec![
        ("open_folder", k("O")),
        ("save", k("S")),
        ("undo", k("Z")),
        (
            "redo",
            if cfg!(target_os = "macos") {
                "⇧⌘Z".into()
            } else {
                k("Y")
            },
        ),
        ("cut", k("X")),
        ("copy", k("C")),
        ("paste", k("V")),
        ("select_all", k("A")),
        ("find", k("F")),
        ("extended", "Alt+T".into()),
        ("online", k("M")),
        ("rename", "Alt+1".into()),
        ("from_name", "Alt+2".into()),
        ("replace", "Alt+3".into()),
        ("case", "Alt+4".into()),
        ("number", "Alt+5".into()),
        ("play", k("P")),
        ("reload", "F5".into()),
        (
            "full_screen",
            if cfg!(target_os = "macos") {
                "⌃⌘F".into()
            } else {
                "F11".into()
            },
        ),
        ("settings", k(",")),
    ]
}

impl App {
    pub(super) fn menu_state(&self, cx: &Cx) -> MenuState {
        MenuState {
            lang: self.lang(),
            blocked: self.dialog.is_some(),
            files: !self.list(cx).rows.is_empty(),
            selected: self.list(cx).picked.len(),
            undo: self.undo.map(|u| u.0),
            redo: self.redo.map(|u| u.0),
            copy: match self.keyboard {
                Keyboard::Text => true,
                Keyboard::Cover => self.panel.has_picture(),
                Keyboard::Elsewhere => false,
            },
            typing: self.keyboard == Keyboard::Text,
            full_screen: self.full_screen,
            panel: self.config.show_panel,
            toolbar: self.config.show_toolbar,
            columns: self.config.columns.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_menus_hold_together() {
        // A key spelt wrong would bring the program down at the start.
        assert!(bindings().len() >= 27);
        let s = MenuState {
            lang: Lang::It,
            blocked: false,
            files: true,
            selected: 1,
            undo: Some(Kind::Tags),
            redo: None,
            copy: false,
            typing: false,
            full_screen: false,
            panel: true,
            toolbar: true,
            columns: vec!["title".into()],
        };
        assert!(menus(&s).len() >= 6);
        for (key, _) in shortcuts() {
            assert_ne!(tr(Lang::En, key), key);
        }
        for key in column_keys() {
            assert_ne!(tr(Lang::En, key), key);
        }
    }
}
