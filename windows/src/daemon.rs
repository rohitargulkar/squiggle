//! Squiggle itself: an icon by the clock, and everything that reacts to drawings.
use crate::actions::{self, Outcome, Volume, glyph};
use crate::core::*;
use crate::listener::Listener;
use crate::overlay::{Message, Overlay, Tone};
#[cfg(debug_assertions)]
use crate::rehearsal;
use crate::system::{self, Note, Saved};
use crate::touchpad::DeviceId;
use std::cell::RefCell;
use std::thread::JoinHandle;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

const WM_TRAY: u32 = WM_APP + 1;
/// A finished job from another thread, boxed.
const WM_DONE: u32 = WM_APP + 2;
/// Runs while the hotkey is down or something is on screen.
const WATCH: usize = 1;

const PAUSE: usize = 1;
const SETTINGS: usize = 2;
const QUIT: usize = 3;

enum Done {
    Acted { outcome: Outcome, title: Option<String>, stroke: Option<Stroke> },
    Linked { progress: Progress, action: Action, name: String, near: Option<String>, stroke: Stroke },
}

struct App {
    window: HWND,
    configuration: Configuration,
    recognizer: Recognizer,
    guesser: Guesser,
    guess: (Option<u64>, Instant),
    listener: Listener,
    overlay: Overlay,
    learner: ShapeLearner,
    volume: Volume,
    start: Instant,
    /// Where the pointer was when the finger came down, so a gesture can leave it there.
    pointer_home: Option<POINT>,
    hotkey_since: Option<Instant>,
    menus_kept_closed: bool,
    /// The window to go back to after a peek, once the peeked app has opened.
    peek: Option<(isize, JoinHandle<()>)>,
    /// Turns not yet used, and steps taken.
    dial: (f64, i32),
    /// The window in front, and the one before it.
    front: (HWND, HWND),
    recording: Option<HWND>,
    /// When the last recording ended.
    recorded_at: Option<Instant>,
    watching: bool,
    notes: [u32; 3],
    taskbar_created: u32,
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

fn with_app<R>(work: impl FnOnce(&mut App) -> R) -> Option<R> {
    // Windows can call back in while a menu is open or a message is being sent. Those can wait.
    APP.with(|app| app.try_borrow_mut().ok().and_then(|mut app| app.as_mut().map(work)))
}

pub fn run() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let name = std::env::var("SQUIGGLE_DATA").map_or("Squiggle.Running".to_string(), |d| format!("Squiggle.Running.{}", d.replace('\\', "/")));
        let _one = CreateMutexW(None, false, &HSTRING::from(name));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Opening Squiggle again shows its settings.
            system::tell(Note::OpenSettings);
            return;
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if let Err(error) = start() {
            MessageBoxW(None, &HSTRING::from(format!("Squiggle couldn't start.\n\n{}", error.message())), w!("Squiggle"), MB_ICONWARNING);
            return;
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        // Let go of the drawing parts while Windows can still tidy them up. Later is too late, and crashes.
        drop(APP.take());
    }
}

unsafe fn start() -> windows::core::Result<()> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW { lpfnWndProc: Some(receive), hInstance: instance, lpszClassName: system::RECEIVER, ..Default::default() };
        RegisterClassW(&class);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(DefWindowProcW_), hInstance: instance, lpszClassName: w!("SquiggleOverlay"), ..Default::default() });
        // An ordinary hidden window rather than a message-only one, which wouldn't hear about sleep or the taskbar.
        let window = CreateWindowExW(WS_EX_TOOLWINDOW, system::RECEIVER, w!("Squiggle"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)?;
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let screen = CreateWindowExW(style, w!("SquiggleOverlay"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)?;

        let (configuration, first_run) = match system::read() {
            Saved::Settings(saved) => (saved, false),
            Saved::Nothing => (system::starter(), true),
            // Good enough to start with. These are never saved over what is there.
            Saved::Busy | Saved::Unreadable => (system::starter(), false),
        };
        let now = Instant::now();
        let mut app = App {
            window,
            recognizer: Recognizer::default(),
            guesser: Guesser::default(),
            guess: (None, now),
            listener: Listener::new(window)?,
            overlay: Overlay::new(screen)?,
            learner: ShapeLearner::default(),
            volume: Volume::default(),
            start: now,
            pointer_home: None,
            hotkey_since: None,
            menus_kept_closed: false,
            peek: None,
            dial: (0.0, 0),
            front: (actions::front_window(), HWND::default()),
            recording: None,
            recorded_at: None,
            watching: false,
            notes: system::note_numbers(),
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            configuration,
        };
        app.configured();
        app.add_icon();
        if first_run {
            let _ = system::save(&app.configuration);
        }
        APP.set(Some(app));
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        if first_run {
            open_settings();
        }
        Ok(())
    }
}

