//! Saved settings, starting at sign-in, and the look of Windows.
use crate::core::*;
use std::path::PathBuf;
use std::time::SystemTime;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, RegisterWindowMessageW};
use windows::core::{HSTRING, PCWSTR, w};

/// %APPDATA%\Squiggle\gestures.json
pub fn settings_file() -> PathBuf {
    std::env::var_os("SQUIGGLE_DATA").or_else(|| std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Squiggle").into_os_string())).map_or_else(PathBuf::new, PathBuf::from).join("gestures.json")
}

pub fn modified() -> Option<SystemTime> {
    std::fs::metadata(settings_file()).and_then(|m| m.modified()).ok()
}

/// What was found where settings are saved.
pub enum Saved {
    Settings(Configuration),
    /// Nothing has been saved yet.
    Nothing,
    /// There is a file, but it can't be opened right now. Whoever asked should keep what they have.
    Busy,
    /// The file made no sense. It has been set aside under another name.
    Unreadable,
}

pub fn read() -> Saved {
    let file = settings_file();
    // Virus scanners and backups can hold a file for a moment.
    let text = (0..10).find_map(|_| match std::fs::read(&file) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            std::thread::sleep(std::time::Duration::from_millis(30));
            None
        }
        result => Some(result),
    });
    let bytes = match text {
        None => return Saved::Busy,
        Some(Err(_)) => return Saved::Nothing,
        Some(Ok(bytes)) => bytes,
    };
    if let Ok(saved) = serde_json::from_slice(&bytes) {
        return Saved::Settings(saved);
    }
    // Kept, so recorded gestures aren't lost when the starter set is saved in its place.
    let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let _ = std::fs::rename(&file, file.with_file_name(format!("gestures-unreadable-{stamp}.json")));
    Saved::Unreadable
}

pub fn save(configuration: &Configuration) -> std::io::Result<()> {
    let file = settings_file();
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // Written beside the old file first, so a crash can't leave half a file.
    let new = file.with_extension("new");
    std::fs::write(&new, serde_json::to_string(configuration)?)?;
    // The same goes for replacing it.
    let mut result = std::fs::rename(&new, &file);
    for _ in 0..10 {
        if result.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
        result = std::fs::rename(&new, &file);
    }
    result
}

/// Changes the saved settings, starting from what is saved now rather than from what this program last saw.
/// If they can't be read, nothing is saved, so nothing can be lost.
pub fn change(how: impl FnOnce(&mut Configuration)) -> std::io::Result<Configuration> {
    let mut configuration = match read() {
        Saved::Settings(saved) => saved,
        Saved::Nothing | Saved::Unreadable => starter(),
        Saved::Busy => return Err(std::io::Error::new(std::io::ErrorKind::ResourceBusy, "another program is using the settings file")),
    };
    how(&mut configuration);
    save(&configuration)?;
    Ok(configuration)
}

pub fn spotify() -> String {
    std::env::var("APPDATA").map_or(String::new(), |d| format!("{d}\\Spotify\\Spotify.exe"))
}

pub fn scribble() -> Gesture {
    let mut gesture = Gesture::new("Scribble", vec![shapes::scribble()], Action::Nothing);
    gesture.is_scribble = true;
    gesture.either_direction = true;
    gesture.places = vec![in_browsers(KeyCombo::CLOSE_TAB, "Close tab")];
    gesture
}

fn in_browsers(keys: KeyCombo, title: &str) -> PlaceAction {
    PlaceAction { place: Place::Browsers, action: Action::Keystroke(keys), title: Some(title.into()) }
}

pub fn starter() -> Configuration {
    let shape = |name, stroke, action, place: Option<PlaceAction>| {
        let mut gesture = Gesture::new(name, shapes::variants(stroke), action);
        gesture.either_direction = true;
        gesture.places.extend(place);
        gesture
    };
    let gestures = vec![
        shape("S", shapes::s(), Action::OpenApp { name: "Spotify".into(), path: spotify() }, None),
        shape(">", shapes::right(), Action::NextTrack, Some(in_browsers(KeyCombo::FORWARD, "Forward"))),
        shape("<", shapes::left(), Action::PreviousTrack, Some(in_browsers(KeyCombo::BACK, "Back"))),
        shape("^", shapes::up(), Action::VolumeUp, None),
        shape("v", shapes::down(), Action::VolumeDown, None),
        scribble(),
    ];
    Configuration { gestures, edge: EdgeSettings::default(), dial_enabled: true, shows_mini_pad: true, hotkey: Hotkey::Alt, paused: false }
}

// ---- Starting at sign-in

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

pub fn starts_at_sign_in() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("Squiggle"), RRF_RT_REG_SZ, None, None, None).is_ok() }
}

pub fn set_starts_at_sign_in(on: bool) -> bool {
    if let Some(r) = crate::rehearsal::on() {
        r.note(format!("start at sign-in {on}"));
        return true;
    }
    unsafe {
        if !on {
            return RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Squiggle")).is_ok();
        }
        let Ok(program) = std::env::current_exe() else { return false };
        let command: Vec<u16> = format!("\"{}\"", program.display()).encode_utf16().chain([0]).collect();
        RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("Squiggle"), REG_SZ.0, Some(command.as_ptr().cast()), command.len() as u32 * 2).is_ok()
    }
}

