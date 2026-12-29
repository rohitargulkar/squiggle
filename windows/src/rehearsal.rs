//! Lets tests run the whole app without touching the PC it runs on. Only in debug builds, and only
//! when SQUIGGLE_REHEARSAL names a file: then key presses, pointer moves, volume and launches are
//! written there instead of happening, and what is held or in front comes from the test.
use std::io::Write;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};
use windows::Win32::UI::WindowsAndMessaging::WM_APP;

/// A made-up finger. Position in hundredths of a millimetre, and whether it touches.
pub const FINGER: u32 = WM_APP + 50;
/// Which key is held (0 for none), and whether the mouse button was clicked.
pub const HOLD: u32 = WM_APP + 51;
/// The window in front, and where the pointer is.
pub const FRONT: u32 = WM_APP + 52;

pub struct Rehearsal {
    log: Mutex<std::fs::File>,
    pub held: AtomicIsize,
    pub clicked: AtomicIsize,
    pub front: AtomicIsize,
    pub pointer: AtomicIsize,
    /// In thousandths, like nothing else here.
    pub volume: AtomicIsize,
}

/// The rehearsal, if this is one. Always None in the finished app.
pub fn on() -> Option<&'static Rehearsal> {
    static ON: OnceLock<Option<Rehearsal>> = OnceLock::new();
    if !cfg!(debug_assertions) {
        return None;
    }
    ON.get_or_init(|| {
        let file = std::env::var_os("SQUIGGLE_REHEARSAL")?;
        let log = Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(file).ok()?);
        let number = || AtomicIsize::new(0);
        Some(Rehearsal { log, held: number(), clicked: number(), front: number(), pointer: number(), volume: AtomicIsize::new(500) })
    })
    .as_ref()
}

impl Rehearsal {
    pub fn note(&self, line: impl std::fmt::Display) {
        if let Ok(mut log) = self.log.lock() {
            let _ = writeln!(log, "{line}");
        }
    }

    pub fn change_volume(&self, delta: f64) -> f64 {
        let level = (self.volume.load(Ordering::SeqCst) as f64 + delta * 1000.0).clamp(0.0, 1000.0);
        self.volume.store(level.round() as isize, Ordering::SeqCst);
        level / 1000.0
    }
}
