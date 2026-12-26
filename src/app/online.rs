//! "Search online": the releases MusicBrainz knows on the left, and on the right which track each file is.

use super::dialogs::Dialog;
use super::list::clock;
use super::panel::image_of;
use super::{App, Job, Msg};
use crate::look::{self, Kind, Pal, checkbox, labelled, pal, press, text, u};
use bollino::field::Field;
use bollino::i18n::{files, tr};
use bollino::musicbrainz::{Album, Clue, NetError, Release, pair};
use bollino::tags::{CoverEdit, Edit};
use gpui_kit::component::input::InputState;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, Entity, FontWeight, Image, ObjectFit, Role, Window, div, img, px};
use std::path::PathBuf;
use std::sync::Arc;

/// The fields a release can give, in the order of the check boxes.
const GIVEN: [Field; 8] = [
    Field::Title,
    Field::Artist,
    Field::Album,
    Field::AlbumArtist,
    Field::Year,
    Field::Track,
    Field::Disc,
    Field::Genre,
];

enum Results {
    /// Nothing asked yet.
    Idle,
    Asking,
    Some(Vec<Release>),
    Failed(NetError),
}

enum Chosen {
    None,
    Asking,
    Some(Album),
    Failed(NetError),
}

enum Front {
    None,
    Asking,
    Some {
        data: Arc<Vec<u8>>,
        image: Option<Arc<Image>>,
    },
    Missing,
}

pub struct Finder {
    artist: Entity<InputState>,
    album: Entity<InputState>,
    results: Results,
    picked: Option<usize>,
    chosen: Chosen,
    front: Front,
    files: Vec<PathBuf>,
    /// The track of each file.
    pairs: Vec<Option<usize>>,
    want: [bool; GIVEN.len()],
    want_cover: bool,
    /// Late answers to questions already left behind are thrown away.
    generation: u64,
}

impl Finder {
    pub fn new(window: &mut Window, cx: &mut Context<App>) -> Self {
        Self {
            artist: cx.new(|cx| InputState::new(window, cx)),
            album: cx.new(|cx| InputState::new(window, cx)),
            results: Results::Idle,
            picked: None,
            chosen: Chosen::None,
            front: Front::None,
            files: Vec::new(),
            pairs: Vec::new(),
            want: [true; GIVEN.len()],
            want_cover: true,
            generation: 0,
        }
    }
}

impl App {
    pub(super) fn open_online(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() || self.list(cx).rows.is_empty() {
            return;
        }
        self.commit(window, cx);
        let (files, artist, album) = {
            let list = self.list(cx);
            let rows = list.targets();
            let first = |f: Field| {
                let mut values = rows.iter().map(|r| r.song.values.get(f)).filter(|v| !v.is_empty());
                values.next().unwrap_or("").to_string()
            };
            let artist = first(Field::AlbumArtist);
            let artist = if artist.is_empty() {
                first(Field::Artist)
            } else {
                artist
            };
            let mut album = first(Field::Album);
            if album.is_empty() {
                // With no tags the folder is the best guess there is.
                let dir = rows.first().and_then(|r| r.song.path.parent()?.file_name());
                album = dir.map(|d| d.to_string_lossy().replace('_', " ")).unwrap_or_default();
            }
            let files = rows
                .iter()
                .filter(|r| r.song.error.is_none())
                .map(|r| r.song.path.clone())
                .collect();
            (files, artist, album)
        };
        let f = &mut self.finder;
        f.files = files;
        f.pairs = vec![None; f.files.len()];
        f.results = Results::Idle;
        f.picked = None;
        f.chosen = Chosen::None;
        f.front = Front::None;
        f.generation += 1;
        let known = !album.is_empty() && !artist.is_empty();
        f.artist.update(cx, |i, cx| i.set_value(artist, window, cx));
        f.album.update(cx, |i, cx| i.set_value(album, window, cx));
        self.show(Dialog::Online, window, cx);
        let input = self.finder.album.clone();
        input.update(cx, |i, cx| i.focus(window, cx));
        if known {
            self.search_online(cx);
        }
    }

    pub(super) fn search_online(&mut self, cx: &mut Context<Self>) {
        let artist = self.finder.artist.read(cx).value().to_string();
        let album = self.finder.album.read(cx).value().to_string();
        if artist.trim().is_empty() && album.trim().is_empty() {
            return;
        }
        let f = &mut self.finder;
        f.generation += 1;
        f.results = Results::Asking;
        f.picked = None;
        f.chosen = Chosen::None;
        f.front = Front::None;
        let (generation, client, msg) = (f.generation, self.client.clone(), self.msg.clone());
        std::thread::spawn(move || {
            let found = client.search(&artist, &album);
            let _ = msg.send_blocking(Msg::Releases { generation, found });
        });
        cx.notify();
    }