#[allow(non_snake_case)]
unsafe extern "system" fn DefWindowProcW_(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(window, message, w, l) }
}

unsafe extern "system" fn front_changed(_: HWINEVENTHOOK, _: u32, window: HWND, _: i32, _: i32, _: u32, _: u32) {
    with_app(|app| app.came_to_front(window));
}

unsafe extern "system" fn receive(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_INPUT => {
            with_app(|app| app.input(l));
        }
        WM_INPUT_DEVICE_CHANGE => {
            with_app(App::start_over);
        }
        WM_POWERBROADCAST => {
            with_app(App::start_over);
            return LRESULT(1);
        }
        WM_TIMER if w.0 == WATCH => {
            with_app(App::watch);
        }
        WM_DONE => {
            let done = unsafe { Box::from_raw(l.0 as *mut Done) };
            with_app(|app| app.done(*done));
        }
        WM_TRAY => match l.0 as u32 & 0xFFFF {
            WM_LBUTTONUP => open_settings(),
            WM_RBUTTONUP | WM_CONTEXTMENU => menu(window),
            _ => {}
        },
        #[cfg(debug_assertions)]
        rehearsal::FINGER..=rehearsal::FRONT => {
            with_app(|app| app.rehearse(message, w.0, l.0));
        }
        WM_CLOSE | WM_ENDSESSION => unsafe {
            with_app(|app| app.remove_icon());
            PostQuitMessage(0);
        },
        _ => {
            let note = with_app(|app| (app.notes, app.taskbar_created));
            if let Some(([reload, recording, open], taskbar)) = note {
                if message == reload {
                    with_app(App::reload);
                } else if message == recording {
                    with_app(|app| app.set_recording((l.0 != 0).then_some(HWND(l.0 as _))));
                } else if message == open {
                    open_settings();
                } else if message == taskbar {
                    with_app(|app| app.add_icon());
                }
            }
        }
    }
    unsafe { DefWindowProcW(window, message, w, l) }
}

/// Settings run as a program of their own, so Squiggle stays small while they're closed.
fn open_settings() {
    if let Ok(program) = std::env::current_exe() {
        actions::keep_menus_closed();
        let _ = std::process::Command::new(program).arg("--settings").spawn();
    }
}

fn menu(window: HWND) {
    let paused = with_app(|app| app.configuration.paused).unwrap_or(false);
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(menu, MF_STRING, SETTINGS, w!("Settings"));
        let _ = AppendMenuW(menu, MF_STRING, PAUSE, if paused { w!("Resume gestures") } else { w!("Pause gestures") });
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, QUIT, w!("Quit Squiggle"));
        let mut pointer = POINT::default();
        let _ = GetCursorPos(&mut pointer);
        // Without this the menu stays open when the user clicks elsewhere.
        let _ = SetForegroundWindow(window);
        let choice = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, pointer.x, pointer.y, None, window, None);
        let _ = DestroyMenu(menu);
        match choice.0 as usize {
            SETTINGS => open_settings(),
            PAUSE => {
                with_app(|app| {
                    match system::change(|c| c.paused = !paused) {
                        Ok(changed) => app.configuration = changed,
                        Err(_) => app.configuration.paused = !paused,
                    }
                    app.configured();
                });
            }
            QUIT => {
                let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            _ => {}
        }
    }
}

