//! The Settings window. A program of its own that saves the settings file and tells the running Squiggle about it.
use crate::actions::{self, MODIFIERS, glyph, is_down};
use crate::core::*;
use crate::listener::Listener;
use crate::overlay::smoothed;
use crate::system::{self, Note, Saved};
use eframe::egui::containers::menu::{MenuButton, MenuConfig};
use eframe::egui::{self, Align, Color32, CornerRadius, FontFamily, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke as Line, Ui, pos2, vec2};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

const TITLE: &str = "Squiggle Settings";

enum News {
    Moved(Stroke),
    Finished(Stroke),
    Cancelled,
    Apps(Vec<(String, String)>),
    Chosen(Target, Option<(String, String)>),
}

/// Which action an app, or a key press, is being chosen for.
#[derive(Clone, Copy, PartialEq)]
enum Target {
    Draft,
    Gesture(u64),
    /// The action a gesture has in one place, by position.
    Place(u64, usize),
    /// A new place for a gesture.
    NewPlace(u64),
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Gesture(u64),
    New,
    Edge,
    Dial,
    Options,
}

#[derive(Clone, Copy, PartialEq)]
enum Purpose {
    New,
    Example(u64),
}

#[derive(Clone, Copy)]
struct Ears {
    hotkey: Hotkey,
    edge: EdgeSettings,
}

pub fn run() {
    unsafe {
        // Only one Settings window. Opening it again brings it to the front.
        if let Ok(open) = FindWindowW(None, &HSTRING::from(TITLE)) {
            actions::activate(open);
            return;
        }
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
    let viewport = egui::ViewportBuilder::default().with_title(TITLE).with_inner_size([820.0, 600.0]).with_min_inner_size([700.0, 460.0]).with_icon(icon);
    // Pictures are taken out of sight.
    let pictures = cfg!(debug_assertions) && std::env::var_os("SQUIGGLE_SHOT").is_some();
    let viewport = if pictures { viewport.with_position([-9000.0, -9000.0]).with_active(false).with_taskbar(false) } else { viewport };
    let options = eframe::NativeOptions { viewport, centered: !pictures, ..Default::default() };
    let result = eframe::run_native(TITLE, options, Box::new(|cc| Ok(Box::new(Settings::new(&cc.egui_ctx)))));
    if let Err(error) = result {
        unsafe { MessageBoxW(None, &HSTRING::from(format!("Squiggle's settings couldn't open.\n\n{error}")), w!("Squiggle"), MB_ICONWARNING) };
    }
}

// ---- Following the finger

thread_local!(static HEARING: std::cell::RefCell<Option<(Listener, Sender<News>, Arc<Mutex<Ears>>, egui::Context)>> = const { std::cell::RefCell::new(None) });

fn listen(news: Sender<News>, ears: Arc<Mutex<Ears>>, ctx: egui::Context) {
    unsafe extern "system" fn hear(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if matches!(message, WM_INPUT | WM_TIMER) {
            HEARING.with_borrow_mut(|hearing| {
                let Some((listener, news, ears, ctx)) = hearing else { return };
                let ears = *ears.lock().unwrap();
                (listener.hotkey, listener.edge) = (ears.hotkey, ears.edge);
                let events = if message == WM_INPUT { listener.input(l) } else { listener.tick().into_iter().collect() };
                for (_, event) in events {
                    let _ = news.send(match event {
                        Event::StrokeMoved(s) => News::Moved(s),
                        Event::StrokeFinished(s) => News::Finished(s),
                        Event::StrokeCancelled | Event::EdgeBegan => News::Cancelled,
                        _ => continue,
                    });
                    ctx.request_repaint();
                }
            });
        }
        unsafe { DefWindowProcW(window, message, w, l) }
    }
    std::thread::spawn(move || unsafe {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hear), lpszClassName: w!("SquiggleSettingsEars"), ..Default::default() });
        let Ok(window) = CreateWindowExW(Default::default(), w!("SquiggleSettingsEars"), w!(""), Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) else { return };
        let Ok(listener) = Listener::new(window) else { return };
        HEARING.set(Some((listener, news, ears, ctx)));
        SetTimer(Some(window), 1, 50, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    });
}

// ---- Look

fn icons() -> FontFamily {
    FontFamily::Name("icons".into())
}
fn strong() -> FontFamily {
    FontFamily::Name("strong".into())
}

#[derive(Clone, Copy)]
struct Colours {
    window: Color32,
    side: Color32,
    card: Color32,
    border: Color32,
    pad: Color32,
    text: Color32,
    faint: Color32,
    accent: Color32,
    on_accent: Color32,
    good: Color32,
    bad: Color32,
}

fn colours(ui: &Ui) -> Colours {
    if ui.visuals().dark_mode {
        Colours { window: Color32::from_gray(39), side: Color32::from_gray(32), card: Color32::from_gray(48), border: Color32::from_gray(62), pad: Color32::from_gray(26), text: Color32::from_gray(255), faint: Color32::from_gray(176), accent: Color32::from_rgb(76, 160, 255), on_accent: Color32::BLACK, good: Color32::from_rgb(61, 210, 104), bad: Color32::from_rgb(255, 159, 46) }
    } else {
        Colours { window: Color32::from_gray(249), side: Color32::from_gray(240), card: Color32::WHITE, border: Color32::from_gray(224), pad: Color32::WHITE, text: Color32::from_gray(26), faint: Color32::from_gray(94), accent: Color32::from_rgb(0, 103, 192), on_accent: Color32::WHITE, good: Color32::from_rgb(23, 128, 61), bad: Color32::from_rgb(184, 84, 0) }
    }
}

fn dress(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut add = |name: &str, file: &str, family: FontFamily| {
        if let Ok(data) = std::fs::read(format!("C:\\Windows\\Fonts\\{file}")) {
            fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(data)));
            fonts.families.entry(family).or_default().insert(0, name.into());
        }
    };
    add("Segoe UI", "segoeui.ttf", FontFamily::Proportional);
    add("Segoe UI Semibold", "seguisb.ttf", strong());
    add("Segoe Fluent Icons", "SegoeIcons.ttf", icons());
    // Every family needs at least one font, and the plain ones fill in for missing characters.
    let plain = fonts.families[&FontFamily::Proportional].clone();
    for family in [strong(), icons()] {
        fonts.families.entry(family).or_default().extend(plain.clone());
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::ThemePreference::System);
    ctx.all_styles_mut(|style| {
        use egui::TextStyle::*;
        for (kind, size) in [(Body, 14.0), (Button, 14.0), (Small, 12.0), (Heading, 20.0)] {
            style.text_styles.insert(kind, FontId::proportional(size));
        }
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(12.0, 5.0);
        style.spacing.interact_size.y = 30.0;
        style.spacing.combo_width = 190.0;
        style.spacing.slider_width = 170.0;
        // Tall enough for every action without scrolling.
        style.spacing.combo_height = 460.0;
        for w in [&mut style.visuals.widgets.inactive, &mut style.visuals.widgets.hovered, &mut style.visuals.widgets.active, &mut style.visuals.widgets.open] {
            w.corner_radius = CornerRadius::same(5);
            w.expansion = 0.0;
        }
    });
    for (theme, face, edge, over, accent) in [
        (egui::Theme::Light, Color32::from_gray(251), Color32::from_gray(208), Color32::from_gray(244), Color32::from_rgb(0, 103, 192)),
        (egui::Theme::Dark, Color32::from_gray(58), Color32::from_gray(76), Color32::from_gray(66), Color32::from_rgb(76, 160, 255)),
    ] {
        ctx.style_mut_of(theme, |style| {
            let v = &mut style.visuals;
            for (w, fill) in [(&mut v.widgets.inactive, face), (&mut v.widgets.hovered, over), (&mut v.widgets.active, over), (&mut v.widgets.open, over)] {
                (w.weak_bg_fill, w.bg_fill, w.bg_stroke) = (fill, fill, Line::new(1.0, edge));
            }
            v.selection.bg_fill = accent.gamma_multiply(0.35);
            v.selection.stroke = Line::new(1.0, accent);
            v.slider_trailing_fill = true;
            v.override_text_color = Some(if v.dark_mode { Color32::WHITE } else { Color32::from_gray(26) });
            v.text_edit_bg_color = Some(if v.dark_mode { Color32::from_gray(30) } else { Color32::WHITE });
        });
    }
}

fn icon(glyph: char, size: f32, colour: Color32) -> RichText {
    RichText::new(glyph.to_string()).font(FontId::new(size, icons())).color(colour)
}

