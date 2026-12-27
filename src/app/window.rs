//! The window itself: title bar with the menus, toolbar, panel, list and the line at the foot.

use super::actions::*;
use super::batch::Op;
use super::dialogs::Dialog;
use super::{App, Job};
use crate::assets::MARK;
use crate::look::{self, Caption, Kind, caption_button, icon, pal, press, text, u};
use bollino::history;
use bollino::i18n::{Lang, files, tr};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Paste;
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::table::DataTable;
use gpui_kit::component::{Sizable as _, Size, TitleBar, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    Action, AnyElement, Context, Decorations, Div, DragMoveEvent, ExternalPaths, FontWeight, MouseButton, Role,
    SharedString, Window, div, img, px,
};

const SITE: &str = "https://github.com/echidistanti/bollino";

type Go = fn(&mut App, &mut Window, &mut Context<App>);
/// A button of the toolbar: its icon, its label, whether it is on, the command it stands for and what it does.
type Tool = (&'static str, &'static str, bool, &'static str, Go);

/// The size of the names on the toolbar, and how wide a button without its name is.
const TOOL_TEXT: f32 = 14.5;
const TOOL_ALONE: f32 = 40.0;

/// What a command does and its keys, for the tooltip of its button.
fn hint(l: Lang, command: &str) -> Option<SharedString> {
    let (name, keys) = shortcuts().into_iter().find(|(k, _)| *k == command)?;
    Some(format!("{} ({keys})", tr(l, name).trim_end_matches('…')).into())
}

impl Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        cx.defer_in(window, |app, window, cx| app.look_around(window, cx));
        let p = pal(cx);
        let l = self.lang();
        let empty = self.list(cx).rows.is_empty();
        let title = self.title(window, cx);
        let toolbar = self.config.show_toolbar.then(|| self.toolbar(window, cx));
        let body = if empty && self.load.is_none() {
            self.empty(cx)
        } else {
            let panel = self.config.show_panel.then(|| self.tag_panel(cx).into_any_element());
            let table = DataTable::new(&self.table)
                .accessibility_label(tr(l, "list_name"))
                .bordered(false)
                .with_size(Size::Size(px(34.0 * self.zoom)));
            h_flex()
                .items_stretch()
                .size_full()
                .p(u(16.0))
                .gap(u(12.0))
                .children(panel)
                .child(
                    look::card(p)
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .p(u(6.0))
                        .overflow_hidden()
                        .child(table),
                )
                .into_any_element()
        };
        let foot = self.foot(window, cx);
        let dialog = self.dialog(cx);
        let height = look::line_height(cx);
        let root = div()
            .id("window")
            .key_context(WINDOW)
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(p.bg)
            .text_color(p.text)
            .text_size(u(13.0))
            .line_height(height)
            .on_action(cx.listener(|app, _: &OpenFolder, window, cx| app.choose(true, window, cx)))
            .on_action(cx.listener(|app, _: &OpenFiles, window, cx| app.choose(false, window, cx)))
            .on_action(cx.listener(|app, _: &Paste, window, cx| app.paste(window, cx)))
            .on_action(cx.listener(|app, _: &Save, window, cx| app.commit(window, cx)))
            .on_action(cx.listener(|app, _: &Reload, window, cx| {
                if app.dialog.is_none() {
                    app.reload(window, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &Play, _, cx| app.play(cx)))
            .on_action(cx.listener(|app, _: &Reveal, _, cx| {
                if let Some(path) = app.first_picked(cx) {
                    cx.reveal_path(&path);
                }
            }))
            .on_action(cx.listener(Self::on_remove))
            .on_action(cx.listener(Self::on_clear_list))
            .on_action(cx.listener(|app, _: &Settings, window, cx| app.show_if_free(Dialog::Settings, window, cx)))
            .on_action(cx.listener(|app, _: &Shortcuts, window, cx| app.show_if_free(Dialog::Shortcuts, window, cx)))
            .on_action(cx.listener(|app, _: &About, window, cx| app.show_if_free(Dialog::About, window, cx)))
            .on_action(cx.listener(|_, _: &Website, _, cx| cx.open_url(SITE)))
            .on_action(cx.listener(|app, _: &Quit, window, cx| app.close(window, cx)))
            .on_action(cx.listener(|app, _: &Undo, window, cx| app.go_back(window, cx)))
            .on_action(cx.listener(|app, _: &Redo, window, cx| {
                app.commit(window, cx);
                if app.dialog.is_none() && app.redo.is_some() && app.jobs == 0 {
                    app.send(Job::Redo);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|app, _: &SelectAllFiles, _, cx| {
                if app.dialog.is_none() {
                    app.table.update(cx, |t, cx| {
                        let n = t.delegate().shown.len();
                        t.set_selected_rows(0..n, cx);
                    });
                }
            }))
            .on_action(cx.listener(|app, _: &Find, window, cx| {
                if app.dialog.is_none() {
                    app.config.show_toolbar = true;
                    app.filter.update(cx, |f, cx| f.focus(window, cx));
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|app, _: &TogglePanel, window, cx| {
                app.commit(window, cx);
                app.config.show_panel = !app.config.show_panel;
                cx.notify();
            }))
            .on_action(cx.listener(|app, _: &ToggleToolbar, _, cx| {
                app.config.show_toolbar = !app.config.show_toolbar;
                cx.notify();
            }))
            .on_action(cx.listener(Self::on_toggle_column))
            .on_action(|_: &FullScreen, window, _| window.toggle_fullscreen())
            .on_action(cx.listener(|app, _: &ZoomIn, _, cx| app.set_zoom(app.zoom + 0.1, cx)))
            .on_action(cx.listener(|app, _: &ZoomOut, _, cx| app.set_zoom(app.zoom - 0.1, cx)))
            .on_action(cx.listener(|app, _: &ZoomReset, _, cx| app.set_zoom(1.0, cx)))
            .on_action(cx.listener(|app, _: &Extended, window, cx| app.open_extended(window, cx)))
            .on_action(cx.listener(Self::on_cover_set))
            .on_action(cx.listener(Self::on_cover_remove))
            .on_action(cx.listener(Self::on_clear_tags))
            .on_action(cx.listener(|app, _: &Online, window, cx| app.open_online(window, cx)))
            .on_action(cx.listener(|app, _: &Rename, window, cx| app.open_batch(Op::Rename, window, cx)))
            .on_action(cx.listener(|app, _: &FromName, window, cx| app.open_batch(Op::FromName, window, cx)))
            .on_action(cx.listener(|app, _: &Replace, window, cx| app.open_batch(Op::Replace, window, cx)))
            .on_action(cx.listener(|app, _: &ChangeCase, window, cx| app.open_batch(Op::Case, window, cx)))
            .on_action(cx.listener(|app, _: &Number, window, cx| app.open_batch(Op::Number, window, cx)))
            .on_action(cx.listener(|app, _: &Dismiss, window, cx| {
                if app.dialog.is_some() {
                    app.dismiss(window, cx);
                } else {
                    app.release_focus(window, cx);
                }
            }))
            .on_action(cx.listener(Self::on_confirm))
            .on_action(cx.listener(|_, _: &Hide, _, cx| cx.hide()))
            .on_action(cx.listener(|_, _: &HideOthers, _, cx| cx.hide_other_apps()))
            .on_action(cx.listener(|_, _: &ShowAll, _, cx| cx.unhide_other_apps()))
            .child(title)
            .children(toolbar)
            .child(div().flex_1().min_h_0().w_full().child(body))
            .child(foot)
            .children(dialog)
            .on_drag_move(cx.listener(|app, e: &DragMoveEvent<ExternalPaths>, _, cx| {
                let pictures = look::pictures(e.drag(cx).paths());
                if app.drag_pictures != pictures {
                    app.drag_pictures = pictures;
                    cx.notify();
                }
            }))
            .when(!self.drag_pictures, |s| s.child(look::drop_cover(tr(l, "drop"), p)));
        let app = cx.entity().downgrade();
        look::drop_zone(root, move |paths, window, cx| {
            app.update(cx, |app, cx| app.dropped(paths, window, cx)).ok();
        })
    }
}

/// The command of the menus that a button of the toolbar stands for.
fn tool_action(command: &str) -> Box<dyn Action> {
    match command {
        "open_folder" => Box::new(OpenFolder),
        "rename" => Box::new(Rename),
        "from_name" => Box::new(FromName),
        "replace" => Box::new(Replace),
        "case" => Box::new(ChangeCase),
        "number" => Box::new(Number),
        _ => Box::new(Online),
    }
}

impl App {
    fn show_if_free(&mut self, d: Dialog, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none() {
            self.show(d, window, cx);
        }
    }

    /// Undo. What is still in the panel is written first, so it becomes the thing that is undone.
    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(window, cx);
        if self.dialog.is_none() && (self.undo.is_some() || self.jobs > 0) {
            self.send(Job::Undo);
            cx.notify();
        }
    }

    fn on_remove(&mut self, _: &RemoveFromList, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() || self.list(cx).picked.is_empty() {
            return;
        }
        self.commit(window, cx);
        let ids = self.list(cx).picked.clone();
        self.table.update(cx, |t, cx| t.clear_selection(cx));
        self.with_list(cx, |l| l.remove(&ids));
        self.load_panel(window, cx);
    }

    fn on_clear_list(&mut self, _: &ClearList, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        self.commit(window, cx);
        if let Some(load) = self.load.take() {
            load.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.waiting.clear();
        self.table.update(cx, |t, cx| t.clear_selection(cx));
        self.with_list(cx, |l| l.clear());
        self.status = None;
        self.load_panel(window, cx);
    }

    /// Empties every field Bollino knows, and the cover, in the picked files. It can be undone.
    fn on_clear_tags(&mut self, _: &ClearTags, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() || self.list(cx).picked.is_empty() {
            return;
        }
        self.commit(window, cx);
        let edits = self
            .list(cx)
            .targets()
            .iter()
            .map(|r| bollino::tags::blank(&r.song.path))
            .collect();
        self.send(Job::Tags(edits));
        cx.notify();
    }

    fn on_toggle_column(&mut self, a: &ToggleColumn, _: &mut Window, cx: &mut Context<Self>) {
        let columns = &mut self.config.columns;
        match columns.iter().position(|c| *c == a.key.as_ref()) {
            Some(i) => {
                columns.remove(i);
            }
            None => columns.push(a.key.to_string()),
        }
        let columns = columns.clone();
        self.config.save();
        self.with_list(cx, |l| l.columns = columns);
    }

    fn title(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let l = self.lang();
        let p = pal(cx);
        let mac = cfg!(target_os = "macos");
        // Where the desktop draws the frame itself, its buttons are there already.
        let ours = cfg!(windows)
            || (cfg!(target_os = "linux") && matches!(window.window_decorations(), Decorations::Client { .. }));
        let (size_icon, size_name) = if window.is_maximized() || window.is_fullscreen() {
            (Caption::Restore, "restore")
        } else {
            (Caption::Maximize, "maximize")
        };
        let app = cx.entity().downgrade();
        let menu = h_flex()
            .h_full()
            .min_w_0()
            .pl(u(5.0))
            .gap(u(7.0))
            .child(img(SharedString::from(MARK)).size(u(16.0)).flex_shrink_0())
            .child(text("Bollino", 13.0, p.muted).flex_shrink_0())
            // The menus take the click for themselves, or it would move the window. macOS has them at the top of the screen.
            .when(!mac, |s| {
                s.child(div().h(u(28.0)).w(u(380.0)).ml(u(5.0)).child(self.menu.clone()))
            });
        let buttons = h_flex()
            .h_full()
            .justify_end()
            .child(caption_button(
                "minimize",
                Caption::Minimize,
                tr(l, "minimize").into(),
                p,
                |window, _| {
                    window.minimize_window();
                },
            ))
            .child(caption_button(
                "maximize",
                size_icon,
                tr(l, size_name).into(),
                p,
                |window, _| {
                    if window.is_fullscreen() {
                        window.toggle_fullscreen();
                    } else {
                        window.zoom_window();
                    }
                },
            ))
            .child(caption_button(
                "close",
                Caption::Close,
                tr(l, "close").into(),
                p,
                move |window, cx| {
                    app.update(cx, |app, cx| app.close(window, cx)).ok();
                },
            ));
        div().flex_shrink_0().child(
            TitleBar::new()
                .window_controls(false)
                .bg(p.title)
                .border_color(p.title)
                .h(u(34.0))
                .child(
                    h_flex()
                        .size_full()
                        .justify_between()
                        .child(menu)
                        .when(ours, |s| s.child(buttons)),
                ),
        )
    }

    /// How wide the window is as it is seen.
    fn room(&self, window: &Window) -> f32 {
        let framed = matches!(window.window_decorations(), Decorations::Client { .. })
            && !window.is_maximized()
            && !window.is_fullscreen();
        f32::from(window.viewport_size().width) - if framed { look::SHADOW } else { 0.0 }
    }

    /// Whether the buttons have room for their names, which ones have no room at all, the least used first, and how wide
    /// the filter is. `tools` has the name and the label of each button.
    fn squeeze(
        &self,
        tools: &[(&'static str, &'static str)],
        window: &Window,
        cx: &Context<Self>,
    ) -> (bool, Vec<&'static str>, f32) {
        const LEAST_USED: [&str; 6] = ["number", "case", "replace", "from-name", "online", "rename"];
        const GAP: f32 = 8.0;
        let k = self.zoom;
        let room = self.room(window);
        let named: Vec<f32> = tools
            .iter()
            .map(|(_, label)| look::width_of(*label, TOOL_TEXT, window, cx) + 50.0 * k)
            .collect();
        let needed = |names: bool, hidden: usize, filter: f32| {
            let shown = tools.len() - hidden;
            let buttons = if names {
                named.iter().sum::<f32>()
            } else {
                TOOL_ALONE * k * (shown + usize::from(hidden > 0)) as f32
            };
            // The edges, the line after the first button, the filter, and the room between one thing and the next.
            let between = GAP * (shown + 2 + usize::from(hidden > 0)) as f32;
            buttons + (32.0 + 9.0 + filter + between) * k + 2.0
        };
        for (names, filter) in [(true, 190.0), (true, 150.0), (false, 190.0), (false, 150.0)] {
            if needed(names, 0, filter) <= room {
                return (names, Vec::new(), filter);
            }
        }
        let n = (1..LEAST_USED.len())
            .find(|n| needed(false, *n, 150.0) <= room)
            .unwrap_or(LEAST_USED.len());
        (false, LEAST_USED[..n].to_vec(), 150.0)
    }

    fn toolbar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let l = self.lang();
        let p = pal(cx);
        let any = !self.list(cx).rows.is_empty();
        let tools: [Tool; 7] = [
            ("open", "tool_open", true, "open_folder", |a, w, cx| {
                a.choose(true, w, cx)
            }),
            ("rename", "tool_rename", any, "rename", |a, w, cx| {
                a.open_batch(Op::Rename, w, cx)
            }),
            ("from-name", "tool_from_name", any, "from_name", |a, w, cx| {
                a.open_batch(Op::FromName, w, cx)
            }),
            ("replace", "tool_replace", any, "replace", |a, w, cx| {
                a.open_batch(Op::Replace, w, cx)
            }),
            ("case", "tool_case", any, "case", |a, w, cx| {
                a.open_batch(Op::Case, w, cx)
            }),
            ("number", "tool_number", any, "number", |a, w, cx| {
                a.open_batch(Op::Number, w, cx)
            }),
            ("online", "tool_online", any, "online", |a, w, cx| a.open_online(w, cx)),
        ];
        let (names, hidden, filter) = self.squeeze(&tools.map(|t| (t.0, tr(l, t.1))), window, cx);
        let (out, shown): (Vec<Tool>, Vec<Tool>) = tools.into_iter().partition(|t| hidden.contains(&t.0));
        let more: Vec<(&'static str, bool)> = out.iter().map(|t| (t.3, t.2)).collect();
        let mut buttons: Vec<AnyElement> = shown
            .into_iter()
            .map(|(name, label, on, command, go)| {
                let label = tr(l, label);
                press(
                    look::control(name, Role::Button, label, on, p)
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .gap(u(7.0))
                        .h(u(34.0))
                        .rounded_full()
                        .bg(p.soft)
                        .when(on, |s| {
                            s.hover(move |s| s.bg(p.soft_hover)).active(move |s| s.bg(p.pressed))
                        })
                        .child(icon(name, 18.0, p.text))
                        .map(|s| {
                            if names {
                                s.pl(u(11.0))
                                    .pr(u(14.0))
                                    .child(text(label, TOOL_TEXT, p.text).whitespace_nowrap())
                            } else {
                                s.w(u(TOOL_ALONE))
                            }
                        }),
                    on,
                    // Without its name on it, a button has to tell it.
                    hint(l, command).or((!names).then(|| label.into())),
                    cx.listener(move |app, _, window, cx| go(app, window, cx)),
                )
            })
            .collect();
        let line = div().flex_shrink_0().w(px(1.0)).h(u(22.0)).mx(u(4.0)).bg(p.line);
        buttons.insert(1, line.into_any_element());
        h_flex()
            .id("toolbar")
            .role(Role::Toolbar)
            .aria_label(tr(l, "toolbar_name"))
            .flex_shrink_0()
            .w_full()
            .h(u(58.0))
            .px(u(16.0))
            .gap(u(8.0))
            .items_center()
            .bg(p.panel)
            .border_b_1()
            .border_color(p.line)
            .children(buttons)
            .when(!more.is_empty(), |s| {
                s.child(
                    Button::new("more")
                        .accessibility_label(tr(l, "tool_more"))
                        .tooltip(tr(l, "tool_more"))
                        .ghost()
                        .w(u(TOOL_ALONE))
                        .h(u(34.0))
                        .flex_shrink_0()
                        .child(icon("more", 18.0, p.text))
                        .dropdown_menu(move |menu, _, _| {
                            more.iter().fold(menu, |menu, (command, on)| {
                                menu.menu_with_enable(tr(l, command), tool_action(command), *on)
                            })
                        }),
                )
            })
            .child(div().flex_1())
            .child(
                look::field(&self.filter, tr(l, "find"), p)
                    .prefix(icon("filter", 16.0, p.muted))
                    .cleanable(true)
                    .flex_shrink_0()
                    .w(u(filter)),
            )
    }

    /// The window before anything is opened.
    fn empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let l = self.lang();
        let p = pal(cx);
        let hint = tr(l, "empty_body").to_string();
        let hint = if cfg!(target_os = "macos") {
            hint.replace("Ctrl+", "⌘")
        } else {
            hint
        };
        let card = look::card(p)
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(u(8.0))
            .child(icon("open", 48.0, p.edge))
            .child(text(tr(l, "empty_title"), 18.0, p.text).font_weight(FontWeight::SEMIBOLD))
            .child(text(hint, 13.0, p.muted))
            .child(div().h(u(8.0)))
            .child(press(
                look::button("empty-open", tr(l, "open_folder"), Kind::Primary, true, p),
                true,
                None,
                cx.listener(|app, _, window, cx| app.choose(true, window, cx)),
            ));
        div().size_full().p(u(16.0)).child(card).into_any_element()
    }

    /// Undo, what is going on or has just been done, how much is picked, and Save.
    fn foot(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let l = self.lang();
        let p = pal(cx);
        let line = h_flex()
            .flex_shrink_0()
            .w_full()
            .h(u(62.0))
            .px(u(16.0))
            .gap(u(12.0))
            .items_center()
            .bg(p.panel)
            .border_t_1()
            .border_color(p.line);
        let undo = match self.undo {
            // In a narrow window the tooltip tells the rest.
            Some((kind, n)) if self.room(window) >= 1100.0 * self.zoom => {
                let what = match kind {
                    history::Kind::Tags => tr(l, "undo_of_tags"),
                    history::Kind::Names => tr(l, "undo_of_names"),
                };
                format!("{}: {what} {}", tr(l, "undo"), files(l, n))
            }
            _ => tr(l, "undo").to_string(),
        };
        let can_undo = self.undo.is_some();
        let undo = press(
            look::button("undo", undo, Kind::Soft, can_undo, p),
            can_undo,
            Some(undo_label(l, self.undo.map(|u| u.0)).into()),
            cx.listener(|app, _, window, cx| app.go_back(window, cx)),
        );
        let work = match (&self.load, self.progress) {
            (Some(load), _) => Some(("reading", load.read, load.total)),
            (None, Some((n, total))) => Some(("writing", n, total)),
            (None, None) if self.jobs > 0 => Some(("writing", 0, 0)),
            _ => None,
        };
        let left: Vec<AnyElement> = if let Some((key, n, total)) = work {
            let mut out = vec![text(format!("{}…", tr(l, key)), 13.0, p.muted).into_any_element()];
            if total > 0 {
                out.push(look::bar(n as f32 / total as f32, p).into_any_element());
                out.push(text(format!("{n} {} {total}", tr(l, "of")), 13.0, p.muted).into_any_element());
            }
            out
        } else if let Some(s) = &self.status {
            let said = if s.bad {
                look::warning(s.text.clone(), 13.0, p)
            } else {
                h_flex()
                    .gap(u(6.0))
                    .child(icon("done", 15.0, p.muted))
                    .child(text(s.text.clone(), 13.0, p.muted))
            };
            let said = said.id("status").role(Role::Status).min_w_0().overflow_hidden();
            let mut out = vec![said.into_any_element()];
            if s.errors.len() > 1 {
                out.push(press(
                    look::button("details", tr(l, "details"), Kind::Ghost, true, p),
                    true,
                    None,
                    cx.listener(|app, _, window, cx| app.show_if_free(Dialog::Errors, window, cx)),
                ));
            }
            out
        } else {
            Vec::new()
        };
        let list = self.list(cx);
        let total: std::time::Duration = list.shown.iter().map(|i| list.rows[*i].song.duration).sum();
        let picked = list.picked.len();
        let count = if list.rows.is_empty() {
            String::new()
        } else if picked > 0 {
            let time: std::time::Duration = list
                .rows
                .iter()
                .filter(|r| list.picked.contains(&r.id))
                .map(|r| r.song.duration)
                .sum();
            format!(
                "{picked} {} {} · {}",
                tr(l, "of"),
                files(l, list.shown.len()),
                super::list::clock(time)
            )
        } else {
            format!("{} · {}", files(l, list.shown.len()), super::list::clock(total))
        };
        let some = picked > 0;
        let save = if some {
            format!("{} {}", tr(l, "save"), files(l, picked))
        } else {
            tr(l, "save").to_string()
        };
        let save = press(
            look::button("save", save, Kind::Primary, some, p)
                .h(u(38.0))
                .px(u(18.0))
                .text_size(u(16.0)),
            some,
            hint(l, "save"),
            cx.listener(|app, _, window, cx| app.commit(window, cx)),
        );
        line.child(undo)
            .children(left)
            .child(div().flex_1())
            .child(text(count, 13.0, p.muted).flex_shrink_0().whitespace_nowrap())
            .child(save)
            // A press here is not a grab of anything under it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    }
}
