//! Runs the real program with made-up fingers, on a Windows desktop of its own that nobody sees. Key presses,
//! pointer moves, volume and launches are written to a log instead of happening, so this can run while the PC is in use.
#![cfg(debug_assertions)]
use squiggle::core::*;
use squiggle::{rehearsal, system};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

const ALT: usize = 0xA4;

fn wait(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// Starts a program on the hidden desktop.
fn start(program: &str, desktop: &str) -> HANDLE {
    let mut desktop: Vec<u16> = desktop.encode_utf16().chain([0]).collect();
    let info = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(desktop.as_mut_ptr()), ..Default::default() };
    let mut process = PROCESS_INFORMATION::default();
    unsafe { CreateProcessW(&HSTRING::from(program), None, None, None, false, PROCESS_CREATION_FLAGS(0), None, PCWSTR::null(), &info, &mut process) }.expect(program);
    process.hProcess
}

fn find(class: PCWSTR, title: &str) -> HWND {
    let wide = HSTRING::from(title);
    (0..100).find_map(|_| { wait(50); unsafe { FindWindowW(class, &wide).ok() } }).unwrap_or_else(|| panic!("no window called {title}"))
}

/// Ends the programs this test started, also when a check fails halfway.
struct Running([HANDLE; 3]);

impl Drop for Running {
    fn drop(&mut self) {
        for process in self.0 {
            unsafe {
                let _ = TerminateProcess(process, 1);
            }
        }
    }
}

struct Stage {
    squiggle: HWND,
    log: PathBuf,
    read: usize,
}

impl Stage {
    fn post(&self, message: u32, w: usize, l: isize) {
        unsafe { PostMessageW(Some(self.squiggle), message, WPARAM(w), LPARAM(l)) }.unwrap();
    }
    fn hold(&self, key: usize) {
        self.post(rehearsal::HOLD, key, 0);
        wait(30);
    }
    fn front(&self, window: HWND, pointer: isize) {
        self.post(rehearsal::FRONT, window.0 as usize, pointer);
        wait(30);
    }
    fn draw(&self, stroke: &Stroke) {
        for (i, q) in stroke.resampled(70).iter().enumerate() {
            self.post(rehearsal::FINGER, (q.x * 100.0) as usize | ((q.y * 100.0) as usize) << 16, 1);
            if i % 2 == 0 {
                wait(5);
            }
        }
    }
    fn lift(&self) {
        self.post(rehearsal::FINGER, 0, 0);
    }
    fn draw_and_lift(&self, stroke: &Stroke) {
        self.draw(stroke);
        self.lift();
    }
    fn lines(&self) -> Vec<String> {
        let log = std::fs::read_to_string(&self.log).unwrap_or_default();
        log.lines().skip(self.read).map(String::from).collect()
    }
    /// Everything that happened since the last call, once `wanted` has happened or two seconds have gone.
    fn until(&mut self, wanted: &str) -> Vec<String> {
        let start = Instant::now();
        while !self.lines().iter().any(|l| l.contains(wanted)) && start.elapsed() < Duration::from_secs(2) {
            wait(20);
        }
        wait(120);
        self.all()
    }
    fn all(&mut self) -> Vec<String> {
        let lines = self.lines();
        self.read += lines.len();
        lines
    }
    /// What happens in a while in which nothing should.
    fn after(&mut self, ms: u64) -> Vec<String> {
        wait(ms);
        self.all()
    }
    fn change(&self, how: impl FnOnce(&mut Configuration)) {
        system::change(how).unwrap();
        self.post(system::note_numbers()[0], 0, 0);
        wait(80);
    }
    fn recording(&self, window: isize) {
        self.post(system::note_numbers()[1], 0, window);
        wait(30);
    }
}

fn keys(lines: &[String]) -> Vec<&str> {
    // E8 is the key that keeps menus closed. It has a check of its own.
    lines.iter().map(String::as_str).filter(|l| (l.starts_with("down ") || l.starts_with("up ")) && !l.ends_with("E8")).collect()
}

fn has(lines: &[String], text: &str) -> bool {
    lines.iter().any(|l| l.contains(text))
}