fn title(text: impl Into<String>) -> RichText {
    RichText::new(text).font(FontId::new(14.0, strong()))
}

/// Draws a line the way the mini touchpad does: thinning towards its end, with a dot where it starts.
fn ink(painter: &egui::Painter, stroke: &Stroke, place: impl Fn(&Point) -> Pos2, width: f32, colour: Color32) {
    let Some(start) = stroke.first() else { return };
    painter.circle_filled(place(start), width * 0.92, colour);
    let points: Vec<Pos2> = smoothed(stroke).iter().map(&place).collect();
    for (i, pair) in points.windows(2).enumerate() {
        let t = i as f32 / (points.len() - 1) as f32;
        let w = width * (1.0 - 0.5 * t * t * (3.0 - 2.0 * t));
        painter.line_segment([pair[0], pair[1]], Line::new(w, colour));
        painter.circle_filled(pair[1], w / 2.0, colour);
    }
}

/// Places a stroke in the middle of an area, as big as fits but no bigger than `most` points to the millimetre.
fn fitted(stroke: &Stroke, area: Rect, most: f32) -> impl Fn(&Point) -> Pos2 {
    let b = stroke.bounds();
    let scale = (area.width() / b.width.max(1.0) as f32).min(area.height() / b.height.max(1.0) as f32).min(most);
    let (cx, cy, middle) = (b.x + b.width / 2.0, b.y + b.height / 2.0, area.center());
    move |q| pos2(middle.x + (q.x - cx) as f32 * scale, middle.y - (q.y - cy) as f32 * scale)
}

fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> egui::Response {
    let (area, mut response) = ui.allocate_exact_size(vec2(40.0, 20.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let (value, enabled) = (*on, ui.is_enabled());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, enabled, value, label));
    let c = colours(ui);
    let slide = ui.ctx().animate_bool(response.id, *on);
    let (fill, knob) = if *on { (c.accent, c.on_accent) } else { (Color32::TRANSPARENT, c.faint) };
    ui.painter().rect(area, 10.0, fill, Line::new(1.0, if *on { c.accent } else { c.faint }), egui::StrokeKind::Inside);
    ui.painter().circle_filled(pos2(egui::lerp(area.left() + 10.0..=area.right() - 10.0, slide), area.center().y), 6.0, knob);
    if response.has_focus() {
        ui.painter().rect_stroke(area.expand(3.0), 12.0, Line::new(2.0, c.text), egui::StrokeKind::Outside);
    }
    response
}

fn card(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let c = colours(ui);
    egui::Frame::NONE.fill(c.card).stroke(Line::new(1.0, c.border)).corner_radius(7.0).inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        contents(ui);
    });
}

/// A line in a card: what it is on the left, and its control on the right, which gets the ID of the words
/// so that screen readers can say what it is for.
fn row(ui: &mut Ui, name: &str, detail: &str, control: impl FnOnce(&mut Ui, egui::Id)) {
    let faint = colours(ui).faint;
    let width = ui.available_width();
    let room = (width * 0.52).max(width - 340.0);
    let lines = |ui: &Ui, text: &str, size: f32| ui.fonts_mut(|f| f.layout(text.into(), FontId::proportional(size), faint, room).size().y);
    let height = lines(ui, name, 14.0) + if detail.is_empty() { 0.0 } else { lines(ui, detail, 12.0) + 1.0 };
    let (area, _) = ui.allocate_exact_size(vec2(width, (height + 8.0).max(38.0)), Sense::hover());
    let words = Rect::from_min_size(pos2(area.left(), area.center().y - height / 2.0), vec2(room, height));
    let label = ui.scope_builder(egui::UiBuilder::new().max_rect(words).layout(Layout::top_down(Align::Min)), |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let label = ui.label(name).id;
        if !detail.is_empty() {
            ui.add(egui::Label::new(RichText::new(detail).small().color(faint)).wrap());
        }
        label
    }).inner;
    let right = Rect::from_min_max(pos2(area.left() + room, area.top()), area.max);
    ui.scope_builder(egui::UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)), |ui| control(ui, label));
}

// ---- The window

struct Settings {
    configuration: Configuration,
    /// The settings as last read or saved. None until they could be read, and until then nothing is saved.
    base: Option<Configuration>,
    saved_at: Option<SystemTime>,
    changed_at: Option<Instant>,
    checked_at: Instant,
    page: Page,
    news: Receiver<News>,
    send: Sender<News>,
    ears: Arc<Mutex<Ears>>,
    pad_size: Point,
    live: Stroke,
    /// The last practice drawing, what it matched, and its best score.
    attempt: Option<(Stroke, Option<u64>, f64)>,
    recording: Option<Purpose>,
    recorded: Option<Stroke>,
    draft: (String, Action),
    capturing: Option<Target>,
    /// Whether every key has been up since then. Until it has, the key that pressed the button is still down.
    capture_ready: bool,
    captured_at: Option<Instant>,
    deleting: Option<u64>,
    apps: Vec<(String, String)>,
    search: String,
    at_sign_in: bool,
    problem: Option<String>,
    #[cfg(debug_assertions)]
    shot: (u32, Option<String>),
}

fn blank() -> (String, Action) {
    (String::new(), Action::OpenApp { name: String::new(), path: String::new() })
}

