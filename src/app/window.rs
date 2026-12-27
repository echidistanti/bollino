//! The window itself: title bar with the menus, toolbar, panel, list and the line at the foot.

use super::actions::*;
use super::batch::Op;
use super::dialogs::Dialog;
use super::{App, Job};
use crate::assets::MARK;
use crate::look::{self, Caption, Kind, caption_button, icon, pal, press, text, u};
use bollino::i18n::{files, tr};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Paste;
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::table::DataTable;
use gpui_kit::component::{Sizable as _, Size, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    Action, AnyElement, Context, Decorations, Div, DragMoveEvent, ExternalPaths, FontWeight, MouseButton, Role,
    SharedString, Window, div, img, px,
};

const SITE: &str = "https://github.com/echidistanti/bollino";

type Go = fn(&mut App, &mut Window, &mut Context<App>);
/// A button of the toolbar: its icon, its label, whether it is on, the command it stands for and what it does.
type Tool = (&'static str, &'static str, bool, &'static str, Go);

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
                .with_size(Size::Size(px(28.0 * self.zoom)));
            h_flex()
                .items_stretch()
                .size_full()
                .children(panel)
                .child(div().flex_1().min_w_0().h_full().bg(p.list).child(table))
                .into_any_element()
        };
        let foot = self.foot(cx);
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
        "save" => Box::new(Save),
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
        self.place = None;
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
        let name = self.place.clone().unwrap_or_else(|| tr(l, "no_music").to_string());
        // In the middle of the window, unless the menus get there.
        let k = self.zoom;
        let menus = [
            "menu_file",
            "menu_edit",
            "menu_view",
            "menu_tag",
            "menu_convert",
            "menu_help",
        ];
        let menus: f32 = menus
            .map(|m| look::width_of(tr(l, m), 14.0, window, cx) + 20.0 * k)
            .iter()
            .sum();
        let half = (look::width_of(name.clone(), 13.0, window, cx) * 1.1).min(320.0 * k) / 2.0;
        let middle = f32::from(window.viewport_size().width) / 2.0 - look::SHADOW / 2.0;
        let fits = mac || 44.0 * k + menus + half < middle;
        let menu = h_flex()
            .h_full()
            .gap(u(8.0))
            .child(img(SharedString::from(MARK)).size(u(18.0)))
            // The menus take the click for themselves, or it would move the window.
            .child(div().h(u(28.0)).w(u(440.0)).child(self.menu.clone()));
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
                .h(u(38.0))
                .child(
                    h_flex()
                        .relative()
                        .size_full()
                        .justify_between()
                        .when(fits, |s| {
                            s.child(
                                div().absolute().inset_0().flex().items_center().justify_center().child(
                                    text(name, 13.0, p.text)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .max_w(u(320.0))
                                        .truncate(),
                                ),
                            )
                        })
                        .child(if mac {
                            div().into_any_element()
                        } else {
                            menu.into_any_element()
                        })
                        .when(ours, |s| s.child(buttons)),
                ),
        )
    }

    /// The buttons there is no room for, the least used first, and how wide the filter is. `tools` has the name and the
    /// label of each button, by group.
    fn squeeze(
        &self,
        tools: &[Vec<(&'static str, &'static str)>],
        window: &Window,
        cx: &Context<Self>,
    ) -> (Vec<&'static str>, f32) {
        const LEAST_USED: [&str; 7] = ["number", "case", "replace", "from-name", "online", "rename", "save"];
        let k = self.zoom;
        let framed = matches!(window.window_decorations(), Decorations::Client { .. })
            && !window.is_maximized()
            && !window.is_fullscreen();
        let room = f32::from(window.viewport_size().width) - if framed { look::SHADOW } else { 0.0 };
        let wide = |label: &'static str| (look::width_of(label, 12.0, window, cx) + 16.0 * k).max(66.0 * k);
        let needed = |hidden: &[&str], filter: f32| {
            let mut parts: Vec<f32> = tools
                .iter()
                .filter_map(|group| {
                    let shown: Vec<f32> = group
                        .iter()
                        .filter(|(name, _)| !hidden.contains(name))
                        .map(|(_, label)| wide(label))
                        .collect();
                    (!shown.is_empty()).then(|| shown.iter().sum::<f32>() + 2.0 * k * (shown.len() - 1) as f32)
                })
                .collect();
            if !hidden.is_empty() {
                parts.push(wide(tr(self.lang(), "tool_more")));
            }
            parts.iter().sum::<f32>() + 20.0 * k * (parts.len() + 1) as f32 + (24.0 + filter) * k
        };
        if needed(&[], 230.0) <= room {
            return (Vec::new(), 230.0);
        }
        let filter = 150.0;
        let n = (0..LEAST_USED.len())
            .find(|n| needed(&LEAST_USED[..*n], filter) <= room)
            .unwrap_or(LEAST_USED.len());
        (LEAST_USED[..n].to_vec(), filter)
    }

    fn toolbar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let l = self.lang();
        let p = pal(cx);
        let any = !self.list(cx).rows.is_empty();
        let some = !self.list(cx).picked.is_empty();
        let groups: [&[Tool]; 3] = [
            &[
                ("open", "tool_open", true, "open_folder", |a, w, cx| {
                    a.choose(true, w, cx)
                }),
                ("save", "save", some, "save", |a, w, cx| a.commit(w, cx)),
            ],
            &[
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
            ],
            &[("online", "tool_online", any, "online", |a, w, cx| a.open_online(w, cx))],
        ];
        let tools: [Vec<(&'static str, &'static str)>; 3] =
            groups.map(|g| g.iter().map(|t| (t.0, tr(l, t.1))).collect());
        let (hidden, filter) = self.squeeze(&tools, window, cx);
        let more: Vec<(&'static str, bool)> = groups
            .iter()
            .flat_map(|g| g.iter())
            .filter(|t| hidden.contains(&t.0))
            .map(|t| (t.3, t.2))
            .collect();
        let keys = shortcuts();
        let shown = groups.into_iter().filter(|g| g.iter().any(|t| !hidden.contains(&t.0)));
        let groups: Vec<Div> =
            shown
                .map(|group| {
                    h_flex()
                        .flex_shrink_0()
                        .gap(u(2.0))
                        .children(group.iter().filter(|t| !hidden.contains(&t.0)).map(
                            |(name, label, on, command, go)| {
                                let (label, on, go) = (tr(l, label), *on, *go);
                                let hint = keys.iter().find(|(k, _)| k == command).map(|(k, keys)| {
                                    SharedString::from(format!("{} ({keys})", tr(l, k).trim_end_matches('…')))
                                });
                                press(
                                    look::control(*name, Role::Button, label, on, p)
                                        .min_w(u(66.0))
                                        .h(u(52.0))
                                        .px(u(7.0))
                                        .flex()
                                        .flex_col()
                                        .items_center()
                                        .justify_center()
                                        .gap(u(4.0))
                                        .rounded(px(9.0))
                                        .when(on, |s| s.hover(move |s| s.bg(p.hover)).active(move |s| s.bg(p.pressed)))
                                        .child(icon(name, 22.0, p.text))
                                        .child(text(label, 12.0, p.text).whitespace_nowrap()),
                                    on,
                                    hint,
                                    cx.listener(move |app, _, window, cx| go(app, window, cx)),
                                )
                            },
                        ))
                })
                .collect();
        h_flex()
            .id("toolbar")
            .role(Role::Toolbar)
            .aria_label(tr(l, "toolbar_name"))
            .flex_shrink_0()
            .w_full()
            .h(u(66.0))
            .pl(u(10.0))
            .pr(u(14.0))
            .gap(u(20.0))
            .items_center()
            .border_b_1()
            .border_color(p.line)
            .children(groups)
            .when(!more.is_empty(), |s| {
                s.child(
                    Button::new("more")
                        .accessibility_label(tr(l, "tool_more"))
                        .ghost()
                        .min_w(u(66.0))
                        .h(u(52.0))
                        .flex_shrink_0()
                        .rounded(px(9.0))
                        .child(
                            v_flex()
                                .items_center()
                                .gap(u(4.0))
                                .child(icon("more", 22.0, p.text))
                                .child(text(tr(l, "tool_more"), 12.0, p.text)),
                        )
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
        v_flex()
            .size_full()
            .bg(p.list)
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
            ))
            .into_any_element()
    }

    /// What is going on or has just been done, and how much is on show.
    fn foot(&self, cx: &mut Context<Self>) -> Div {
        let l = self.lang();
        let p = pal(cx);
        let line = h_flex()
            .flex_shrink_0()
            .w_full()
            .h(u(32.0))
            .px(u(14.0))
            .gap(u(10.0))
            .items_center()
            .border_t_1()
            .border_color(p.line);
        let work = match (&self.load, self.progress) {
            (Some(load), _) => Some(("reading", load.read, load.total)),
            (None, Some((n, total))) => Some(("writing", n, total)),
            (None, None) if self.jobs > 0 => Some(("writing", 0, 0)),
            _ => None,
        };
        let left: Vec<AnyElement> = if let Some((key, n, total)) = work {
            let mut out = vec![text(format!("{}…", tr(l, key)), 12.0, p.muted).into_any_element()];
            if total > 0 {
                out.push(look::bar(n as f32 / total as f32, p).into_any_element());
                out.push(text(format!("{n} {} {total}", tr(l, "of")), 12.0, p.muted).into_any_element());
            }
            out
        } else if let Some(s) = &self.status {
            let said = if s.bad {
                look::warning(s.text.clone(), 12.0, p)
            } else {
                h_flex()
                    .gap(u(6.0))
                    .child(icon("done", 15.0, p.muted))
                    .child(text(s.text.clone(), 12.0, p.muted))
            };
            let said = said.id("status").role(Role::Status).min_w_0().overflow_hidden();
            let mut out = vec![said.into_any_element()];
            let link =
                |id: &'static str, key: &'static str| look::button(id, tr(l, key), Kind::Ghost, true, p).h(u(24.0));
            if s.errors.len() > 1 {
                out.push(press(
                    link("details", "details"),
                    true,
                    None,
                    cx.listener(|app, _, window, cx| app.show_if_free(Dialog::Errors, window, cx)),
                ));
            }
            if s.undo && self.undo.is_some() {
                out.push(press(
                    link("undo", "undo"),
                    true,
                    Some(undo_label(l, self.undo.map(|u| u.0)).into()),
                    cx.listener(|app, _, window, cx| app.go_back(window, cx)),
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
                "{picked} {} {} {}, {} {} {}",
                tr(l, "of"),
                files(l, list.shown.len()),
                tr(l, "selected"),
                super::list::clock(time),
                tr(l, "of"),
                super::list::clock(total)
            )
        } else {
            format!("{}, {}", files(l, list.shown.len()), super::list::clock(total))
        };
        line.children(left)
            .child(div().flex_1())
            .child(text(count, 12.0, p.muted).flex_shrink_0().whitespace_nowrap())
            // A press here is not a grab of anything under it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    }
}
