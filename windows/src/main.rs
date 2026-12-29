#![windows_subsystem = "windows"]

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--settings") {
        squiggle::settings::run();
    } else {
        squiggle::daemon::run();
    }
}