impl Settings {
    fn new(ctx: &egui::Context) -> Settings {
        let settings = Settings::without_ears(ctx);
        listen(settings.send.clone(), settings.ears.clone(), ctx.clone());
        let (apps, again) = (settings.send.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = apps.send(News::Apps(system::installed_apps()));
            again.request_repaint();
        });
        settings
    }

    /// The window without the touchpad and the list of apps, which tests bring themselves.
    fn without_ears(ctx: &egui::Context) -> Settings {
        dress(ctx);
        let saved_at = system::modified();
        let (configuration, base) = match system::read() {
            Saved::Settings(saved) => (saved.clone(), Some(saved)),
            Saved::Nothing | Saved::Unreadable => (system::starter(), Some(system::starter())),
            Saved::Busy => (system::starter(), None),
        };
        let (send, news) = channel();
        let ears = Arc::new(Mutex::new(Ears { hotkey: configuration.hotkey, edge: configuration.edge }));
        let page = configuration.gestures.first().map_or(Page::Options, |g| Page::Gesture(g.id));
        let pad_size = crate::touchpad::Touchpads::sizes().first().copied().unwrap_or(p(120.0, 80.0));
        #[allow(unused_mut)]
        let mut settings = Settings {
            configuration, base, saved_at, changed_at: None, checked_at: Instant::now(), page, news, send, ears, pad_size,
            live: vec![], attempt: None, recording: None, recorded: None, draft: blank(), capturing: None, capture_ready: false, captured_at: None, deleting: None,
            apps: vec![], search: String::new(), at_sign_in: system::starts_at_sign_in(), problem: None,
            #[cfg(debug_assertions)]
            shot: (0, std::env::var("SQUIGGLE_SHOT").ok()),
        };
        #[cfg(debug_assertions)]
        settings.stage(ctx);
        settings
    }

    fn catch_up(&mut self, ctx: &egui::Context) {
        while let Ok(news) = self.news.try_recv() {
            match news {
                News::Moved(stroke) => self.live = stroke,
                News::Cancelled => self.live.clear(),
                News::Finished(stroke) => {
                    self.live.clear();
                    self.finished(stroke);
                }
                News::Apps(apps) => self.apps = apps,
                News::Chosen(target, Some((name, path))) => self.choose(target, name, path),
                News::Chosen(_, None) => {}
            }
        }
        if self.checked_at.elapsed() > Duration::from_millis(500) {
            self.checked_at = Instant::now();
            // The running Squiggle saves too, when it learns a shape or is paused.
            let now = system::modified();
            let news = self.changed_at.is_none() && (now != self.saved_at || self.base.is_none());
            if let (true, Saved::Settings(saved)) = (news, if news { system::read() } else { Saved::Nothing }) {
                self.saved_at = now;
                self.configuration = saved.clone();
                self.base = Some(saved);
                self.problem = None;
                self.share();
                if let Page::Gesture(id) = self.page {
                    if self.configuration.gesture(id).is_none() {
                        self.first_page();
                    }
                }
            }
        }
        if self.changed_at.is_some_and(|at| at.elapsed() > Duration::from_millis(250)) {
            self.save();
        }
        ctx.request_repaint_after(Duration::from_millis(if self.capturing.is_some() { 20 } else { 500 }));
    }

    fn share(&self) {
        let mut edge = self.configuration.edge;
        // While recording, a vertical stroke by the edge is part of the drawing.
        edge.enabled &= self.recording.is_none();
        *self.ears.lock().unwrap() = Ears { hotkey: self.configuration.hotkey, edge };
    }

    fn save(&mut self) {
        let busy = "Another program is using the settings file. Your change will be saved as soon as it lets go.";
        let Some(base) = &self.base else {
            self.changed_at = None;
            self.problem = Some("Your settings can't be read right now, so this change wasn't kept. Try again in a moment.".into());
            return;
        };
        if system::modified() != self.saved_at {
            match system::read() {
                Saved::Settings(theirs) => self.configuration = self.configuration.clone().with_changes(base, theirs),
                Saved::Busy => {
                    self.changed_at = Some(Instant::now());
                    self.problem = Some(busy.into());
                    return;
                }
                Saved::Nothing | Saved::Unreadable => {}
            }
        }
        if let Err(error) = system::save(&self.configuration) {
            // Tried again in a moment.
            self.changed_at = Some(Instant::now());
            self.problem = Some(if error.kind() == std::io::ErrorKind::PermissionDenied { busy.into() } else { format!("Couldn't save: {error}") });
            return;
        }
        (self.changed_at, self.problem) = (None, None);
        self.saved_at = system::modified();
        self.base = Some(self.configuration.clone());
        self.share();
        system::tell(Note::Reload);
    }

    fn first_page(&mut self) {
        self.page = self.configuration.gestures.first().map_or(Page::Edge, |g| Page::Gesture(g.id));
    }

    fn open(&mut self, page: Page) {
        self.stop_recording();
        (self.page, self.attempt, self.capturing, self.problem) = (page, None, None, None);
        if page == Page::New {
            self.draft = blank();
            self.record(Purpose::New);
        }
    }

    fn record(&mut self, purpose: Purpose) {
        (self.recording, self.recorded, self.attempt) = (Some(purpose), None, None);
        self.share();
        let window = unsafe { FindWindowW(None, &HSTRING::from(TITLE)) }.map_or(1, |w| w.0 as isize);
        system::tell(Note::Recording(window));
    }

    /// Gestures don't fire while recording, so every way out has to end up here.
    fn stop_recording(&mut self) {
        if self.recording.take().is_some() {
            system::tell(Note::Recording(0));
        }
        self.recorded = None;
        self.share();
    }

    fn finished(&mut self, stroke: Stroke) {
        if stroke.extent() < 4.0 {
            return;
        }
        match self.recording {
            Some(purpose) => {
                // Once there is a drawing, gestures can fire again while the rest is filled in.
                self.stop_recording();
                if let (Purpose::Example(id), None) = (purpose, self.trouble(&stroke, match purpose { Purpose::Example(id) => Some(id), _ => None })) {
                    self.add_example(id, stroke);
                } else {
                    self.recorded = Some(stroke);
                }
            }
            None => {
                let recognizer = self.configuration.recognizer(None);
                let best = recognizer.ranking(&stroke).first().map_or(0.0, |m| m.score.max(0.0));
                self.attempt = Some((stroke.clone(), recognizer.recognize(&stroke).map(|m| m.id), best));
            }
        }
    }

    fn add_example(&mut self, id: u64, stroke: Stroke) {
        if let Some(gesture) = self.configuration.gestures.iter_mut().find(|g| g.id == id) {
            gesture.examples.push(stroke);
            self.changed_at = Some(Instant::now());
        }
        self.recorded = None;
    }

    /// Why a new drawing might not work well.
    fn trouble(&self, stroke: &Stroke, own: Option<u64>) -> Option<String> {
        if stroke.extent() < Recognizer::MINIMUM_EXTENT {
            return Some("Too small to recognise later. Draw it at least 2 cm across.".into());
        }
        if let Some(other) = self.configuration.lookalike(stroke, own) {
            return Some(format!("This looks a lot like “{}”, so Squiggle may mix them up.", other.display_name()));
        }
        let key = self.configuration.hotkey.name();
        stroke.is_straight().then(|| format!("A straight line can also go off when you move the pointer with {key} held. A shape with a bend is safer."))
    }

    fn action_at(&mut self, target: Target) -> Option<&mut Action> {
        let gestures = &mut self.configuration.gestures;
        match target {
            Target::Draft => Some(&mut self.draft.1),
            Target::Gesture(id) => gestures.iter_mut().find(|g| g.id == id).map(|g| &mut g.action),
            Target::Place(id, i) => gestures.iter_mut().find(|g| g.id == id).and_then(|g| g.places.get_mut(i)).map(|a| {
                // The name described the old action.
                a.title = None;
                &mut a.action
            }),
            Target::NewPlace(_) => None,
        }
    }

    fn choose(&mut self, target: Target, name: String, path: String) {
        if let Target::NewPlace(id) = target {
            let exe = actions::file_name(&path);
            if let Some(gesture) = self.configuration.gestures.iter_mut().find(|g| g.id == id) {
                if !gesture.places.iter().any(|a| matches!(&a.place, Place::App { exe: e, .. } if e.eq_ignore_ascii_case(&exe))) {
                    gesture.places.push(PlaceAction { place: Place::App { exe, name }, action: Action::Keystroke(KeyCombo::default()), title: None });
                }
            }
        } else if let Some(action) = self.action_at(target) {
            *action = Action::OpenApp { name, path };
        }
        self.changed_at = Some(Instant::now());
    }

    // ---- Pieces

    fn pad(&self, ui: &mut Ui, saved: Option<&Stroke>, fresh: Option<&Stroke>, prompt: Option<&str>, strip: Option<(f64, bool)>) {
        let c = colours(ui);
        let width = 330.0_f32.min(ui.available_width());
        let (area, response) = ui.allocate_exact_size(vec2(width, width * (self.pad_size.y / self.pad_size.x) as f32), Sense::hover());
        let says = prompt.unwrap_or(if fresh.is_some() { "Touchpad showing your drawing" } else { "Touchpad showing the saved shape" });
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, says));
        let painter = ui.painter_at(area);
        painter.rect(area, 10.0, c.pad, Line::new(1.0, c.border), egui::StrokeKind::Inside);
        let scale = area.width() / self.pad_size.x as f32;
        if let Some((share, on)) = strip {
            let strip = Rect::from_min_max(pos2(area.right() - area.width() * share as f32, area.top() + 1.0), area.max - vec2(1.0, 1.0));
            painter.rect_filled(strip, CornerRadius { ne: 9, se: 9, nw: 0, sw: 0 }, if on { c.accent.gamma_multiply(0.45) } else { c.faint.gamma_multiply(0.25) });
        }
        if let Some(saved) = saved {
            let colour = if fresh.is_none() && prompt.is_none() { c.text } else { c.faint.gamma_multiply(0.3) };
            ink(&painter, saved, fitted(saved, area.shrink(26.0), scale * 1.3), 7.0, colour);
        }
        if let Some(fresh) = fresh {
            ink(&painter, fresh, |q| pos2(area.left() + q.x as f32 * scale, area.bottom() - q.y as f32 * scale), 7.0, c.accent);
        } else if let Some(prompt) = prompt {
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(area.shrink(28.0)).layout(Layout::top_down(Align::Center)));
            inside.add_space(28.0);
            inside.add(egui::Button::new(title(self.configuration.hotkey.name())).sense(Sense::hover()).min_size(vec2(56.0, 34.0)));
            inside.add_space(8.0);
            inside.label(prompt);
        }
    }

    fn line(&self, ui: &mut Ui, glyph: Option<char>, colour: Color32, text: &str) {
        ui.horizontal_wrapped(|ui| {
            if let Some(glyph) = glyph {
                ui.label(icon(glyph, 14.0, colour));
            }
            ui.label(RichText::new(text).color(if glyph.is_some() { colours(ui).text } else { colours(ui).faint }));
        });
    }

    fn action_editor(&mut self, ui: &mut Ui, target: Target) {
        let Some(before) = self.action_at_quietly(target) else { return };
        let mut action = before.clone();
        let place = matches!(target, Target::Place(..));
        let kinds = [
            Action::OpenApp { name: String::new(), path: String::new() }, Action::OpenUrl(String::new()), Action::TypeText(String::new()), Action::Keystroke(KeyCombo::default()),
            Action::PlayPause, Action::NextTrack, Action::PreviousTrack, Action::VolumeUp, Action::VolumeDown, Action::Mute, Action::Nothing,
        ];
        let same = |a: &Action, b: &Action| std::mem::discriminant(a) == std::mem::discriminant(b);
        row(ui, "Action", "", |ui, label| {
            // Keys and text would land in this window instead of the one they are meant for.
            if !place && !action.presses_keys() && action != Action::Nothing && ui.add_enabled(action.is_complete(), egui::Button::new("Try it")).clicked() {
                let action = action.clone();
                std::thread::spawn(move || actions::run(&action));
            }
            let current = kinds.iter().find(|k| same(k, &action)).map_or(String::new(), Action::summary);
            egui::ComboBox::from_id_salt(("action", format!("{:?}", target_id(target)))).selected_text(current).show_ui(ui, |ui| {
                for (i, kind) in kinds.iter().enumerate() {
                    if matches!(i, 4 | 7 | 10) {
                        ui.separator();
                    }
                    if ui.selectable_label(same(kind, &action), kind.summary()).clicked() && !same(kind, &action) {
                        action = kind.clone();
                    }
                }
            }).response.labelled_by(label);
        });
        match &mut action {
            Action::OpenApp { name, path } => {
                let missing = !path.is_empty() && !std::path::Path::new(path).exists();
                row(ui, "App", if missing { "This app isn't installed here any more." } else { "" }, |ui, _| {
                    self.app_menu(ui, target, "Choose…");
                    ui.label(name.as_str());
                });
            }
            Action::OpenUrl(url) => {
                let wrong = !url.is_empty() && web_address(url).is_none();
                row(ui, "Address", if wrong { "That isn't a web address." } else { "" }, |ui, label| {
                    ui.add(egui::TextEdit::singleline(url).hint_text("example.com").desired_width(260.0)).labelled_by(label);
                });
            }
            Action::TypeText(text) => {
                let detail = format!("Typed where your cursor is once you let go of {}. It's saved unencrypted, so don't use it for passwords.", self.configuration.hotkey.name());
                row(ui, "Text", &detail, |ui, label| {
                    ui.add(egui::TextEdit::singleline(text).hint_text("Your email or a link").desired_width(240.0)).labelled_by(label);
                });
            }
            Action::Keystroke(keys) => {
                let listening = self.capturing == Some(target);
                row(ui, "Keys", if listening { "Press Esc to cancel." } else { "" }, |ui, _| {
                    let label = if listening { "Press the keys…".into() } else if keys.key == 0 { "Record keys…".into() } else { keys.label() };
                    if ui.add(egui::Button::new(label).min_size(vec2(130.0, 30.0))).clicked() {
                        self.capturing = (!listening).then_some(target);
                        self.capture_ready = false;
                    }
                });
            }
            _ => {}
        }
        if action != before {
            if let Some(slot) = self.action_at(target) {
                *slot = action;
            }
            if target != Target::Draft {
                self.changed_at = Some(Instant::now());
            }
        }
    }

    /// Reads an action without marking it as changed.
    fn action_at_quietly(&self, target: Target) -> Option<Action> {
        match target {
            Target::Draft => Some(self.draft.1.clone()),
            Target::Gesture(id) => self.configuration.gesture(id).map(|g| g.action.clone()),
            Target::Place(id, i) => self.configuration.gesture(id)?.places.get(i).map(|a| a.action.clone()),
            Target::NewPlace(_) => None,
        }
    }

    fn app_menu(&mut self, ui: &mut Ui, target: Target, label: &str) {
        let mut chosen = None;
        // A click inside has to leave the list open, or the search box couldn't be used.
        let stays = MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        MenuButton::new(label).config(stays).ui(ui, |ui| {
            ui.set_width(270.0);
            let name = ui.label(RichText::new("Search").small()).id;
            let field = ui.add(egui::TextEdit::singleline(&mut self.search).desired_width(f32::INFINITY)).labelled_by(name);
            if ui.memory(|m| m.focused().is_none()) {
                field.request_focus();
            }
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                let wanted = self.search.to_lowercase();
                for (name, path) in self.apps.iter().filter(|a| a.0.to_lowercase().contains(&wanted)) {
                    if ui.add(egui::Button::selectable(false, name).min_size(vec2(ui.available_width(), 28.0))).clicked() {
                        chosen = Some((name.clone(), path.clone()));
                        ui.close();
                    }
                }
            });
            ui.separator();
            if ui.button("Browse…").clicked() {
                let (send, ctx) = (self.send.clone(), ui.ctx().clone());
                std::thread::spawn(move || {
                    let _ = send.send(News::Chosen(target, system::choose_program()));
                    ctx.request_repaint();
                });
                ui.close();
            }
        });
        if let Some((name, path)) = chosen {
            self.search.clear();
            self.choose(target, name, path);
        }
    }

    fn capture_keys(&mut self, ctx: &egui::Context) {
        // Alt+F4 is an answer here, not a way to close the window. The close button still works.
        let answering = self.capturing.is_some() || self.captured_at.is_some_and(|at| at.elapsed() < Duration::from_millis(500));
        if answering && is_down(0x73) && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        let Some(target) = self.capturing else { return };
        if !ctx.input(|i| i.focused) {
            self.capturing = None;
            return;
        }
        // The keys belong to the recording, not to whatever has focus.
        ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_))));
        // Leaves out the modifiers, and the key Squiggle presses to keep menus closed.
        let Some(key) = (0x08..0xFF_u16).filter(|k| !matches!(k, 0x10..=0x12) && *k != actions::UNUSED_KEY && !MODIFIERS.contains(k)).find(|k| is_down(*k)) else {
            self.capture_ready = true;
            return;
        };
        if !self.capture_ready {
            return;
        }
        self.capturing = None;
        self.captured_at = Some(Instant::now());
        let combo = KeyCombo { key, ctrl: is_down(0x11), alt: is_down(0x12), shift: is_down(0x10), win: is_down(0x5B) || is_down(0x5C) };
        if key == 0x1B && combo.label() == "Esc" {
            return;
        }
        if let Some(action) = self.action_at(target) {
            *action = Action::Keystroke(combo);
        }
        self.changed_at = Some(Instant::now());
    }

    // ---- Pages

    fn sidebar(&mut self, ui: &mut Ui) {
        let c = colours(ui);
        let mut open = None;
        let mut item = |ui: &mut Ui, page: Page, name: &str, detail: &str, on: bool, picture: &dyn Fn(&egui::Painter, Rect, Color32)| {
            let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
            let selected = self.page == page;
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListBoxOption, true, selected, format!("{name}, {detail}")));
            if selected || response.hovered() || response.has_focus() {
                ui.painter().rect_filled(area, 6.0, c.text.gamma_multiply(if selected { 0.09 } else { 0.05 }));
            }
            if selected {
                ui.painter().rect_filled(Rect::from_min_size(area.left_center() - vec2(0.0, 9.0), vec2(3.0, 18.0)), 1.5, c.accent);
            }
            let pad = Rect::from_min_size(area.min + vec2(12.0, 10.0), vec2(42.0, 28.0));
            ui.painter().rect_filled(pad, 4.0, c.text.gamma_multiply(0.08));
            let colour = if on { c.text } else { c.faint.gamma_multiply(0.6) };
            picture(&ui.painter_at(pad), pad, colour);
            let room = area.width() - 72.0;
            for (text, y, size, colour) in [(name, 7.0, 14.0, colour), (detail, 26.0, 12.0, c.faint)] {
                let mut job = egui::text::LayoutJob::simple_singleline(text.into(), FontId::proportional(size), colour);
                job.wrap = egui::text::TextWrapping::truncate_at_width(room);
                let text = ui.fonts_mut(|f| f.layout_job(job));
                ui.painter().galley(area.min + vec2(64.0, y), text, colour);
            }
            if response.clicked() {
                open = Some(page);
            }
        };
        ui.add_space(4.0);
        egui::ScrollArea::vertical().max_height(ui.available_height() - 48.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new("Gestures").small().color(c.faint));
            for g in &self.configuration.gestures {
                let picture = portrait(g);
                let detail = if g.enabled { g.summary() } else { "Off".into() };
                item(ui, Page::Gesture(g.id), &g.display_name(), &detail, g.enabled, &|painter, area, colour| ink(painter, picture, fitted(picture, area.shrink(6.0), 9.0), 2.2, colour));
            }
            ui.add_space(8.0);
            ui.label(RichText::new("Touchpad").small().color(c.faint));
            let edge = self.configuration.edge;
            item(ui, Page::Edge, "Volume edge", if edge.enabled { "Slide to change volume" } else { "Off" }, edge.enabled, &|painter, area, colour| {
                painter.rect_filled(Rect::from_min_max(pos2(area.right() - 5.0, area.top()), area.max), 2.0, colour);
            });
            let dial = self.configuration.dial_enabled;
            item(ui, Page::Dial, "Video dial", if dial { "Circle to skip in videos" } else { "Off" }, dial, &|painter, area, colour| {
                let shape = spiral();
                ink(painter, &shape, fitted(&shape, area.shrink(5.0), 9.0), 1.8, colour);
            });
            item(ui, Page::Options, "Options", if self.configuration.paused { "Gestures are paused" } else { "Key, mini touchpad, sign-in" }, true, &|painter, area, colour| {
                painter.text(area.center(), egui::Align2::CENTER_CENTER, '\u{E713}', FontId::new(16.0, icons()), colour);
            });
        });
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            ui.add_space(6.0);
            let button = egui::Button::new(RichText::new("New gesture").color(c.on_accent)).fill(c.accent).stroke(Line::NONE).min_size(vec2(ui.available_width(), 32.0));
            if ui.add_enabled(self.page != Page::New, button).clicked() {
                open = Some(Page::New);
            }
        });
        if let Some(page) = open {
            self.open(page);
        }
    }

    fn gesture_page(&mut self, ui: &mut Ui, id: u64) {
        let Some(mut gesture) = self.configuration.gesture(id).cloned() else { return self.first_page() };
        let before = gesture.clone();
        let (c, key) = (colours(ui), self.configuration.hotkey.name());
        let adding = self.recording == Some(Purpose::Example(id));
        let fresh = if !self.live.is_empty() { Some(self.live.clone()) } else { self.recorded.clone().or_else(|| self.attempt.as_ref().map(|a| a.0.clone())) };
        let picture = portrait(&gesture).clone();
        ui.vertical_centered(|ui| {
            let prompt = format!("Hold {key} and draw “{}” again", gesture.display_name());
            self.pad(ui, Some(&picture), fresh.as_ref(), adding.then_some(prompt.as_str()), None);
        });
        ui.add_space(2.0);
        if let Some(stroke) = self.recorded.clone() {
            let trouble = self.trouble(&stroke, Some(id)).unwrap_or_default();
            self.line(ui, Some(glyph::WARNING), c.bad, &trouble);
            ui.horizontal(|ui| {
                if stroke.extent() >= Recognizer::MINIMUM_EXTENT && ui.button("Add anyway").clicked() {
                    self.add_example(id, stroke);
                }
                if ui.button("Draw again").clicked() {
                    self.record(Purpose::Example(id));
                }
                if ui.button("Cancel").clicked() {
                    self.recorded = None;
                }
            });
            if self.recorded.is_none() {
                return;
            }
        } else if adding {
            if ui.button("Cancel").clicked() {
                self.stop_recording();
            }
        } else if self.configuration.paused {
            self.line(ui, Some(glyph::WARNING), c.bad, "Squiggle is paused, so drawing does nothing. Resume it under Options.");
        } else if let Some((_, matched, score)) = &self.attempt {
            let percent = (score * 100.0).round();
            match matched.and_then(|m| self.configuration.gesture(m)) {
                Some(m) if m.id == id => self.line(ui, Some(glyph::CHECK), c.good, &format!("That's “{}”, a {percent}% match.", m.display_name())),
                Some(m) => self.line(ui, Some(glyph::QUESTION), c.bad, &format!("That matched “{}” instead.", m.display_name())),
                None => self.line(ui, Some(glyph::QUESTION), c.bad, &format!("No match. The closest was {percent}%, and it takes {:.0}%.", Recognizer::THRESHOLD * 100.0)),
            }
        } else if gesture.is_scribble {
            self.line(ui, None, c.faint, &format!("Hold {key} and scribble back and forth to practise."));
        } else {
            let from = if gesture.either_direction { "Start from either end." } else { "Start from the dot." };
            self.line(ui, None, c.faint, &format!("Hold {key} and draw this to practise. {from}"));
        }
        ui.add_space(4.0);
        card(ui, |ui| {
            row(ui, "Name", "", |ui, label| {
                ui.add(egui::TextEdit::singleline(&mut gesture.name).hint_text(gesture.action.summary()).desired_width(220.0)).labelled_by(label);
            });
            row(ui, "Turned on", "", |ui, _| {
                switch(ui, &mut gesture.enabled, "Turned on");
            });
        });
        if gesture != before {
            self.replace(gesture.clone());
        }
        card(ui, |ui| self.action_editor(ui, Target::Gesture(id)));
        card(ui, |ui| {
            row(ui, "In certain apps", "Make this drawing do something else while an app is in front.", |ui, _| {
                self.app_menu(ui, Target::NewPlace(id), "Add an app…");
                let has_browsers = self.configuration.gesture(id).is_some_and(|g| g.places.iter().any(|a| a.place == Place::Browsers));
                if !has_browsers && ui.button("Add browsers").clicked() {
                    if let Some(g) = self.configuration.gestures.iter_mut().find(|g| g.id == id) {
                        g.places.push(PlaceAction { place: Place::Browsers, action: Action::Keystroke(KeyCombo::default()), title: None });
                        self.changed_at = Some(Instant::now());
                    }
                }
            });
            let places: Vec<PlaceAction> = self.configuration.gesture(id).map_or(vec![], |g| g.places.clone());
            for (i, place) in places.iter().enumerate() {
                ui.separator();
                let mut removed = false;
                ui.horizontal(|ui| {
                    ui.label(title(format!("In {}", place.place.name())));
                    if let Some(name) = &place.title {
                        ui.label(RichText::new(name).color(c.faint));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| removed = ui.button("Remove").clicked());
                });
                if removed {
                    if let Some(g) = self.configuration.gestures.iter_mut().find(|g| g.id == id) {
                        g.places.remove(i);
                        self.changed_at = Some(Instant::now());
                    }
                    break;
                }
                self.action_editor(ui, Target::Place(id, i));
            }
        });
        card(ui, |ui| {
            if gesture.is_scribble {
                ui.label(RichText::new("Any quick back-and-forth works, in any direction, as long as you cross at least five times.").color(c.faint));
                return;
            }
            let count = gesture.examples.len();
            row(ui, &if count == 1 { "1 example".to_string() } else { format!("{count} examples") }, "Draw it a few different ways and Squiggle recognises it more easily.", |ui, _| {
                if ui.add_enabled(!adding, egui::Button::new("Add an example")).clicked() {
                    self.record(Purpose::Example(id));
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (i, example) in gesture.examples.iter().enumerate() {
                    let (area, response) = ui.allocate_exact_size(vec2(62.0, 42.0), Sense::click());
                    ui.painter().rect_filled(area, 5.0, c.text.gamma_multiply(if response.hovered() && count > 1 { 0.16 } else { 0.07 }));
                    ink(&ui.painter_at(area), example, fitted(example, area.shrink(8.0), 9.0), 2.6, c.text);
                    let response = if count > 1 { response.on_hover_text("Click to remove this example") } else { response };
                    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, count > 1, format!("Remove example {}", i + 1)));
                    if response.clicked() && count > 1 {
                        let mut changed = gesture.clone();
                        changed.examples.remove(i);
                        self.replace(changed);
                    }
                }
            });
        });
        if ui.button("Delete gesture…").clicked() {
            self.deleting = Some(id);
        }
    }

    fn replace(&mut self, gesture: Gesture) {
        if let Some(slot) = self.configuration.gestures.iter_mut().find(|g| g.id == gesture.id) {
            *slot = gesture;
            self.changed_at = Some(Instant::now());
        }
    }

    fn new_page(&mut self, ui: &mut Ui) {
        let c = colours(ui);
        let fresh = if self.live.is_empty() { self.recorded.clone() } else { Some(self.live.clone()) };
        ui.vertical_centered(|ui| {
            let prompt = format!("Hold {} and draw a shape on your touchpad with one finger", self.configuration.hotkey.name());
            self.pad(ui, None, fresh.as_ref(), Some(&prompt), None)
        });
        let Some(stroke) = self.recorded.clone() else {
            self.line(ui, None, c.faint, "Lift your finger when you're done. Other gestures are off while you draw.");
            if ui.button("Cancel").clicked() {
                self.stop_recording();
                self.first_page();
            }
            return;
        };
        ui.horizontal(|ui| {
            if ui.button("Draw again").clicked() {
                self.record(Purpose::New);
            }
            if let Some(trouble) = self.trouble(&stroke, None) {
                self.line(ui, Some(glyph::WARNING), c.bad, &trouble);
            }
        });
        card(ui, |ui| {
            let hint = if self.draft.1.is_complete() { self.draft.1.summary() } else { "Optional".into() };
            row(ui, "Name", "", |ui, label| {
                ui.add(egui::TextEdit::singleline(&mut self.draft.0).hint_text(hint).desired_width(220.0)).labelled_by(label);
            });
            self.action_editor(ui, Target::Draft);
        });
        ui.horizontal(|ui| {
            let ready = self.draft.1.is_complete() && stroke.extent() >= Recognizer::MINIMUM_EXTENT;
            let save = egui::Button::new(RichText::new("Save").color(c.on_accent)).fill(c.accent).stroke(Line::NONE).min_size(vec2(90.0, 32.0));
            if ui.add_enabled(ready, save).clicked() {
                let (name, action) = std::mem::replace(&mut self.draft, blank());
                let gesture = Gesture::new(name.trim(), vec![stroke], action);
                let id = gesture.id;
                self.configuration.gestures.push(gesture);
                self.save();
                self.open(Page::Gesture(id));
            }
            if ui.button("Cancel").clicked() {
                self.stop_recording();
                self.first_page();
            }
        });
    }

    fn edge_page(&mut self, ui: &mut Ui) {
        let mut edge = self.configuration.edge;
        let key = self.configuration.hotkey.name();
        ui.vertical_centered(|ui| self.pad(ui, None, None, None, Some((edge.width / self.pad_size.x, edge.enabled))));
        let hint = match (edge.enabled, edge.needs_hotkey) {
            (false, _) => "Turn this on to change the volume by sliding along the right edge.".to_string(),
            (_, true) => format!("Hold {key} and slide one finger up or down the right edge."),
            _ => format!("Slide one finger up or down the right edge, with or without {key}."),
        };
        self.line(ui, None, colours(ui).faint, &hint);
        card(ui, |ui| {
            row(ui, "Change the volume from the edge", "", |ui, _| {
                switch(ui, &mut edge.enabled, "Change the volume from the edge");
            });
            ui.add_enabled_ui(edge.enabled, |ui| {
                row(ui, &format!("Only while holding {key}"), "Keeps the volume still when you move the pointer near the edge.", |ui, _| {
                    switch(ui, &mut edge.needs_hotkey, "Only while holding the key");
                });
                row(ui, "Strip width", "", |ui, label| {
                    ui.add(egui::Slider::new(&mut edge.width, 2.0..=15.0).step_by(1.0).fixed_decimals(0).suffix(" mm")).labelled_by(label);
                });
                let mut percent = edge.sensitivity * 100.0;
                row(ui, "Sensitivity", "How much a slide from bottom to top changes the volume.", |ui, label| {
                    ui.add(egui::Slider::new(&mut percent, 25.0..=200.0).step_by(5.0).fixed_decimals(0).suffix("%")).labelled_by(label);
                });
                if (percent - edge.sensitivity * 100.0).abs() > 0.01 {
                    edge.sensitivity = percent / 100.0;
                }
            });
        });
        if edge != self.configuration.edge {
            self.configuration.edge = edge;
            self.changed_at = Some(Instant::now());
        }
    }

    fn dial_page(&mut self, ui: &mut Ui) {
        let mut on = self.configuration.dial_enabled;
        let shape = spiral();
        ui.vertical_centered(|ui| self.pad(ui, Some(&shape), (!self.live.is_empty()).then_some(&self.live), None, None));
        let key = self.configuration.hotkey.name();
        let hint = if on { format!("Hold {key} and keep circling. Clockwise goes forward, the other way goes back.") } else { "Turn this on to move through videos by circling.".into() };
        self.line(ui, None, colours(ui).faint, &hint);
        card(ui, |ui| {
            row(ui, "Move through videos by circling", "Works in Edge, Chrome, Firefox and Brave, in players that skip with the arrow keys. YouTube moves 5 seconds for each quarter turn.", |ui, _| {
                switch(ui, &mut on, "Move through videos by circling");
            });
        });
        if on != self.configuration.dial_enabled {
            self.configuration.dial_enabled = on;
            self.changed_at = Some(Instant::now());
        }
    }

    fn options_page(&mut self, ui: &mut Ui) {
        let mut new = self.configuration.clone();
        card(ui, |ui| {
            row(ui, "Hold to draw", "The key you hold while drawing. Either side of the keyboard works.", |ui, label| {
                egui::ComboBox::from_id_salt("hotkey").selected_text(new.hotkey.name()).show_ui(ui, |ui| {
                    for key in Hotkey::ALL {
                        ui.selectable_value(&mut new.hotkey, key, key.name());
                    }
                }).response.labelled_by(label);
            });
            row(ui, "Mini touchpad", "Shows your line and guesses the shape, at the bottom left of the screen, while you hold the key.", |ui, _| {
                switch(ui, &mut new.shows_mini_pad, "Mini touchpad");
            });
            row(ui, "Start when you sign in", "", |ui, _| {
                if switch(ui, &mut self.at_sign_in, "Start when you sign in").changed() && !system::set_starts_at_sign_in(self.at_sign_in) {
                    self.at_sign_in = system::starts_at_sign_in();
                    self.problem = Some("Windows didn't allow that change.".into());
                }
            });
            row(ui, "Pause gestures", "", |ui, _| {
                switch(ui, &mut new.paused, "Pause gestures");
            });
        });
        if new != self.configuration {
            self.configuration = new;
            self.changed_at = Some(Instant::now());
        }
    }

    fn confirm_delete(&mut self, ctx: &egui::Context) {
        let Some(gesture) = self.deleting.and_then(|id| self.configuration.gesture(id)) else { return };
        let (id, name) = (gesture.id, gesture.display_name());
        let modal = egui::Modal::new(egui::Id::unique("delete")).show(ctx, |ui| {
            ui.set_width(320.0);
            ui.label(RichText::new(format!("Delete “{name}”?")).font(FontId::new(18.0, strong())));
            ui.label("Its drawings go too, and you can't undo this.");
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let cancel = ui.button("Cancel").clicked();
                (ui.button("Delete").clicked(), cancel)
            }).inner
        });
        if modal.inner.0 {
            self.configuration.gestures.retain(|g| g.id != id);
            self.save();
            self.first_page();
        }
        if modal.inner.0 || modal.inner.1 || modal.should_close() {
            self.deleting = None;
        }
    }
}

