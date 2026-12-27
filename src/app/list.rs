//! The list of files: what the table shows, in which order, and which rows are picked.

use super::actions::*;
use crate::look::{Pal, icon, pal, text, u};
use bollino::field::Field;
use bollino::i18n::{Lang, tr};
use bollino::scan::natural;
use bollino::tags::Song;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::component::table::{Column, TableDelegate, TableState};
use gpui_kit::component::{SelectionKey, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClickEvent, Context, Div, Edges, FontWeight, Pixels, Role, SharedString, Stateful, Window, div, px,
};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct Row {
    /// Stays with the file through sorting and renaming; its order is the one the files were found in.
    pub id: u64,
    pub song: Song,
}

pub struct List {
    pub rows: Vec<Row>,
    /// The rows on show, as places in `rows`.
    pub shown: Vec<usize>,
    pub picked: HashSet<u64>,
    by_path: HashMap<PathBuf, usize>,
    pub filter: String,
    sort: Option<(String, bool)>,
    pub columns: Vec<String>,
    widths: HashMap<String, f32>,
    pub lang: Lang,
    pub zoom: f32,
    pub loading: bool,
}

pub fn clock(d: Duration) -> String {
    let s = (d.as_millis() as u64 + 500) / 1000;
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

pub fn megabytes(l: Lang, bytes: u64) -> String {
    let s = format!("{:.1} MB", bytes as f64 / 1e6);
    if l == Lang::It { s.replace('.', ",") } else { s }
}

impl List {
    pub fn new(columns: Vec<String>, lang: Lang) -> Self {
        Self {
            rows: Vec::new(),
            shown: Vec::new(),
            picked: HashSet::new(),
            by_path: HashMap::new(),
            filter: String::new(),
            sort: None,
            columns,
            widths: HashMap::new(),
            lang,
            zoom: 1.0,
            loading: false,
        }
    }

    pub fn has(&self, p: &Path) -> bool {
        self.by_path.contains_key(p)
    }

    /// The rows to work on, in the order of the list: the picked ones, or all those on show when none is.
    pub fn targets(&self) -> Vec<&Row> {
        let all = self.shown.iter().map(|i| &self.rows[*i]);
        if self.picked.is_empty() {
            all.collect()
        } else {
            all.filter(|r| self.picked.contains(&r.id)).collect()
        }
    }

    pub fn add(&mut self, lot: impl IntoIterator<Item = Row>) {
        for r in lot {
            if !self.by_path.contains_key(&r.song.path) {
                self.by_path.insert(r.song.path.clone(), self.rows.len());
                self.rows.push(r);
            }
        }
    }

    pub fn clear(&mut self) {
        self.rows.clear();
        self.shown.clear();
        self.picked.clear();
        self.by_path.clear();
    }

    pub fn remove(&mut self, ids: &HashSet<u64>) {
        self.rows.retain(|r| !ids.contains(&r.id));
        self.picked.retain(|id| !ids.contains(id));
        self.index();
        self.arrange();
    }

    fn index(&mut self) {
        self.by_path = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| (r.song.path.clone(), i))
            .collect();
    }

    /// Puts the file as it is now in the place of the one that was at `old`.
    pub fn replace(&mut self, old: &Path, song: Song) {
        if let Some(i) = self.by_path.remove(old) {
            self.by_path.insert(song.path.clone(), i);
            self.rows[i].song = song;
        }
    }

    /// Works out again which rows show and in which order.
    pub fn arrange(&mut self) {
        let words: Vec<String> = self
            .filter
            .to_lowercase()
            .split_whitespace()
            .map(String::from)
            .collect();
        self.shown = (0..self.rows.len())
            .filter(|i| words.is_empty() || matches(&self.rows[*i].song, &words))
            .collect();
        let rows = &self.rows;
        match &self.sort {
            Some((key, down)) => self.shown.sort_by(|a, b| {
                let (a, b) = (&rows[*a], &rows[*b]);
                let o = compare(key, &a.song, &b.song).then(a.id.cmp(&b.id));
                if *down { o.reverse() } else { o }
            }),
            None => self.shown.sort_by_key(|i| rows[*i].id),
        }
    }

    /// A click on the header of a column: down, then up, then back to the order the files were found in.
    fn turn(&mut self, key: &str) {
        self.sort = match &self.sort {
            Some((k, true)) if k == key => Some((key.into(), false)),
            Some((k, false)) if k == key => None,
            _ => Some((key.into(), true)),
        };
        self.arrange();
    }

    fn cell(&self, song: &Song, key: &str) -> String {
        match key {
            "_file" => song.path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            "_folder" => song
                .path
                .parent()
                .unwrap_or(Path::new(""))
                .to_string_lossy()
                .into_owned(),
            "_kind" => song.kind.clone(),
            "_length" if song.duration.is_zero() => String::new(),
            "_length" => clock(song.duration),
            "_bitrate" if song.bitrate == 0 => String::new(),
            "_bitrate" => format!("{} kbps", song.bitrate),
            "_size" => megabytes(self.lang, song.size),
            // Of a full date the year is enough here; the panel shows it whole.
            "year" => song.values.get(Field::Year).chars().take(4).collect(),
            key => Field::from_key(key).map_or(String::new(), |f| song.values.get(f).to_string()),
        }
    }
}

