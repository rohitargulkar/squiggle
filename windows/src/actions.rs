//! Carries out what a gesture is set to do.
use crate::core::{Action, KeyCombo, is_browser, web_address};
use crate::rehearsal;
use std::path::Path;
use std::sync::atomic::Ordering::SeqCst;
use std::time::{Duration, Instant};
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Media;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BSTR, HSTRING, Interface, PCWSTR, PWSTR, w};

/// Characters from the Segoe Fluent Icons font that comes with Windows 11.
pub mod glyph {
    pub const CHECK: char = '\u{E930}';
    pub const QUESTION: char = '\u{E9CE}';
    pub const WARNING: char = '\u{E7BA}';
    pub const PEN: char = '\u{EE56}';
    pub const TOUCH: char = '\u{E815}';
    pub const APP: char = '\u{E8A7}';
    pub const WEB: char = '\u{E774}';
    pub const KEYS: char = '\u{E765}';
    pub const TEXT: char = '\u{E8D2}';
    pub const PLAY: char = '\u{E768}';
    pub const NEXT: char = '\u{E893}';
    pub const PREVIOUS: char = '\u{E892}';
    pub const MUTED: char = '\u{E74F}';
    pub const VOLUME: [char; 4] = ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];
    pub const BACK: char = '\u{E72B}';
    pub const FORWARD: char = '\u{E72A}';
    pub const EYE: char = '\u{E7B3}';
    pub const PLUS: char = '\u{E710}';
    pub const NOTHING: char = '\u{E738}';
}

/// What happened, for the on-screen display.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub title: String,
    pub glyph: char,
    /// 0...1 when the action changed the volume.
    pub level: Option<f64>,
    pub failed: bool,
}

impl Outcome {
    pub fn done(title: impl Into<String>, glyph: char) -> Outcome {
        Outcome { title: title.into(), glyph, level: None, failed: false }
    }
    pub fn failure(title: impl Into<String>) -> Outcome {
        Outcome { title: title.into(), glyph: glyph::WARNING, level: None, failed: true }
    }
}

/// Runs an action and says what happened. Can take a while, so it belongs on a thread of its own.
pub fn run(action: &Action) -> Outcome {
    // Every thread that talks to Windows components has to say so first.
    let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let outcome = match action {
        Action::OpenApp { name, path } => open_app(name, path),
        Action::OpenUrl(url) => open_url(url),
        Action::TypeText(text) => type_text(text),
        Action::Keystroke(keys) => press(*keys),
        Action::PlayPause => media("Play/Pause", glyph::PLAY, |m| m.TryTogglePlayPauseAsync()?.join()),
        Action::NextTrack => media("Next song", glyph::NEXT, |m| m.TrySkipNextAsync()?.join()),
        Action::PreviousTrack => media("Previous song", glyph::PREVIOUS, |m| m.TrySkipPreviousAsync()?.join()),
        Action::VolumeUp => Volume::default().change(1.0 / 16.0),
        Action::VolumeDown => Volume::default().change(-1.0 / 16.0),
        Action::Mute => toggle_mute(),
        Action::Nothing => Outcome::done("Nothing", glyph::NOTHING),
    };
    if started {
        unsafe { CoUninitialize() };
    }
    outcome
}

// ---- Windows and apps

/// The program a window belongs to, such as C:\Windows\explorer.exe.
pub fn program_of(window: HWND) -> Option<String> {
    unsafe {
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let mut name = [0u16; 1024];
        let mut length = name.len() as u32;
        let read = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut length);
        let _ = CloseHandle(handle);
        read.ok()?;
        Some(String::from_utf16_lossy(&name[..length as usize]))
    }
}

/// "C:\Windows\explorer.exe" becomes "explorer.exe".
pub fn file_name(path: &str) -> String {
    Path::new(path).file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())
}

pub fn title_of(window: HWND) -> String {
    let mut text = [0u16; 512];
    let length = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..length.max(0) as usize])
}

/// Whether this is a window people switch to, rather than a taskbar, a tooltip or the like.
pub fn is_app_window(window: HWND) -> bool {
    unsafe {
        let style = WINDOW_EX_STYLE(GetWindowLongPtrW(window, GWL_EXSTYLE) as u32);
        IsWindowVisible(window).as_bool() && !style.contains(WS_EX_TOOLWINDOW) && !style.contains(WS_EX_NOACTIVATE) && !title_of(window).is_empty()
    }
}