fn place(s: Stroke) -> Stroke {
    s.iter().map(|q| p(q.x + 45.0, q.y + 20.0)).collect()
}

#[test]
fn the_whole_app_works() {
    let folder = std::env::temp_dir().join(format!("squiggle-app-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let squiggle = env!("CARGO_BIN_EXE_squiggle");
    let stand_in = PathBuf::from(squiggle).parent().unwrap().join("examples").join("stand_in.exe");
    for name in ["chrome.exe", "Spotify.exe", "Other.exe"] {
        std::fs::copy(&stand_in, folder.join(name)).expect("run cargo build --examples first");
    }
    let log = folder.join("log.txt");
    unsafe {
        std::env::set_var("SQUIGGLE_DATA", &folder);
        std::env::set_var("SQUIGGLE_REHEARSAL", &log);
    }
    let path = |name: &str| folder.join(name).to_string_lossy().into_owned();
    let gesture = |name: &str, shape: Stroke, action| {
        let mut g = Gesture::new(name, shapes::variants(shape), action);
        g.either_direction = true;
        g
    };
    let app = |name: &str, file: &str| Action::OpenApp { name: name.into(), path: path(file) };
    let mut back = gesture("<", shapes::left(), Action::PreviousTrack);
    back.places.push(PlaceAction { place: Place::Browsers, action: Action::Keystroke(KeyCombo::BACK), title: Some("Back".into()) });
    let settings = Configuration {
        gestures: vec![
            gesture("S", shapes::s(), app("Spotify", "Spotify.exe")), back, system::scribble(), gesture("^", shapes::up(), Action::VolumeUp),
            gesture("N", shapes::n(), Action::TypeText("Hé 1".into())), gesture("Y", shapes::y(), Action::OpenUrl("www.youtube.com".into())),
        ],
        edge: EdgeSettings { width: 2.0, ..Default::default() }, dial_enabled: true, shows_mini_pad: true, hotkey: Hotkey::Alt, paused: false,
    };
    system::save(&settings).unwrap();

    // A desktop of its own. This thread moves there too, so that it can find the windows.
    let desktop = format!("SquiggleTest{}", std::process::id());
    let hidden = unsafe { CreateDesktopW(&HSTRING::from(&desktop), PCWSTR::null(), None, DESKTOP_CONTROL_FLAGS(0), GENERIC_ALL.0, None) }.expect("a hidden desktop");
    unsafe { SetThreadDesktop(hidden) }.expect("move to the hidden desktop");
    let programs = Running([start(squiggle, &desktop), start(&path("chrome.exe"), &desktop), start(&path("Spotify.exe"), &desktop)]);
    let running = programs.0;
    let (browser, spotify) = (find(w!("SquiggleStandIn"), "Squiggle test: chrome"), find(w!("SquiggleStandIn"), "Squiggle test: Spotify"));
    let mut stage = Stage { squiggle: find(system::RECEIVER, "Squiggle"), log, read: 0 };
    let s = place(shapes::s());

    stage.front(browser, 100);
    stage.draw_and_lift(&s);
    let seen = stage.after(300);
    assert!(seen.is_empty(), "without Alt nothing happens: {seen:?}");

    // The mini touchpad waits a moment, so that shortcuts don't flash it.
    stage.hold(ALT);
    let early = stage.after(120);
    assert!(early.is_empty(), "too early: {early:?}");
    let shown = stage.until("pad shown");
    assert!(has(&shown, "pad shown") && has(&shown, "down E8"), "it shows, and Alt won't open a menu: {shown:?}");
    stage.hold(0);
    stage.after(200);

    // Keys arrive without the Alt that is being held, and Alt is held again afterwards.
    stage.hold(ALT);
    stage.draw_and_lift(&place(shapes::scribble()));
    let seen = stage.until("down 57");
    assert_eq!(keys(&seen), ["up A4", "down A2", "down 57", "up 57", "up A2", "down A4"], "a scribble presses Ctrl+W");
    assert!(has(&seen, "says Scribble · Close tab") && has(&seen, "pointer 100"), "{seen:?}");
    stage.draw_and_lift(&place(shapes::left()));
    let seen = stage.until("down 25");
    assert_eq!(keys(&seen), ["up A4", "down A4", "down 25", "up 25", "up A4", "down A4"], "< goes back in a browser");
    stage.front(spotify, 100);
    stage.draw_and_lift(&place(shapes::left()));
    let seen = stage.until("media");
    assert!(has(&seen, "media Previous song") && keys(&seen).is_empty(), "and skips songs elsewhere: {seen:?}");
    stage.draw_and_lift(&place(shapes::scribble()));
    let seen = stage.until("does nothing here");
    assert!(has(&seen, "Scribble does nothing here") && keys(&seen).is_empty(), "{seen:?}");

    // Circles only dial in browsers.
    let circles: Stroke = (0..=180).map(|i| { let a = -(i as f64) / 60.0 * std::f64::consts::TAU; p(65.0 + 14.0 * a.cos(), 41.0 + 14.0 * a.sin()) }).collect();
    stage.front(browser, 100);
    stage.draw_and_lift(&circles);
    let seen = stage.until("Forward ×6");
    let rights = seen.iter().filter(|l| *l == "down 27").count();
    assert!((6..=8).contains(&rights) && !seen.iter().any(|l| l == "down 25"), "three circles press the right arrow {rights} times: {seen:?}");

    stage.draw_and_lift(&place(shapes::y()));
    let seen = stage.until("open ");
    assert!(seen.iter().any(|l| l == "open https://www.youtube.com"), "{seen:?}");

    // Text waits until Alt is up.
    stage.draw_and_lift(&place(shapes::n()));
    let seen = stage.after(400);
    assert!(!has(&seen, "type "), "too early: {seen:?}");
    stage.hold(0);
    let seen = stage.until("type 1");
    assert_eq!(seen.iter().filter(|l| l.starts_with("type ")).map(|l| &l[5..]).collect::<Vec<_>>(), ["H", "é", " ", "1"]);

    // Opening, going back and peeking.
    stage.hold(ALT);
    stage.draw_and_lift(&s);
    assert!(has(&stage.until("front "), "front Squiggle test: Spotify"));
    stage.front(spotify, 100);
    stage.draw_and_lift(&s);
    let seen = stage.until("says Back to");
    assert!(has(&seen, "front Squiggle test: chrome") && has(&seen, "says Back to Google Chrome"), "{seen:?}");
    stage.front(browser, 100);
    stage.draw(&s);
    let seen = stage.until("front ");
    assert!(has(&seen, "Peeking at Spotify") && has(&seen, "front Squiggle test: Spotify"), "resting the finger peeks: {seen:?}");
    stage.hold(0);
    let seen = stage.after(300);
    assert!(!has(&seen, "front "), "letting go of Alt doesn't end it: {seen:?}");
    stage.lift();
    assert!(has(&stage.until("front "), "front Squiggle test: chrome"), "lifting does");

    // An app that isn't running is started, and one that is gone is reported.
    stage.change(|c| c.gestures[0].action = Action::OpenApp { name: "Other".into(), path: path("Other.exe") });
    stage.hold(ALT);
    stage.draw_and_lift(&s);
    let seen = stage.until("open ");
    assert!(has(&seen, "Other.exe"), "{seen:?}");
    stage.change(|c| c.gestures[0].action = Action::OpenApp { name: "Gone".into(), path: path("Gone.exe") });
    stage.draw_and_lift(&s);
    assert!(has(&stage.until("wasn't found"), "says Gone wasn't found"));
    stage.change(|c| c.gestures[0].action = app("Spotify", "Spotify.exe"));

    // Volume, by drawing and from the edge.
    stage.draw_and_lift(&place(shapes::up()));
    assert!(has(&stage.until("says Volume"), "says Volume 56%"));
    stage.draw_and_lift(&vec![p(130.0, 20.0), p(130.0, 45.0)]);
    let seen = stage.until("says Volume 8");
    assert!(has(&seen, "says Volume 8"), "sliding up the edge raises it: {seen:?}");
    stage.hold(0);
    stage.after(1300);
    stage.draw_and_lift(&vec![p(130.0, 45.0), p(130.0, 20.0)]);
    assert!(!has(&stage.after(250), "Volume"), "the edge needs Alt");
    stage.change(|c| c.edge.needs_hotkey = false);
    stage.draw_and_lift(&vec![p(130.0, 45.0), p(130.0, 20.0)]);
    let seen = stage.until("says Volume 5");
    assert!(has(&seen, "note shown") && !has(&seen, "pad shown"), "without Alt it shows at the bottom centre: {seen:?}");
    stage.change(|c| c.edge.needs_hotkey = true);
    stage.after(1300);

    // A click means Alt was for something else.
    stage.hold(ALT);
    stage.draw(&s);
    stage.post(rehearsal::HOLD, ALT, 1);
    stage.draw_and_lift(&s);
    let seen = stage.after(300);
    assert!(!has(&seen, "front "), "Alt-click cancels the drawing: {seen:?}");
    stage.hold(0);
    wait(80);

    // While Settings records, nothing fires, whichever program notices the end first.
    stage.hold(ALT);
    stage.recording(browser.0 as isize);
    stage.draw_and_lift(&s);
    let seen = stage.until("says Recorded");
    assert!(has(&seen, "says Recorded") && !has(&seen, "front "), "{seen:?}");
    stage.draw(&s[..s.len() - 2].to_vec());
    stage.recording(0);
    stage.lift();
    let seen = stage.after(250);
    assert!(!has(&seen, "front "), "the recorded drawing isn't a gesture too: {seen:?}");
    wait(200);
    stage.draw_and_lift(&s);
    assert!(has(&stage.until("front "), "front Squiggle test: Spotify"), "and then gestures work again");

    // A touchpad that comes back mid-drawing leaves nothing behind.
    stage.front(browser, 111);
    stage.draw(&s[..20].to_vec());
    stage.post(WM_INPUT_DEVICE_CHANGE, 1, 0);
    stage.lift();
    stage.front(browser, 222);
    stage.all();
    stage.draw_and_lift(&s);
    let seen = stage.until("front ");
    assert!(has(&seen, "pointer 222") && !has(&seen, "pointer 111"), "the pointer goes back to where it was now: {seen:?}");
    stage.front(browser, 100);

    // The third drawing of a new shape saves it. The stand-in has no page, so it links to the app.
    let triangle = place(vec![p(5.0, 5.0), p(20.0, 35.0), p(35.0, 5.0), p(5.0, 5.0)]);
    for expected in ["No match", "Draw it once more to link it to Google Chrome", "Saved. Draw it to open Google Chrome"] {
        stage.draw_and_lift(&triangle);
        let seen = stage.until(expected);
        assert!(has(&seen, expected), "{expected}: {seen:?}");
    }
    let system::Saved::Settings(learned) = system::read() else { panic!("no settings") };
    let last = learned.gestures.last().unwrap();
    assert!(learned.gestures.len() == 7 && last.examples.len() == 3 && last.action.summary() == "Open Google Chrome");

    // Settings changed elsewhere count at once.
    stage.change(|c| c.hotkey = Hotkey::Ctrl);
    stage.hold(ALT);
    stage.draw_and_lift(&s);
    assert!(!has(&stage.after(250), "front "), "Alt no longer counts");
    stage.hold(0xA2);
    stage.draw_and_lift(&s);
    assert!(has(&stage.until("front "), "front "), "Ctrl does");
    stage.change(|c| c.paused = true);
    stage.all();
    stage.draw_and_lift(&s);
    let seen = stage.after(300);
    assert!(seen.is_empty(), "paused means nothing at all: {seen:?}");

    stage.post(WM_CLOSE, 0, 0);
    let mut code = 1;
    unsafe {
        assert_eq!(WaitForSingleObject(running[0], 5000), WAIT_OBJECT_0, "Squiggle quits when asked");
        GetExitCodeProcess(running[0], &mut code).unwrap();
        for window in [browser, spotify] {
            let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        running[1..].iter().for_each(|p| { WaitForSingleObject(*p, 3000); });
    }
    assert_eq!(code, 0, "and without a crash");
    let _ = std::fs::remove_dir_all(&folder);
}
