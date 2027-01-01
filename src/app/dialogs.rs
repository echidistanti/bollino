//! The frame every dialog has, and the small ones: extended tags, settings, shortcuts, what went wrong, about.

use super::actions::{self, DIALOG};
use super::batch::Op;
use super::{App, Job};
use crate::assets::MARK;
use crate::look::{self, Kind, Pal, checkbox, icon, labelled, pal, press, segmented, text, u};
use bollino::i18n::{Lang, tr};
use bollino::musicbrainz::Source;
use bollino::tags::{Edit, SEPARATOR, extended, key_from_name, known_keys};
use bollino::theme::Mode;
use gpui_kit::component::input::InputState;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{FocusTrapElement as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, Entity, FontWeight, MouseButton, SharedString, Window, black, div, img, px};

pub enum Dialog {
    Batch(Op),
    Online,
    Extended(Sheet),
    Settings,
    Shortcuts,
    Errors,
    About,
}

/// All the fields of the picked files, to write in.
pub struct Sheet {
    files: Vec<std::path::PathBuf>,
    lines: Vec<Line>,
    /// What can still be added.
    keys: Vec<String>,
}

struct Line {
    key: String,
    /// `None` where the files differ.
    old: Option<String>,
    input: Entity<InputState>,
}

/// The name of a key: the one the rest of the window uses, or its own with spaces.
fn key_label(l: Lang, key: &str) -> String {
    let known = match key {
        "TrackTitle" => "title",
        "TrackArtist" => "artist",
        "AlbumTitle" => "album",
        "AlbumArtist" => "albumartist",
        "RecordingDate" => "year",
        "TrackNumber" => "track",
        "TrackTotal" => "k_track_total",
        "DiscNumber" => "discnumber",
        "DiscTotal" => "k_disc_total",
        "Genre" => "genre",
        "Composer" => "composer",
        "Comment" => "comment",
        "Label" => "k_label",
        "Publisher" => "k_publisher",
        "Conductor" => "k_conductor",
        "Lyricist" => "k_lyricist",
        "Lyrics" | "UnsyncLyrics" => "k_lyrics",
        "CopyrightMessage" => "k_copyright",
        "EncoderSettings" => "k_encoder_settings",
        "EncoderSoftware" => "k_encoder_software",
        "EncodedBy" => "k_encoded_by",
        "Isrc" => return "ISRC".into(),
        "Bpm" | "IntegerBpm" => return "BPM".into(),
        key => return spaced(key),
    };
    tr(l, known).to_string()
}

/// "AlbumArtistSortOrder" becomes "Album Artist Sort Order".
fn spaced(key: &str) -> String {
    let mut out = String::new();
    let mut last = ' ';
    for c in key.chars() {
        if c.is_uppercase() && last.is_lowercase() {
            out.push(' ');
        }
        out.push(c);
        last = c;
    }
    out
}

impl App {
    pub(super) fn show(&mut self, d: Dialog, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = Some(d);
        self.dialog_focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.take().is_some() {
            // Whoever is still asking a busy service can stop.
            self.finder.turn();
            self.release_focus(window, cx);
            cx.notify();
        }
    }

    /// Enter in a dialog: its main button.
    pub(super) fn on_confirm(&mut self, _: &actions::Confirm, window: &mut Window, cx: &mut Context<Self>) {
        match &self.dialog {
            Some(Dialog::Batch(_)) => self.apply_batch(window, cx),
            Some(Dialog::Online) => self.search_online(cx),
            Some(Dialog::Extended(_)) => self.apply_extended(window, cx),
            Some(_) => self.dismiss(window, cx),
            None => {}
        }
    }