/// The frontmost window of a program that is already running.
pub fn window_of(path: &str) -> Option<HWND> {
    struct Search {
        path: String,
        name: String,
        exact: Option<HWND>,
        similar: Option<HWND>,
    }
    unsafe extern "system" fn visit(window: HWND, search: LPARAM) -> windows::core::BOOL {
        let search = unsafe { &mut *(search.0 as *mut Search) };
        if is_app_window(window) {
            if let Some(program) = program_of(window) {
                if program.eq_ignore_ascii_case(&search.path) {
                    search.exact.get_or_insert(window);
                } else if file_name(&program).eq_ignore_ascii_case(&search.name) {
                    search.similar.get_or_insert(window);
                }
            }
        }
        search.exact.is_none().into()
    }
    let mut search = Search { path: path.into(), name: file_name(path), exact: None, similar: None };
    unsafe {
        // Stopping early counts as an error.
        let _ = EnumWindows(Some(visit), LPARAM(&mut search as *mut _ as isize));
    }
    search.exact.or(search.similar)
}

/// The window in front.
pub fn front_window() -> HWND {
    match rehearsal::on() {
        Some(r) => HWND(r.front.load(SeqCst) as _),
        None => unsafe { GetForegroundWindow() },
    }
}

/// Brings a window to the front.
pub fn activate(window: HWND) -> bool {
    if let Some(r) = rehearsal::on() {
        r.front.store(window.0 as isize, SeqCst);
        r.note(format!("front {}", title_of(window)));
        return true;
    }
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        for attempt in 0..3 {
            if GetForegroundWindow() == window {
                return true;
            }
            // Windows only lets the program that got the last key press change which window is in front.
            send(&tap(UNUSED_KEY));
            let front = GetWindowThreadProcessId(GetForegroundWindow(), None);
            let own = GetCurrentThreadId();
            let attached = attempt > 0 && front != 0 && front != own && AttachThreadInput(own, front, true).as_bool();
            let _ = SetForegroundWindow(window);
            if attached {
                let _ = AttachThreadInput(own, front, false);
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        GetForegroundWindow() == window
    }
}

fn open_app(name: &str, path: &str) -> Outcome {
    if path.is_empty() {
        return Outcome::failure("No app is chosen for this gesture");
    }
    if let Some(window) = window_of(path) {
        activate(window);
        return Outcome::done(name, glyph::APP);
    }
    if !Path::new(path).exists() {
        return Outcome::failure(format!("{name} wasn't found"));
    }
    if launch(path) { Outcome::done(name, glyph::APP) } else { Outcome::failure(format!("{name} couldn't be opened")) }
}

fn open_url(url: &str) -> Outcome {
    let Some(address) = web_address(url) else { return Outcome::failure("That isn't a web address") };
    let title = crate::core::short_address(&address);
    if launch(&address) { Outcome::done(title, glyph::WEB) } else { Outcome::failure(format!("{title} couldn't be opened")) }
}

fn launch(target: &str) -> bool {
    if let Some(r) = rehearsal::on() {
        r.note(format!("open {target}"));
        return true;
    }
    unsafe {
        send(&tap(UNUSED_KEY));
        ShellExecuteW(None, w!("open"), &HSTRING::from(target), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL).0 as isize > 32
    }
}

// ---- Keys

/// A key code that no keyboard or program uses. Pressing it while Alt or the Windows key is
/// down stops Windows from opening a menu when that key is let go.
pub const UNUSED_KEY: u16 = 0xE8;

fn key(code: u16, up: bool) -> INPUT {
    // Arrows, Home, the right-hand modifiers and so on share scan codes with the number pad.
    let extended = matches!(code, 0x21..=0x2E | 0x5B | 0x5C | 0xA3 | 0xA5);
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let scan = unsafe { MapVirtualKeyW(code as u32, MAPVK_VK_TO_VSC) } as u16;
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(code), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn tap(code: u16) -> [INPUT; 2] {
    [key(code, false), key(code, true)]
}

fn send(inputs: &[INPUT]) -> bool {
    if let Some(r) = rehearsal::on() {
        for ki in inputs.iter().map(|i| unsafe { i.Anonymous.ki }) {
            let up = ki.dwFlags.contains(KEYEVENTF_KEYUP);
            if ki.dwFlags.contains(KEYEVENTF_UNICODE) {
                if !up {
                    r.note(format!("type {}", char::from_u32(ki.wScan as u32).unwrap_or('?')));
                }
            } else {
                r.note(format!("{} {:02X}", if up { "up" } else { "down" }, ki.wVk.0));
            }
        }
        return true;
    }
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) == inputs.len() as u32 }
}

pub fn is_down(code: u16) -> bool {
    match rehearsal::on() {
        Some(r) => r.is_held(code),
        None => unsafe { GetAsyncKeyState(code as i32) < 0 },
    }
}