fn matches(s: &Song, words: &[String]) -> bool {
    let mut all = s.path.to_string_lossy().to_lowercase();
    for f in Field::ALL {
        all.push('\n');
        all.push_str(&s.values.get(f).to_lowercase());
    }
    words.iter().all(|w| all.contains(w))
}

fn compare(key: &str, a: &Song, b: &Song) -> Ordering {
    match key {
        "_file" => natural(
            &a.path.file_name().unwrap_or_default().to_string_lossy(),
            &b.path.file_name().unwrap_or_default().to_string_lossy(),
        ),
        "_folder" => natural(&a.path.to_string_lossy(), &b.path.to_string_lossy()),
        "_kind" => a.kind.cmp(&b.kind),
        "_length" => a.duration.cmp(&b.duration),
        "_bitrate" => a.bitrate.cmp(&b.bitrate),
        "_size" => a.size.cmp(&b.size),
        key => match Field::from_key(key) {
            Some(f) => {
                let (a, b) = (a.values.get(f), b.values.get(f));
                // What is missing goes last.
                a.is_empty().cmp(&b.is_empty()).then_with(|| natural(a, b))
            }
            None => Ordering::Equal,
        },
    }
}

fn numeric(key: &str) -> bool {
    matches!(key, "track" | "discnumber" | "year" | "_length" | "_bitrate" | "_size")
}

fn usual_width(key: &str) -> f32 {
    match key {
        "_file" => 216.0,
        "_folder" => 260.0,
        "title" => 180.0,
        "track" => 90.0,
        "discnumber" | "_kind" => 72.0,
        "year" => 78.0,
        "_length" => 86.0,
        "_bitrate" | "_size" => 90.0,
        _ => 132.0,
    }
}

