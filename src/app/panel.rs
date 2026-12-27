//! The tag panel: the fields of the picked files and their cover. What is typed goes into the files when the selection
//! changes, with Enter and with Save.

use super::actions::{COVER, CoverRemove, CoverSet};
use super::{App, Job, Status};
use crate::look::{self, Kind, icon, labelled, pal, press, text, u};
use bollino::field::{COUNT, Field, Values};
use bollino::i18n::{files, tr};
use bollino::tags::{CoverEdit, Edit, cover, covers_differ, picture_size};
use gpui_kit::component::input::{Copy, Cut, InputEvent, InputState, Paste};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, Div, Entity, ExternalPaths, FocusHandle, FontWeight, Image, ImageFormat,
    ObjectFit, PathPromptOptions, RenderImage, Role, SharedString, Subscription, Window, div, img, px,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

pub struct Panel {
    inputs: [Entity<InputState>; COUNT],
    /// What the picked files have in common for each field; `None` where they differ.
    common: [Option<String>; COUNT],
    /// Fields that differ and are to be emptied everywhere.
    cleared: [bool; COUNT],
    ids: Vec<u64>,
    cover: Cover,
    /// Tells the answer for these files from a late one for others.
    turn: Arc<AtomicU64>,
    cover_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

enum Cover {
    None,
    Reading,
    Picture {
        /// Small, to show. There is none for a picture too big to unpack or of a kind not known.
        small: Option<Arc<RenderImage>>,
        data: Vec<u8>,
        mime: String,
        about: String,
    },
    /// The picked files do not have the same one.
    Different,
}

impl Panel {
    pub fn new(window: &mut Window, cx: &mut Context<App>) -> Self {
        let inputs: [Entity<InputState>; COUNT] = std::array::from_fn(|_| cx.new(|cx| InputState::new(window, cx)));
        let subscriptions = inputs
            .iter()
            .enumerate()
            .map(|(i, input)| {
                cx.subscribe_in(input, window, move |app, _, e: &InputEvent, window, cx| match e {
                    InputEvent::PressEnter { .. } => app.commit(window, cx),
                    InputEvent::Change => {
                        app.panel.cleared[i] = false;
                        cx.notify();
                    }
                    _ => {}
                })
            })
            .collect();
        Self {
            inputs,
            common: std::array::from_fn(|_| Some(String::new())),
            cleared: [false; COUNT],
            ids: Vec::new(),
            cover: Cover::None,
            turn: Arc::default(),
            cover_focus: cx.focus_handle().tab_stop(true),
            _subscriptions: subscriptions,
        }
    }

    pub fn has_picture(&self) -> bool {
        matches!(self.cover, Cover::Picture { .. })
    }

    /// The fields whose text is not the one in the files.
    fn changes(&self, cx: &gpui_kit::App) -> Vec<(Field, String)> {
        if self.ids.is_empty() {
            return Vec::new();
        }
        Field::ALL
            .into_iter()
            .filter_map(|f| {
                let i = f as usize;
                let typed = self.inputs[i].read(cx).value().trim().to_string();
                match &self.common[i] {
                    _ if self.cleared[i] => Some((f, String::new())),
                    Some(old) if *old == typed => None,
                    None if typed.is_empty() => None,
                    _ => Some((f, typed)),
                }
            })
            .collect()
    }
}

/// The value the files share, or `None`.
fn shared<'a>(mut all: impl Iterator<Item = &'a str>) -> Option<String> {
    let first = all.next()?;
    all.all(|v| v == first).then(|| first.to_string())
}