/// Whether a mouse button is down, or was clicked since this was last asked.
pub fn was_clicked() -> bool {
    match rehearsal::on() {
        Some(r) => r.clicked.swap(0, SeqCst) != 0,
        // Left, right and middle. All three have to be asked, or an old click would turn up later.
        None => [1, 2, 4].map(|button| unsafe { GetAsyncKeyState(button) } != 0).contains(&true),
    }
}

pub fn pointer() -> Option<POINT> {
    if let Some(r) = rehearsal::on() {
        let at = r.pointer.load(SeqCst) as i32;
        return Some(POINT { x: at, y: at });
    }
    let mut pointer = POINT::default();
    unsafe { GetCursorPos(&mut pointer) }.is_ok().then_some(pointer)
}

pub fn move_pointer(to: POINT) {
    match rehearsal::on() {
        Some(r) => r.note(format!("pointer {}", to.x)),
        None => unsafe {
            let _ = SetCursorPos(to.x, to.y);
        },
    }
}

/// Left and right Shift, Ctrl and Alt, then the Windows keys.
pub const MODIFIERS: [u16; 8] = [0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0x5B, 0x5C];

pub fn keep_menus_closed() {
    send(&tap(UNUSED_KEY));
}

/// The key presses for a combination, given which modifiers the user is holding. Those are let
/// go for a moment, or holding Alt to draw would turn Ctrl+W into Ctrl+Alt+W.
pub fn sequence(combo: KeyCombo, held: &[u16]) -> Vec<(u16, bool)> {
    let wanted: Vec<u16> = [(combo.ctrl, 0xA2), (combo.alt, 0xA4), (combo.shift, 0xA0), (combo.win, 0x5B)].iter().filter(|m| m.0).map(|m| m.1).collect();
    let mut keys = vec![];
    let mask = [(UNUSED_KEY, false), (UNUSED_KEY, true)];
    if !held.is_empty() {
        keys.extend(mask);
        keys.extend(held.iter().map(|k| (*k, true)));
    }
    keys.extend(wanted.iter().map(|k| (*k, false)));
    keys.extend([(combo.key, false), (combo.key, true)]);
    keys.extend(wanted.iter().rev().map(|k| (*k, true)));
    if !held.is_empty() {
        keys.extend(held.iter().map(|k| (*k, false)));
        keys.extend(mask);
    }
    keys
}

pub fn press(combo: KeyCombo) -> Outcome {
    if combo.key == 0 {
        return Outcome::failure("No keys are set for this gesture");
    }
    let held: Vec<u16> = MODIFIERS.into_iter().filter(|k| is_down(*k)).collect();
    let inputs: Vec<INPUT> = sequence(combo, &held).into_iter().map(|(code, up)| key(code, up)).collect();
    if send(&inputs) { Outcome::done(combo.label(), glyph::KEYS) } else { Outcome::failure("Windows didn't allow key presses here") }
}

fn type_text(text: &str) -> Outcome {
    if text.is_empty() {
        return Outcome::failure("No text is set for this gesture");
    }
    // Apps would take the letters for shortcuts while the hotkey is still down.
    let start = Instant::now();
    while MODIFIERS.into_iter().any(is_down) {
        if start.elapsed() > Duration::from_secs(5) {
            return Outcome::failure("Let go of the key to type the text");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut inputs = vec![];
    for unit in text.encode_utf16() {
        for up in [false, true] {
            let flags = if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE };
            inputs.push(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: unit, dwFlags: flags, time: 0, dwExtraInfo: 0 } } });
        }
    }
    if send(&inputs) { Outcome::done("Typed your text", glyph::TEXT) } else { Outcome::failure("Windows didn't allow typing here") }
}

// ---- Sound

/// Works with whichever player Windows shows in its own media controls.
fn media(title: &str, glyph: char, command: impl Fn(&windows::Media::Control::GlobalSystemMediaTransportControlsSession) -> windows::core::Result<bool>) -> Outcome {
    if let Some(r) = rehearsal::on() {
        r.note(format!("media {title}"));
        return Outcome::done(title, glyph);
    }
    let session = Media::RequestAsync().and_then(|r| r.join()).and_then(|m| m.GetCurrentSession());
    match session.map(|s| command(&s)) {
        Err(_) => Outcome::failure("Nothing is playing"),
        Ok(Ok(true)) => Outcome::done(title, glyph),
        Ok(_) => Outcome::failure("The player can't do that right now"),
    }
}

/// The volume of the current sound output. Keeps the exact value during a slide, so small steps aren't lost to rounding.
#[derive(Default)]
pub struct Volume {
    slide: Option<(IAudioEndpointVolume, f64)>,
}