impl App {
    // ---- Icon

    fn icon(&self) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.window, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: WM_TRAY, ..Default::default() };
        let tip = if self.configuration.paused { "Squiggle (paused)" } else { "Squiggle" };
        for (to, from) in data.szTip.iter_mut().zip(tip.encode_utf16()) {
            *to = from;
        }
        unsafe {
            let own = GetModuleHandleW(None).ok().and_then(|m| LoadIconW(Some(m.into()), windows::core::PCWSTR(1 as _)).ok());
            data.hIcon = own.or_else(|| LoadIconW(None, IDI_APPLICATION).ok()).unwrap_or_default();
        }
        data
    }

    fn add_icon(&self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &self.icon());
        }
    }

    fn remove_icon(&self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.icon());
        }
    }

    // ---- Settings

    fn configured(&mut self) {
        self.recognizer = self.configuration.recognizer(None);
        self.guesser = self.configuration.guesser();
        self.listener.hotkey = self.configuration.hotkey;
        self.listener.edge = self.configuration.edge;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &self.icon());
        }
        if self.configuration.paused {
            self.overlay.hide();
            self.end_drawing();
        }
    }

    fn reload(&mut self) {
        if let Saved::Settings(saved) = system::read() {
            self.configuration = saved;
            self.configured();
        }
    }

    fn set_recording(&mut self, window: Option<HWND>) {
        if window.is_none() && self.recording.is_some() {
            self.recorded_at = Some(Instant::now());
        }
        self.recording = window;
    }

    fn is_recording(&mut self) -> bool {
        // The Settings window may have gone without saying so.
        self.recording = self.recording.filter(|w| unsafe { IsWindow(Some(*w)) }.as_bool());
        // Settings sees the same drawing, and can say it's done before the end of it arrives here.
        self.recording.is_some() || self.recorded_at.is_some_and(|at| at.elapsed().as_millis() < 300)
    }

    // ---- Watching

    fn came_to_front(&mut self, window: HWND) {
        if actions::is_app_window(window) && self.front.0 != window {
            self.front = (window, self.front.0);
        }
    }

    /// Touchpads came or went, or the PC slept. Whatever the finger was doing is over.
    fn start_over(&mut self) {
        self.listener.reset();
        self.volume.end();
        self.end_peek();
        self.overlay.clear();
        self.end_drawing();
    }

    /// Settles what fingers can do at the moment.
    fn prepare(&mut self) {
        let recording = self.is_recording();
        // While recording, a vertical stroke by the edge or a spiral is part of the drawing.
        self.listener.edge.enabled = self.configuration.edge.enabled && !recording;
        self.listener.dial = self.configuration.dial_enabled && !recording && is_browser(&self.front_program());
    }

    fn input(&mut self, message: LPARAM) {
        if self.configuration.paused {
            return;
        }
        self.prepare();
        for (device, event) in self.listener.input(message) {
            self.handle(event, device);
        }
        if !self.watching && self.configuration.hotkey.keys().into_iter().any(actions::is_down) {
            self.start_watching();
        }
    }

    #[cfg(debug_assertions)]
    fn rehearse(&mut self, message: u32, w: usize, l: isize) {
        use std::sync::atomic::Ordering::SeqCst;
        match (message, rehearsal::on()) {
            (rehearsal::HOLD, Some(r)) => {
                r.hold(if w == 0 { vec![] } else { vec![w as u16] }.as_slice());
                r.clicked.store(l, SeqCst);
                if w != 0 {
                    self.start_watching();
                }
            }
            (rehearsal::FRONT, Some(r)) => {
                r.front.store(w as isize, SeqCst);
                r.pointer.store(l, SeqCst);
                self.came_to_front(HWND(w as _));
            }
            _ if self.configuration.paused => {}
            _ => {
                let at = p((w & 0xFFFF) as f64 / 100.0, (w >> 16) as f64 / 100.0);
                self.prepare();
                if let Some((device, event)) = self.listener.frame(-1, p(131.0, 82.0), if l != 0 { vec![Touch { id: 1, position: at }] } else { vec![] }) {
                    self.handle(event, device);
                }
            }
        }
    }

    fn start_watching(&mut self) {
        if !self.watching {
            self.watching = true;
            unsafe { SetTimer(Some(self.window), WATCH, 16, None) };
        }
    }

    /// Shows the mini touchpad once the hotkey has been held for a moment, so quick shortcuts don't flash it.
    fn watch(&mut self) {
        if let Some((device, event)) = self.listener.tick() {
            self.handle(event, device);
        }
        let state = self.listener.hotkey_state();
        match state {
            HotkeyState::Armed => {
                let since = *self.hotkey_since.get_or_insert_with(Instant::now);
                if since.elapsed().as_millis() >= 300 {
                    self.show_pad();
                }
            }
            HotkeyState::Spent => {
                self.hotkey_since = None;
                if self.overlay.is_pad_visible() {
                    self.overlay.hide();
                }
            }
            HotkeyState::Up => {
                self.hotkey_since = None;
                self.menus_kept_closed = false;
            }
        }
        self.overlay.tick(state == HotkeyState::Armed);
        if state == HotkeyState::Up && !self.overlay.is_visible() && self.pointer_home.is_none() {
            self.watching = false;
            unsafe {
                let _ = KillTimer(Some(self.window), WATCH);
            }
        }
    }

    fn show_pad(&mut self) {
        if self.configuration.paused {
            return;
        }
        // Letting go of Alt on its own opens an app's menu. After a drawing it shouldn't.
        if !self.menus_kept_closed {
            self.menus_kept_closed = true;
            actions::keep_menus_closed();
        }
        if self.configuration.shows_mini_pad {
            let edge = self.configuration.edge;
            let size = self.listener.pad_size;
            self.overlay.show_pad(size, edge.enabled.then(|| edge.width / size.x));
        }
    }

    fn front_program(&self) -> String {
        actions::program_of(actions::front_window()).map_or(String::new(), |p| actions::file_name(&p))
    }

    // ---- Reacting

    fn handle(&mut self, event: Event, device: DeviceId) {
        match event {
            Event::StrokeMoved(stroke) => {
                self.remember_pointer();
                self.start_watching();
                self.sketch(&stroke);
            }
            Event::StrokeFinished(stroke) => {
                self.finish(stroke);
                self.end_drawing();
            }
            Event::StrokeCancelled => {
                self.overlay.clear();
                self.end_drawing();
            }
            Event::StrokeHeld(stroke) => {
                if self.start_peek(&stroke) {
                    self.listener.begin_hold(device);
                    self.end_drawing();
                }
            }
            Event::HoldEnded => self.end_peek(),
            Event::DialBegan => {
                self.dial = (0.0, 0);
                self.return_pointer();
            }
            Event::DialTurned(turns) => {
                self.return_pointer();
                self.turn_dial(turns);
            }
            Event::DialEnded => self.end_drawing(),
            Event::EdgeTouched => {
                self.pointer_home = None;
                self.remember_pointer();
            }
            Event::EdgeBegan => {
                self.overlay.clear();
                self.start_watching();
                // Without the hotkey the pad would vanish again at once. The volume is shown at the bottom centre then.
                if self.listener.hotkey_state() != HotkeyState::Up {
                    self.show_pad();
                }
                self.return_pointer();
            }
            Event::EdgeMoved(distance) => {
                // Moving the pointer back every time holds it still while the finger slides.
                self.return_pointer();
                let outcome = self.volume.change(distance * self.configuration.edge.sensitivity);
                self.report(outcome, None);
            }
            Event::EdgeEnded => {
                self.volume.end();
                self.pointer_home = None;
            }
        }
    }

    fn remember_pointer(&mut self) {
        if self.pointer_home.is_none() {
            self.pointer_home = actions::pointer();
        }
    }

    fn return_pointer(&self) {
        if let Some(home) = self.pointer_home {
            actions::move_pointer(home);
        }
    }

    fn end_drawing(&mut self) {
        self.guess.0 = None;
        self.pointer_home = None;
    }

    /// Says what happened.
    fn report(&mut self, outcome: Outcome, stroke: Option<&Stroke>) {
        let tone = if outcome.failed { Tone::Problem } else { Tone::Understood };
        let mut message = Message::new(outcome.title, outcome.glyph, tone);
        message.level = outcome.level;
        self.overlay.tell(message, stroke);
        self.start_watching();
    }

    /// Runs something slow away from the touchpad, and hears about it later.
    fn work(&self, job: impl FnOnce() -> Option<Done> + Send + 'static) -> JoinHandle<()> {
        let window = self.window.0 as isize;
        std::thread::spawn(move || {
            if let Some(done) = job() {
                let done = Box::into_raw(Box::new(done));
                unsafe {
                    if PostMessageW(Some(HWND(window as _)), WM_DONE, WPARAM(0), LPARAM(done as isize)).is_err() {
                        drop(Box::from_raw(done));
                    }
                }
            }
        })
    }

    fn done(&mut self, done: Done) {
        match done {
            // The mini touchpad has already named the gesture.
            Done::Acted { outcome, stroke: Some(_), .. } if self.overlay.is_pad_visible() && !outcome.failed && outcome.level.is_none() => {}
            Done::Acted { mut outcome, title, stroke } => {
                if let (Some(title), false) = (title, outcome.failed) {
                    outcome.title = title;
                }
                self.report(outcome, stroke.as_ref());
            }
            Done::Linked { progress, action, name, near, stroke } => {
                let text = match progress {
                    Progress::Nothing => return,
                    Progress::OnceMore => near.map_or(format!("Draw it once more to link it to {name}"), |n| format!("Not quite “{n}”. Once more links it to {name}")),
                    Progress::Learned(drawings) => {
                        match system::change(|c| c.gestures.push(Gesture::new("", drawings, action))) {
                            Ok(changed) => {
                                self.configuration = changed;
                                self.configured();
                                format!("Saved. Draw it to open {name}")
                            }
                            Err(_) => "The new shape couldn't be saved".into(),
                        }
                    }
                };
                self.report(Outcome::done(text, glyph::PLUS), Some(&stroke));
            }
        }
    }

    // ---- Drawings

    fn sketch(&mut self, stroke: &Stroke) {
        // A finger that is clearly drawing doesn't wait for the delay.
        if stroke.extent() >= 3.0 {
            self.show_pad();
        }
        self.overlay.draw(stroke);
        // Thirty guesses a second look continuous, and the touchpad reports far more often.
        if self.overlay.is_pad_visible() && self.guess.1.elapsed().as_millis() >= 33 && !self.is_recording() {
            self.guess.1 = Instant::now();
            let (message, rest) = self.progress(stroke).unzip();
            self.overlay.guess(message, rest.unwrap_or_default());
        }
    }

    /// What the unfinished drawing looks like, and what would happen if the finger lifted now.
    fn progress(&mut self, stroke: &Stroke) -> Option<(Message, Stroke)> {
        let front = self.front_program();
        let guesses = self.guesser.guesses(stroke, self.guess.0);
        let first = guesses.first()?;
        self.guess.0 = Some(first.id);
        let likeliest = self.configuration.gesture(first.id)?;
        let say = |text: String, detail: String, glyph, tone, fit| Message { detail, fit: Some(fit), ..Message::new(text, glyph, tone) };

        if let Some(ready) = self.recognizer.recognize(stroke) {
            let goes_on = ready.id != first.id && first.score >= Recognizer::THRESHOLD && first.rest.len() > 1;
            let detail = if goes_on { format!("Lift now, or keep going for {}", likeliest.short_name()) } else { "Lift your finger to run it".into() };
            let rest = if goes_on { first.rest.clone() } else { vec![] };
            return Some((say(self.configuration.gesture(ready.id)?.label_in(&front), detail, glyph::CHECK, Tone::Understood, ready.score), rest));
        }
        if first.score < 0.8 {
            // A short line hasn't had the chance to look like anything yet.
            let long = stroke.extent() >= Recognizer::MINIMUM_EXTENT;
            return long.then(|| (say("Not like any of yours".into(), format!("Nearest is {}", likeliest.short_name()), glyph::QUESTION, Tone::Problem, first.score.max(0.0)), vec![]));
        }
        let other = guesses[1..].iter().find(|g| g.score >= 0.8).and_then(|g| self.configuration.gesture(g.id));
        let detail = other.map_or("Keep going".into(), |g| format!("Could also be {}", g.short_name()));
        Some((say(likeliest.label_in(&front), detail, glyph::PEN, Tone::Plain, first.score), first.rest.clone()))
    }

    fn finish(&mut self, stroke: Stroke) {
        if self.is_recording() {
            // Settings has its own ears, and says how it went.
            if stroke.extent() >= 4.0 {
                self.return_pointer();
                self.overlay.tell(Message::new("Recorded", glyph::CHECK, Tone::Understood), Some(&stroke));
            }
            return;
        }
        if stroke.extent() < Recognizer::MINIMUM_EXTENT {
            if stroke.extent() < 7.0 {
                self.overlay.clear();
            } else if self.overlay.is_pad_visible() {
                self.overlay.tell(Message::new("Too small. Draw it bigger.", glyph::PEN, Tone::Plain), None);
            }
            return;
        }
        let front = self.front_program();
        if let Some(found) = self.recognizer.recognize(&stroke) {
            let Some(gesture) = self.configuration.gesture(found.id).cloned() else { return };
            let (action, title) = gesture.action_in(&front);
            let nothing = *action == Action::Nothing;
            if self.overlay.is_pad_visible() {
                let (glyph, tone) = if nothing { (glyph::NOTHING, Tone::Plain) } else { (glyph::CHECK, Tone::Understood) };
                self.overlay.tell(Message::new(gesture.label_in(&front), glyph, tone), Some(&stroke));
            }
            if !nothing {
                self.return_pointer();
                self.perform(action.clone(), title.map(String::from), stroke);
            }
            return;
        }
        let closest = self.recognizer.ranking(&stroke).first().copied();
        if self.overlay.is_pad_visible() {
            let nearest = closest.and_then(|c| Some(format!(" Closest is “{}”, {:.0}%.", self.configuration.gesture(c.id)?.short_name(), c.score.max(0.0) * 100.0)));
            self.overlay.tell(Message::new(format!("No match.{}", nearest.unwrap_or_default()), glyph::QUESTION, Tone::Problem), Some(&stroke));
        }
        self.learn(stroke, closest);
    }

    fn perform(&mut self, action: Action, title: Option<String>, stroke: Stroke) {
        let (front, previous) = (actions::front_window(), self.front.1);
        if let Action::OpenApp { path, .. } = &action {
            // Drawing the shape for the app that is already in front goes back to the one before.
            let same = actions::program_of(front).is_some_and(|p| actions::file_name(&p).eq_ignore_ascii_case(&actions::file_name(path)));
            let back = if self.front.0 == front { previous } else { self.front.0 };
            if same && back != front && actions::is_app_window(back) {
                let window = back.0 as isize;
                self.work(move || {
                    let window = HWND(window as _);
                    let name = actions::program_of(window).map_or(String::new(), |p| actions::file_name(&p));
                    let name = friendly(&name);
                    let outcome = if actions::activate(window) { Outcome::done(format!("Back to {name}"), glyph::BACK) } else { Outcome::failure(format!("Windows didn't let {name} come to the front")) };
                    Some(Done::Acted { outcome, title: None, stroke: None })
                });
                return;
            }
        }
        self.work(move || Some(Done::Acted { outcome: actions::run(&action), title, stroke: Some(stroke) }));
    }

    // ---- Peeking

    fn start_peek(&mut self, stroke: &Stroke) -> bool {
        if self.is_recording() {
            return false;
        }
        let program = self.front_program();
        let Some(gesture) = self.recognizer.recognize(stroke).and_then(|m| self.configuration.gesture(m.id)) else { return false };
        let Action::OpenApp { name, path } = gesture.action_in(&program).0.clone() else { return false };
        if actions::file_name(&path).eq_ignore_ascii_case(&program) {
            return false;
        }
        let origin = actions::front_window().0 as isize;
        self.return_pointer();
        self.overlay.tell(Message::new(format!("Peeking at {name}. Lift to go back."), glyph::EYE, Tone::Understood), Some(stroke));
        let opening = self.work(move || {
            let outcome = actions::run(&Action::OpenApp { name, path });
            outcome.failed.then_some(Done::Acted { outcome, title: None, stroke: None })
        });
        self.peek = Some((origin, opening));
        true
    }

    fn end_peek(&mut self) {
        if let Some((origin, opening)) = self.peek.take() {
            self.work(move || {
                let _ = opening.join();
                actions::activate(HWND(origin as _));
                None
            });
        }
    }

    // ---- Dial

    fn turn_dial(&mut self, turns: f64) {
        self.dial.0 += turns;
        while self.dial.0.abs() >= 0.25 {
            let forward = self.dial.0 > 0.0;
            self.dial.0 -= if forward { 0.25 } else { -0.25 };
            self.dial.1 += if forward { 1 } else { -1 };
            let pressed = actions::press(if forward { KeyCombo::RIGHT } else { KeyCombo::LEFT });
            let steps = self.dial.1;
            let outcome = match steps {
                _ if pressed.failed => pressed,
                0 => Outcome::done("Where you started", glyph::PLAY),
                n if n > 0 => Outcome::done(format!("Forward ×{n}"), glyph::FORWARD),
                n => Outcome::done(format!("Back ×{}", -n), glyph::BACK),
            };
            self.report(outcome, None);
        }
    }

    // ---- Learning

    fn learn(&mut self, stroke: Stroke, closest: Option<Match>) {
        let progress = self.learner.offer(&stroke, closest.map_or(0.0, |c| c.score), self.start.elapsed().as_secs_f64());
        if progress == Progress::Nothing {
            return;
        }
        let window = actions::front_window();
        let Some(program) = actions::program_of(window).filter(|p| !actions::file_name(p).eq_ignore_ascii_case("squiggle.exe")) else { return };
        self.return_pointer();
        let near = closest.filter(|c| c.score >= 0.75).and_then(|c| self.configuration.gesture(c.id)).map(Gesture::short_name);
        let window = window.0 as isize;
        self.work(move || {
            let (action, name) = match actions::page_address(HWND(window as _)) {
                Some(address) => (Action::OpenUrl(address.clone()), short_address(&address)),
                None => {
                    let name = friendly(&actions::file_name(&program));
                    (Action::OpenApp { name: name.clone(), path: program }, name)
                }
            };
            Some(Done::Linked { progress, action, name, near, stroke })
        });
    }
}

/// "msedge.exe" becomes "Edge".
pub fn friendly(file: &str) -> String {
    let name = file.strip_suffix(".exe").or(file.strip_suffix(".EXE")).unwrap_or(file);
    match name.to_ascii_lowercase().as_str() {
        "msedge" => "Edge".into(),
        "chrome" => "Google Chrome".into(),
        "explorer" => "File Explorer".into(),
        _ => {
            let mut letters = name.chars();
            letters.next().map_or(String::new(), |c| c.to_uppercase().collect::<String>() + letters.as_str())
        }
    }
}
