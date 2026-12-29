use super::geometry::{Point, Stroke, p};
use super::guesser::Guesser;
use super::recognizer::{GestureId, Recognizer};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyCombo {
    /// Windows virtual-key code, 0 while no key has been chosen.
    pub key: u16,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl KeyCombo {
    pub const BACK: KeyCombo = KeyCombo { key: 0x25, alt: true, ctrl: false, shift: false, win: false };
    pub const FORWARD: KeyCombo = KeyCombo { key: 0x27, alt: true, ctrl: false, shift: false, win: false };
    pub const CLOSE_TAB: KeyCombo = KeyCombo { key: 0x57, ctrl: true, alt: false, shift: false, win: false };
    pub const LEFT: KeyCombo = KeyCombo { key: 0x25, ctrl: false, alt: false, shift: false, win: false };
    pub const RIGHT: KeyCombo = KeyCombo { key: 0x27, ctrl: false, alt: false, shift: false, win: false };

    pub fn label(&self) -> String {
        let mut parts: Vec<String> = vec![];
        for (down, name) in [(self.win, "Win"), (self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift")] {
            if down {
                parts.push(name.into());
            }
        }
        parts.push(key_name(self.key));
        parts.join("+")
    }
}

pub fn key_name(key: u16) -> String {
    match key {
        0x08 => "Backspace".into(),
        0x09 => "Tab".into(),
        0x0D => "Enter".into(),
        0x1B => "Esc".into(),
        0x20 => "Space".into(),
        0x21 => "Page Up".into(),
        0x22 => "Page Down".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x2C => "Print Screen".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0x30..=0x39 | 0x41..=0x5A => ((key as u8) as char).to_string(),
        0x70..=0x87 => format!("F{}", key - 0x6F),
        0xBA => ";".into(),
        0xBB => "=".into(),
        0xBC => ",".into(),
        0xBD => "-".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0xC0 => "`".into(),
        0xDB => "[".into(),
        0xDC => "\\".into(),
        0xDD => "]".into(),
        0xDE => "'".into(),
        _ => format!("Key {key}"),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    OpenApp { name: String, path: String },
    OpenUrl(String),
    TypeText(String),
    Keystroke(KeyCombo),
    PlayPause,
    NextTrack,
    PreviousTrack,
    VolumeUp,
    VolumeDown,
    Mute,
    Nothing,
}

impl Action {
    /// What it does in a few words, such as "Open Spotify".
    pub fn summary(&self) -> String {
        match self {
            Action::OpenApp { name, .. } if !name.is_empty() => format!("Open {name}"),
            Action::OpenApp { .. } => "Open an app".into(),
            Action::OpenUrl(url) if !url.is_empty() => format!("Open {}", short_address(url)),
            Action::OpenUrl(_) => "Open a web page".into(),
            Action::TypeText(text) if !text.is_empty() => {
                let short: String = text.chars().take(23).collect();
                format!("Type “{short}{}”", if text.chars().count() > 23 { "…" } else { "" })
            }
            Action::TypeText(_) => "Type text".into(),
            Action::Keystroke(keys) if keys.key != 0 => format!("Press {}", keys.label()),
            Action::Keystroke(_) => "Press keys".into(),
            Action::PlayPause => "Play or pause".into(),
            Action::NextTrack => "Next song".into(),
            Action::PreviousTrack => "Previous song".into(),
            Action::VolumeUp => "Volume up".into(),
            Action::VolumeDown => "Volume down".into(),
            Action::Mute => "Mute".into(),
            Action::Nothing => "Nothing".into(),
        }
    }

    /// Whether everything the action needs has been filled in.
    pub fn is_complete(&self) -> bool {
        match self {
            Action::OpenApp { path, .. } => !path.is_empty(),
            Action::OpenUrl(url) => web_address(url).is_some(),
            Action::TypeText(text) => !text.is_empty(),
            Action::Keystroke(keys) => keys.key != 0,
            _ => true,
        }
    }

    /// Whether it presses keys in the window in front.
    pub fn presses_keys(&self) -> bool {
        matches!(self, Action::TypeText(_) | Action::Keystroke(_))
    }
}

/// Adds https:// when someone types just "example.com". Only web pages count, never files or programs.
pub fn web_address(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let lower = typed.to_ascii_lowercase();
    let full = if lower.starts_with("https://") || lower.starts_with("http://") {
        typed.to_string()
    } else if typed.contains("://") {
        return None;
    } else {
        format!("https://{typed}")
    };
    let host = full.split("://").nth(1)?.split(['/', '?', '#']).next()?;
    let plain = host.chars().all(|c| c.is_alphanumeric() || "-._:".contains(c));
    let valid = plain && !full.contains(char::is_whitespace) && (host.contains('.') || host.starts_with("localhost"));
    valid.then_some(full)
}

/// "https://www.github.com/a" becomes "github.com".
pub fn short_address(url: &str) -> String {
    let rest = url.split("://").last().unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

/// Where a gesture does something other than usual.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    Browsers,
    /// `exe` is a file name such as "spotify.exe".
    App { exe: String, name: String },
}

impl Place {
    pub fn name(&self) -> &str {
        match self {
            Place::Browsers => "web browsers",
            Place::App { name, .. } => name,
        }
    }

    pub fn matches(&self, front: &str) -> bool {
        match self {
            Place::Browsers => is_browser(front),
            Place::App { exe, .. } => exe.eq_ignore_ascii_case(front),
        }
    }
}

pub fn is_browser(exe: &str) -> bool {
    ["msedge.exe", "chrome.exe", "firefox.exe", "brave.exe"].iter().any(|b| b.eq_ignore_ascii_case(exe))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceAction {
    pub place: Place,
    pub action: Action,
    /// A plainer name than the action's own, such as "Back" for Alt+Left.
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Gesture {
    pub id: GestureId,
    pub name: String,
    pub examples: Vec<Stroke>,
    /// Built-in shapes match drawn from either end. Recorded ones keep their direction, so a
    /// left swipe and a right swipe can do different things.
    #[serde(default)]
    pub either_direction: bool,
    pub action: Action,
    pub enabled: bool,
    #[serde(default)]
    pub places: Vec<PlaceAction>,
    /// Matches any quick back-and-forth instead of the examples.
    #[serde(default)]
    pub is_scribble: bool,
}

impl Gesture {
    pub fn new(name: &str, examples: Vec<Stroke>, action: Action) -> Gesture {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as u64);
        let id = now * 1000 + NEXT.fetch_add(1, Ordering::Relaxed) % 1000;
        Gesture { id, name: name.into(), examples, either_direction: false, action, enabled: true, places: vec![], is_scribble: false }
    }

    pub fn display_name(&self) -> String {
        let trimmed = self.name.trim();
        if trimmed.is_empty() { self.action.summary() } else { trimmed.into() }
    }

    /// Its name without a leading "Open", as in "Could also be Netflix".
    pub fn short_name(&self) -> String {
        let name = self.display_name();
        match name.get(..5) {
            Some(start) if start.eq_ignore_ascii_case("open ") => name[5..].to_string(),
            _ => name,
        }
    }

    /// What to do with this app in front, and a name for it if it has one.
    pub fn action_in(&self, front: &str) -> (&Action, Option<&str>) {
        match self.places.iter().find(|a| a.place.matches(front)) {
            Some(a) => (&a.action, a.title.as_deref()),
            None => (&self.action, None),
        }
    }

    /// Names the gesture and what it does with this app in front, such as "S · Open Spotify".
    pub fn label_in(&self, front: &str) -> String {
        let (action, title) = self.action_in(front);
        let name = self.display_name();
        if *action == Action::Nothing {
            return format!("{name} does nothing here");
        }
        let does = title.map_or_else(|| action.summary(), String::from);
        // A longer name usually says what it does already.
        if name == does || name.chars().count() > 10 { name } else { format!("{name} · {does}") }
    }

    /// What it does, for the list in Settings.
    pub fn summary(&self) -> String {
        let Some(first) = self.places.first() else { return self.action.summary() };
        let there = first.title.clone().unwrap_or_else(|| first.action.summary());
        match (&self.action, self.places.len()) {
            (Action::Nothing, 1) => format!("{there} in {}", first.place.name()),
            (Action::Nothing, n) => format!("Different in {n} places"),
            (action, 1) => format!("{} · {there}", action.summary()),
            (action, n) => format!("{} · {n} more", action.summary()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EdgeSettings {
    pub enabled: bool,
    /// Width of the strip along the right edge, in millimetres.
    pub width: f64,
    /// Volume change for a slide covering the full height of the touchpad.
    pub sensitivity: f64,
    /// Whether the hotkey has to be held, so that ordinary pointer movement by the edge does nothing.
    pub needs_hotkey: bool,
}

impl Default for EdgeSettings {
    fn default() -> Self {
        EdgeSettings { enabled: true, width: 12.0, sensitivity: 1.0, needs_hotkey: true }
    }
}

/// The key held down while drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Hotkey {
    #[default]
    Alt,
    Ctrl,
    Win,
}

impl Hotkey {
    pub const ALL: [Hotkey; 3] = [Hotkey::Alt, Hotkey::Ctrl, Hotkey::Win];

    pub fn name(self) -> &'static str {
        match self {
            Hotkey::Alt => "Alt",
            Hotkey::Ctrl => "Ctrl",
            Hotkey::Win => "Windows key",
        }
    }

    /// Left and right virtual-key codes.
    pub fn keys(self) -> [u16; 2] {
        match self {
            Hotkey::Alt => [0xA4, 0xA5],
            Hotkey::Ctrl => [0xA2, 0xA3],
            Hotkey::Win => [0x5B, 0x5C],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Configuration {
    pub gestures: Vec<Gesture>,
    #[serde(default)]
    pub edge: EdgeSettings,
    /// Circling moves through a video while a browser is in front.
    #[serde(default = "yes")]
    pub dial_enabled: bool,
    /// The small touchpad at the bottom left of the screen while the hotkey is held.
    #[serde(default = "yes")]
    pub shows_mini_pad: bool,
    #[serde(default)]
    pub hotkey: Hotkey,
    #[serde(default)]
    pub paused: bool,
}

fn yes() -> bool {
    true
}

impl Configuration {
    /// These settings, plus what the running Squiggle saved meanwhile: shapes it learned, and whether it is paused.
    /// `base` is what both started from.
    pub fn with_changes(mut self, base: &Configuration, theirs: Configuration) -> Configuration {
        if self.paused == base.paused {
            self.paused = theirs.paused;
        }
        for gesture in theirs.gestures {
            // One that was there before and is gone from here has been deleted on purpose.
            if base.gesture(gesture.id).is_none() && self.gesture(gesture.id).is_none() {
                self.gestures.push(gesture);
            }
        }
        self
    }

    fn active(&self) -> impl Iterator<Item = &Gesture> {
        self.gestures.iter().filter(|g| g.enabled)
    }

    pub fn recognizer(&self, excluding: Option<GestureId>) -> Recognizer {
        let mut recognizer = Recognizer::default();
        for gesture in self.active().filter(|g| Some(g.id) != excluding) {
            if gesture.is_scribble {
                recognizer.scribble = Some(gesture.id);
            } else {
                recognizer.add(gesture.id, &gesture.examples, gesture.either_direction);
            }
        }
        recognizer
    }

    pub fn guesser(&self) -> Guesser {
        Guesser::new(self.active())
    }

    pub fn gesture(&self, id: GestureId) -> Option<&Gesture> {
        self.gestures.iter().find(|g| g.id == id)
    }

    /// An existing gesture that a new drawing could be confused with.
    pub fn lookalike(&self, stroke: &Stroke, excluding: Option<GestureId>) -> Option<&Gesture> {
        let best = *self.recognizer(excluding).ranking(stroke).first()?;
        (best.score > 0.84).then(|| self.gesture(best.id)).flatten()
    }
}

/// Starter shapes on a 40 mm square, y pointing up.
pub mod shapes {
    use super::*;

    pub fn right() -> Stroke {
        vec![p(8.0, 38.0), p(32.0, 20.0), p(8.0, 2.0)]
    }
    pub fn left() -> Stroke {
        vec![p(32.0, 38.0), p(8.0, 20.0), p(32.0, 2.0)]
    }
    pub fn up() -> Stroke {
        vec![p(2.0, 8.0), p(20.0, 32.0), p(38.0, 8.0)]
    }
    pub fn down() -> Stroke {
        vec![p(2.0, 32.0), p(20.0, 8.0), p(38.0, 32.0)]
    }
    pub fn scribble() -> Stroke {
        (0..=6).map(|i| p(if i % 2 == 0 { 2.0 } else { 38.0 }, 32.0 - i as f64 * 4.0)).collect()
    }
    pub fn n() -> Stroke {
        vec![p(6.0, 3.0), p(10.0, 37.0), p(26.0, 4.0), p(32.0, 38.0)]
    }
    /// Down the left arm, up the right one, then back down through the stem.
    pub fn y() -> Stroke {
        vec![p(4.0, 37.0), p(17.0, 21.0), p(33.0, 37.0), p(12.0, 2.0)]
    }
    pub fn c() -> Stroke {
        arc(p(22.0, 20.0), 14.0, 18.0, 45.0, 315.0)
    }
    /// Two arcs: over the top and down the left, then down the right and under.
    pub fn s() -> Stroke {
        let mut s = arc(p(20.0, 29.0), 10.0, 9.0, 30.0, 270.0);
        s.extend(arc(p(20.0, 11.0), 10.0, 9.0, 90.0, -150.0).into_iter().skip(1));
        s
    }

    fn arc(centre: Point, rx: f64, ry: f64, from: f64, to: f64) -> Stroke {
        (0..=24)
            .map(|i| {
                let a = (from + (to - from) * i as f64 / 24.0).to_radians();
                p(centre.x + rx * a.cos(), centre.y + ry * a.sin())
            })
            .collect()
    }

    /// The whole shape, then with its start or its end cut short, since people rarely draw both halves the same length.
    pub fn variants(stroke: Stroke) -> Vec<Stroke> {
        use super::super::geometry::StrokeExt;
        let steps = stroke.resampled(41);
        vec![stroke, steps[4..].to_vec(), steps[..37].to_vec()]
    }
}
