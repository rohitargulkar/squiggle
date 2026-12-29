//! Follows the touchpad and the hotkey, and turns them into drawings and slides.
use crate::actions::{MODIFIERS, is_down};
use crate::core::*;
use crate::touchpad::{DeviceId, RawInput, Touchpads};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Input::*;

/// Knows whether the hotkey is held on its own. Looks at which modifier keys are down and when
/// another key was last pressed, and never keeps which key that was.
#[derive(Default)]
struct Keys {
    pressed_at: Option<Instant>,
    other_at: Option<Instant>,
}

impl Keys {
    fn read(&mut self, key: RAWKEYBOARD, real: bool) {
        let up = key.Flags & 1 != 0;
        // Shift, Ctrl, Alt and the Windows keys. Keys pressed by programs, Squiggle included, don't count.
        let modifier = matches!(key.VKey, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5);
        if real && !up && !modifier && key.VKey != 0xFF {
            self.other_at = Some(Instant::now());
        }
    }

    fn state(&mut self, hotkey: Hotkey) -> HotkeyState {
        if !hotkey.keys().into_iter().any(is_down) {
            self.pressed_at = None;
            return HotkeyState::Up;
        }
        // Left, right and middle button. Asking also says whether one was clicked since last time.
        let clicked = [1, 2, 4].map(|b| unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(b) } != 0).contains(&true);
        let Some(pressed_at) = self.pressed_at else {
            self.pressed_at = Some(Instant::now());
            return HotkeyState::Armed;
        };
        if clicked {
            self.other_at = Some(Instant::now());
        }
        let others = MODIFIERS.into_iter().any(|k| !hotkey.keys().contains(&k) && is_down(k));
        if others || self.other_at.is_some_and(|at| at > pressed_at) { HotkeyState::Spent } else { HotkeyState::Armed }
    }

    fn is_typing(&self) -> bool {
        self.other_at.is_some_and(|at| at.elapsed() < Duration::from_millis(400))
    }
}

pub struct Listener {
    pads: Touchpads,
    engines: HashMap<DeviceId, TouchEngine>,
    keys: Keys,
    last: Option<(DeviceId, Vec<Touch>, Instant)>,
    start: Instant,
    pub pad_size: Point,
    pub hotkey: Hotkey,
    pub edge: EdgeSettings,
    pub dial: bool,
}

impl Listener {
    /// `window` gets a WM_INPUT message for every report, whichever app is in front.
    pub fn new(window: HWND) -> windows::core::Result<Listener> {
        Touchpads::listen(window)?;
        let keyboard = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: window };
        unsafe { RegisterRawInputDevices(&[keyboard], size_of::<RAWINPUTDEVICE>() as u32)? };
        let pad_size = Touchpads::sizes().first().copied().unwrap_or(p(120.0, 80.0));
        Ok(Listener { pads: Touchpads::default(), engines: HashMap::new(), keys: Keys::default(), last: None, start: Instant::now(), pad_size, hotkey: Hotkey::Alt, edge: EdgeSettings::default(), dial: false })
    }

    /// Call when touchpads come or go, or after sleep.
    pub fn reset(&mut self) {
        self.pads.reset();
        self.engines.clear();
        self.last = None;
    }

    pub fn hotkey_state(&mut self) -> HotkeyState {
        self.keys.state(self.hotkey)
    }

    /// Takes a WM_INPUT message.
    pub fn input(&mut self, message: LPARAM) -> Vec<(DeviceId, Event)> {
        let Some(mut input) = RawInput::read(HRAWINPUT(message.0 as _)) else { return vec![] };
        if let Some((key, real)) = input.keyboard() {
            self.keys.read(key, real);
            return vec![];
        }
        let frames = self.pads.read(&mut input);
        frames.into_iter().filter_map(|f| self.frame(f.device, f.size, f.touches)).collect()
    }

    pub fn frame(&mut self, device: DeviceId, size: Point, touches: Vec<Touch>) -> Option<(DeviceId, Event)> {
        self.pad_size = size;
        let hotkey = self.hotkey_state();
        let event = self.process(device, &touches, hotkey);
        self.last = Some((device, touches, Instant::now()));
        event
    }

    fn process(&mut self, device: DeviceId, touches: &[Touch], hotkey: HotkeyState) -> Option<(DeviceId, Event)> {
        let engine = self.engines.entry(device).or_insert_with(|| TouchEngine::new(self.pad_size, self.edge));
        engine.pad_size = self.pad_size;
        engine.edge = self.edge;
        engine.dial_enabled = self.dial;
        let time = self.start.elapsed().as_secs_f64();
        engine.process(touches, hotkey, self.keys.is_typing(), time).map(|e| (device, e))
    }

    /// Notices a resting finger even if the touchpad stops reporting one that doesn't move.
    pub fn tick(&mut self) -> Option<(DeviceId, Event)> {
        let (device, touches, at) = self.last.clone()?;
        if touches.is_empty() || at.elapsed() < Duration::from_millis(60) {
            return None;
        }
        let hotkey = self.hotkey_state();
        self.process(device, &touches, hotkey)
    }

    pub fn begin_hold(&mut self, device: DeviceId) {
        if let Some(engine) = self.engines.get_mut(&device) {
            engine.begin_hold();
        }
    }
}