fn target_id(target: Target) -> (u64, usize) {
    match target {
        Target::Draft => (0, 0),
        Target::Gesture(id) => (id, 0),
        Target::Place(id, i) => (id, i + 1),
        Target::NewPlace(id) => (id, 999),
    }
}

/// The example that stands for a gesture.
fn portrait(gesture: &Gesture) -> &Stroke {
    static EMPTY: Stroke = Vec::new();
    gesture.examples.first().unwrap_or(&EMPTY)
}

/// Clockwise, as it is drawn to go forward.
fn spiral() -> Stroke {
    (0..=70).map(|i| {
        let t = i as f64 / 70.0;
        let (angle, radius) = ((0.5 - 3.4 * t) * std::f64::consts::PI, 13.0 + 9.0 * t);
        p(60.0 + radius * angle.cos(), 40.0 + radius * angle.sin())
    }).collect()
}

impl eframe::App for Settings {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.catch_up(&ctx);
        self.capture_keys(&ctx);
        let c = colours(ui);
        egui::Panel::left("side").resizable(false).exact_size(244.0).show_separator_line(false).frame(egui::Frame::NONE.fill(c.side).inner_margin(10.0)).show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(c.window)).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                egui::Frame::NONE.inner_margin(egui::Margin::symmetric(24, 18)).show(ui, |ui| {
                    if let Some(problem) = self.problem.clone() {
                        self.line(ui, Some(glyph::WARNING), c.bad, &problem);
                    }
                    match self.page {
                        Page::Gesture(id) => self.gesture_page(ui, id),
                        Page::New => self.new_page(ui),
                        Page::Edge => self.edge_page(ui),
                        Page::Dial => self.dial_page(ui),
                        Page::Options => self.options_page(ui),
                    }
                });
            });
        });
        self.confirm_delete(&ctx);
        #[cfg(debug_assertions)]
        self.take_shot(&ctx);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.stop_recording();
        if self.changed_at.is_some() {
            self.save();
        }
    }
}

