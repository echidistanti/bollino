//! How the window looks: colours for the light and the dark appearance, text, and the controls the component library does
//! not draw the way this window wants. The greys and the shapes are those of Stiva, Pressa and RenameBot; the red is
//! Bollino's, unless the user picks another accent. Since red can be the accent, trouble is amber and always comes with a sign and a word.

use bollino::config::Config;
use bollino::theme::{Accent, Shades};
use gpui_kit::base::A11yDisabledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode, TitleBar, h_flex, tooltip::Tooltip, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, AnyView, App, Bounds, BoxShadow, ClickEvent, ClipboardEntry, DefiniteLength, Div, ElementId, Entity,
    ExternalPaths, Global, Hsla, MouseButton, PathBuilder, Pixels, Point, Rems, Role, SharedString, Stateful, Svg,
    TextRun, Toggled, Window, WindowAppearance, WindowBounds, WindowControlArea, WindowDecorations, WindowOptions,
    canvas, div, font, point, px, relative, rems, rgb, size, svg, white,
};
use std::path::PathBuf;
use std::rc::Rc;

/// The size of text the library calls one rem.
const REM: f32 = 16.0;

/// The colours in use.
#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: Hsla,
    pub panel: Hsla,
    /// The cards that stand on the window, and the lists in them.
    pub list: Hsla,
    pub field: Hsla,
    /// The outline of what one can write in or press.
    pub edge: Hsla,
    /// Behind a button that is not the main one, and the same under the pointer.
    pub soft: Hsla,
    pub soft_hover: Hsla,
    /// Between one part of the window and the next.
    pub line: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub title: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
    /// The accent as text or outline.
    pub accent: Hsla,
    /// Behind a selected row.
    pub dim: Hsla,
    pub warn: Hsla,
    /// The main button, with white on it in both appearances.
    pub fill: Hsla,
    pub fill_hover: Hsla,
}

impl Global for Pal {}

fn palette(dark: bool, accent: Accent) -> Pal {
    let c = |hex: u32| -> Hsla { rgb(hex).into() };
    let Shades {
        fill,
        fill_hover,
        text,
        dim,
    } = accent.shades();
    let (fill, fill_hover) = (c(fill), c(fill_hover));
    let side = usize::from(!dark);
    let (accent, dim) = (c(text[side]), c(dim[side]));
    if dark {
        Pal {
            bg: c(0x1a1c1e),
            panel: c(0x222527),
            list: c(0x2a2d30),
            field: c(0x34383b),
            edge: c(0x767b80),
            soft: c(0x34383b),
            soft_hover: c(0x42474c),
            line: c(0x3b4044),
            text: c(0xe8eaec),
            muted: c(0x9ba1a7),
            title: c(0x0f1011),
            hover: c(0x34383b),
            pressed: c(0x4c5258),
            accent,
            dim,
            warn: c(0xe3a63c),
            fill,
            fill_hover,
        }
    } else {
        Pal {
            bg: c(0xecedee),
            panel: c(0xf5f6f7),
            list: c(0xffffff),
            field: c(0xffffff),
            edge: c(0x868b90),
            soft: c(0xe1e4e6),
            soft_hover: c(0xd3d7da),
            line: c(0xdadde0),
            text: c(0x1c1e20),
            muted: c(0x555b61),
            title: c(0xe0e2e4),
            hover: c(0xdcdfe1),
            pressed: c(0xcdd1d4),
            accent,
            dim,
            warn: c(0x855600),
            fill,
            fill_hover,
        }
    }
}

pub fn pal(cx: &App) -> Pal {
    *cx.global::<Pal>()
}

