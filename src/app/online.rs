//! "Search online": the releases the chosen service knows on the left, and on the right which track each file is.

use super::dialogs::Dialog;
use super::list::clock;
use super::panel::shown;
use super::{App, Job, Msg};
use crate::look::{self, Kind, Pal, checkbox, labelled, pal, press, text, u};
use bollino::field::{Field, Values};
use bollino::i18n::{files, tr};
use bollino::musicbrainz::{Album, Clue, NetError, PATIENCE, Release, Source, Track, pair};
use bollino::tags::{CoverEdit, Edit};
use gpui_kit::component::input::InputState;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, FontWeight, ObjectFit, RenderImage, Role, SharedString, Window, div, img, px,
};
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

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
        image: Option<Arc<RenderImage>>,
    },
    Missing,
}

/// What is known of a file when the search opens. The tracks are paired with these, and not with the list, which may
/// have grown in the meantime.
struct Known {
    values: Values,
    name: String,
    length: Duration,
}

/// The track of each of `files`, in their order.
fn pairs_of(files: &[Known], tracks: &[Track]) -> Vec<Option<usize>> {
    let clues: Vec<Clue> = files
        .iter()
        .map(|k| Clue {
            values: &k.values,
            name: &k.name,
            length: k.length,
        })
        .collect();
    pair(&clues, tracks)
}

/// A cover from the network, with its preview.
pub type Fetched = Result<(Vec<u8>, Option<Arc<RenderImage>>), NetError>;

pub struct Finder {
    artist: Entity<InputState>,
    album: Entity<InputState>,
    results: Results,
    picked: Option<usize>,
    chosen: Chosen,
    front: Front,
    files: Vec<PathBuf>,
    /// The same files, one for one.
    known: Vec<Known>,
    /// The track of each file.
    pairs: Vec<Option<usize>>,
    want: [bool; GIVEN.len()],
    want_cover: bool,
    /// Late answers to questions already left behind are thrown away.
    generation: Arc<AtomicU64>,
    /// Since when the service has been busy, while it is asked again.
    waiting: Option<Instant>,
    source: Source,
}

/// A question that was asked, and what is needed to know whether its answer is still wanted.
struct Question {
    generation: u64,
    now: Arc<AtomicU64>,
    msg: async_channel::Sender<Msg>,
    /// When to stop asking a busy service: it counts from the first time it was.
    end: Cell<Option<Instant>>,
}