/// Whether apps are set to dark.
pub fn is_dark() -> bool {
    let (mut light, mut size) = (1u32, 4u32);
    unsafe {
        let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        let _ = RegGetValueW(HKEY_CURRENT_USER, key, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some((&mut light as *mut u32).cast()), Some(&mut size));
    }
    light == 0
}

// ---- Messages between the running Squiggle and its Settings window

#[derive(Clone, Copy)]
pub enum Note {
    /// The settings file has changed.
    Reload,
    /// A drawing is being recorded, so gestures shouldn't fire. Carries the window that is recording, or 0.
    Recording(isize),
    OpenSettings,
}

pub const RECEIVER: PCWSTR = w!("SquiggleReceiver");

pub fn note_numbers() -> [u32; 3] {
    unsafe { ["Squiggle.Reload", "Squiggle.Recording", "Squiggle.OpenSettings"].map(|n| RegisterWindowMessageW(&HSTRING::from(n))) }
}

/// Tells the running Squiggle something. False if there isn't one.
pub fn tell(note: Note) -> bool {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    if let Some(r) = crate::rehearsal::on() {
        r.note(match note {
            Note::Reload => "tell reload",
            Note::Recording(0) => "tell recording off",
            Note::Recording(_) => "tell recording on",
            Note::OpenSettings => "tell open",
        });
        return true;
    }
    let [reload, recording, open] = note_numbers();
    let (message, value) = match note {
        Note::Reload => (reload, 0),
        Note::Recording(window) => (recording, window),
        Note::OpenSettings => (open, 0),
    };
    unsafe { FindWindowW(RECEIVER, None).is_ok_and(|w| PostMessageW(Some(w), message, WPARAM(0), LPARAM(value)).is_ok()) }
}

// ---- Installed apps

/// Names and programs of the apps in the Start menu, by name.
pub fn installed_apps() -> Vec<(String, String)> {
    use windows::Win32::System::Com::*;
    let mut shortcuts = vec![];
    for (variable, folder) in [("ProgramData", "Microsoft\\Windows\\Start Menu\\Programs"), ("APPDATA", "Microsoft\\Windows\\Start Menu\\Programs")] {
        if let Some(root) = std::env::var_os(variable) {
            find_shortcuts(&PathBuf::from(root).join(folder), 0, &mut shortcuts);
        }
    }
    let mut apps: Vec<(String, String)> = unsafe {
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let found = shortcuts.iter().filter_map(|s| Some((s.file_stem()?.to_string_lossy().into_owned(), program_behind(s)?))).collect();
        if started {
            CoUninitialize();
        }
        found
    };
    // Several names can lead to one program. The shortest is usually the plain one.
    apps.sort_by_key(|a| (a.1.to_lowercase(), a.0.len()));
    apps.dedup_by_key(|a| a.1.to_lowercase());
    apps.sort_by_key(|a| a.0.to_lowercase());
    apps
}

fn find_shortcuts(folder: &std::path::Path, depth: usize, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() && depth < 3 {
            find_shortcuts(&path, depth + 1, found);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
            found.push(path);
        }
    }
}

unsafe fn program_behind(shortcut: &std::path::Path) -> Option<String> {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::Interface;
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(shortcut), STGM_READ).ok()?;
        // Websites installed as apps, for one, all share a program and differ in what they tell it. Only the
        // program is remembered, so those would open the wrong thing.
        let mut arguments = [0u16; 1024];
        if link.GetArguments(&mut arguments).is_ok() && arguments[0] != 0 {
            return None;
        }
        let mut path = [0u16; 1024];
        link.GetPath(&mut path, std::ptr::null_mut(), 0).ok()?;
        let length = path.iter().position(|c| *c == 0)?;
        let path = String::from_utf16_lossy(&path[..length]);
        let lower = path.to_lowercase();
        let useful = lower.ends_with(".exe") && !lower.contains("unins") && !lower.starts_with("c:\\windows\\installer") && std::path::Path::new(&path).exists();
        useful.then_some(path)
    }
}

/// Windows' own window for choosing a file, for programs that aren't in the Start menu.
pub fn choose_program() -> Option<(String, String)> {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::{Common::COMDLG_FILTERSPEC, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
    unsafe {
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let choose = || -> windows::core::Result<String> {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Programs"), pszSpec: w!("*.exe") }])?;
            dialog.SetTitle(w!("Choose an app"))?;
            dialog.Show(None)?;
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = String::from_utf16_lossy(name.as_wide());
            CoTaskMemFree(Some(name.0 as _));
            Ok(path)
        };
        let path = choose().ok();
        if started {
            CoUninitialize();
        }
        path.map(|path| (crate::daemon::friendly(&crate::actions::file_name(&path)), path))
    }
}