/// Whether the system is dark. `BOLLINO_APPEARANCE` answers for it, for the screenshots.
fn system_dark(cx: &App) -> bool {
    match std::env::var("BOLLINO_APPEARANCE").as_deref() {
        Ok("dark") => true,
        Ok("light") => false,
        _ => matches!(
            cx.window_appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    }
}

/// A length that follows the zoom of the window. `u(12.0)` is 12 pixels at 100%.
pub fn u(pixels: f32) -> Rems {
    rems(pixels / REM)
}

/// Dresses the library in the colours of the window. Called again when the system changes
/// appearance, and when the zoom or the choices of the user do.
pub fn apply(config: &Config, zoom: f32, cx: &mut App) {
    let dark = config.mode.dark(system_dark(cx));
    let p = palette(dark, config.accent);
    cx.set_global(p);
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    Theme::update(cx, |t| {
        t.font_size = px(REM * zoom);
        t.radius = px(8.0);
        t.radius_lg = px(14.0);
        t.shadow = true;
        t.background = p.bg;
        t.foreground = p.text;
        t.border = p.line;
        t.window_border = p.line;
        t.input = p.edge;
        t.ring = p.accent;
        t.caret = p.text;
        t.selection = p.fill.opacity(if dark { 0.55 } else { 0.25 });
        t.muted = p.hover;
        t.muted_foreground = p.muted;
        t.accent = p.hover;
        t.accent_foreground = p.text;
        t.popover = p.panel;
        t.popover_foreground = p.text;
        t.link = p.accent;
        t.primary = p.fill;
        t.primary_hover = p.fill_hover;
        t.primary_active = p.fill;
        t.primary_foreground = white();
        t.secondary = p.field;
        t.secondary_hover = p.hover;
        t.secondary_active = p.pressed;
        t.secondary_foreground = p.text;
        t.button_secondary = p.field;
        t.button_secondary_hover = p.hover;
        t.button_secondary_active = p.pressed;
        t.button_secondary_foreground = p.text;
        t.table = p.list;
        t.table_head = p.list;
        t.table_head_foreground = p.muted;
        t.table_even = p.list;
        t.table_hover = p.hover.opacity(0.5);
        t.table_active = p.dim;
        t.table_active_border = p.dim;
        t.table_row_border = p.line;
        t.list_active = p.dim;
        t.list_hover = p.hover;
        t.title_bar = p.title;
        t.title_bar_border = p.title;
        t.progress_bar = p.fill;
        t.scrollbar = p.list.opacity(0.0);
        t.scrollbar_thumb = p.edge.opacity(0.6);
        t.scrollbar_thumb_hover = p.edge;
        t.drag_border = p.accent;
    });
}

/// On Linux, the font fontconfig gives for "sans-serif", as the rest of the desktop shows it: the library would look
/// for one few systems have and fall back on a list of its own. Windows and macOS already get theirs. Called once,
/// after the first `apply`.
pub fn use_system_font(cx: &mut App) {
    if !cfg!(target_os = "linux") {
        return;
    }
    let asked = std::process::Command::new("fc-match")
        .args(["-f", "%{family[0]}", "sans-serif:weight=80"])
        .output();
    let Some(family) = asked
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
    else {
        return;
    };
    if cx.text_system().all_font_names().contains(&family) {
        Theme::update(cx, |t| t.font_family = family.into());
    }
}

/// The height of a line that the interface font itself asks for, which is what egui used; without this GPUI spreads
/// lines to 1.6 times the size of the text. For `.line_height(..)` on the root of the window.
pub fn line_height(cx: &App) -> DefiniteLength {
    let fonts = cx.text_system();
    let id = fonts.resolve_font(&font(cx.theme().font_family.clone()));
    let tall = f32::from(fonts.ascent(id, px(100.0))).abs() + f32::from(fonts.descent(id, px(100.0))).abs();
    relative((tall / 100.0).clamp(1.1, 1.6))
}

/// On Linux the shadow around a window that draws its own frame is part of its surface: 20 pixels on every side, so this
/// is what the size GPUI knows has more than the window as it is seen. An app that saves its size has to take it off.
pub const SHADOW: f32 = if cfg!(target_os = "linux") { 40.0 } else { 0.0 };

fn on_wayland() -> bool {
    ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()))
}