    pub(super) fn on_releases(
        &mut self,
        generation: u64,
        found: Result<Vec<Release>, NetError>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if generation != self.finder.generation {
            return;
        }
        match found {
            Ok(mut all) => {
                // Among releases that fit as well, the ones with as many tracks as there are files come first.
                let n = self.finder.files.len();
                all.sort_by_key(|r| r.tracks != n);
                let any = !all.is_empty();
                self.finder.results = Results::Some(all);
                if any {
                    self.choose_release(0, cx);
                }
            }
            Err(e) => self.finder.results = Results::Failed(e),
        }
    }

    fn choose_release(&mut self, n: usize, cx: &mut Context<Self>) {
        let Results::Some(all) = &self.finder.results else {
            return;
        };
        let Some(r) = all.get(n) else { return };
        let id = r.id.clone();
        let f = &mut self.finder;
        f.generation += 1;
        f.picked = Some(n);
        f.chosen = Chosen::Asking;
        f.front = Front::Asking;
        f.pairs.fill(None);
        let (generation, client, msg) = (f.generation, self.client.clone(), self.msg.clone());
        std::thread::spawn({
            let (client, msg, id) = (client.clone(), msg.clone(), id.clone());
            move || {
                let album = client.album(&id);
                let _ = msg.send_blocking(Msg::Album { generation, album });
            }
        });
        std::thread::spawn(move || {
            let cover = client.cover(&id);
            let _ = msg.send_blocking(Msg::Cover { generation, cover });
        });
        cx.notify();
    }

    pub(super) fn on_album(&mut self, generation: u64, album: Result<Album, NetError>, cx: &mut Context<Self>) {
        if generation != self.finder.generation {
            return;
        }
        match album {
            Ok(a) => {
                let pairs = {
                    let list = self.list(cx);
                    let rows = list.targets();
                    let names: Vec<String> = rows
                        .iter()
                        .map(|r| {
                            r.song
                                .path
                                .file_stem()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned()
                        })
                        .collect();
                    let clues: Vec<Clue> = rows
                        .iter()
                        .zip(&names)
                        .filter(|(r, _)| r.song.error.is_none())
                        .map(|(r, name)| Clue {
                            values: &r.song.values,
                            name,
                            length: r.song.duration,
                        })
                        .collect();
                    pair(&clues, &a.tracks)
                };
                self.finder.pairs = pairs;
                self.finder.pairs.resize(self.finder.files.len(), None);
                self.finder.chosen = Chosen::Some(a);
            }
            Err(e) => self.finder.chosen = Chosen::Failed(e),
        }
    }

    pub(super) fn on_cover(&mut self, generation: u64, cover: Result<Vec<u8>, NetError>) {
        if generation == self.finder.generation {
            self.finder.front = match cover {
                Ok(data) => Front::Some {
                    image: image_of(data.clone(), ""),
                    data: Arc::new(data),
                },
                Err(_) => Front::Missing,
            };
        }
    }

    fn paired(&self) -> usize {
        self.finder.pairs.iter().flatten().count()
    }

    fn apply_online(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let f = &self.finder;
        let Chosen::Some(album) = &f.chosen else { return };
        let front = match &f.front {
            Front::Some { data, .. } if f.want_cover => Some(CoverEdit::Front(data.clone())),
            _ => None,
        };
        let edits: Vec<Edit> = f
            .files
            .iter()
            .zip(&f.pairs)
            .filter_map(|(path, t)| Some((path, album.tracks.get((*t)?)?)))
            .map(|(path, track)| {
                let wanted = album
                    .fields(track)
                    .into_iter()
                    .filter(|(field, _)| GIVEN.iter().zip(f.want).any(|(g, on)| on && g == field));
                let mut e = wanted.fold(Edit::new(path), |e, (field, v)| e.field(field, &v));
                e.cover = front.clone();
                e
            })
            .collect();
        if edits.is_empty() {
            return;
        }
        self.send(Job::Tags(edits));
        self.dismiss(window, cx);
    }

