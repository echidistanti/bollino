//! The state of the window and the work behind it. Reading, writing and the network run in threads of their own, which
//! answer with [`Msg`]. The other modules draw the window, one for each part of it.

mod actions;
mod batch;
mod dialogs;
mod list;
mod online;
mod panel;
mod window;

pub use actions::bind as bind_keys;

use crate::look;
use actions::{MenuState, menus};
use batch::Batch;
use bollino::config::{self, Config};
use bollino::history::{Keeper, Peek, Report};
use bollino::i18n::{Lang, files, tr};
use bollino::musicbrainz::{Album, Client, NetError, Release};
use bollino::tags::{Edit, Error, Song, read};
use bollino::{fsx, scan};
use dialogs::Dialog;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::component::table::{TableEvent, TableState};
use gpui_kit::component::{GlobalState, SelectionChange};
use gpui_kit::prelude::*;
use gpui_kit::{App as Cx, Context, Entity, FocusHandle, PathPromptOptions, Subscription, Window};
use list::{List, Row};
use online::Finder;
use panel::Panel;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Work for the thread that writes. One thread, so things happen in the order they were asked for.
enum Job {
    Tags(Vec<Edit>),
    Names(Vec<(PathBuf, PathBuf)>),
    Undo,
    Redo,
    Id3v23(bool),
}

#[derive(Clone, Copy, PartialEq)]
enum Did {
    Tags,
    Names,
    Undo,
    Redo,
}

enum Msg {
    /// What can be undone and redone from the last time.
    Ready {
        undo: Peek,
        redo: Peek,
        /// The history of the last time could not be read.
        lost: bool,
    },
    Found {
        generation: u64,
        files: usize,
    },
    Read {
        generation: u64,
        lot: Vec<(usize, Song)>,
    },
    AllRead {
        generation: u64,
    },
    Progress(usize, usize),
    Done {
        did: Did,
        report: Report,
        /// Each file as it is now, with the path it had.
        songs: Vec<(PathBuf, Song)>,
        undo: Peek,
        redo: Peek,
    },
    Releases {
        generation: u64,
        found: Result<Vec<Release>, NetError>,
    },
    Album {
        generation: u64,
        album: Result<Album, NetError>,
    },
    Cover {
        generation: u64,
        cover: online::Fetched,
    },
}

/// Files being read.
struct Load {
    generation: u64,
    first_id: u64,
    total: usize,
    read: usize,
    /// When the list was last put in order: with a lot of files that is not for every handful that comes in.
    arranged: Option<Instant>,
    stop: Arc<AtomicBool>,
}

/// The line at the foot of the window.
struct Status {
    text: String,
    bad: bool,
    /// It tells of something that can be undone from there.
    undo: bool,
    errors: Vec<(PathBuf, Error)>,
}

impl Status {
    fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            bad: false,
            undo: false,
            errors: Vec::new(),
        }
    }
}

/// Where the keyboard is, as far as the Edit menu cares.
#[derive(Clone, Copy, PartialEq)]
enum Keyboard {
    Text,
    Cover,
    Elsewhere,
}