/// How the window opens: no frame of the system, since `title_bar` draws it, except for the three buttons on macOS.
/// `start` and `min` are the measures of the window as it is seen.
pub fn window_options(app_id: &str, title: &str, start: [f32; 2], min: [f32; 2], cx: &App) -> WindowOptions {
    // An X11 window counts the shadow in its size. A Wayland compositor hears the size before the library adds the
    // shadow, and gives it back as the size of the window as it is seen (measured on sway).
    let shadow = if on_wayland() { 0.0 } else { SHADOW };
    let (start, min) = (start.map(|side| side + shadow), min.map(|side| side + shadow));
    let bounds = Bounds::centered(None, size(px(start[0]), px(start[1])), cx);
    let mut options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(min[0]), px(min[1]))),
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some(app_id.to_owned()),
        ..TitleBar::window_options()
    };
    if let Some(bar) = &mut options.titlebar {
        bar.title = Some(title.to_owned().into());
    }
    options
}

#[derive(Clone, Copy, PartialEq)]
pub enum Caption {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// One button of the title bar. Not a stop of the Tab key: the caption buttons of a window never are, the system has
/// keys for them. On Windows the system does the click, from the area declared here.
pub fn caption_button(
    id: &'static str,
    icon: Caption,
    label: SharedString,
    p: Pal,
    act: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let hover = if icon == Caption::Close {
        rgb(0xe81123).into()
    } else {
        p.hover
    };
    let hover_ink = if icon == Caption::Close { white() } else { p.text };
    let tip = label.clone();
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .w(u(46.0))
        .h_full()
        .text_color(p.muted)
        // Over the bar that drags the window: without this Windows would take a click here for a grab of the bar.
        .occlude()
        .hover(move |s| s.bg(hover).text_color(hover_ink))
        .when(cfg!(windows), |s| {
            s.window_control_area(match icon {
                Caption::Minimize => WindowControlArea::Min,
                Caption::Maximize | Caption::Restore => WindowControlArea::Max,
                Caption::Close => WindowControlArea::Close,
            })
        })
        .when(!cfg!(windows), |s| {
            // Without this the press would also start moving the window.
            s.on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                act(window, cx);
            })
        })
        .child(
            canvas(
                |_, _, _| (),
                move |b, _, window, _| {
                    // Grey, and white under the pointer: the colour the button gives its text.
                    let ink = window.text_style().color;
                    let k = f32::from(window.rem_size()) / REM;
                    let c = b.center();
                    let at = |x: f32, y: f32| c + point(px(x * k), px(y * k));
                    let frame = |a: Point<Pixels>, b: Point<Pixels>| [a, point(b.x, a.y), b, point(a.x, b.y), a];
                    match icon {
                        Caption::Minimize => stroke(window, &[at(-5.0, 0.0), at(5.0, 0.0)], 1.3, ink),
                        Caption::Maximize => stroke(window, &frame(at(-5.0, -5.0), at(5.0, 5.0)), 1.3, ink),
                        Caption::Restore => {
                            stroke(window, &frame(at(-5.0, -3.0), at(3.0, 5.0)), 1.3, ink);
                            stroke(window, &[at(-2.0, -5.0), at(5.0, -5.0), at(5.0, 2.0)], 1.3, ink);
                        }
                        Caption::Close => {
                            stroke(window, &[at(-5.0, -5.0), at(5.0, 5.0)], 1.6, ink);
                            stroke(window, &[at(-5.0, 5.0), at(5.0, -5.0)], 1.6, ink);
                        }
                    }
                },
            )
            .size_full(),
        )
}

/// The outline that shows which control the keyboard has reached. A shadow, so it takes no room and moves nothing.
pub fn ring(p: Pal) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.0), px(0.0), p.accent).spread_radius(px(2.0))]
}

