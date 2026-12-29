//! Counts input messages for each device, and nothing about what they contain. Usage: devices [seconds]
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

thread_local!(static SEEN: RefCell<BTreeMap<(u32, isize), usize>> = const { RefCell::new(BTreeMap::new()) });

unsafe extern "system" fn receive(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_INPUT {
        let (mut header, mut size) = (RAWINPUTHEADER::default(), size_of::<RAWINPUTHEADER>() as u32);
        unsafe { GetRawInputData(HRAWINPUT(l.0 as _), RID_HEADER, Some((&mut header as *mut RAWINPUTHEADER).cast()), &mut size, size_of::<RAWINPUTHEADER>() as u32) };
        SEEN.with_borrow_mut(|s| *s.entry((header.dwType, header.hDevice.0 as isize)).or_default() += 1);
    }
    unsafe { DefWindowProcW(window, message, w, l) }
}

fn name(device: isize) -> String {
    let mut text = [0u16; 300];
    let mut size = text.len() as u32;
    let read = unsafe { GetRawInputDeviceInfoW(Some(HANDLE(device as _)), RIDI_DEVICENAME, Some(text.as_mut_ptr().cast()), &mut size) };
    if device == 0 || read as i32 <= 0 { "no device (sent by a program)".into() } else { String::from_utf16_lossy(&text[..read as usize]).chars().take(48).collect() }
}

fn main() {
    let seconds: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    unsafe {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(receive), lpszClassName: w!("SquiggleDevices"), ..Default::default() });
        let window = CreateWindowExW(Default::default(), w!("SquiggleDevices"), w!(""), Default::default(), 0, 0, 0, 0, None, None, None, None).unwrap();
        let wanted = [(1, 2), (1, 6), (0x0D, 5), (0x0D, 4)].map(|(page, usage)| RAWINPUTDEVICE { usUsagePage: page, usUsage: usage, dwFlags: RIDEV_INPUTSINK, hwndTarget: window });
        RegisterRawInputDevices(&wanted, size_of::<RAWINPUTDEVICE>() as u32).unwrap();
        SetTimer(Some(window), 1, 100, None);
        let (start, mut message) = (Instant::now(), MSG::default());
        let (mut last, mut moves) = (POINT::default(), 0);
        while start.elapsed().as_secs() < seconds && GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
            let mut now = POINT::default();
            let _ = GetCursorPos(&mut now);
            moves += (now != last) as usize;
            last = now;
        }
        println!("pointer moved {moves} times");
    }
    SEEN.with_borrow(|s| for ((kind, device), count) in s { println!("{count:6}  {}  {}", ["mouse", "keyboard", "other"][*kind as usize], name(*device)) });
}
