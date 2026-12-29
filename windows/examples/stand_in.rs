//! A window that writes down the keys it gets. Rehearsals copy it to "chrome.exe" and "Spotify.exe".
use std::io::Write;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

fn note(line: String) {
    let file = std::env::current_exe().unwrap().with_extension("log");
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = writeln!(file, "{line}");
    }
}

unsafe extern "system" fn receive(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let down = |k: i32| unsafe { GetKeyState(k) } < 0;
    match message {
        WM_KEYDOWN | WM_SYSKEYDOWN if !matches!(w.0, 0x10..=0x12 | 0xE8) => {
            let mods: String = [(0x11, "Ctrl+"), (0x12, "Alt+"), (0x10, "Shift+")].iter().filter(|m| down(m.0)).map(|m| m.1).collect();
            note(format!("key {mods}{:02X}", w.0));
        }
        WM_CHAR => note(format!("char {:04X}", w.0)),
        // What an app gets when Alt alone opens its menu.
        WM_SYSCOMMAND if w.0 & 0xFFF0 == 0xF100 => {
            note("menu".into());
            return LRESULT(0);
        }
        WM_ACTIVATE if w.0 & 0xFFFF != 0 => note("front".into()),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => {}
    }
    unsafe { DefWindowProcW(window, message, w, l) }
}

fn main() {
    unsafe {
        let name = std::env::current_exe().unwrap().file_stem().unwrap().to_string_lossy().into_owned();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(receive), lpszClassName: w!("SquiggleStandIn"), ..Default::default() });
        let title = HSTRING::from(format!("Squiggle test: {name}"));
        CreateWindowExW(Default::default(), w!("SquiggleStandIn"), &title, WS_OVERLAPPEDWINDOW | WS_VISIBLE, 80, 80, 360, 160, None, None, None, None).unwrap();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}