    pub(super) fn dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = pal(cx);
        let l = self.lang();
        Some(match self.dialog.as_ref()? {
            Dialog::Batch(op) => {
                let op = *op;
                self.batch_dialog(op, cx)
            }
            Dialog::Online => self.online_dialog(cx),
            Dialog::Extended(_) => self.extended_dialog(cx),
            Dialog::Settings => self.settings_dialog(cx),
            Dialog::Shortcuts => {
                let rows = actions::shortcuts().into_iter().map(|(key, keys)| {
                    h_flex()
                        .h(u(28.0))
                        .justify_between()
                        .child(text(tr(l, key).trim_end_matches('…'), 13.0, p.text))
                        .child(text(keys, 13.0, p.muted))
                });
                let body = v_flex().px(u(20.0)).children(rows);
                self.small(tr(l, "shortcuts"), body, cx)
            }
            Dialog::Errors => {
                let errors = self.status.as_ref().map(|s| s.errors.as_slice()).unwrap_or_default();
                let rows = errors.iter().map(|(path, e)| {
                    v_flex()
                        .py(u(6.0))
                        .gap(u(2.0))
                        .border_b_1()
                        .border_color(p.line)
                        .child(text(path.to_string_lossy().into_owned(), 13.0, p.text))
                        .child(look::warning(e.text(l), 12.0, p))
                });
                let body = div()
                    .h(u(320.0))
                    .child(v_flex().px(u(20.0)).children(rows).overflow_y_scrollbar());
                self.small(tr(l, "errors_title"), body, cx)
            }
            Dialog::About => {
                let body = v_flex()
                    .items_center()
                    .gap(u(6.0))
                    .px(u(20.0))
                    .child(img(SharedString::from(MARK)).size(u(64.0)))
                    .child(text("Bollino", 18.0, p.text).font_weight(FontWeight::SEMIBOLD))
                    .child(text(
                        format!("{} {}", tr(l, "about_body"), env!("CARGO_PKG_VERSION")),
                        13.0,
                        p.muted,
                    ))
                    .child(text("MIT · echidistanti", 12.0, p.muted));
                self.small("", body, cx)
            }
        })
    }

    /// The window dims and the dialog stands in the middle of it.
    pub(super) fn veil(&self, panel: Div, cx: &mut Context<Self>) -> AnyElement {
        let p = pal(cx);
        div()
            .id("veil")
            .absolute()
            .inset_0()
            .occlude()
            .p(u(24.0))
            .flex()
            .items_center()
            .justify_center()
            .bg(black().opacity(0.45))
            .child(
                panel
                    .key_context(DIALOG)
                    .rounded(px(14.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(p.line)
                    .bg(p.list)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .focus_trap("dialog", &self.dialog_focus),
            )
            .into_any_element()
    }

    pub(super) fn dialog_title(&self, title: impl Into<SharedString>, p: Pal) -> Div {
        div()
            .flex_shrink_0()
            .px(u(20.0))
            .pt(u(18.0))
            .pb(u(12.0))
            .child(text(title, 16.0, p.text).font_weight(FontWeight::SEMIBOLD))
    }

    /// The foot of a dialog that can be given up. The caller adds the main button, which goes last.
    pub(super) fn dialog_foot(&self, cx: &mut Context<Self>) -> Div {
        let p = pal(cx);
        foot(p).child(press(
            look::button("cancel", tr(self.lang(), "cancel"), Kind::Soft, true, p),
            true,
            None,
            cx.listener(|app, _, window, cx| app.dismiss(window, cx)),
        ))
    }

    /// A dialog that only shows something.
    fn small(&self, title: &'static str, body: Div, cx: &mut Context<Self>) -> AnyElement {
        let p = pal(cx);
        let panel = v_flex()
            .w(u(480.0))
            .max_h_full()
            .child(self.dialog_title(title, p))
            .child(body)
            .child(foot(p).border_t_0().child(press(
                look::button("done", tr(self.lang(), "done"), Kind::Primary, true, p),
                true,
                None,
                cx.listener(|app, _, window, cx| app.dismiss(window, cx)),
            )));
        self.veil(panel, cx)
    }

    fn settings_dialog(&self, cx: &mut Context<Self>) -> AnyElement {
        let l = self.lang();
        let p = pal(cx);
        let langs = [None, Some(Lang::It), Some(Lang::En)];
        let now = langs.iter().position(|x| *x == self.config.lang).unwrap_or(0);
        let app = cx.entity().downgrade();
        let choice = segmented(
            "language",
            &[tr(l, "lang_system"), "Italiano", "English"],
            now,
            p,
            move |n, window, cx| {
                app.update(cx, |app, cx| {
                    app.config.lang = langs[n];
                    app.config.save();
                    let l = app.lang();
                    app.with_list(cx, |list| list.lang = l);
                    app.filter
                        .update(cx, |f, cx| f.set_placeholder(tr(l, "find"), window, cx));
                    app.refresh_panel(window, cx);
                })
                .ok();
            },
        );
        let app = cx.entity().downgrade();
        let mode = segmented(
            "mode",
            &[tr(l, "lang_system"), tr(l, "mode_light"), tr(l, "mode_dark")],
            Mode::ALL.iter().position(|m| *m == self.config.mode).unwrap_or(0),
            p,
            move |n, _, cx| {
                app.update(cx, |app, cx| {
                    app.config.mode = Mode::ALL[n];
                    app.dress(cx);
                })
                .ok();
            },
        );
        let app = cx.entity().downgrade();
        let names = tr(l, "accents").split(' ');
        let accent = look::swatches("accent", names, self.config.accent, p, move |accent, _, cx| {
            app.update(cx, |app, cx| {
                app.config.accent = accent;
                app.dress(cx);
            })
            .ok();
        });
        let app = cx.entity().downgrade();
        let source = segmented(
            "source",
            &Source::ALL.map(Source::name),
            Source::ALL.iter().position(|s| *s == self.config.source).unwrap_or(0),
            p,
            move |n, _, cx| {
                app.update(cx, |app, cx| {
                    app.config.source = Source::ALL[n];
                    app.config.save();
                    cx.notify();
                })
                .ok();
            },
        );
        let body = v_flex()
            .px(u(20.0))
            .gap(u(16.0))
            .child(labelled(tr(l, "language"), h_flex().child(choice), p))
            .child(labelled(tr(l, "mode"), h_flex().child(mode), p))
            .child(labelled(tr(l, "accent"), accent, p))
            .child(
                v_flex()
                    .gap(u(5.0))
                    .child(labelled(tr(l, "source"), h_flex().child(source), p))
                    .child(text(tr(l, "source_help"), 12.0, p.muted)),
            )
            .child(
                v_flex()
                    .gap(u(2.0))
                    .items_start()
                    .child(press(
                        checkbox("id3v23", tr(l, "id3v23"), self.config.id3v23, p),
                        true,
                        None,
                        cx.listener(|app, _, _, cx| {
                            app.set_id3v23(!app.config.id3v23);
                            cx.notify();
                        }),
                    ))
                    .child(text(tr(l, "id3v23_help"), 12.0, p.muted).pl(u(25.0))),
            );
        self.small(tr(l, "settings_title"), body, cx)
    }

    // Extended tags.

    pub(super) fn open_extended(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() || self.list(cx).picked.is_empty() {
            return;
        }
        // What the panel holds has to be in the files before they are read here.
        self.commit(window, cx);
        if self.jobs > 0 {
            // The answer is a moment away: try again then.
            cx.spawn_in(window, async move |app, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(80))
                    .await;
                app.update_in(cx, |app, window, cx| app.open_extended(window, cx)).ok();
            })
            .detach();
            return;
        }
        let files: Vec<_> = self.list(cx).targets().iter().map(|r| r.song.path.clone()).collect();
        let work = cx.background_executor().spawn({
            let files = files.clone();
            async move {
                let all: Vec<_> = files.iter().map(|f| extended(f).unwrap_or_default()).collect();
                let keys = files.first().map(|f| known_keys(f)).unwrap_or_default();
                (all, keys)
            }
        });
        cx.spawn_in(window, async move |app, cx| {
            let (all, keys) = work.await;
            app.update_in(cx, |app, window, cx| {
                if app.dialog.is_some() {
                    return;
                }
                let l = app.lang();
                let mut names: Vec<String> = Vec::new();
                for (k, _) in all.iter().flatten() {
                    if !names.contains(k) {
                        names.push(k.clone());
                    }
                }
                let lines = names
                    .into_iter()
                    .map(|key| {
                        let mut values = all
                            .iter()
                            .map(|f| f.iter().find(|(k, _)| *k == key).map_or("", |(_, v)| v.as_str()));
                        let first = values.next().unwrap_or("");
                        let old = values.all(|v| v == first).then(|| first.to_string());
                        let hint = if old.is_none() { tr(l, "mixed") } else { "" };
                        let value = old.clone().unwrap_or_default();
                        let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint).default_value(value));
                        Line { key, old, input }
                    })
                    .collect::<Vec<_>>();
                let keys = keys
                    .into_iter()
                    .filter(|k| lines.iter().all(|line| line.key != *k))
                    .collect();
                app.show(Dialog::Extended(Sheet { files, lines, keys }), window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn apply_extended(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Extended(sheet)) = &self.dialog else {
            return;
        };
        let sets: Vec<_> = sheet
            .lines
            .iter()
            .filter_map(|line| {
                let typed = line.input.read(cx).value().trim().to_string();
                let same = match &line.old {
                    Some(old) => *old == typed,
                    None => typed.is_empty(),
                };
                if same {
                    return None;
                }
                let values = typed.split(SEPARATOR).map(str::trim).filter(|v| !v.is_empty());
                Some((key_from_name(&line.key)?, values.map(String::from).collect::<Vec<_>>()))
            })
            .collect();
        if !sets.is_empty() {
            let edits = sheet
                .files
                .iter()
                .map(|f| Edit {
                    sets: sets.clone(),
                    ..Edit::new(f)
                })
                .collect();
            self.send(Job::Tags(edits));
        }
        self.dismiss(window, cx);
    }

    fn extended_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let l = self.lang();
        let p = pal(cx);
        let app = cx.entity().downgrade();
        let Some(Dialog::Extended(sheet)) = &self.dialog else {
            return div().into_any_element();
        };
        let lines = sheet.lines.iter().enumerate().map(|(i, line)| {
            h_flex()
                .gap(u(10.0))
                .child(
                    text(key_label(l, &line.key), 13.0, p.muted)
                        .w(u(200.0))
                        .flex_shrink_0()
                        .truncate(),
                )
                .child(look::field(&line.input, key_label(l, &line.key), p).flex_1())
                .child(press(
                    look::control(("drop-line", i), gpui_kit::Role::Button, tr(l, "cover_delete"), true, p)
                        .size(u(26.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .hover(move |s| s.bg(p.hover))
                        .child(icon("remove", 16.0, p.muted)),
                    true,
                    Some(tr(l, "cover_delete").into()),
                    cx.listener(move |app, _, window, cx| {
                        if let Some(Dialog::Extended(s)) = &mut app.dialog
                            && let Some(line) = s.lines.get_mut(i)
                        {
                            // Something other than empty, or a field that differs would be left alone.
                            line.old = Some("\u{0}".into());
                            let hint = tr(app.config.language(), "will_clear");
                            line.input.update(cx, |s, cx| {
                                s.set_value("", window, cx);
                                s.set_placeholder(hint, window, cx);
                            });
                        }
                        cx.notify();
                    }),
                ))
        });
        let keys = sheet.keys.clone();
        let add = look::opener("add-field", tr(l, "add_field"), p)
            .child(text(tr(l, "add_field"), 13.0, p.text))
            .dropdown_menu(move |menu, _, _| {
                keys.iter().fold(menu.max_h(px(320.0)).scrollable(true), |menu, key| {
                    let (app, key) = (app.clone(), key.clone());
                    menu.item(PopupMenuItem::new(key_label(l, &key)).on_click(move |_, window, cx| {
                        app.update(cx, |app, cx| {
                            let input = cx.new(|cx| InputState::new(window, cx));
                            if let Some(Dialog::Extended(s)) = &mut app.dialog {
                                s.keys.retain(|k| *k != key);
                                s.lines.push(Line {
                                    key: key.clone(),
                                    old: Some(String::new()),
                                    input: input.clone(),
                                });
                            }
                            input.update(cx, |i, cx| i.focus(window, cx));
                            cx.notify();
                        })
                        .ok();
                    }))
                })
            });
        let empty = sheet.lines.is_empty();
        let body = v_flex()
            .px(u(20.0))
            .py(u(4.0))
            .gap(u(6.0))
            .children(lines)
            .when(empty, |s| s.child(text(tr(l, "no_fields"), 13.0, p.muted)))
            .overflow_y_scrollbar();
        let panel = v_flex()
            .w(u(720.0))
            .max_w_full()
            .h(u(600.0))
            .max_h_full()
            .child(self.dialog_title(tr(l, "extended_title"), p))
            .child(div().flex_1().min_h_0().child(body))
            .child(h_flex().border_t_1().border_color(p.line).pl(u(20.0)).child(add).child(
                self.dialog_foot(cx).border_t_0().flex_1().child(press(
                    look::button("apply", tr(l, "save"), Kind::Primary, true, p),
                    true,
                    None,
                    cx.listener(|app, _, window, cx| app.apply_extended(window, cx)),
                )),
            ));
        self.veil(panel, cx)
    }
}

/// The row of buttons at the bottom of a dialog.
fn foot(p: Pal) -> Div {
    h_flex()
        .flex_shrink_0()
        .justify_end()
        .gap(u(10.0))
        .px(u(20.0))
        .py(u(14.0))
        .border_t_1()
        .border_color(p.line)
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_with_spaces() {
        assert_eq!(super::spaced("AlbumArtistSortOrder"), "Album Artist Sort Order");
        assert_eq!(super::spaced("Isrc"), "Isrc");
    }
}