fn endpoint() -> windows::core::Result<IAudioEndpointVolume> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
    }
}

fn volume_outcome(level: f64, muted: bool) -> Outcome {
    let index = if level < 0.01 { 0 } else { 1 + (level * 3.0).min(2.0) as usize };
    let (title, glyph, level) = if muted { ("Muted", glyph::MUTED, 0.0) } else { ("Volume", glyph::VOLUME[index], level) };
    Outcome { title: title.into(), glyph, level: Some(level), failed: false }
}

impl Volume {
    /// Adds a fraction (-1...1) to the volume. Turning it up also unmutes.
    pub fn change(&mut self, delta: f64) -> Outcome {
        if let Some(r) = rehearsal::on() {
            return volume_outcome(r.change_volume(delta), false);
        }
        unsafe {
            if self.slide.is_none() {
                self.slide = endpoint().and_then(|e| e.GetMasterVolumeLevelScalar().map(|v| (e, v as f64))).ok();
            }
            let Some((endpoint, level)) = &mut self.slide else { return Outcome::failure("There is no sound output") };
            *level = (*level + delta).clamp(0.0, 1.0);
            let set = endpoint.SetMasterVolumeLevelScalar(*level as f32, std::ptr::null());
            if delta > 0.0 {
                let _ = endpoint.SetMute(false, std::ptr::null());
            }
            let muted = endpoint.GetMute().is_ok_and(|m| m.as_bool());
            if set.is_ok() { volume_outcome(*level, muted) } else { Outcome::failure("This output's volume can't be changed") }
        }
    }

    pub fn end(&mut self) {
        self.slide = None;
    }
}

fn toggle_mute() -> Outcome {
    if let Some(r) = rehearsal::on() {
        r.note("mute");
        return volume_outcome(0.0, true);
    }
    unsafe {
        let result = endpoint().and_then(|e| {
            let muted = !e.GetMute()?.as_bool();
            e.SetMute(muted, std::ptr::null())?;
            Ok(volume_outcome(e.GetMasterVolumeLevelScalar()? as f64, muted))
        });
        result.unwrap_or_else(|_| Outcome::failure("There is no sound output"))
    }
}

// ---- The page in front

/// The address of the page a browser window is showing, or None if there isn't one or the window is private.
pub fn page_address(window: HWND) -> Option<String> {
    if !is_browser(&file_name(&program_of(window)?)) {
        return None;
    }
    unsafe {
        let started = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let address = read_address(window);
        if started {
            CoUninitialize();
        }
        address.ok().flatten()
    }
}

unsafe fn read_address(window: HWND) -> windows::core::Result<Option<String>> {
    unsafe {
        let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let element = automation.ElementFromHandle(window)?;
        let text = |name: windows::core::Result<BSTR>| name.map(|n| String::from_utf16_lossy(&n)).unwrap_or_default();
        if ["InPrivate", "Incognito", "Private Browsing"].iter().any(|private| title_of(window).contains(private)) {
            return Ok(None);
        }
        // Chrome doesn't say "Incognito" in its title, only in the name of the part that holds everything, which ends
        // in "(Incognito)" or that word in another language. Without that part there is no telling, so nothing is read.
        if text(element.CurrentClassName()).starts_with("Chrome_WidgetWin") {
            let class = automation.CreatePropertyCondition(UIA_ClassNamePropertyId, &VARIANT::from(BSTR::from("BrowserRootView")))?;
            let whole = element.FindFirst(TreeScope_Descendants, &class).map(|part| text(part.CurrentName())).unwrap_or_default();
            if whole.is_empty() || whole.trim_end().ends_with(')') {
                return Ok(None);
            }
        }
        // The address box is the only text field that says Ctrl+L goes to it. Firefox gives it an ID instead.
        let edit = automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_EditControlTypeId.0))?;
        let shortcut = automation.CreatePropertyCondition(UIA_AccessKeyPropertyId, &VARIANT::from(BSTR::from("Ctrl+L")))?;
        let id = automation.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(BSTR::from("urlbar-input")))?;
        let name = automation.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from(BSTR::from("Address and search bar")))?;
        let known = automation.CreateOrCondition(&automation.CreateOrCondition(&shortcut, &name)?, &id)?;
        let field = element.FindFirst(TreeScope_Descendants, &automation.CreateAndCondition(&edit, &known)?)?;
        let value: IUIAutomationValuePattern = field.GetCurrentPattern(UIA_ValuePatternId)?.cast()?;
        // Browsers leave out "https://", and show their own pages as "chrome://settings".
        Ok(web_address(&String::from_utf16_lossy(&value.CurrentValue()?)))
    }
}