/// What every hand-made control starts from: a name and a role for a screen reader, a stop of the Tab key, and the ring
/// while the keyboard is on it. Enter and Space click it, as the mouse does.
pub fn control(
    id: impl Into<ElementId>,
    role: Role,
    name: impl Into<SharedString>,
    enabled: bool,
    p: Pal,
) -> Stateful<Div> {
    let el = div().id(id).role(role).aria_label(name);
    if enabled {
        el.focusable().tab_stop(true).focus_visible(move |s| s.shadow(ring(p)))
    } else {
        el.opacity(0.45)
    }
}

/// Ends a control: what a press does and its tooltip, or its being off for a screen reader too.
pub fn press(
    el: Stateful<Div>,
    enabled: bool,
    hint: Option<SharedString>,
    on_press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let el = if enabled { el.on_click(on_press) } else { el };
    el.when_some(hint, |el, hint| el.tooltip(tip(hint)))
        .a11y_disabled(!enabled)
        .into_any_element()
}

pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text: SharedString = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// The one action of the moment.
    Primary,
    Soft,
    /// Text only, until the pointer is over it.
    Ghost,
}

/// A capsule with a word in it.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: Kind,
    enabled: bool,
    p: Pal,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let clear = p.field.opacity(0.0);
    let (ink, bg, hover) = match kind {
        Kind::Primary => (white(), p.fill, p.fill_hover),
        Kind::Soft => (p.text, p.soft, p.soft_hover),
        Kind::Ghost => (p.accent, clear, p.hover),
    };
    control(id, Role::Button, label.clone(), enabled, p)
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .h(u(34.0))
        .px(u(if kind == Kind::Ghost { 8.0 } else { 15.0 }))
        .rounded_full()
        .bg(bg)
        .text_size(u(14.0))
        .text_color(ink)
        .whitespace_nowrap()
        .when(enabled, |s| {
            s.hover(move |s| s.bg(hover)).active(move |s| s.bg(hover.opacity(0.8)))
        })
        .child(label)
}

/// One of Bollino's icons, by file name.
pub fn icon(name: &'static str, size: f32, color: Hsla) -> Svg {
    svg()
        .path(SharedString::from(format!("bollino/{name}.svg")))
        .size(u(size))
        .flex_shrink_0()
        .text_color(color)
}

pub fn text(s: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
    let s: SharedString = s.into();
    div().text_size(u(size)).text_color(color).child(s)
}

/// A line of the amber kind: the sign and the words.
pub fn warning(s: impl Into<SharedString>, size: f32, p: Pal) -> Div {
    h_flex()
        .gap(u(5.0))
        .items_center()
        .child(icon("warning", size + 3.0, p.warn))
        .child(text(s, size, p.warn).font_weight(gpui_kit::FontWeight::SEMIBOLD))
}

/// A short word on a wash of amber: what is wrong with a file.
pub fn chip(s: impl Into<SharedString>, p: Pal) -> Div {
    text(s, 12.0, p.warn)
        .flex_shrink_0()
        .px(u(9.0))
        .py(u(2.0))
        .rounded_full()
        .bg(p.warn.opacity(0.14))
        .whitespace_nowrap()
}

/// What the parts of the window stand on.
pub fn card(p: Pal) -> Div {
    div().rounded(px(12.0)).border_1().border_color(p.line).bg(p.list)
}

/// A button that opens a list to choose from. The caller adds the text and the list.
pub fn opener(id: impl Into<ElementId>, name: impl Into<SharedString>, p: Pal) -> Button {
    Button::new(id)
        .accessibility_label(name)
        .secondary()
        .h(u(32.0))
        .border_1()
        .border_color(p.edge)
        .dropdown_caret(true)
}

/// A line to write in.
pub fn field(state: &Entity<InputState>, name: impl Into<SharedString>, p: Pal) -> Input {
    let input = Input::new(state)
        .aria_label(name)
        .px(u(8.0))
        .py(px(0.0))
        .rounded(px(8.0))
        .bg(p.field)
        .text_size(u(13.5));
    Styled::h(input, u(32.0))
}

