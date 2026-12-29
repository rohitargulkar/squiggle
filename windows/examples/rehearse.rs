//! Runs the whole app with made-up fingers and stand-in apps. Takes over the keyboard for about 25 seconds.
//! Needs a debug build. Usage: cargo run --example rehearse <empty folder>
use squiggle::actions::{Volume, activate, title_of};
use squiggle::core::*;
use squiggle::system;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

const REHEARSE: u32 = squiggle::rehearsal::FINGER;

fn wait(ms: u64) {
    sleep(Duration::from_millis(ms));
}

fn alt(down: bool) {
    let flags = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
    let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_LMENU, wScan: 0x38, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

struct Stage {
    folder: PathBuf,
    squiggle: HWND,
    failures: usize,
}

impl Stage {
    fn finger(&self, at: Point, touching: bool) {
        let packed = (at.x * 100.0) as usize | ((at.y * 100.0) as usize) << 16;
        unsafe { PostMessageW(Some(self.squiggle), REHEARSE, WPARAM(packed), LPARAM(touching as isize)).unwrap() };
    }
    /// Draws at 125 positions a second, resting at the end for `rest` seconds.
    fn draw(&self, stroke: &Stroke, seconds: f64, rest: f64) {
        for q in stroke.resampled((seconds * 125.0) as usize) {
            self.finger(q, true);
            wait(8);
        }
        for _ in 0..(rest * 60.0) as usize {
            self.finger(stroke[stroke.len() - 1], true);
            wait(16);
        }
    }
    fn lift(&self) {
        self.finger(p(0.0, 0.0), false);
    }
    fn log(&self, app: &str) -> Vec<String> {
        std::fs::read_to_string(self.folder.join(app).with_extension("log")).unwrap_or_default().lines().map(String::from).collect()
    }
    fn forget(&self) {
        for app in ["chrome", "Spotify"] {
            let _ = std::fs::remove_file(self.folder.join(app).with_extension("log"));
        }
    }
    fn check(&mut self, what: &str, ok: bool, found: impl std::fmt::Debug) {
        println!("{}  {what}{}", if ok { "ok  " } else { "FAIL" }, if ok { String::new() } else { format!(": {found:?}") });
        self.failures += !ok as usize;
    }
    fn front(&self) -> String {
        title_of(unsafe { GetForegroundWindow() }).replace("Squiggle test: ", "")
    }
}

fn overlay_visible() -> bool {
    unsafe { FindWindowW(w!("SquiggleOverlay"), None).is_ok_and(|w| IsWindowVisible(w).as_bool()) }
}

fn window(title: &str) -> Option<HWND> {
    (0..40).find_map(|_| {
        wait(50);
        unsafe { FindWindowW(None, &HSTRING::from(title)).ok() }
    })
}

fn main() {
    let folder = PathBuf::from(std::env::args().nth(1).expect("folder"));
    let build = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        assert!(FindWindowW(system::RECEIVER, None).is_err(), "Squiggle is already running");
        std::env::set_var("SQUIGGLE_DATA", &folder);
    }
    for app in ["chrome.exe", "Spotify.exe"] {
        std::fs::copy(build.join("stand_in.exe"), folder.join(app)).unwrap();
    }
    let place = |s: Stroke| -> Stroke { s.iter().map(|q| p(q.x + 40.0, q.y + 20.0)).collect() };
    let gesture = |name: &str, s: Stroke, action| { let mut g = Gesture::new(name, shapes::variants(s), action); g.either_direction = true; g };
    let spotify = folder.join("Spotify.exe").to_string_lossy().into_owned();
    let mut back = gesture("<", shapes::left(), Action::Nothing);
    back.places.push(PlaceAction { place: Place::Browsers, action: Action::Keystroke(KeyCombo::BACK), title: Some("Back".into()) });
    let configuration = Configuration {
        gestures: vec![
            gesture("S", shapes::s(), Action::OpenApp { name: "Spotify".into(), path: spotify }),
            back, system::scribble(), gesture("^", shapes::up(), Action::VolumeUp), gesture("N", shapes::n(), Action::TypeText("Hé 1".into())),
        ],
        edge: EdgeSettings { width: 2.0, ..Default::default() }, dial_enabled: true, shows_mini_pad: true, hotkey: Hotkey::Alt, paused: false,
    };
    system::save(&configuration).unwrap();
    let start = |path: &Path| -> Child { Command::new(path).spawn().unwrap() };
    let mut running = vec![start(&build.parent().unwrap().join("squiggle.exe")), start(&folder.join("chrome.exe"))];
    let squiggle = (0..60).find_map(|_| { wait(50); unsafe { FindWindowW(system::RECEIVER, None).ok() } }).expect("Squiggle starts");
    let browser = window("Squiggle test: chrome").expect("stand-in browser");
    let mut stage = Stage { folder: folder.clone(), squiggle, failures: 0 };
    let volume = |delta: f64| Volume::default().change(delta).level.unwrap_or(-1.0);
    let volume_before = volume(0.0);
    activate(browser);
    wait(300);
    let front = stage.front();
    stage.check("the stand-in browser is in front", front == "chrome", front.clone());
    stage.forget();

    // Without the key, nothing happens.
    stage.draw(&place(shapes::s()), 0.5, 0.0);
    stage.lift();
    wait(300);
    let (front, visible) = (stage.front(), overlay_visible());
    stage.check("drawing without Alt does nothing", front == "chrome" && !visible, (front.clone(), visible));

    // The mini touchpad comes and goes.
    alt(true);
    wait(150);
    let early = overlay_visible();
    wait(350);
    let late = overlay_visible();
    alt(false);
    wait(200);
    stage.check("the mini touchpad waits, shows, and goes", !early && late && !overlay_visible(), (early, late, overlay_visible()));
    let log = stage.log("chrome");
    stage.check("Alt doesn't open the browser's menu", !log.contains(&"menu".to_string()), log.clone());

    alt(true);
    stage.draw(&place(shapes::left()), 0.5, 0.0);
    stage.lift();
    wait(250);
    let held = unsafe { GetAsyncKeyState(VK_MENU.0 as i32) } < 0;
    stage.draw(&place(shapes::scribble()), 0.9, 0.0);
    stage.lift();
    wait(250);
    let log = stage.log("chrome");
    stage.check("< goes back and a scribble closes the tab, in one hold of Alt", log == ["key Alt+25", "key Ctrl+57", "char 0017"], log.clone());
    stage.check("Alt still counts as held after a key press", held, held);
    alt(false);
    wait(200);
    stage.forget();

    alt(true);
    let circle: Stroke = (0..=165).map(|i| { let a = -(i as f64) / 60.0 * std::f64::consts::TAU; p(65.0 + 14.0 * a.cos(), 41.0 + 14.0 * a.sin()) }).collect();
    stage.draw(&circle, 1.6, 0.0);
    stage.lift();
    wait(200);
    alt(false);
    let log = stage.log("chrome");
    let rights = log.iter().filter(|l| *l == "key 27").count();
    stage.check("circling presses the right arrow on its own", (5..=7).contains(&rights) && rights == log.len(), log.clone());
    wait(200);
    stage.forget();

    alt(true);
    stage.draw(&place(shapes::n()), 0.7, 0.0);
    stage.lift();
    wait(200);
    let early = stage.log("chrome");
    alt(false);
    wait(400);
    let typed: Vec<String> = stage.log("chrome").into_iter().filter(|l| l.starts_with("char")).collect();
    stage.check("text is typed once Alt is up", early.is_empty() && typed == ["char 0048", "char 00E9", "char 0020", "char 0031"], (early.clone(), typed.clone()));

    // Opening, going back and peeking.
    alt(true);
    stage.draw(&place(shapes::s()), 0.6, 0.0);
    stage.lift();
    alt(false);
    wait(1500);
    let front = stage.front();
    stage.check("S opens the app", front == "Spotify", front.clone());
    alt(true);
    stage.draw(&place(shapes::s()), 0.6, 0.0);
    stage.lift();
    alt(false);
    wait(700);
    let front = stage.front();
    stage.check("S again goes back", front == "chrome", front.clone());
    alt(true);
    stage.draw(&place(shapes::s()), 0.6, 0.9);
    let during = stage.front();
    alt(false);
    wait(300);
    let still = stage.front();
    stage.lift();
    wait(700);
    let after = stage.front();
    stage.check("holding S peeks, and lifting goes back", (during.as_str(), still.as_str(), after.as_str()) == ("Spotify", "Spotify", "chrome"), (during.clone(), still.clone(), after.clone()));

    // Volume, put back exactly afterwards.
    alt(true);
    stage.draw(&place(shapes::up()), 0.6, 0.0);
    stage.lift();
    wait(300);
    let raised = volume(0.0);
    stage.check("^ raises the volume one step", volume_before < 0.0 || raised >= 1.0 || (raised - volume_before - 1.0 / 16.0).abs() < 0.02, (volume_before, raised));
    stage.draw(&vec![p(130.0, 50.0), p(130.0, 20.0)], 0.4, 0.0);
    stage.lift();
    wait(200);
    let lowered = volume(0.0);
    stage.check("sliding down the edge lowers it", volume_before < 0.0 || lowered < raised - 0.15 || lowered <= 0.01, (raised, lowered));
    alt(false);
    volume(volume_before - volume(0.0));

    // Learning a shape while a page-less stand-in is in front links it to the app.
    let triangle = place(vec![p(5.0, 5.0), p(20.0, 35.0), p(35.0, 5.0), p(5.0, 5.0)]);
    alt(true);
    for _ in 0..3 {
        stage.draw(&triangle, 0.7, 0.0);
        stage.lift();
        wait(900);
    }
    alt(false);
    wait(900);
    let system::Saved::Settings(learned) = system::read() else { panic!("no settings") };
    let last = learned.gestures.last().map(|g| (g.examples.len(), g.action.summary()));
    stage.check("a new shape drawn three times is saved", learned.gestures.len() == 6 && last == Some((3, "Open Google Chrome".into())), last.clone());

    unsafe {
        let _ = PostMessageW(Some(squiggle), WM_CLOSE, WPARAM(0), LPARAM(0));
        for title in ["Squiggle test: chrome", "Squiggle test: Spotify"] {
            if let Ok(w) = FindWindowW(None, &HSTRING::from(title)) {
                let _ = PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
    wait(600);
    let quit = matches!(running[0].try_wait(), Ok(Some(status)) if status.success());
    stage.check("Squiggle quits cleanly", quit, quit);
    running.iter_mut().for_each(|c| { let _ = c.kill(); });
    println!("{}", if stage.failures == 0 { "All passed".into() } else { format!("{} failed", stage.failures) });
    std::process::exit(stage.failures.min(1) as i32);
}