impl App {
    /// The selection changed: what was typed is written, then the panel shows the new files.
    pub(super) fn on_pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_values(cx);
        let rows = self.table.read(cx).selected_rows(cx);
        let ids: Vec<u64> = {
            let list = self.list(cx);
            rows.iter()
                .filter_map(|r| list.shown.get(*r))
                .map(|i| list.rows[*i].id)
                .collect()
        };
        let set = ids.iter().copied().collect();
        self.table.update(cx, |t, cx| {
            t.delegate_mut().picked = set;
            cx.notify();
        });
        self.load_panel(window, cx);
    }

    /// Fills the panel from the picked files.
    pub(super) fn load_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let l = self.lang();
        let (ids, common, paths) = {
            let list = self.list(cx);
            let rows = if list.picked.is_empty() {
                Vec::new()
            } else {
                list.targets()
            };
            let common: [Option<String>; COUNT] = std::array::from_fn(|i| {
                if rows.is_empty() {
                    Some(String::new())
                } else {
                    shared(rows.iter().map(|r| r.song.values.get(Field::ALL[i])))
                }
            });
            let ids: Vec<u64> = rows.iter().map(|r| r.id).collect();
            let good = rows.iter().filter(|r| r.song.error.is_none());
            (ids, common, good.map(|r| r.song.path.clone()).collect::<Vec<_>>())
        };
        for ((f, input), value) in Field::ALL.into_iter().zip(&self.panel.inputs).zip(&common) {
            let hint = match (value, f) {
                (Some(_), _) => "",
                (None, Field::Genre | Field::Composer | Field::Year | Field::Track | Field::Disc) => {
                    tr(l, "mixed_short")
                }
                _ => tr(l, "mixed"),
            };
            let value = value.clone().unwrap_or_default();
            input.update(cx, |s, cx| {
                s.set_placeholder(hint, window, cx);
                s.set_value(value, window, cx);
            });
        }
        self.panel.ids = ids;
        self.panel.common = common;
        self.panel.cleared = [false; COUNT];
        let turn = self.panel.turn.fetch_add(1, Ordering::Relaxed) + 1;
        if paths.is_empty() {
            self.set_cover(Cover::None, cx);
            return;
        }
        if matches!(self.panel.cover, Cover::None) {
            self.panel.cover = Cover::Reading;
        }
        let latest = self.panel.turn.clone();
        let show = move |app: &mut App, new: Cover, cx: &mut Context<App>| {
            if app.panel.turn.load(Ordering::Relaxed) == turn {
                app.set_cover(new, cx);
            }
        };
        let background = cx.background_executor().clone();
        cx.spawn(async move |app, cx| {
            // An album is told at once. In a longer pick the first cover shows while the others are being compared.
            let paths = Arc::new(paths);
            let differ = |n: usize| {
                let (paths, latest) = (paths.clone(), latest.clone());
                background.spawn(async move {
                    let some = paths.iter().take(n).map(PathBuf::as_path);
                    covers_differ(some, || latest.load(Ordering::Relaxed) == turn)
                })
            };
            const FEW: usize = 40;
            let mut different = differ(FEW).await;
            if !different {
                let all = paths.clone();
                let still = latest.clone();
                let found = background.spawn(async move {
                    // Going through the list fast, most of the covers on the way are never seen.
                    let wanted = still.load(Ordering::Relaxed) == turn;
                    let found = if wanted { cover(&all[0]) } else { None };
                    found.map_or(Cover::None, |(data, mime)| picture(data, mime))
                });
                let found = found.await;
                app.update(cx, |app, cx| show(app, found, cx)).ok();
                different = paths.len() > FEW && differ(paths.len()).await;
            }
            if different {
                app.update(cx, |app, cx| show(app, Cover::Different, cx)).ok();
            }
        })
        .detach();
        cx.notify();
    }

    /// Changes the cover on show, and lets go of the one before: GPUI would keep it for ever.
    fn set_cover(&mut self, new: Cover, cx: &mut Context<Self>) {
        if let Cover::Picture { small: Some(old), .. } = std::mem::replace(&mut self.panel.cover, new) {
            cx.drop_image(old, None);
        }
        cx.notify();
    }

    /// After a write: the panel follows the files, unless one is typing.
    pub(super) fn refresh_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel.changes(cx).is_empty() {
            self.load_panel(window, cx);
        }
    }

    /// Writes what was typed in the panel, and shows it as written.
    pub(super) fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.commit_values(cx) {
            self.load_panel(window, cx);
        }
    }

    /// The same without touching the panel. Says whether there was something to write.
    pub(super) fn commit_values(&mut self, cx: &mut Context<Self>) -> bool {
        let changes = self.panel.changes(cx);
        if changes.is_empty() {
            return false;
        }
        let set: HashSet<u64> = self.panel.ids.iter().copied().collect();
        let edits: Vec<Edit> = {
            let list = self.list(cx);
            list.rows
                .iter()
                .filter(|r| set.contains(&r.id))
                .map(|r| changes.iter().fold(Edit::new(&r.song.path), |e, (f, v)| e.field(*f, v)))
                .collect()
        };
        // The list shows it at once; if a file refuses, the answer puts back what it holds.
        self.with_list(cx, |l| {
            for r in l.rows.iter_mut().filter(|r| set.contains(&r.id)) {
                set_all(&mut r.song.values, &changes);
            }
        });
        for (f, v) in &changes {
            self.panel.common[*f as usize] = Some(v.clone());
            self.panel.cleared[*f as usize] = false;
        }
        self.send(Job::Tags(edits));
        true
    }

    /// Changes the cover of the picked files.
    fn edit_cover(&mut self, new: CoverEdit, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(window, cx);
        let edits: Vec<Edit> = {
            let list = self.list(cx);
            if list.picked.is_empty() {
                return;
            }
            list.targets()
                .iter()
                .map(|r| {
                    let mut e = Edit::new(&r.song.path);
                    e.cover = Some(new.clone());
                    e
                })
                .collect()
        };
        self.send(Job::Tags(edits));
        cx.notify();
    }

    pub(super) fn on_cover_remove(&mut self, _: &CoverRemove, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_cover(CoverEdit::Remove, window, cx);
    }

    pub(super) fn on_cover_set(&mut self, _: &CoverSet, window: &mut Window, cx: &mut Context<Self>) {
        if self.choosing || self.list(cx).picked.is_empty() {
            return;
        }
        self.choosing = true;
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |app, cx| {
            let answer = answer.await;
            app.update_in(cx, |app, window, cx| {
                app.choosing = false;
                if let Ok(Ok(Some(paths))) = answer
                    && let Some(p) = paths.first()
                {
                    app.cover_from(p, window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn tag_panel(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let l = self.lang();
        let p = pal(cx);
        let n = self.panel.ids.len();
        let title = match n {
            0 => tr(l, "panel_none").to_string(),
            1 => format!("{} {}", files(l, 1), tr(l, "selected_one")),
            n => format!("{} {}", files(l, n), tr(l, "selected")),
        };
        let wide = [Field::Title, Field::Artist, Field::Album, Field::AlbumArtist];
        let wide: Vec<Div> = wide.into_iter().map(|f| self.panel_field(f, cx)).collect();
        let mut side_by_side = |fields: &[Field]| {
            let fields: Vec<Div> = fields
                .iter()
                .map(|f| self.panel_field(*f, cx).flex_1().min_w_0())
                .collect();
            h_flex().flex_shrink_0().gap(u(8.0)).children(fields)
        };
        let two = side_by_side(&[Field::Genre, Field::Composer]);
        let three = side_by_side(&[Field::Year, Field::Track, Field::Disc]);
        let comment = self.panel_field(Field::Comment, cx);
        look::card(p)
            .id("tag-panel")
            .w(u(306.0))
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .child(
                v_flex()
                    .size_full()
                    .px(u(14.0))
                    .py(u(12.0))
                    .gap(u(8.0))
                    .child(text(title, 16.0, p.text).font_weight(FontWeight::MEDIUM))
                    .when(n > 0, |s| {
                        s.children(wide)
                            .child(two)
                            .child(three)
                            .child(comment)
                            .child(self.cover_box(cx))
                    })
                    .overflow_y_scrollbar(),
            )
    }

    fn panel_field(&self, f: Field, cx: &mut Context<Self>) -> Div {
        let l = self.lang();
        let p = pal(cx);
        let i = f as usize;
        let input = &self.panel.inputs[i];
        let mixed = self.panel.common[i].is_none() && !self.panel.cleared[i] && input.read(cx).value().is_empty();
        let name = f.label(l);
        // Where the files differ an empty field means "leave them alone": emptying them takes a click of its own.
        let clear = mixed.then(|| {
            press(
                look::control(("clear", i), gpui_kit::Role::Button, tr(l, "clear_field"), true, p)
                    .size(u(18.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.0))
                    .hover(move |s| s.bg(p.pressed))
                    .child(icon("close", 14.0, p.muted)),
                true,
                Some(tr(l, "clear_field").into()),
                cx.listener(move |app, _, window, cx| {
                    app.panel.cleared[i] = true;
                    let hint = tr(app.lang(), "will_clear");
                    app.panel.inputs[i].update(cx, |s, cx| s.set_placeholder(hint, window, cx));
                    cx.notify();
                }),
            )
        });
        let field = look::field(input, name, p).when_some(clear, |s, c| s.suffix(c));
        labelled(name, field, p).flex_shrink_0()
    }

    /// The cover as wide as the panel, a place to drop another one, and under it the buttons that do the same.
    fn cover_box(&self, cx: &mut Context<Self>) -> Div {
        let l = self.lang();
        let p = pal(cx);
        let round = px(9.0);
        let sign = |name, words| {
            v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap(u(8.0))
                .rounded(round)
                .child(icon(name, 48.0, p.muted))
                .child(text(words, 13.0, p.muted))
        };
        let (view, about, has): (AnyElement, SharedString, bool) = match &self.panel.cover {
            // All of it, whatever its shape: what is cut off here would be missed in the file.
            Cover::Picture { small: None, about, .. } => (
                sign("cover", tr(l, "cover_unseen"))
                    .border_1()
                    .border_color(p.line)
                    .into_any_element(),
                about.clone().into(),
                true,
            ),
            Cover::Picture {
                small: Some(small),
                about,
                ..
            } => (
                img(small.clone())
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .rounded(round)
                    .into_any_element(),
                about.clone().into(),
                true,
            ),
            Cover::Reading => (div().into_any_element(), "".into(), false),
            Cover::None => (
                sign("cover-load", tr(l, "cover_hint"))
                    .border_1()
                    .border_dashed()
                    .border_color(p.edge)
                    .hover(move |s| s.bg(p.hover))
                    .into_any_element(),
                tr(l, "cover_none").into(),
                false,
            ),
            // Showing one of them would say it is the cover of all.
            Cover::Different => (
                sign("covers", tr(l, "covers_differ"))
                    .border_1()
                    .border_color(p.line)
                    .into_any_element(),
                "".into(),
                true,
            ),
        };
        let set = if has { "cover_replace" } else { "cover_add" };
        let empty = matches!(self.panel.cover, Cover::None);
        let dragged = self.drag_pictures && cx.has_active_drag();
        let well = div()
            .id("cover-well")
            .key_context(COVER)
            .track_focus(&self.panel.cover_focus)
            .role(if empty { Role::Button } else { Role::Image })
            .aria_label(if empty { tr(l, "cover_add") } else { tr(l, "cover") })
            .rounded(round)
            .focus(move |s| s.shadow(look::ring(p)))
            .when(empty, |s| {
                s.on_click(cx.listener(|app, _, window, cx| app.on_cover_set(&CoverSet, window, cx)))
            })
            .when(self.panel.has_picture(), |s| {
                s.on_action(cx.listener(|app, _: &Copy, _, cx| app.copy_cover(cx)))
                    .on_action(cx.listener(|app, _: &Cut, window, cx| {
                        app.copy_cover(cx);
                        app.on_cover_remove(&CoverRemove, window, cx);
                    }))
            })
            .relative()
            .w_full()
            .h(u(276.0))
            .flex_shrink_0()
            .child(view)
            .when(dragged, |s| {
                s.child(
                    v_flex()
                        .id("cover-target")
                        .absolute()
                        .inset_0()
                        .items_center()
                        .justify_center()
                        .gap(u(8.0))
                        .rounded(round)
                        .border_2()
                        .border_color(p.accent)
                        .bg(p.dim.opacity(0.7))
                        .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(p.dim))
                        .child(icon("cover-load", 48.0, p.text))
                        .child(text(tr(l, "cover_use"), 13.0, p.text).font_weight(FontWeight::SEMIBOLD)),
                )
            })
            .can_drop(|dragged, _, _| {
                dragged
                    .downcast_ref::<ExternalPaths>()
                    .is_some_and(|paths| look::pictures(paths.paths()))
            })
            .on_drop(cx.listener(|app, paths: &ExternalPaths, window, cx| {
                cx.stop_propagation();
                if let Some(path) = paths.paths().first() {
                    app.cover_from(path, window, cx);
                }
            }))
            .context_menu({
                let (focus, copy) = (self.panel.cover_focus.clone(), self.panel.has_picture());
                move |menu, _, _| {
                    menu.action_context(focus.clone())
                        .menu_with_enable(tr(l, "cut"), Box::new(Cut), copy)
                        .menu_with_enable(tr(l, "copy"), Box::new(Copy), copy)
                        .menu(tr(l, "paste"), Box::new(Paste))
                        .separator()
                        .menu(tr(l, set), Box::new(CoverSet))
                        .menu_with_enable(tr(l, "cover_delete"), Box::new(CoverRemove), has)
                }
            });
        v_flex()
            .flex_shrink_0()
            .gap(u(8.0))
            .child(
                h_flex()
                    .justify_between()
                    .child(text(tr(l, "cover"), 12.5, p.muted))
                    .child(text(about, 12.5, p.muted)),
            )
            .child(well)
            .child(
                h_flex()
                    .gap(u(8.0))
                    .child(div().flex_1().child(press(
                        look::button("cover-set", tr(l, set), Kind::Soft, true, p),
                        true,
                        None,
                        cx.listener(|app, _, window, cx| app.on_cover_set(&CoverSet, window, cx)),
                    )))
                    .when(has, |s| {
                        s.child(div().flex_1().child(press(
                            look::button("cover-remove", tr(l, "cover_delete"), Kind::Soft, true, p),
                            true,
                            None,
                            cx.listener(|app, _, window, cx| app.on_cover_remove(&CoverRemove, window, cx)),
                        )))
                    }),
            )
    }

    /// Puts the picture in this file on the picked songs.
    pub(super) fn cover_from(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        match std::fs::read(path) {
            Ok(data) => self.cover_data(data, window, cx),
            Err(_) => self.refuse_cover("err_unreadable", cx),
        }
    }

    pub(super) fn cover_data(&mut self, data: Vec<u8>, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        if self.list(cx).picked.is_empty() {
            self.refuse_cover("cover_pick", cx);
        } else if picture_size(&data).is_none() {
            self.refuse_cover("cover_kind", cx);
        } else {
            self.edit_cover(CoverEdit::Front(Arc::new(data)), window, cx);
        }
    }

    fn refuse_cover(&mut self, why: &'static str, cx: &mut Context<Self>) {
        self.status = Some(Status {
            bad: true,
            ..Status::plain(tr(self.lang(), why))
        });
        cx.notify();
    }

    fn copy_cover(&self, cx: &mut Context<Self>) {
        if let Cover::Picture { data, mime, .. } = &self.panel.cover
            && let Some(image) = image_of(data.clone(), mime)
        {
            cx.write_to_clipboard(ClipboardItem::new_image(&image));
        }
    }
}

fn set_all(values: &mut Values, changes: &[(Field, String)]) {
    for (f, v) in changes {
        values.set(*f, v.clone());
    }
}

/// The picture as it is, for the clipboard.
fn image_of(data: Vec<u8>, mime: &str) -> Option<Image> {
    let format = match (mime, data.as_slice()) {
        ("image/png", _) | (_, [0x89, b'P', ..]) => ImageFormat::Png,
        ("image/jpeg" | "image/jpg", _) | (_, [0xff, 0xd8, ..]) => ImageFormat::Jpeg,
        ("image/gif", _) => ImageFormat::Gif,
        ("image/bmp", _) => ImageFormat::Bmp,
        ("image/tiff", _) => ImageFormat::Tiff,
        ("image/webp", _) | (_, [b'R', b'I', b'F', b'F', ..]) => ImageFormat::Webp,
        _ => return None,
    };
    Some(Image::from_bytes(format, data))
}

/// The picture ready to be drawn, small. Takes a while with a big one: not for the thread of the window.
pub(super) fn shown(data: &[u8]) -> Option<Arc<RenderImage>> {
    // Twice as wide as the panel at 200%, for the screens with small pixels.
    let mut picture = bollino::picture::preview(data, 1104)?;
    // GPUI wants blue first.
    for pixel in picture.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(picture)])))
}

fn picture(data: Vec<u8>, mime: String) -> Cover {
    let about = picture_size(&data)
        .map(|(w, h)| format!("{w} × {h}"))
        .unwrap_or_default();
    Cover::Picture {
        small: shown(&data),
        data,
        mime,
        about,
    }
}