/// A name above a control.
pub fn labelled(label: impl Into<SharedString>, control: impl IntoElement, p: Pal) -> Div {
    v_flex()
        .w_full()
        .gap(u(3.0))
        .child(text(label, 12.5, p.muted))
        .child(control)
}

pub fn checkbox(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool, p: Pal) -> Stateful<Div> {
    let label: SharedString = label.into();
    control(id, Role::CheckBox, label.clone(), true, p)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(u(7.0))
        .h(u(26.0))
        .px(u(2.0))
        .rounded(px(5.0))
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .size(u(16.0))
                .rounded(px(4.0))
                .border_1()
                .border_color(if on { p.fill } else { p.edge })
                .bg(if on { p.fill } else { p.field })
                .when(on, |s| s.child(icon("done", 13.0, white()))),
        )
        .child(text(label, 13.0, p.text))
}

/// A row of choices of which one is on.
pub fn segmented(
    id: &'static str,
    labels: &[&'static str],
    selected: usize,
    p: Pal,
    on_pick: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Div {
    let on_pick = Rc::new(on_pick);
    h_flex()
        .h(u(34.0))
        .p(px(2.0))
        .rounded_full()
        .border_1()
        .border_color(p.line)
        .bg(p.soft)
        .children(labels.iter().enumerate().map(|(n, label)| {
            let on = n == selected;
            let pick = on_pick.clone();
            control((id, n), Role::RadioButton, *label, true, p)
                .aria_selected(on)
                .flex()
                .items_center()
                .h_full()
                .px(u(12.0))
                .rounded_full()
                .border_1()
                .border_color(if on { p.accent } else { p.accent.opacity(0.0) })
                .text_size(u(13.5))
                .text_color(if on { p.accent } else { p.text })
                .when(on, |s| s.bg(p.dim).font_weight(gpui_kit::FontWeight::SEMIBOLD))
                .when(!on, |s| s.hover(move |s| s.bg(p.soft_hover)))
                .on_click(move |_, window, cx| pick(n, window, cx))
                .child(*label)
        }))
}

/// The accents to choose from, as a row of dots: each a radio button named by its colour, which shows under the pointer
/// too. `names` go as `Accent::ALL`.
pub fn swatches(
    id: &'static str,
    names: impl IntoIterator<Item = &'static str>,
    selected: Accent,
    p: Pal,
    on_pick: impl Fn(Accent, &mut Window, &mut App) + 'static,
) -> Div {
    let on_pick = Rc::new(on_pick);
    let dots = Accent::ALL
        .into_iter()
        .zip(names)
        .enumerate()
        .map(|(n, (accent, name))| {
            let (on, pick) = (accent == selected, on_pick.clone());
            let sample: Hsla = rgb(accent.shades().fill_hover).into();
            let el = control((id, n), Role::RadioButton, name, true, p)
                .aria_selected(on)
                .flex_shrink_0()
                .size(u(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_2()
                .border_color(if on { p.text } else { p.text.opacity(0.0) })
                .when(!on, |s| s.hover(move |s| s.border_color(p.edge)))
                .child(div().size(u(18.0)).rounded_full().bg(sample));
            press(el, true, Some(name.into()), move |_, window, cx| {
                pick(accent, window, cx)
            })
        });
    h_flex().gap(u(4.0)).children(dots)
}

/// A thin bar that fills as the work goes on.
pub fn bar(fraction: f32, p: Pal) -> Div {
    div()
        .w(u(160.0))
        .h(u(5.0))
        .rounded_full()
        .overflow_hidden()
        .bg(p.line)
        .child(
            div()
                .h_full()
                .rounded_full()
                .w(relative(fraction.clamp(0.0, 1.0)))
                .bg(p.fill),
        )
}

const DROP_GROUP: &str = "drop-files";

/// Makes the whole of `el` take files dragged from the file manager, wherever they are let go. Works on Windows, macOS,
/// X11 and native Wayland. `drop_cover` shows it, in whatever part of `el` it is put.
pub fn drop_zone(el: Stateful<Div>, on_files: impl Fn(Vec<PathBuf>, &mut Window, &mut App) + 'static) -> Stateful<Div> {
    el.relative()
        .group(DROP_GROUP)
        .on_drop(move |paths: &ExternalPaths, window, cx| {
            cx.stop_propagation();
            on_files(paths.paths().to_vec(), window, cx);
        })
}

/// Covers the element it is put in (which has to be `relative`) with `label` while files are over the `drop_zone`
/// around it. It goes in last, to be above everything else.
pub fn drop_cover(label: impl Into<SharedString>, p: Pal) -> Div {
    div()
        .invisible()
        .absolute()
        .inset(px(8.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(14.0))
        .border_2()
        .border_color(p.accent)
        .bg(p.dim.opacity(0.94))
        // GPUI looks at the style for the group only on an element that listens to something itself.
        .drag_over::<ExternalPaths>(|s, _, _, _| s)
        .group_drag_over::<ExternalPaths>(DROP_GROUP, |s| s.visible())
        .child(text(label, 20.0, p.text))
}

/// Whether all of these are pictures, going by their names.
pub fn pictures(paths: &[PathBuf]) -> bool {
    const KINDS: [&str; 9] = ["jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "avif"];
    let picture = |p: &PathBuf| {
        p.extension()
            .is_some_and(|e| KINDS.iter().any(|k| e.eq_ignore_ascii_case(k)))
    };
    !paths.is_empty() && paths.iter().all(picture)
}

/// The picture on the clipboard, copied in a browser or in an image editor.
pub fn clipboard_picture(cx: &App) -> Option<Vec<u8>> {
    cx.read_from_clipboard()?.into_entries().find_map(|e| match e {
        ClipboardEntry::Image(i) => Some(i.bytes),
        _ => None,
    })
}

/// How wide a line of text comes out, at this size and the zoom of now.
pub fn width_of(text: impl Into<SharedString>, size: f32, window: &Window, cx: &App) -> f32 {
    let text: SharedString = text.into();
    let run = TextRun {
        len: text.len(),
        font: font(cx.theme().font_family.clone()),
        color: pal(cx).text,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let size = px(size / REM * f32::from(window.rem_size()));
    f32::from(window.text_system().shape_line(text, size, &[run], None).width)
}

/// The files copied in a file manager. Text on the clipboard is left to the app, which knows how to read paths in it.
pub fn clipboard_files(cx: &App) -> Vec<PathBuf> {
    let Some(item) = cx.read_from_clipboard() else {
        return Vec::new();
    };
    item.entries()
        .iter()
        .filter_map(|e| {
            if let ClipboardEntry::ExternalPaths(p) = e {
                Some(p.paths().to_vec())
            } else {
                None
            }
        })
        .flatten()
        .collect()
}

/// The same in a colour already worked out, such as the one of the text around it.
pub fn stroke(window: &mut Window, points: &[Point<Pixels>], width: f32, color: Hsla) {
    let mut path = PathBuilder::stroke(px(width));
    path.add_polygon(points, false);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How much lighter one is than the other, as WCAG counts it.
    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let light = |c: Hsla| {
            let c = c.to_rgb();
            let [r, g, b] = [c.r, c.g, c.b].map(|v| {
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn every_accent_can_be_read() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = palette(dark, accent);
                for (ink, ground) in [
                    (white(), p.fill),
                    (white(), p.fill_hover),
                    (p.accent, p.dim),
                    (p.accent, p.list),
                    (p.accent, p.panel),
                    (p.accent, p.hover),
                    (p.text, p.dim),
                ] {
                    assert!(contrast(ink, ground) >= 4.5, "{accent:?}, dark: {dark}");
                }
            }
        }
    }
}
