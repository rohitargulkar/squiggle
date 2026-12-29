//! Shows whether the touchpad can be read, with totals only. Usage: cargo run --example probe [seconds]
use squiggle::touchpad::{RawInput, Touchpads};
use std::cell::RefCell;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::HRAWINPUT;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

#[derive(Default)]
struct Seen {
    pads: Touchpads,
    messages: usize,
    frames: usize,
    touching: usize,
    lifts: usize,
    most: usize,
    last: usize,
    range: [f64; 4],
    at: Option<Instant>,
    longest_gap: f64,
    resting: f64,
    rest: Option<(f64, f64, Instant)>,
}

thread_local!(static SEEN: RefCell<Seen> = RefCell::new(Seen { range: [1e9, -1e9, 1e9, -1e9], ..Default::default() }));

unsafe extern "system" fn proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_INPUT {
        SEEN.with_borrow_mut(|s| {
            s.messages += 1;
            let Some(mut input) = RawInput::read(HRAWINPUT(l.0 as _)) else { return };
            for frame in s.pads.read(&mut input) {
                s.frames += 1;
                let n = frame.touches.len();
                s.touching += (n > 0) as usize;
                s.lifts += (n == 0 && s.last > 0) as usize;
                s.most = s.most.max(n);
                let now = Instant::now();
                if let (true, true, Some(at)) = (n == 1, s.last == 1, s.at) {
                    s.longest_gap = s.longest_gap.max(now.duration_since(at).as_secs_f64());
                }
                if n == 1 {
                    let q = frame.touches[0].position;
                    match s.rest {
                        Some((x, y, since)) if (q.x - x).hypot(q.y - y) < 1.2 && s.last == 1 => s.resting = s.resting.max(now.duration_since(since).as_secs_f64()),
                        _ => s.rest = Some((q.x, q.y, now)),
                    }
                }
                s.at = Some(now);
                s.last = n;
                for t in &frame.touches {
                    let r = &mut s.range;
                    *r = [r[0].min(t.position.x), r[1].max(t.position.x), r[2].min(t.position.y), r[3].max(t.position.y)];
                }
            }
        });
    }
    unsafe { DefWindowProcW(window, message, w, l) }
}

fn main() -> windows::core::Result<()> {
    let seconds: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    println!("touchpads: {:?}", Touchpads::sizes());
    unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("SquiggleProbe"), ..Default::default() };
        RegisterClassW(&class);
        let window = CreateWindowExW(Default::default(), w!("SquiggleProbe"), w!(""), Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None)?;
        Touchpads::listen(window)?;
        println!("listening for {seconds} s");
        SetTimer(Some(window), 1, 100, None);
        let start = Instant::now();
        let mut message = MSG::default();
        while start.elapsed().as_secs() < seconds && GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    }
    SEEN.with_borrow(|s| {
        println!("messages {} frames {} touching {} lifts {} most fingers {}", s.messages, s.frames, s.touching, s.lifts, s.most);
        println!("x {:.1} to {:.1} mm, y {:.1} to {:.1} mm", s.range[0], s.range[1], s.range[2], s.range[3]);
        println!("longest gap within a touch {:.0} ms, longest rest seen {:.2} s", s.longest_gap * 1000.0, s.resting);
    });
    Ok(())
}