    pub(super) fn online_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let l = self.lang();
        let p = pal(cx);
        let f = &self.finder;
        let ask = h_flex()
            .items_end()
            .gap(u(10.0))
            .px(u(20.0))
            .pb(u(14.0))
            .child(labelled(tr(l, "artist"), look::field(&f.artist, tr(l, "artist"), p), p).flex_1())
            .child(labelled(tr(l, "album"), look::field(&f.album, tr(l, "album"), p), p).flex_1())
            .child(press(
                look::button("search", tr(l, "search"), Kind::Soft, true, p),
                true,
                None,
                cx.listener(|app, _, _, cx| app.search_online(cx)),
            ));
        let n = self.paired();
        let can = n > 0 && matches!(f.chosen, Chosen::Some(_)) && !matches!(f.front, Front::Asking if f.want_cover);
        let go = if n > 0 {
            format!("{} {}", tr(l, "do_write"), files(l, n))
        } else {
            tr(l, "apply").to_string()
        };
        let releases = self.releases(cx);
        let tracks = self.tracks(cx);
        let panel = v_flex()
            .w(u(1040.0))
            .max_w_full()
            .h(u(680.0))
            .max_h_full()
            .child(self.dialog_title(tr(l, "online_title"), p))
            .child(ask)
            .child(
                h_flex()
                    .items_stretch()
                    .flex_1()
                    .min_h_0()
                    .border_t_1()
                    .border_color(p.line)
                    .bg(p.list)
                    .child(
                        div()
                            .w(u(340.0))
                            .flex_shrink_0()
                            .h_full()
                            .border_r_1()
                            .border_color(p.line)
                            .child(releases),
                    )
                    .child(div().flex_1().min_w_0().h_full().child(tracks)),
            )
            .child(self.dialog_foot(cx).child(press(
                look::button("apply", go, Kind::Primary, can, p),
                can,
                None,
                cx.listener(|app, _, window, cx| app.apply_online(window, cx)),
            )));
        self.veil(panel, cx)
    }

    fn releases(&self, cx: &mut Context<Self>) -> AnyElement {
        let l = self.lang();
        let p = pal(cx);
        let all = match &self.finder.results {
            Results::Idle => return note(tr(l, "online_hint"), p),
            Results::Asking => return note(tr(l, "searching"), p),
            Results::Failed(e) => return trouble(e.text(l), p),
            Results::Some(all) if all.is_empty() => return note(tr(l, "no_results"), p),
            Results::Some(all) => all,
        };
        let rows = all.iter().enumerate().map(|(i, r)| {
            let on = self.finder.picked == Some(i);
            let facts = [
                r.date.clone(),
                r.country.clone(),
                r.format.clone(),
                r.label.clone(),
                format!("{} {}", r.tracks, tr(l, "tracks")),
            ];
            let facts = facts
                .into_iter()
                .filter(|f| !f.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            press(
                look::control(
                    ("release", i),
                    Role::Button,
                    format!("{}, {}, {facts}", r.title, r.artist),
                    true,
                    p,
                )
                .aria_selected(on)
                .w_full()
                .px(u(14.0))
                .py(u(8.0))
                .border_b_1()
                .border_color(p.line)
                .when(on, |s| s.bg(p.dim))
                .when(!on, |s| s.hover(move |s| s.bg(p.panel)))
                .child(
                    text(r.title.clone(), 13.0, p.text)
                        .truncate()
                        .when(on, |s| s.font_weight(FontWeight::SEMIBOLD)),
                )
                .child(text(r.artist.clone(), 12.0, p.text).truncate())
                .child(text(facts, 12.0, p.muted).truncate()),
                true,
                None,
                cx.listener(move |app, _, _, cx| app.choose_release(i, cx)),
            )
        });
        v_flex().children(rows).overflow_y_scrollbar().into_any_element()
    }

    fn tracks(&self, cx: &mut Context<Self>) -> AnyElement {
        let l = self.lang();
        let p = pal(cx);
        let f = &self.finder;
        let album = match &f.chosen {
            Chosen::None => {
                let quiet = matches!(f.results, Results::Some(ref r) if !r.is_empty());
                return note(if quiet { tr(l, "pick_release") } else { "" }, p);
            }
            Chosen::Asking => return note(tr(l, "searching"), p),
            Chosen::Failed(e) => return trouble(e.text(l), p),
            Chosen::Some(a) => a,
        };
        let labels: Vec<String> = album
            .tracks
            .iter()
            .map(|t| {
                let n = if album.discs > 1 {
                    format!("{}.{:02}", t.disc, t.number)
                } else {
                    t.number.to_string()
                };
                let length = t.length.map(|d| format!(" ({})", clock(d))).unwrap_or_default();
                format!("{n}. {}{length}", t.title)
            })
            .collect();
        let labels = Arc::new(labels);
        let rows = f.files.iter().zip(&f.pairs).enumerate().map(|(i, (path, track))| {
            let now = *track;
            let label = now.and_then(|t| labels.get(t).cloned());
            let missing = label.is_none();
            let label = label.unwrap_or_else(|| tr(l, "no_track").to_string());
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let app = cx.entity().downgrade();
            let labels = labels.clone();
            let choice = look::opener(("track-of", i), format!("{name}: {label}"), p)
                .w_full()
                .child(
                    text(label, 13.0, if missing { p.muted } else { p.text })
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                )
                .dropdown_menu(move |menu, _, _| {
                    let all = std::iter::once(None).chain((0..labels.len()).map(Some));
                    all.fold(menu.max_h(px(340.0)).scrollable(true), |menu, t| {
                        let app = app.clone();
                        let label = t.map_or(tr(l, "no_track").to_string(), |t| labels[t].clone());
                        menu.item(PopupMenuItem::new(label).checked(t == now).on_click(move |_, _, cx| {
                            app.update(cx, |app, cx| {
                                app.give_track(i, t);
                                cx.notify();
                            })
                            .ok();
                        }))
                    })
                });
            h_flex()
                .h(u(36.0))
                .flex_shrink_0()
                .gap(u(12.0))
                .child(text(name, 13.0, p.text).flex_1().min_w_0().truncate())
                .child(div().w(u(320.0)).flex_shrink_0().child(choice))
        });
        v_flex()
            .size_full()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(v_flex().px(u(16.0)).py(u(6.0)).children(rows).overflow_y_scrollbar()),
            )
            .child(self.wanted(cx))
            .into_any_element()
    }

    /// Gives a track to a file. If another had it, that one is left without.
    fn give_track(&mut self, file: usize, track: Option<usize>) {
        let pairs = &mut self.finder.pairs;
        if track.is_some() {
            for t in pairs.iter_mut().filter(|t| **t == track) {
                *t = None;
            }
        }
        if let Some(t) = pairs.get_mut(file) {
            *t = track;
        }
    }

    /// Which fields to write, and the cover.
    fn wanted(&self, cx: &mut Context<Self>) -> Div {
        let l = self.lang();
        let p = pal(cx);
        let f = &self.finder;
        let boxes = GIVEN.into_iter().enumerate().map(|(i, field)| {
            press(
                checkbox(("want", i), field.label(l), f.want[i], p),
                true,
                None,
                cx.listener(move |app, _, _, cx| {
                    app.finder.want[i] = !app.finder.want[i];
                    cx.notify();
                }),
            )
        });
        let frame = div()
            .size(u(72.0))
            .flex_shrink_0()
            .rounded(px(6.0))
            .overflow_hidden()
            .border_1()
            .border_color(p.line);
        let cover = match &f.front {
            Front::Some { image: Some(i), .. } => frame
                .child(img(i.clone()).size_full().object_fit(ObjectFit::Cover))
                .into_any_element(),
            _ => frame
                .flex()
                .items_center()
                .justify_center()
                .child(look::icon("cover", 26.0, p.edge))
                .into_any_element(),
        };
        let cover_line = match f.front {
            Front::Missing => text(tr(l, "cover_missing"), 12.0, p.muted)
                .h(u(26.0))
                .pt(u(5.0))
                .into_any_element(),
            _ => press(
                checkbox("want-cover", tr(l, "cover"), f.want_cover, p),
                true,
                None,
                cx.listener(|app, _, _, cx| {
                    app.finder.want_cover = !app.finder.want_cover;
                    cx.notify();
                }),
            ),
        };
        h_flex()
            .flex_shrink_0()
            .items_start()
            .gap(u(14.0))
            .px(u(16.0))
            .py(u(12.0))
            .border_t_1()
            .border_color(p.line)
            .bg(p.panel)
            .child(cover)
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .flex_wrap()
                    .gap_x(u(16.0))
                    .gap_y(u(2.0))
                    .children(boxes)
                    .child(cover_line),
            )
    }
}

fn note(s: &'static str, p: Pal) -> AnyElement {
    div()
        .size_full()
        .p(u(20.0))
        .child(text(s, 13.0, p.muted))
        .into_any_element()
}

fn trouble(s: String, p: Pal) -> AnyElement {
    h_flex()
        .size_full()
        .items_start()
        .gap(u(6.0))
        .p(u(20.0))
        .child(look::icon("warning", 16.0, p.warn))
        .child(
            text(s, 13.0, p.warn)
                .flex_1()
                .min_w_0()
                .font_weight(FontWeight::SEMIBOLD),
        )
        .into_any_element()
}