/// Pictures of each page, for checking how they look. Only in debug builds:
/// SQUIGGLE_SHOT=page:theme:file.bmp squiggle --settings
#[cfg(debug_assertions)]
impl Settings {
    fn stage(&mut self, ctx: &egui::Context) {
        let Some(wanted) = self.shot.1.clone() else { return };
        let mut parts = wanted.splitn(3, ':');
        let (page, theme) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        ctx.set_theme(if theme == "dark" { egui::Theme::Dark } else { egui::Theme::Light });
        match page {
            "new" => self.open(Page::New),
            "drawn" => {
                self.open(Page::New);
                self.finished(shapes::right().iter().map(|q| p(q.x * 1.3 + 30.0, q.y + 20.0)).collect());
            }
            "edge" => self.open(Page::Edge),
            "dial" => self.open(Page::Dial),
            "options" => self.open(Page::Options),
            "delete" => self.deleting = self.configuration.gestures.first().map(|g| g.id),
            index => {
                if let Some(g) = index.parse::<usize>().ok().and_then(|i| self.configuration.gestures.get(i)) {
                    self.page = Page::Gesture(g.id);
                    let drawn: Stroke = portrait(g).iter().map(|q| p(q.x + 45.0, q.y + 18.0)).collect();
                    if theme == "dark" {
                        self.finished(drawn);
                    }
                }
            }
        }
    }

