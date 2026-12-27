//! The operations on many files at once: rename, tags from names, replace, change case, number. Each shows what it would
//! do, row by row, before doing it.

use super::dialogs::Dialog;
use super::{App, Job};
use crate::look::{self, Kind, Pal, checkbox, labelled, pal, press, segmented, text, u};
use bollino::config::{Config, remember};
use bollino::field::{COUNT, Field};
use bollino::i18n::{Lang, files, tr};
use bollino::mask::Mask;
use bollino::plan::{self, Case, Item, Numbering, Row, Status};
use bollino::tags::Edit;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, FontWeight, Subscription, UniformListScrollHandle, Window, div, px, uniform_list,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Rename,
    FromName,
    Replace,
    Case,
    Number,
}

pub struct Batch {
    rename: Entity<InputState>,
    read: Entity<InputState>,
    find: Entity<InputState>,
    with: Entity<InputState>,
    start: Entity<InputState>,
    /// The field to replace in; `None` is all of them.
    field: Option<Field>,
    match_case: bool,
    regex: bool,
    case: Case,
    case_fields: [bool; COUNT],
    total: bool,
    per_folder: bool,
    zero: bool,
    rows: Vec<Row>,
    /// Tells the answer about the names of now from a late one.
    turn: Arc<AtomicU64>,
    /// Why there is no preview.
    error: Option<String>,
    scroll: UniformListScrollHandle,
    _subscriptions: Vec<Subscription>,
}

const CASES: [(Case, &str); 4] = [
    (Case::Title, "case_title_case"),
    (Case::Sentence, "case_sentence"),
    (Case::Upper, "case_upper"),
    (Case::Lower, "case_lower"),
];

/// The fields whose capitals make sense to change.
const WORDY: [Field; 6] = [
    Field::Title,
    Field::Artist,
    Field::Album,
    Field::AlbumArtist,
    Field::Genre,
    Field::Composer,
];

impl Batch {
    pub fn new(config: &Config, window: &mut Window, cx: &mut Context<App>) -> Self {
        let mut line = |value: &str| {
            let value = value.to_string();
            cx.new(|cx| InputState::new(window, cx).default_value(value))
        };
        let first = |masks: &[String], usual: &str| masks.first().cloned().unwrap_or_else(|| usual.to_string());
        let rename = line(&first(&config.rename_masks, bollino::config::DEFAULT_RENAME));
        let read = line(&first(&config.read_masks, bollino::config::DEFAULT_READ));
        let (find, with, start) = (line(""), line(""), line("1"));
        let subscriptions = [&rename, &read, &find, &with, &start]
            .into_iter()
            .map(|i| {
                cx.subscribe(i, |app: &mut App, _, e: &InputEvent, cx| {
                    if matches!(e, InputEvent::Change) {
                        app.preview(cx);
                    }
                })
            })
            .collect();
        let mut case_fields = [false; COUNT];
        for f in [Field::Title, Field::Artist, Field::Album] {
            case_fields[f as usize] = true;
        }
        Self {
            rename,
            read,
            find,
            with,
            start,
            field: None,
            match_case: false,
            regex: false,
            case: Case::Title,
            case_fields,
            total: true,
            per_folder: true,
            zero: false,
            rows: Vec::new(),
            turn: Arc::default(),
            error: None,
            scroll: UniformListScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    fn ready(&self) -> usize {
        self.rows.iter().filter(|r| r.status == Status::Ready).count()
    }
}

fn status_word(l: Lang, s: Status) -> &'static str {
    match s {
        Status::Ready => "",
        Status::Unchanged => tr(l, "st_unchanged"),
        Status::Exists => tr(l, "st_exists"),
        Status::Duplicate => tr(l, "st_duplicate"),
        Status::NoMatch => tr(l, "st_no_match"),
        Status::NoName => tr(l, "st_no_name"),
    }
}

impl App {
    pub(super) fn open_batch(&mut self, op: Op, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() || self.list(cx).rows.is_empty() {
            return;
        }
        self.commit(window, cx);
        for (input, masks) in [
            (&self.batch.rename, &self.config.rename_masks),
            (&self.batch.read, &self.config.read_masks),
        ] {
            if let Some(last) = masks.first().cloned() {
                input.update(cx, |i, cx| i.set_value(last, window, cx));
            }
        }
        self.show(Dialog::Batch(op), window, cx);
        self.preview(cx);
        let input = match op {
            Op::Rename => Some(&self.batch.rename),
            Op::FromName => Some(&self.batch.read),
            Op::Replace => Some(&self.batch.find),
            Op::Case => None,
            Op::Number => Some(&self.batch.start),
        };
        if let Some(i) = input.cloned() {
            i.update(cx, |i, cx| i.focus(window, cx));
        }
    }

