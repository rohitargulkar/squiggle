//! Reads the page address from real browsers, and makes sure private windows are left alone. They run on a desktop
//! nobody sees, with empty profiles of their own, so the user's own browsers and pages aren't involved.
use squiggle::actions::{is_app_window, page_address, program_of, title_of};
use std::path::Path;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::EnumWindows;
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR};

/// A browser and everything it starts, ended together, also when a check fails.
struct Browser(HANDLE);

impl Drop for Browser {
    fn drop(&mut self) {
        unsafe {
            let _ = TerminateJobObject(self.0, 0);
        }
    }
}

fn start(program: &str, arguments: &str, desktop: &str) -> Browser {
    let mut desktop: Vec<u16> = desktop.encode_utf16().chain([0]).collect();
    let mut line: Vec<u16> = format!("\"{program}\" {arguments}").encode_utf16().chain([0]).collect();
    let info = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(desktop.as_mut_ptr()), ..Default::default() };
    let mut process = PROCESS_INFORMATION::default();
    unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null()).unwrap();
        CreateProcessW(&HSTRING::from(program), Some(PWSTR(line.as_mut_ptr())), None, None, false, CREATE_SUSPENDED, None, PCWSTR::null(), &info, &mut process).expect(program);
        AssignProcessToJobObject(job, process.hProcess).unwrap();
        ResumeThread(process.hThread);
        Browser(job)
    }
}

/// The window of `program` on this thread's desktop, which is the hidden one.
fn window(program: &str) -> Option<HWND> {
    unsafe extern "system" fn visit(window: HWND, found: LPARAM) -> BOOL {
        unsafe { (*(found.0 as *mut Vec<HWND>)).push(window) };
        true.into()
    }
    let mut found: Vec<HWND> = vec![];
    unsafe { EnumWindows(Some(visit), LPARAM(&mut found as *mut _ as isize)) }.ok()?;
    found.into_iter().find(|w| is_app_window(*w) && program_of(*w).is_some_and(|p| p.eq_ignore_ascii_case(program)))
}

fn wait_for<T>(seconds: u64, mut look: impl FnMut() -> Option<T>) -> Option<T> {
    (0..seconds * 5).find_map(|_| { std::thread::sleep(Duration::from_millis(200)); look() })
}

#[test]
fn addresses_are_read_but_not_from_private_windows() {
    let desktop = format!("SquiggleBrowsers{}", std::process::id());
    let hidden = unsafe { CreateDesktopW(&HSTRING::from(&desktop), PCWSTR::null(), None, DESKTOP_CONTROL_FLAGS(0), GENERIC_ALL.0, None) }.expect("a hidden desktop");
    unsafe { SetThreadDesktop(hidden) }.unwrap();
    let browsers = [
        ("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", "--incognito"),
        ("C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe", "--inprivate"),
    ];
    for (i, (program, private)) in browsers.into_iter().filter(|b| Path::new(b.0).exists()).enumerate() {
        for (j, mode) in ["", private].into_iter().enumerate() {
            let profile = squiggle::rehearsal::empty_folder(&format!("browser-{i}{j}"));
            // Nothing listens at this address. It only has to show up in the address box.
            let quiet = "--no-first-run --no-default-browser-check --disable-sync --disable-background-networking --disable-component-update --disable-extensions";
            let browser = start(program, &format!("--user-data-dir=\"{}\" {quiet} {mode} http://localhost:9/squiggle-test", profile.display()), &desktop);
            let window = wait_for(20, || window(program)).unwrap_or_else(|| panic!("{program} {mode} shows no window"));
            if mode.is_empty() {
                let address = wait_for(15, || page_address(window));
                assert!(address.as_deref().is_some_and(|a| a.ends_with("localhost:9/squiggle-test")), "{program}: {address:?}");
            } else {
                // As long as it takes for an ordinary window to give its address, and then some.
                let address = wait_for(6, || page_address(window));
                assert_eq!(address, None, "{program} {mode}, titled “{}”", title_of(window));
            }
            println!("{} {} as it should", program.rsplit('\\').next().unwrap(), if mode.is_empty() { "read" } else { "private window left alone" });
            drop(browser);
        }
    }
}