    fn take_shot(&mut self, ctx: &egui::Context) {
        let Some(wanted) = self.shot.1.clone() else { return };
        self.shot.0 += 1;
        ctx.request_repaint();
        if self.shot.0 == 25 {
            let file = wanted.splitn(3, ':').nth(2).unwrap_or("shot.bmp").to_string();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |image| {
                let _ = std::fs::write(file, bitmap(image.resolution()[0], image.resolution()[1], image.pixels().iter().map(|q| [q.b(), q.g(), q.r()])));
                std::process::exit(0);
            })));
        }
    }
}

/// A plain 24-bit BMP file from pixels in rows from the top.
pub fn bitmap(width: usize, height: usize, pixels: impl Iterator<Item = [u8; 3]>) -> Vec<u8> {
    let stride = (width * 3).div_ceil(4) * 4;
    let size = 54 + stride * height;
    let mut out = Vec::with_capacity(size);
    out.extend(b"BM");
    for n in [size as u32, 0, 54, 40, width as u32, (-(height as i32)) as u32, 1 | 24 << 16, 0, 0, 0, 0, 0, 0] {
        out.extend(n.to_le_bytes());
    }
    for (i, pixel) in pixels.enumerate() {
        out.extend(pixel);
        if i % width == width - 1 {
            out.resize(54 + stride * (i / width + 1), 0);
        }
    }
    out
}