impl TableDelegate for List {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.shown.len()
    }

    fn column(&self, ix: usize, _: &App) -> Column {
        let key = self.columns[ix].clone();
        let name = super::actions::column_keys()
            .into_iter()
            .find(|k| *k == key)
            .map_or("", |k| tr(self.lang, k));
        let width = self.widths.get(&key).copied().unwrap_or(usual_width(&key) * self.zoom);
        let side = px(10.0 * self.zoom);
        let column = Column::new(key.clone(), name)
            .width(px(width))
            .min_width(px(48.0))
            .selectable(false)
            .paddings(Edges {
                left: side,
                right: side,
                top: px(0.0),
                bottom: px(0.0),
            });
        if numeric(&key) { column.text_right() } else { column }
    }

    fn move_column(&mut self, from: usize, to: usize, _: &mut Window, _: &mut Context<TableState<Self>>) {
        let c = self.columns.remove(from);
        self.columns.insert(to.min(self.columns.len()), c);
    }

    fn row_key(&self, row: usize, _: &App) -> Option<SelectionKey> {
        self.shown.get(row).map(|i| self.rows[*i].id.into())
    }

    fn render_th(&mut self, ix: usize, _: &mut Window, cx: &mut Context<TableState<Self>>) -> impl IntoElement {
        let p = pal(cx);
        let key = self.columns[ix].clone();
        let name = self.column(ix, cx).name;
        let (sign, on) = match &self.sort {
            Some((k, true)) if *k == key => ("sort-down", true),
            Some((k, false)) if *k == key => ("sort-up", true),
            _ => ("sort", false),
        };
        // The library sorts from its small sign alone. Here the whole header does, up to the edges of its cell.
        let side = px(10.0 * self.zoom);
        h_flex()
            .id(("sort", ix))
            .role(Role::Button)
            .aria_label(format!("{} {name}", tr(self.lang, "sort_by")))
            .flex_1()
            .min_w_0()
            .h_full()
            .mx(-side)
            .px(side)
            .gap(u(4.0))
            .items_center()
            .hover(move |s| s.bg(p.hover))
            .on_click(cx.listener(move |table, e: &ClickEvent, _, cx| {
                // A header that was dragged is a column being moved.
                if let ClickEvent::Mouse(m) = e
                    && (m.up.position - m.down.position).magnitude() > 5.0
                {
                    return;
                }
                table.delegate_mut().turn(&key);
                table.refresh(cx);
                cx.notify();
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(u(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.muted)
                    .child(name),
            )
            .child(icon(sign, 12.0, p.text).when(!on, |s| s.opacity(0.5)))
    }

    fn render_tr(&mut self, row: usize, _: &mut Window, _: &mut Context<TableState<Self>>) -> Stateful<Div> {
        div().id(("song", row))
    }

    fn render_td(
        &mut self,
        row: usize,
        col: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let p = pal(cx);
        let Some(r) = self.shown.get(row).map(|i| &self.rows[*i]) else {
            return div();
        };
        let key = self.columns[col].as_str();
        let picked = self.picked.contains(&r.id);
        let cell = text(
            self.cell(&r.song, key),
            13.0,
            if key == "_kind" && !picked { p.muted } else { p.text },
        )
        // Picked rows are bolder as well as red: the colour alone would not reach everybody.
        .when(picked, |s| s.font_weight(FontWeight::SEMIBOLD))
        .min_w_0()
        .truncate();
        if key == "_file" {
            h_flex()
                .size_full()
                .items_center()
                .gap(u(6.0))
                .child(cell)
                .children(mark(&r.song, self.lang, p))
        } else {
            h_flex()
                .size_full()
                .items_center()
                .when(numeric(key), |s| s.justify_end())
                .child(cell)
        }
    }

    fn cell_label(&self, row: usize, col: usize, _: &App) -> Option<SharedString> {
        let r = &self.rows[*self.shown.get(row)?];
        Some(self.cell(&r.song, &self.columns[col]).into())
    }

    fn render_empty(&mut self, _: &mut Window, cx: &mut Context<TableState<Self>>) -> impl IntoElement {
        let p = pal(cx);
        h_flex()
            .size_full()
            .items_center()
            .justify_center()
            .when(!self.loading, |s| {
                s.child(text(tr(self.lang, "no_match"), 13.0, p.muted))
            })
    }

    fn context_menu(
        &mut self,
        _: usize,
        menu: PopupMenu,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> PopupMenu {
        let l = self.lang;
        menu.menu(tr(l, "play"), Box::new(Play))
            .menu(tr(l, "reveal"), Box::new(Reveal))
            .separator()
            .menu(tr(l, "extended"), Box::new(Extended))
            .menu(tr(l, "online"), Box::new(Online))
            .menu(tr(l, "rename"), Box::new(Rename))
            .separator()
            .menu(tr(l, "remove_from_list"), Box::new(RemoveFromList))
    }
}

/// What is wrong with a file, beside its name.
fn mark(s: &Song, l: Lang, p: Pal) -> Option<Div> {
    let word = if s.error.is_some() {
        tr(l, "unreadable")
    } else if s.read_only {
        tr(l, "read_only")
    } else {
        return None;
    };
    Some(
        h_flex()
            .flex_shrink_0()
            .gap(u(4.0))
            .items_center()
            .child(icon("warning", 15.0, p.warn))
            .child(text(word, 12.0, p.warn).font_weight(FontWeight::SEMIBOLD)),
    )
}

impl List {
    pub fn keep_widths(&mut self, widths: &[Pixels]) {
        for (key, w) in self.columns.iter().zip(widths) {
            self.widths.insert(key.clone(), f32::from(*w));
        }
    }

    pub fn forget_widths(&mut self) {
        self.widths.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bollino::field::Values;

    fn row(id: u64, name: &str, title: &str) -> Row {
        let mut values = Values::default();
        values.set(Field::Title, title);
        Row {
            id,
            song: Song {
                path: PathBuf::from("/m").join(name),
                values,
                kind: "MP3".into(),
                duration: Duration::from_millis(61_600),
                bitrate: 0,
                size: 1_250_000,
                read_only: false,
                error: None,
            },
        }
    }

    #[test]
    fn sorts_filters_and_replaces() {
        let mut l = List::new(vec!["title".into()], Lang::It);
        l.add([
            row(2, "b.mp3", "Largo"),
            row(1, "a.mp3", ""),
            row(3, "c.mp3", "Allegro"),
            row(9, "a.mp3", "twice"),
        ]);
        l.arrange();
        let ids = |l: &List| l.shown.iter().map(|i| l.rows[*i].id).collect::<Vec<_>>();
        assert_eq!(ids(&l), [1, 2, 3]);
        l.sort = Some(("title".into(), false));
        l.arrange();
        assert_eq!(ids(&l), [3, 2, 1], "the one without a title goes last");
        l.turn("title");
        assert_eq!(ids(&l), [1, 2, 3], "back to how they were found");
        l.turn("title");
        assert_eq!(l.sort, Some(("title".into(), true)));
        l.turn("title");
        assert_eq!(ids(&l), [3, 2, 1]);
        l.filter = "lar mp3".into();
        l.arrange();
        assert_eq!(ids(&l), [2]);
        assert_eq!(l.targets().len(), 1);
        l.replace(Path::new("/m/b.mp3"), row(0, "z.mp3", "Lento").song);
        assert!(l.has(Path::new("/m/z.mp3")) && !l.has(Path::new("/m/b.mp3")));
        l.remove(&[2].into());
        assert_eq!(l.rows.len(), 2);
        assert_eq!(clock(Duration::from_millis(61_600)), "1:02");
        assert_eq!(megabytes(Lang::It, 1_250_000), "1,2 MB");
    }
}