pub struct App {
    config: Config,
    table: Entity<TableState<List>>,
    menu: Entity<AppMenuBar>,
    menu_state: Option<MenuState>,
    filter: Entity<InputState>,
    panel: Panel,
    dialog: Option<Dialog>,
    batch: Batch,
    finder: Finder,
    status: Option<Status>,
    undo: Peek,
    redo: Peek,
    load: Option<Load>,
    /// Files asked for while others were being read: they go in after.
    waiting: Vec<PathBuf>,
    generation: u64,
    next_id: u64,
    /// The name of what is open, for the title bar.
    place: Option<String>,
    /// How many jobs the writing thread still has.
    jobs: usize,
    progress: Option<(usize, usize)>,
    job: Option<mpsc::Sender<Job>>,
    writer: Option<JoinHandle<()>>,
    msg: async_channel::Sender<Msg>,
    client: Arc<Client>,
    /// A system dialog to choose files is open.
    choosing: bool,
    /// What is being dragged over the window is pictures: they go on the cover, not in the list.
    drag_pictures: bool,
    keyboard: Keyboard,
    full_screen: bool,
    dark: bool,
    zoom: f32,
    /// Where the keyboard is when it is on no control: the shortcuts start from here.
    focus: FocusHandle,
    dialog_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

/// The thread that writes, until the window lets go of its end.
fn writer(jobs: mpsc::Receiver<Job>, msg: async_channel::Sender<Msg>) {
    let mut keeper = Keeper::open(&config::home());
    let _ = msg.send_blocking(Msg::Ready {
        undo: keeper.peek_undo(),
        redo: keeper.peek_redo(),
        lost: keeper.lost,
    });
    while let Ok(job) = jobs.recv() {
        let total = match &job {
            Job::Tags(e) => e.len(),
            Job::Names(n) => n.len(),
            Job::Undo => keeper.peek_undo().map_or(0, |p| p.1),
            Job::Redo => keeper.peek_redo().map_or(0, |p| p.1),
            Job::Id3v23(_) => 0,
        };
        let progress = |n: usize| {
            // Not every file, or the window would do nothing but count.
            if total > 20 && n % 5 == 0 {
                let _ = msg.try_send(Msg::Progress(n, total));
            }
        };
        let (did, report) = match job {
            Job::Tags(edits) => (Did::Tags, keeper.write_tags(&edits, &progress)),
            Job::Names(moves) => (Did::Names, keeper.rename(&moves, &progress)),
            Job::Undo => (Did::Undo, keeper.undo(&progress)),
            Job::Redo => (Did::Redo, keeper.redo(&progress)),
            Job::Id3v23(on) => {
                keeper.id3v23 = on;
                continue;
            }
        };
        let changed = report.changed.iter().map(|(old, new)| (old.clone(), read(new)));
        // A file that could not be written goes back to showing what it holds.
        let failed = report.errors.iter().map(|(p, _)| (p.clone(), read(p)));
        let songs = changed.chain(failed).collect();
        let done = Msg::Done {
            did,
            report,
            songs,
            undo: keeper.peek_undo(),
            redo: keeper.peek_redo(),
        };
        if msg.send_blocking(done).is_err() {
            return;
        }
    }
}

impl App {
    pub fn new(open: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let config = Config::load();
        let lang = config.language();
        let list = List::new(config.columns.clone(), lang);
        let table = cx.new(|cx| TableState::new(list, window, cx).multiple(true).col_selectable(false));
        let filter = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr(lang, "find"))
                .clean_on_escape()
        });
        let (msg, inbox) = async_channel::unbounded();
        let (job, jobs) = mpsc::channel();
        let _ = job.send(Job::Id3v23(config.id3v23));
        let thread = std::thread::spawn({
            let msg = msg.clone();
            move || writer(jobs, msg)
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);

        let picks = table.read(cx).selection_events().clone();
        let subscriptions = vec![
            cx.subscribe_in(&picks, window, |app, _, _: &SelectionChange, window, cx| {
                app.on_pick(window, cx);
            }),
            cx.subscribe_in(&table, window, |app, table, e: &TableEvent, _, cx| match e {
                TableEvent::DoubleClickedRow(_) => app.play(cx),
                TableEvent::RightClickedRow(Some(row)) => {
                    // The menu acts on what is picked: a click elsewhere picks that row first.
                    let row = *row;
                    table.update(cx, |t, cx| {
                        if !t.is_row_selected(row, cx) {
                            t.set_selected_row(row, cx);
                            t.set_right_clicked_row(Some(row), cx);
                        }
                    });
                }
                TableEvent::ColumnWidthsChanged(w) => {
                    let w = w.clone();
                    table.update(cx, |t, _| t.delegate_mut().keep_widths(&w));
                }
                TableEvent::MoveColumn(..) => {
                    app.config.columns = table.read(cx).delegate().columns.clone();
                    app.config.save();
                }
                _ => {}
            }),
            cx.subscribe_in(&filter, window, |app, input, e: &InputEvent, _, cx| {
                if matches!(e, InputEvent::Change) {
                    let text = input.read(cx).value().to_string();
                    app.with_list(cx, |l| {
                        l.filter = text;
                        l.arrange();
                    });
                }
            }),
            // A control that goes away with the keyboard on it gives it back to the window, or no shortcut would work.
            cx.on_focus_lost(window, |app, window, cx| app.release_focus(window, cx)),
            cx.observe_window_appearance(window, |app, _, cx| {
                app.dark = look::system_dark(cx);
                look::apply(app.dark, app.zoom, cx);
                cx.notify();
            }),
            cx.observe_self(|app, cx| app.sync_menus(cx)),
            cx.on_app_quit(|app, cx| {
                app.finish(cx);
                async {}
            }),
        ];
        cx.spawn_in(window, async move |app, cx| {
            while let Ok(m) = inbox.recv().await {
                if app.update_in(cx, |app, window, cx| app.on_msg(m, window, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        let mut app = Self {
            table,
            menu: AppMenuBar::new(cx),
            menu_state: None,
            filter,
            panel: Panel::new(window, cx),
            dialog: None,
            batch: Batch::new(&config, window, cx),
            finder: Finder::new(window, cx),
            status: None,
            undo: None,
            redo: None,
            load: None,
            waiting: Vec::new(),
            generation: 0,
            next_id: 0,
            place: None,
            jobs: 0,
            progress: None,
            job: Some(job),
            writer: Some(thread),
            msg,
            client: Arc::default(),
            choosing: false,
            drag_pictures: false,
            keyboard: Keyboard::Elsewhere,
            full_screen: false,
            dark: look::system_dark(cx),
            zoom: 1.0,
            focus,
            dialog_focus: cx.focus_handle(),
            config,
            _subscriptions: subscriptions,
        };
        app.sync_menus(cx);
        if !open.is_empty() {
            app.open(open, true, window, cx);
        }
        app
    }

    fn lang(&self) -> Lang {
        self.config.language()
    }

    fn list<'a>(&self, cx: &'a Cx) -> &'a List {
        self.table.read(cx).delegate()
    }

    /// Changes the list and has the table look at it again.
    fn with_list<R>(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut List) -> R) -> R {
        let r = self.table.update(cx, |t, cx| {
            let r = f(t.delegate_mut());
            t.refresh(cx);
            cx.notify();
            r
        });
        cx.notify();
        r
    }

    fn release_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
    }

    /// Takes note of what the menus depend on and only the window knows. For when it has been drawn: it asks the drawing.
    fn look_around(&mut self, window: &Window, cx: &mut Context<Self>) {
        let around = window.context_stack();
        let on = |name| around.iter().any(|c| c.contains(name));
        // An open menu has the keyboard for a moment: what it is about is where the keyboard was.
        let keyboard = if on("PopupMenu") {
            self.keyboard
        } else if on("Input") {
            Keyboard::Text
        } else if on(actions::COVER) {
            Keyboard::Cover
        } else {
            Keyboard::Elsewhere
        };
        let full_screen = window.is_fullscreen();
        if (keyboard, full_screen) != (self.keyboard, self.full_screen) {
            (self.keyboard, self.full_screen) = (keyboard, full_screen);
            cx.notify();
        }
    }

    /// Makes the menus again when what they depend on has changed.
    fn sync_menus(&mut self, cx: &mut Context<Self>) {
        let state = self.menu_state(cx);
        if self.menu_state.as_ref() == Some(&state) {
            return;
        }
        if cfg!(target_os = "macos") {
            cx.set_menus(menus(&state));
        } else {
            let owned = menus(&state).into_iter().map(|m| m.owned()).collect();
            GlobalState::global_mut(cx).set_app_menus(owned);
            self.menu.update(cx, |m, cx| m.reload(cx));
        }
        self.menu_state = Some(state);
    }

    // Opening.

    /// Reads `paths` into the list, in place of what is there or after it.
    fn open(&mut self, paths: Vec<PathBuf>, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(window, cx);
        if replace {
            if let Some(load) = self.load.take() {
                load.stop.store(true, Ordering::Relaxed);
            }
            self.waiting.clear();
            self.with_list(cx, List::clear);
            self.table.update(cx, |t, cx| t.clear_selection(cx));
            self.place = place_of(&paths);
            self.load_panel(window, cx);
        } else if self.load.is_some() {
            self.waiting.extend(paths);
            return;
        }
        if self.place.is_none() {
            self.place = place_of(&paths);
        }
        self.status = None;
        self.generation += 1;
        let generation = self.generation;
        let stop = Arc::new(AtomicBool::new(false));
        self.load = Some(Load {
            generation,
            first_id: self.next_id,
            total: 0,
            read: 0,
            arranged: None,
            stop: stop.clone(),
        });
        self.with_list(cx, |l| l.loading = true);
        let msg = self.msg.clone();
        std::thread::spawn(move || {
            let files = scan::collect(&paths, &stop);
            let _ = msg.send_blocking(Msg::Found {
                generation,
                files: files.len(),
            });
            scan::read_all(files, stop, |lot| {
                let _ = msg.send_blocking(Msg::Read { generation, lot });
            });
            let _ = msg.send_blocking(Msg::AllRead { generation });
        });
        cx.notify();
    }

    fn choose(&mut self, folders: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.choosing || self.dialog.is_some() {
            return;
        }
        self.choosing = true;
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: !folders,
            directories: folders,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |app, cx| {
            let answer = answer.await;
            app.update_in(cx, |app, window, cx| {
                app.choosing = false;
                match answer {
                    Ok(Ok(Some(paths))) if !paths.is_empty() => app.open(paths, true, window, cx),
                    Ok(Err(e)) => {
                        app.status = Some(Status {
                            bad: true,
                            ..Status::plain(e.to_string())
                        });
                    }
                    _ => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Reads again the files in the list, keeping their order and what is picked.
    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = self.list(cx).rows.iter().map(|r| r.song.path.clone()).collect();
        if !paths.is_empty() {
            let place = self.place.clone();
            self.open(paths, true, window, cx);
            self.place = place;
        }
    }

    // Answers from the threads.

    fn on_msg(&mut self, m: Msg, window: &mut Window, cx: &mut Context<Self>) {
        let l = self.lang();
        match m {
            Msg::Ready { undo, redo, lost } => {
                (self.undo, self.redo) = (undo, redo);
                if lost {
                    self.status = Some(Status {
                        bad: true,
                        ..Status::plain(tr(l, "history_lost"))
                    });
                }
            }
            Msg::Found { generation, files } => {
                if let Some(load) = self.load.as_mut().filter(|x| x.generation == generation) {
                    load.total = files;
                    self.next_id = load.first_id + files as u64;
                }
            }
            Msg::Read { generation, lot } => {
                if let Some(load) = self.load.as_mut().filter(|x| x.generation == generation) {
                    load.read += lot.len();
                    let first = load.first_id;
                    let arrange = load.arranged.is_none_or(|t| t.elapsed() > Duration::from_millis(250));
                    if arrange {
                        load.arranged = Some(Instant::now());
                    }
                    let rows = lot.into_iter().map(|(i, song)| Row {
                        id: first + i as u64,
                        song,
                    });
                    self.with_list(cx, |l| {
                        l.add(rows);
                        if arrange {
                            l.arrange();
                        }
                    });
                }
            }
            Msg::AllRead { generation } => {
                if self.load.as_ref().is_some_and(|x| x.generation == generation) {
                    let load = self.load.take();
                    self.with_list(cx, |l| {
                        l.loading = false;
                        l.arrange();
                    });
                    if load.is_some_and(|x| x.total == 0) {
                        self.status = Some(Status {
                            bad: true,
                            ..Status::plain(tr(l, "no_audio"))
                        });
                    }
                    if !self.waiting.is_empty() {
                        let more = std::mem::take(&mut self.waiting);
                        self.open(more, false, window, cx);
                    }
                }
            }
            Msg::Progress(n, total) => self.progress = Some((n, total)),
            Msg::Done {
                did,
                report,
                songs,
                undo,
                redo,
            } => {
                self.jobs = self.jobs.saturating_sub(1);
                self.progress = None;
                (self.undo, self.redo) = (undo, redo);
                self.with_list(cx, |l| {
                    for (old, song) in songs {
                        l.replace(&old, song);
                    }
                    // A filter or an order by a field may see things differently now, but rows that jump away from
                    // under the pointer are worse: the list is put in order again when names change only.
                    if did == Did::Names {
                        l.arrange();
                    }
                });
                self.status = Some(told(l, did, report));
                self.refresh_panel(window, cx);
            }
            Msg::Releases { generation, found } => self.on_releases(generation, found, window, cx),
            Msg::Album { generation, album } => self.on_album(generation, album),
            Msg::Cover { generation, cover } => self.on_cover(generation, cover, cx),
        }
        cx.notify();
    }

    // Writing.

    fn send(&mut self, job: Job) {
        if self.job.as_ref().is_some_and(|j| j.send(job).is_ok()) {
            self.jobs += 1;
        } else {
            self.status = Some(Status {
                bad: true,
                ..Status::plain(tr(self.lang(), "writer_gone"))
            });
        }
    }

    fn set_id3v23(&mut self, on: bool) {
        self.config.id3v23 = on;
        self.config.save();
        if let Some(j) = &self.job {
            let _ = j.send(Job::Id3v23(on));
        }
    }

    /// Before the window goes: writes what is in the panel and waits for the thread to end its work.
    fn finish(&mut self, cx: &mut Context<Self>) {
        self.commit_values(cx);
        self.config.save();
        if let Some(load) = &self.load {
            load.stop.store(true, Ordering::Relaxed);
        }
        self.job = None;
        if let Some(w) = self.writer.take() {
            let _ = w.join();
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish(cx);
        window.remove_window();
    }

    fn play(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.first_picked(cx) {
            cx.open_with_system(&p);
        }
    }

    fn first_picked(&self, cx: &Cx) -> Option<PathBuf> {
        let list = self.list(cx);
        if list.picked.is_empty() {
            return None;
        }
        list.targets().first().map(|r| r.song.path.clone())
    }

    /// Files from the clipboard, copied in a file manager or written as paths. A picture goes on the picked files.
    fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        if let Some(data) = look::clipboard_picture(cx) {
            self.cover_data(data, window, cx);
            return;
        }
        let mut paths = look::clipboard_files(cx);
        if paths.is_empty() {
            let text = cx.read_from_clipboard().and_then(|c| c.text());
            paths = fsx::pasted_paths(&text.unwrap_or_default());
        }
        paths.retain(|p| p.exists());
        if look::pictures(&paths) {
            self.cover_from(&paths[0], window, cx);
        } else {
            self.add(paths, window, cx);
        }
    }

    fn add(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = {
            let list = self.list(cx);
            paths.into_iter().filter(|p| !list.has(p)).collect()
        };
        if !paths.is_empty() && self.dialog.is_none() {
            self.open(paths, false, window, cx);
        }
    }

    /// Files let go on the window. The cover takes the pictures let go on it before they get here.
    fn dropped(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag_pictures {
            self.status = Some(Status {
                bad: true,
                ..Status::plain(tr(self.lang(), "cover_elsewhere"))
            });
            cx.notify();
        } else {
            self.add(paths, window, cx);
        }
    }

    fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        self.zoom = (zoom.clamp(0.7, 2.0) * 10.0).round() / 10.0;
        look::apply(self.dark, self.zoom, cx);
        let zoom = self.zoom;
        self.with_list(cx, |l| {
            l.zoom = zoom;
            l.forget_widths();
        });
    }
}

/// What to say of a job that is over.
fn told(l: Lang, did: Did, report: Report) -> Status {
    let n = report.changed.len();
    let key = match did {
        Did::Tags => "saved",
        Did::Names => "renamed",
        Did::Undo => "undone",
        Did::Redo => "redone",
    };
    let mut text = if n == 0 && report.errors.is_empty() {
        tr(l, "nothing_changed").to_string()
    } else if n == 0 {
        String::new()
    } else {
        format!("{} {}", tr(l, key), files(l, n))
    };
    match report.errors.as_slice() {
        [] => {}
        // One alone is told in full.
        [(path, e)] => {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            text = [text, format!("{name}: {}", e.text(l))]
                .into_iter()
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
        }
        many => {
            let failed = format!("{} {}", files(l, many.len()), tr(l, "failed"));
            text = [text, failed]
                .into_iter()
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
        }
    }
    if report.forgotten {
        text = format!("{text} · {}", tr(l, "err_history"));
    }
    Status {
        text,
        bad: report.forgotten || !report.errors.is_empty(),
        undo: n > 0 && did != Did::Undo,
        errors: report.errors,
    }
}

/// The name of the folder being opened, for the title bar.
fn place_of(paths: &[PathBuf]) -> Option<String> {
    let p = paths.first()?;
    let dir = if p.is_dir() { p.as_path() } else { p.parent()? };
    dir.file_name().map(|n| n.to_string_lossy().into_owned())
}