/// Drives the window without showing it. Nothing here reaches the running Squiggle, the real settings or start-up.
#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;
    use crate::rehearsal;
    use egui_kittest::{Harness, kittest::NodeT, kittest::Queryable};
    use std::sync::MutexGuard;

    struct Stage<'a> {
        window: Harness<'a, Settings>,
        /// Tests share one settings file, so they take turns.
        _turn: MutexGuard<'static, ()>,
    }

    fn stage<'a>() -> Stage<'a> {
        static TURN: Mutex<()> = Mutex::new(());
        let turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        static FOLDER: std::sync::Once = std::sync::Once::new();
        FOLDER.call_once(|| {
            let folder = rehearsal::empty_folder("settings");
            unsafe {
                std::env::set_var("SQUIGGLE_DATA", &folder);
                std::env::set_var("SQUIGGLE_REHEARSAL", folder.join("log.txt"));
            }
        });
        rehearsal::on().expect("tests must not reach the real PC").hold(&[]);
        let mut settings = system::starter();
        for gesture in &mut settings.gestures {
            gesture.examples.truncate(3);
        }
        system::save(&settings).unwrap();
        let window = Harness::builder().with_size([820.0, 1500.0]).with_max_steps(12).build_eframe(|cc| Settings::without_ears(&cc.egui_ctx));
        let mut stage = Stage { window, _turn: turn };
        stage.settle();
        stage
    }

    impl Stage<'_> {
        fn settle(&mut self) {
            self.window.run_steps(6);
        }
        /// Clicks what has this name. A control goes before the words beside it.
        fn click(&mut self, label: &str) {
            let mut found: Vec<_> = self.window.query_all_by_label(label).collect();
            found.sort_by_key(|n| matches!(n.accesskit_node().role(), egui::Role::Label));
            found.first().unwrap_or_else(|| panic!("nothing called {label}")).click();
            drop(found);
            self.settle();
        }
        fn shows(&self, text: &str) -> bool {
            self.window.query_all_by_label_contains(text).next().is_some()
        }
        /// A drawing arrives, as it does from the touchpad.
        fn draw(&mut self, stroke: Stroke) {
            let placed = stroke.iter().map(|q| p(q.x + 40.0, q.y + 20.0)).collect();
            self.window.state().send.send(News::Finished(placed)).unwrap();
            self.settle();
        }
        /// Long enough for changes to be saved.
        fn saved(&mut self) -> Configuration {
            std::thread::sleep(Duration::from_millis(300));
            self.settle();
            let Saved::Settings(saved) = system::read() else { panic!("no settings") };
            saved
        }
        fn type_into(&mut self, name: &str, text: &str) {
            self.window.get_by_role_and_label(egui::Role::TextInput, name).focus();
            self.settle();
            self.window.get_by_role_and_label(egui::Role::TextInput, name).type_text(text);
            self.settle();
        }
        fn recording(&self) -> bool {
            self.window.state().recording.is_some()
        }
        fn shown(&self) -> &Gesture {
            let state = self.window.state();
            let Page::Gesture(id) = state.page else { panic!("not on a gesture") };
            state.configuration.gesture(id).unwrap()
        }
        fn pick(&mut self, from: &str, choice: &str) {
            self.window.get_all_by_role(egui::Role::ComboBox).find(|b| b.value().as_deref() == Some(from)).unwrap_or_else(|| panic!("no list showing {from}")).click();
            self.settle();
            self.click(choice);
        }
    }

    #[test]
    fn a_new_gesture_can_be_drawn_and_saved() {
        let mut s = stage();
        s.click("New gesture");
        assert!(s.recording() && s.shows("Hold Alt and draw a shape"));
        s.draw(vec![p(1.0, 1.0), p(3.0, 2.0)]);
        assert!(s.recording(), "a tap isn't a drawing");
        s.draw(shapes::n().iter().map(|q| p(q.x / 4.0, q.y / 4.0)).collect());
        assert!(!s.recording() && s.shows("Too small to recognise later"));
        s.click("Draw again");
        s.draw(shapes::right());
        assert!(s.shows("This looks a lot like “>”"));
        s.click("Draw again");
        s.draw(vec![p(0.0, 0.0), p(45.0, 3.0)]);
        assert!(s.shows("A straight line can also go off"));
        s.click("Draw again");
        s.draw(shapes::n());
        assert!(!s.shows("looks a lot like") && !s.shows("Too small"));

        s.click("Save");
        assert_eq!(s.saved().gestures.len(), 6, "it can't be saved before it does something");
        s.pick("Open an app", "Open a web page");
        s.type_into("Address", "not an address");
        assert!(s.shows("That isn't a web address."));
        s.click("Save");
        assert_eq!(s.saved().gestures.len(), 6);
        s.pick("Open a web page", "Mute");
        s.type_into("Name", "Quiet");
        s.click("Save");
        let saved = s.saved();
        let new = saved.gestures.last().unwrap();
        assert!(saved.gestures.len() == 7 && new.name == "Quiet" && new.action == Action::Mute && new.examples.len() == 1 && !new.either_direction);
        assert_eq!(s.shown().id, new.id, "and it is shown");
    }

    #[test]
    fn recording_always_ends() {
        let mut s = stage();
        s.click("New gesture");
        s.click("Cancel");
        assert!(!s.recording());
        s.click("New gesture");
        s.click("Volume edge, Slide to change volume");
        assert!(!s.recording(), "going to another page ends it");
        s.click("S, Open Spotify");
        s.click("Add an example");
        assert!(s.recording() && s.shows("Hold Alt and draw “S” again"));
        s.click("Cancel");
        assert!(!s.recording());
    }

    #[test]
    fn examples_can_be_added_and_removed() {
        let mut s = stage();
        s.click("Add an example");
        s.draw(shapes::s());
        assert_eq!(s.saved().gestures[0].examples.len(), 4);
        s.click("Add an example");
        s.draw(shapes::up());
        assert!(s.shows("This looks a lot like “^”"), "a drawing like another gesture waits for a decision");
        assert_eq!(s.saved().gestures[0].examples.len(), 4);
        s.click("Cancel");
        s.click("Add an example");
        s.draw(shapes::up());
        s.click("Add anyway");
        assert_eq!(s.saved().gestures[0].examples.len(), 5);
        s.click("Remove example 5");
        assert_eq!(s.saved().gestures[0].examples.len(), 4);
    }

    #[test]
    fn practising_says_how_it_went() {
        let mut s = stage();
        s.draw(shapes::s());
        assert!(s.shows("That's “S”, a 100% match."));
        s.draw(shapes::up());
        assert!(s.shows("That matched “^” instead."));
        s.draw(vec![p(8.0, 38.0), p(8.0, 4.0), p(30.0, 4.0)]);
        assert!(s.shows("No match."));
    }

    #[test]
    fn an_app_can_be_found_and_chosen() {
        let mut s = stage();
        let apps = ["Calculator", "Notepad", "Paint"].map(|n| (n.to_string(), format!("C:\\Apps\\{n}.exe")));
        s.window.state().send.send(News::Apps(apps.to_vec())).unwrap();
        s.settle();
        s.click("Choose…");
        assert!(s.shows("Calculator") && s.shows("Paint"));
        s.window.get_by_role_and_label(egui::Role::TextInput, "Search").click();
        s.settle();
        assert!(s.shows("Calculator"), "clicking the search box must not close the list");
        s.type_into("Search", "pai");
        assert!(s.shows("Paint") && !s.shows("Calculator"), "typing narrows the list");
        s.click("Paint");
        assert_eq!(s.saved().gestures[0].action, Action::OpenApp { name: "Paint".into(), path: "C:\\Apps\\Paint.exe".into() });
        assert!(!s.shows("Browse…"), "choosing closes the list");
        assert!(s.shows("This app isn't installed here any more."));

        s.click("Add an app…");
        s.click("Notepad");
        let places = s.saved().gestures[0].places.clone();
        assert!(places.len() == 1 && places[0].place == Place::App { exe: "Notepad.exe".into(), name: "Notepad".into() });
        s.click("Remove");
        assert!(s.saved().gestures[0].places.is_empty());
    }

    #[test]
    fn keys_can_be_recorded() {
        let mut s = stage();
        let held = |keys: &[u16]| rehearsal::on().unwrap().hold(keys);
        s.pick("Open an app", "Press keys");
        // Pressing the button with Enter mustn't record the Enter.
        held(&[0x0D]);
        s.click("Record keys…");
        assert!(s.shows("Press the keys…"), "the key that pressed the button isn't the answer");
        held(&[]);
        s.settle();
        held(&[0xA4, 0xE8]);
        s.settle();
        assert!(s.shows("Press the keys…"), "neither is the one Squiggle presses to keep menus closed");
        held(&[0xA2, 0xA0]);
        s.settle();
        assert!(s.shows("Press the keys…"), "modifiers alone aren't enough");
        held(&[0xA2, 0xA0, 0x4B]);
        s.settle();
        held(&[]);
        assert_eq!(s.saved().gestures[0].action, Action::Keystroke(KeyCombo { key: 0x4B, ctrl: true, shift: true, ..Default::default() }));
        assert!(s.shows("Ctrl+Shift+K"));
        s.click("Ctrl+Shift+K");
        held(&[0x1B]);
        s.settle();
        held(&[]);
        s.settle();
        assert!(s.shows("Ctrl+Shift+K") && s.window.state().capturing.is_none(), "Esc keeps what was there");
    }

    #[test]
    fn alt_f4_can_be_recorded_without_closing_the_window() {
        let mut s = stage();
        let held = |keys: &[u16]| rehearsal::on().unwrap().hold(keys);
        s.pick("Open an app", "Press keys");
        s.click("Record keys…");
        // Asks to close, as Windows does for Alt+F4 or the close button, and says whether that was refused.
        let refused = |s: &mut Stage| {
            let input = s.window.input_mut();
            let id = input.viewport_id;
            input.viewports.get_mut(&id).unwrap().events.push(egui::ViewportEvent::Close);
            s.window.step();
            let refused = s.window.output().viewport_output.values().any(|v| v.commands.contains(&egui::ViewportCommand::CancelClose));
            s.window.input_mut().viewports.get_mut(&id).unwrap().events.clear();
            refused
        };
        assert!(!refused(&mut s), "the close button always works");
        held(&[0xA4, 0x73]);
        assert!(refused(&mut s), "Alt+F4 is the answer");
        assert!(refused(&mut s), "also when the window hears of it a moment later");
        held(&[]);
        assert_eq!(s.saved().gestures[0].action, Action::Keystroke(KeyCombo { key: 0x73, alt: true, ..Default::default() }));
        std::thread::sleep(Duration::from_millis(550));
        held(&[0xA4, 0x73]);
        assert!(!refused(&mut s), "afterwards Alt+F4 closes the window as usual");
        held(&[]);
    }

    #[test]
    fn a_name_for_one_place_goes_when_its_action_changes() {
        let mut s = stage();
        s.click("<, Previous song · Back");
        assert!(s.shows("In web browsers"));
        s.pick("Press keys", "Mute");
        let place = s.saved().gestures[2].places[0].clone();
        assert!(place.action == Action::Mute && place.title.is_none(), "{place:?}");
    }

    #[test]
    fn deleting_asks_first() {
        let mut s = stage();
        s.click("Delete gesture…");
        assert!(s.shows("Delete “S”?"));
        s.click("Cancel");
        assert_eq!(s.saved().gestures.len(), 6);
        s.click("Delete gesture…");
        s.click("Delete");
        assert!(s.saved().gestures.iter().all(|g| g.name != "S"));
        assert_eq!(s.shown().name, ">");
    }

    #[test]
    fn options_are_saved() {
        let mut s = stage();
        s.click("Turned on");
        assert!(!s.saved().gestures[0].enabled && s.shows("S, Off"));
        s.click("Volume edge, Slide to change volume");
        s.click("Only while holding the key");
        s.click("Change the volume from the edge");
        let edge = s.saved().edge;
        assert!(!edge.enabled && !edge.needs_hotkey && edge.width == 12.0 && edge.sensitivity == 1.0);
        s.click("Video dial, Circle to skip in videos");
        s.click("Move through videos by circling");
        assert!(!s.saved().dial_enabled);
        s.click("Options, Key, mini touchpad, sign-in");
        s.click("Mini touchpad");
        s.pick("Alt", "Ctrl");
        s.click("Pause gestures");
        s.click("Start when you sign in");
        let saved = s.saved();
        assert!(!saved.shows_mini_pad && saved.hotkey == Hotkey::Ctrl && saved.paused);
        let log = std::fs::read_to_string(std::env::var("SQUIGGLE_REHEARSAL").unwrap()).unwrap();
        assert!(log.contains("start at sign-in"), "start-up is only changed for real outside tests");
    }

    #[test]
    fn changes_from_squiggle_show_up_and_survive() {
        let mut s = stage();
        let learned = Gesture::new("Learned", vec![shapes::n()], Action::Mute);
        system::change(|c| c.gestures.push(learned.clone())).unwrap();
        std::thread::sleep(Duration::from_millis(600));
        s.settle();
        assert!(s.shows("Learned, Mute"));
        // Now one arrives while a change here is still waiting to be saved.
        s.click("Turned on");
        let second = Gesture::new("Second", vec![shapes::y()], Action::Mute);
        system::change(|c| c.gestures.push(second.clone())).unwrap();
        let saved = s.saved();
        assert!(!saved.gestures[0].enabled && saved.gesture(learned.id).is_some() && saved.gesture(second.id).is_some());
    }

    #[test]
    fn a_busy_file_is_waited_for() {
        use std::os::windows::fs::OpenOptionsExt;
        let mut s = stage();
        let hold = std::fs::OpenOptions::new().read(true).share_mode(0).open(system::settings_file()).unwrap();
        s.click("Turned on");
        std::thread::sleep(Duration::from_millis(300));
        s.settle();
        assert!(s.shows("Another program is using the settings file"));
        drop(hold);
        assert!(!s.saved().gestures[0].enabled, "saved once the file is free");
        assert!(!s.shows("Another program"));
    }

    #[test]
    fn scribble_has_no_examples_to_add() {
        let mut s = stage();
        s.click("Scribble, Close tab in web browsers");
        assert!(s.shows("Any quick back-and-forth works") && !s.shows("Add an example"));
    }
}
