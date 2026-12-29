//! Pictures of the mini touchpad in each state, light and dark. Usage: cargo run --example gallery <folder>
use squiggle::actions::glyph;
use squiggle::core::*;
use squiggle::overlay::{Canvas, Message, Painter, Scene, Tone, pixels};

fn main() {
    let folder = std::env::args().nth(1).unwrap_or(".".into());
    let scale = 1.5;
    let drawn = |s: Stroke| -> Stroke { s.resampled(46).iter().enumerate().map(|(i, q)| p(q.x * 1.2 + 45.0 + 0.6 * (i as f64 * 0.55).sin(), q.y + 22.0 + 0.5 * (i as f64 * 0.42).cos())).collect() };
    let (s, n) = (drawn(shapes::s()), drawn(shapes::n()));
    let mut gesture = Gesture::new("S", vec![shapes::s()], Action::Mute);
    gesture.either_direction = true;
    let rest = Guesser::new([&gesture]).guesses(&s[..18].to_vec(), None)[0].rest.clone();
    let fit = |text: &str, detail: &str, glyph, tone, fit| Message { detail: detail.into(), fit: Some(fit), ..Message::new(text, glyph, tone) };
    let level = |m: Message, level| Message { level: Some(level), ..m };
    let scenes: Vec<(&str, bool, Message, Stroke, Stroke)> = vec![
        ("waiting", true, Message::new("Draw a shape", glyph::TOUCH, Tone::Plain), vec![], vec![]),
        ("guess", true, fit("S · Open Spotify", "Could also be Google Chrome", glyph::PEN, Tone::Plain, 0.86), s[..18].to_vec(), rest),
        ("understood", true, Message::new("S · Open Spotify", glyph::CHECK, Tone::Understood), s.clone(), vec![]),
        ("offtrack", true, fit("Not like any of yours", "Nearest is Netflix", glyph::QUESTION, Tone::Problem, 0.58), n.clone(), vec![]),
        ("missed", true, Message::new("No match. Closest is “Google Chrome”, 72%.", glyph::QUESTION, Tone::Problem), n, vec![]),
        ("volume", true, level(Message::new("Volume", glyph::VOLUME[2], Tone::Understood), 0.62), vec![], vec![]),
        ("note", false, Message::new("Back to Edge", glyph::BACK, Tone::Understood), vec![], vec![]),
        ("note-volume", false, level(Message::new("Volume", glyph::VOLUME[3], Tone::Understood), 0.8), vec![], vec![]),
        ("note-long", false, Message::new("Draw it once more to link it to calendar.google.com", glyph::PLUS, Tone::Understood), vec![], vec![]),
    ];
    let painter = Painter::new().expect("Direct2D");
    for dark in [false, true] {
        for (name, with_pad, message, stroke, rest) in &scenes {
            let scene = Scene { message: message.clone(), stroke: stroke.clone(), rest: rest.clone(), pad_size: p(131.0, 82.0), strip: Some(2.0 / 131.0), dark };
            let panel = if *with_pad { Painter::pad_panel(scene.pad_size) } else { painter.note_panel(message) };
            let size = pixels(panel, scale);
            let canvas = Canvas::new(size).expect("canvas");
            painter.paint(canvas.dc, size, scale, &scene, *with_pad).expect("paint");
            let raw = unsafe { std::slice::from_raw_parts(canvas.pixels, (size.cx * size.cy * 4) as usize) };
            // Over a plain backdrop, as the screen behind would show through.
            let behind = if dark { [90.0, 70.0, 40.0] } else { [230.0, 200.0, 160.0] };
            let over = raw.chunks_exact(4).map(|q| [0, 1, 2].map(|i| (q[i] as f32 + behind[i] * (1.0 - q[3] as f32 / 255.0)).min(255.0) as u8));
            let file = format!("{folder}/{name}-{}.bmp", if dark { "dark" } else { "light" });
            std::fs::write(file, squiggle::settings::bitmap(size.cx as usize, size.cy as usize, over)).expect("write");
        }
    }
}