    /// Works out what the open operation would do.
    fn preview(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Batch(op)) = self.dialog else { return };
        let l = self.lang();
        let typed = |i: &Entity<InputState>| i.read(cx).value().to_string();
        let b = &self.batch;
        let told = |e: bollino::mask::MaskError| {
            let text = tr(l, e.key);
            if e.detail.is_empty() {
                text.to_string()
            } else {
                format!("{text}: {}", e.detail)
            }
        };
        let rows = {
            let targets = self.list(cx).targets();
            let items: Vec<Item> = targets
                .iter()
                .filter(|r| r.song.error.is_none())
                .map(|r| Item {
                    path: &r.song.path,
                    values: &r.song.values,
                })
                .collect();
            match op {
                Op::Rename => Mask::parse(&typed(&b.rename))
                    .map(|m| plan::rename(&items, &m))
                    .map_err(told),
                Op::FromName => Mask::parse(&typed(&b.read))
                    .and_then(|m| m.reader())
                    .map(|r| plan::from_name(&items, &r))
                    .map_err(told),
                Op::Replace => {
                    let find = typed(&b.find);
                    if find.is_empty() {
                        Ok(Vec::new())
                    } else {
                        plan::pattern(&find, b.regex, b.match_case)
                            .map(|find| plan::replace(&items, b.field, &find, &typed(&b.with), b.regex))
                    }
                }
                Op::Case => {
                    let fields: Vec<Field> = WORDY.into_iter().filter(|f| b.case_fields[*f as usize]).collect();
                    Ok(plan::case(&items, &fields, b.case))
                }
                Op::Number => match typed(&b.start).trim().parse::<u32>() {
                    Ok(start) => Ok(plan::number(
                        &items,
                        Numbering {
                            start,
                            total: b.total,
                            per_folder: b.per_folder,
                            zero: b.zero,
                        },
                    )),
                    Err(_) => Err(tr(l, "mask_not_a_number").to_string()),
                },
            }
        };
        match rows {
            Ok(mut rows) => {
                // Searching a big list, the rows it does not touch would hide the ones it does.
                if op == Op::Replace {
                    rows.retain(|r| r.status != Status::Unchanged);
                }
                self.batch.rows = rows;
                self.batch.error = None;
            }
            Err(e) => {
                self.batch.rows.clear();
                self.batch.error = Some(e);
            }
        }
        let turn = self.batch.turn.fetch_add(1, Ordering::Relaxed) + 1;
        if op == Op::Rename {
            self.look_for_taken(turn, cx);
        }
        cx.notify();
    }