impl Question {
    /// Tells the window that the service is busy and lets the time pass. `false` when nobody waits for the answer any more,
    /// or it has been too long.
    fn wait(&self, time: Duration) -> bool {
        let _ = self.msg.send_blocking(Msg::Waiting(self.generation));
        let now = Instant::now();
        let end = self.end.get().unwrap_or(now + PATIENCE);
        self.end.set(Some(end));
        if now >= end {
            return false;
        }
        let until = end.min(now + time);
        while self.now.load(Ordering::Relaxed) == self.generation {
            if Instant::now() >= until {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    }
}

impl Finder {
    /// Leaves behind what was asked before, and gives the number of what comes next.
    pub(super) fn turn(&mut self) -> u64 {
        self.waiting = None;
        self.generation.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn is_now(&self, generation: u64) -> bool {
        self.generation.load(Ordering::Relaxed) == generation
    }

    pub fn new(window: &mut Window, cx: &mut Context<App>) -> Self {
        Self {
            artist: cx.new(|cx| InputState::new(window, cx)),
            album: cx.new(|cx| InputState::new(window, cx)),
            results: Results::Idle,
            picked: None,
            chosen: Chosen::None,
            front: Front::None,
            files: Vec::new(),
            known: Vec::new(),
            pairs: Vec::new(),
            want: [true; GIVEN.len()],
            want_cover: true,
            generation: Arc::default(),
            waiting: None,
            source: Source::default(),
        }
    }
}

impl App {
    pub(super) fn open_online(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() || self.list(cx).rows.is_empty() {
            return;
        }
        self.commit(window, cx);
        let (files, known, artist, album) = {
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
            let good = rows.iter().filter(|r| r.song.error.is_none());
            let (files, known): (Vec<_>, Vec<_>) = good
                .map(|r| {
                    let name = r.song.path.file_stem().unwrap_or_default();
                    let known = Known {
                        values: r.song.values.clone(),
                        name: name.to_string_lossy().into_owned(),
                        length: r.song.duration,
                    };
                    (r.song.path.clone(), known)
                })
                .unzip();
            (files, known, artist, album)
        };
        self.set_front(Front::None, cx);
        let f = &mut self.finder;
        f.files = files;
        f.known = known;
        f.pairs = vec![None; f.files.len()];
        f.results = Results::Idle;
        f.picked = None;
        f.chosen = Chosen::None;
        f.source = self.config.source;
        f.turn();
        let asked = !album.is_empty() && !artist.is_empty();
        f.artist.update(cx, |i, cx| i.set_value(artist, window, cx));
        f.album.update(cx, |i, cx| i.set_value(album, window, cx));
        self.show(Dialog::Online, window, cx);
        let input = self.finder.album.clone();
        input.update(cx, |i, cx| i.focus(window, cx));
        if asked {
            self.search_online(cx);
        }
    }

    pub(super) fn search_online(&mut self, cx: &mut Context<Self>) {
        let artist = self.finder.artist.read(cx).value().to_string();
        let album = self.finder.album.read(cx).value().to_string();
        if artist.trim().is_empty() && album.trim().is_empty() {
            return;
        }
        self.set_front(Front::None, cx);
        let f = &mut self.finder;
        let generation = f.turn();
        f.results = Results::Asking;
        f.picked = None;
        f.chosen = Chosen::None;
        let (source, now) = (f.source, f.generation.clone());
        let (client, msg) = (self.client.clone(), self.msg.clone());
        std::thread::spawn(move || {
            let question = Question {
                generation,
                now,
                msg: msg.clone(),
                end: Cell::default(),
            };
            let found = client.search(source, &artist, &album, &|time| question.wait(time));
            let _ = msg.send_blocking(Msg::Releases { generation, found });
        });
        cx.notify();
    }

    pub(super) fn on_waiting(&mut self, generation: u64, cx: &mut Context<Self>) {
        if !self.finder.is_now(generation) || self.finder.waiting.is_some() {
            return;
        }
        self.finder.waiting = Some(Instant::now());
        // The seconds go by on the window until there is an answer.
        cx.spawn(async move |app, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                let still = app.update(cx, |app, cx| {
                    cx.notify();
                    app.finder.is_now(generation) && app.finder.waiting.is_some()
                });
                if !still.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn on_releases(
        &mut self,
        generation: u64,
        found: Result<Vec<Release>, NetError>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.finder.is_now(generation) {
            return;
        }
        self.finder.waiting = None;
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
        let release = r.clone();
        self.set_front(Front::Asking, cx);
        let f = &mut self.finder;
        let generation = f.turn();
        f.picked = Some(n);
        f.chosen = Chosen::Asking;
        f.pairs.fill(None);
        let (source, now) = (f.source, f.generation.clone());
        let (client, msg) = (self.client.clone(), self.msg.clone());
        std::thread::spawn({
            let (client, msg, id) = (client.clone(), msg.clone(), release.id.clone());
            move || {
                let question = Question {
                    generation,
                    now,
                    msg: msg.clone(),
                    end: Cell::default(),
                };
                let album = client.album(source, &id, &|time| question.wait(time));
                let _ = msg.send_blocking(Msg::Album { generation, album });
            }
        });
        std::thread::spawn(move || {
            let cover = client.cover(&release).map(|data| {
                let image = shown(&data);
                (data, image)
            });
            let _ = msg.send_blocking(Msg::Cover { generation, cover });
        });
        cx.notify();
    }

    pub(super) fn on_album(&mut self, generation: u64, album: Result<Album, NetError>) {
        let f = &mut self.finder;
        if !f.is_now(generation) {
            return;
        }
        f.waiting = None;
        match album {
            Ok(a) => {
                f.pairs = pairs_of(&f.known, &a.tracks);
                f.chosen = Chosen::Some(a);
            }
            Err(e) => f.chosen = Chosen::Failed(e),
        }
    }

    pub(super) fn on_cover(&mut self, generation: u64, cover: Fetched, cx: &mut Context<Self>) {
        if self.finder.is_now(generation) {
            let front = match cover {
                Ok((data, image)) => Front::Some {
                    data: Arc::new(data),
                    image,
                },
                Err(_) => Front::Missing,
            };
            self.set_front(front, cx);
        }
    }

    /// Changes the cover on show, and lets go of the one before.
    fn set_front(&mut self, new: Front, cx: &mut Context<Self>) {
        if let Front::Some { image: Some(old), .. } = std::mem::replace(&mut self.finder.front, new) {
            cx.drop_image(old, None);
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
            .child(self.dialog_title(tr(l, "online_title").replace("{}", f.source.name()), p))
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

    /// What to show while the answer is on its way.
    fn asking(&self, p: Pal) -> AnyElement {
        let l = self.lang();
        let Some(since) = self.finder.waiting else {
            return note(tr(l, "searching"), p);
        };
        let left = PATIENCE.saturating_sub(since.elapsed()).as_secs_f32().ceil();
        h_flex()
            .size_full()
            .items_start()
            .gap(u(10.0))
            .p(u(20.0))
            .child(Spinner::new().with_size(px(18.0 * self.zoom)).color(p.accent))
            .child(
                text(
                    tr(l, "net_waiting").replace("{}", self.finder.source.name()),
                    13.0,
                    p.muted,
                )
                .flex_1()
                .min_w_0(),
            )
            .child(
                text(format!("{left} s"), 13.0, p.text)
                    .flex_shrink_0()
                    .whitespace_nowrap(),
            )
            .into_any_element()
    }

    fn releases(&self, cx: &mut Context<Self>) -> AnyElement {
        let l = self.lang();
        let p = pal(cx);
        let all = match &self.finder.results {
            Results::Idle => return note(tr(l, "online_hint"), p),
            Results::Asking => return self.asking(p),
            Results::Failed(e) => return trouble(e.text(l, self.finder.source), p),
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
                .when(!on, |s| s.hover(move |s| s.bg(p.hover.opacity(0.5))))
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
            Chosen::Asking => return self.asking(p),
            Chosen::Failed(e) => return trouble(e.text(l, self.finder.source), p),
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

fn note(s: impl Into<SharedString>, p: Pal) -> AnyElement {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_goes_to_the_file_it_was_found_for() {
        let known = |title: &str, name: &str| {
            let mut values = Values::default();
            values.set(Field::Title, title);
            Known {
                values,
                name: name.into(),
                length: Duration::from_secs(100),
            }
        };
        let track = |n: usize, title: &str| Track {
            title: title.into(),
            disc: 1,
            number: n,
            length: Some(Duration::from_secs(100)),
            ..Track::default()
        };
        let files = [known("Something else", "x"), known("Largo", "y"), known("Allegro", "z")];
        let pairs = pairs_of(&files, &[track(1, "Allegro"), track(2, "Largo")]);
        assert_eq!(pairs, [None, Some(1), Some(0)]);
    }
}