    /// Marks the names that are taken, once one has stopped typing. The rename itself never goes over a file anyway.
    fn look_for_taken(&self, turn: u64, cx: &mut Context<Self>) {
        let ready = self.batch.rows.iter().enumerate();
        let moves: Vec<_> = ready
            .filter(|(_, r)| r.status == Status::Ready)
            .filter_map(|(n, r)| Some((n, r.path.clone(), r.target.clone()?)))
            .collect();
        let latest = self.batch.turn.clone();
        let background = cx.background_executor().clone();
        cx.spawn(async move |app, cx| {
            background.timer(Duration::from_millis(120)).await;
            let taken = background
                .spawn(async move { plan::taken(&moves, || latest.load(Ordering::Relaxed) == turn) })
                .await;
            app.update(cx, |app, cx| {
                if app.batch.turn.load(Ordering::Relaxed) == turn {
                    for n in taken {
                        if let Some(r) = app.batch.rows.get_mut(n) {
                            r.status = Status::Exists;
                        }
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn apply_batch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Batch(op)) = self.dialog else { return };
        if self.batch.ready() == 0 {
            return;
        }
        self.batch.turn.fetch_add(1, Ordering::Relaxed);
        let rows = std::mem::take(&mut self.batch.rows);
        let ready = rows.into_iter().filter(|r| r.status == Status::Ready);
        if op == Op::Rename {
            let moves = ready.filter_map(|r| Some((r.path, r.target?))).collect();
            let mask = self.batch.rename.read(cx).value().to_string();
            remember(&mut self.config.rename_masks, &mask);
            self.send(Job::Names(moves));
        } else {
            if op == Op::FromName {
                let mask = self.batch.read.read(cx).value().to_string();
                remember(&mut self.config.read_masks, &mask);
            }
            let edits = ready
                .map(|r| r.sets.iter().fold(Edit::new(&r.path), |e, (f, v)| e.field(*f, v)))
                .collect();
            self.send(Job::Tags(edits));
        }
        self.config.save();
        self.dismiss(window, cx);
    }

    pub(super) fn batch_dialog(&mut self, op: Op, cx: &mut Context<Self>) -> AnyElement {
        let l = self.lang();
        let p = pal(cx);
        let title = match op {
            Op::Rename => "rename_title",
            Op::FromName => "from_name_title",
            Op::Replace => "replace_title",
            Op::Case => "case_title",
            Op::Number => "number_title",
        };
        let ready = self.batch.ready();
        let verb = if op == Op::Rename { "do_rename" } else { "do_write" };
        let go = if ready > 0 {
            format!("{} {}", tr(l, verb), files(l, ready))
        } else {
            tr(l, if op == Op::Rename { "do_rename" } else { "apply" }).to_string()
        };
        let controls = match op {
            Op::Rename => self.mask_controls(op, cx),
            Op::FromName => self.mask_controls(op, cx),
            Op::Replace => self.replace_controls(cx),
            Op::Case => self.case_controls(cx),
            Op::Number => self.number_controls(cx),
        };
        let error = self.batch.error.clone();
        let panel = v_flex()
            .w(u(860.0))
            .max_w_full()
            .h(u(620.0))
            .max_h_full()
            .child(self.dialog_title(tr(l, title), p))
            .child(
                v_flex()
                    .px(u(20.0))
                    .pb(u(12.0))
                    .gap(u(10.0))
                    .child(controls)
                    // Its room is always there, so nothing moves while one types.
                    .child(div().h(u(18.0)).children(error.map(|e| look::warning(e, 12.0, p)))),
            )
            .child(self.preview_table(op, cx))
            .child(self.dialog_foot(cx).child(press(
                look::button("apply", go, Kind::Primary, ready > 0, p),
                ready > 0,
                None,
                cx.listener(|app, _, window, cx| app.apply_batch(window, cx)),
            )));
        self.veil(panel, cx)
    }

    fn mask_controls(&self, op: Op, cx: &mut Context<Self>) -> Div {
        let l = self.lang();
        let p = pal(cx);
        let (input, recent, help) = if op == Op::Rename {
            (self.batch.rename.clone(), &self.config.rename_masks, "rename_help")
        } else {
            (self.batch.read.clone(), &self.config.read_masks, "from_name_help")
        };
        let recent = recent.clone();
        let app = cx.entity().downgrade();
        let menu = {
            let input = input.clone();
            look::opener("recent", tr(l, "recent"), p)
                .child(text(tr(l, "recent"), 13.0, p.text))
                .dropdown_menu(move |menu, _, _| {
                    recent.iter().fold(menu, |menu, mask| {
                        let (input, app, mask) = (input.clone(), app.clone(), mask.clone());
                        menu.item(PopupMenuItem::new(mask.clone()).on_click(move |_, window, cx| {
                            input.update(cx, |i, cx| i.set_value(mask.clone(), window, cx));
                            app.update(cx, |app, cx| app.preview(cx)).ok();
                        }))
                    })
                })
        };
        let mut pieces: Vec<(&'static str, String)> = Field::ALL
            .iter()
            .map(|f| (f.label(l), format!("%{}%", f.key())))
            .collect();
        if op == Op::Rename {
            pieces[Field::Track as usize].1 = "$num(%track%,2)".into();
        }
        let chips = pieces.into_iter().enumerate().map(|(i, (label, piece))| {
            let input = input.clone();
            let hint = piece.clone();
            press(
                look::control(("piece", i), gpui_kit::Role::Button, label, true, p)
                    .h(u(26.0))
                    .px(u(10.0))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .bg(p.soft)
                    .hover(move |s| s.bg(p.soft_hover))
                    .child(text(label, 12.0, p.text)),
                true,
                Some(hint.into()),
                cx.listener(move |app, _, window, cx| {
                    input.update(cx, |i, cx| {
                        i.insert(piece.clone(), window, cx);
                        i.focus(window, cx);
                    });
                    app.preview(cx);
                }),
            )
        });
        v_flex()
            .gap(u(8.0))
            .child(
                h_flex()
                    .items_end()
                    .gap(u(8.0))
                    .child(labelled(tr(l, "mask"), look::field(&input, tr(l, "mask"), p), p).flex_1())
                    .child(menu),
            )
            .child(h_flex().flex_wrap().gap(u(6.0)).children(chips))
            .child(text(tr(l, help), 12.0, p.muted))
    }

    fn replace_controls(&self, cx: &mut Context<Self>) -> Div {
        let l = self.lang();
        let p = pal(cx);
        let b = &self.batch;
        let chosen = b.field.map_or(tr(l, "all_fields"), |f| f.label(l));
        let app = cx.entity().downgrade();
        let field = look::opener("in-field", format!("{}: {chosen}", tr(l, "in_field")), p)
            .w(u(180.0))
            .child(text(chosen, 13.0, p.text).flex_1())
            .dropdown_menu({
                let now = b.field;
                move |menu, _, _| {
                    let all = std::iter::once(None).chain(Field::ALL.into_iter().map(Some));
                    all.fold(menu, |menu, f| {
                        let app = app.clone();
                        let label = f.map_or(tr(l, "all_fields"), |f| f.label(l));
                        menu.item(PopupMenuItem::new(label).checked(f == now).on_click(move |_, _, cx| {
                            app.update(cx, |app, cx| {
                                app.batch.field = f;
                                app.preview(cx);
                            })
                            .ok();
                        }))
                    })
                }
            });
        v_flex()
            .gap(u(8.0))
            .child(
                h_flex()
                    .items_end()
                    .gap(u(10.0))
                    .child(labelled(tr(l, "find_text"), look::field(&b.find, tr(l, "find_text"), p), p).flex_1())
                    .child(labelled(tr(l, "replace_with"), look::field(&b.with, tr(l, "replace_with"), p), p).flex_1())
                    .child(labelled(tr(l, "in_field"), field, p).w(u(180.0)).flex_shrink_0()),
            )
            .child(
                h_flex()
                    .gap(u(18.0))
                    .child(self.option("match-case", "match_case", b.match_case, |b| &mut b.match_case, cx))
                    .child(self.option("regex", "use_regex", b.regex, |b| &mut b.regex, cx)),
            )
    }

    /// A check box tied to one of the options.
    fn option(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        which: fn(&mut Batch) -> &mut bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        press(
            checkbox(id, tr(self.lang(), label), on, pal(cx)),
            true,
            None,
            cx.listener(move |app, _, _, cx| {
                let v = which(&mut app.batch);
                *v = !*v;
                app.preview(cx);
            }),
        )
    }

    fn case_controls(&self, cx: &mut Context<Self>) -> Div {
        let l = self.lang();
        let p = pal(cx);
        let now = CASES.iter().position(|(c, _)| *c == self.batch.case).unwrap_or(0);
        let app = cx.entity().downgrade();
        let kinds = segmented("case-kind", &CASES.map(|(_, k)| tr(l, k)), now, p, move |n, _, cx| {
            app.update(cx, |app, cx| {
                app.batch.case = CASES[n].0;
                app.preview(cx);
            })
            .ok();
        });
        let fields = WORDY.into_iter().map(|f| {
            press(
                checkbox(
                    ("case-field", f as usize),
                    f.label(l),
                    self.batch.case_fields[f as usize],
                    p,
                ),
                true,
                None,
                cx.listener(move |app, _, _, cx| {
                    let on = &mut app.batch.case_fields[f as usize];
                    *on = !*on;
                    app.preview(cx);
                }),
            )
        });
        v_flex()
            .gap(u(10.0))
            .items_start()
            .child(kinds)
            .child(h_flex().flex_wrap().gap_x(u(18.0)).gap_y(u(2.0)).children(fields))
    }

    fn number_controls(&self, cx: &mut Context<Self>) -> Div {
        let l = self.lang();
        let p = pal(cx);
        let b = &self.batch;
        v_flex()
            .gap(u(8.0))
            .child(
                h_flex()
                    .items_end()
                    .gap(u(18.0))
                    .child(
                        labelled(tr(l, "start_at"), look::field(&b.start, tr(l, "start_at"), p), p)
                            .w(u(90.0))
                            .flex_shrink_0(),
                    )
                    .child(self.option("total", "with_total", b.total, |b| &mut b.total, cx))
                    .child(self.option("zero", "with_zero", b.zero, |b| &mut b.zero, cx))
                    .child(self.option("per-folder", "per_folder", b.per_folder, |b| &mut b.per_folder, cx)),
            )
            .child(text(tr(l, "number_help"), 12.0, p.muted))
    }

    /// Before and after, one file for each row.
    fn preview_table(&self, op: Op, cx: &mut Context<Self>) -> Div {
        let l = self.lang();
        let p = pal(cx);
        let head = |s: &'static str| text(tr(l, s), 12.0, p.muted).font_weight(FontWeight::SEMIBOLD);
        let named = matches!(op, Op::Rename | Op::FromName);
        let columns = h_flex()
            .h(u(28.0))
            .flex_shrink_0()
            .px(u(20.0))
            .gap(u(12.0))
            .bg(p.panel)
            .border_t_1()
            .border_b_1()
            .border_color(p.line)
            .when(!named, |s| s.child(head("_file").flex_1()))
            .child(head("before").flex_1())
            .child(head("after").flex_1())
            .child(div().w(u(130.0)).flex_shrink_0());
        let rows = uniform_list(
            "preview",
            self.batch.rows.len(),
            cx.processor(move |app: &mut App, range: std::ops::Range<usize>, _, _| {
                range
                    .filter_map(|i| app.batch.rows.get(i))
                    .map(|r| preview_row(r, named, l, p))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.batch.scroll)
        .size_full();
        v_flex()
            .flex_1()
            .min_h_0()
            .bg(p.list)
            .child(columns)
            .child(div().flex_1().min_h_0().child(rows))
    }
}

fn preview_row(r: &Row, named: bool, l: Lang, p: Pal) -> Div {
    let ready = r.status == Status::Ready;
    let cell = |s: &str, color| text(s.to_string(), 13.0, color).flex_1().min_w_0().truncate();
    let state = div().w(u(130.0)).flex_shrink_0().child(match r.status {
        Status::Ready => div(),
        Status::Unchanged => text(status_word(l, r.status), 12.0, p.muted),
        s => look::warning(status_word(l, s), 12.0, p),
    });
    h_flex()
        .w_full()
        .h(u(28.0))
        .px(u(20.0))
        .gap(u(12.0))
        .items_center()
        .border_b_1()
        .border_color(p.line)
        .when(!named, |s| {
            let name = r.path.file_name().unwrap_or_default().to_string_lossy();
            s.child(cell(&name, p.muted))
        })
        .child(cell(&r.before, p.muted))
        .child(
            cell(&r.after, if ready { p.text } else { p.muted }).when(ready, |s| s.font_weight(FontWeight::SEMIBOLD)),
        )
        .child(state)
}
