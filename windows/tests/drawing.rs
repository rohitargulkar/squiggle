//! The mini touchpad and the messages, painted into memory at the screen scales Windows offers.
use squiggle::actions::glyph;
use squiggle::core::*;
use squiggle::overlay::{Canvas, Message, Painter, Scene, Tone, pixels};
use squiggle::system;

fn paint(painter: &Painter, scene: &Scene, with_pad: bool, scale: f32) -> (Vec<u8>, usize, usize) {
    let panel = if with_pad { Painter::pad_panel(scene.pad_size) } else { painter.note_panel(&scene.message) };
    let size = pixels(panel, scale);
    let canvas = Canvas::new(size).unwrap();
    painter.paint(canvas.dc, size, scale, scene, with_pad).expect("it paints");
    let length = (size.cx * size.cy * 4) as usize;
    (unsafe { std::slice::from_raw_parts(canvas.pixels, length) }.to_vec(), size.cx as usize, size.cy as usize)
}

fn scene(message: Message, stroke: Stroke, dark: bool) -> Scene {
    Scene { message, stroke, rest: vec![], pad_size: p(131.0, 82.0), strip: Some(0.02), dark }
}

#[test]
fn every_state_paints_at_every_scale() {
    let painter = Painter::new().unwrap();
    let drawn: Stroke = shapes::s().iter().map(|q| p(q.x + 45.0, q.y + 20.0)).collect();
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
        for dark in [false, true] {
            let message = Message::new("S · Open Spotify", glyph::CHECK, Tone::Understood);
            let (empty, w, h) = paint(&painter, &scene(message.clone(), vec![], dark), true, scale);
            let (inked, ..) = paint(&painter, &scene(message, drawn.clone(), dark), true, scale);
            let at = |image: &[u8], x: usize, y: usize| <[u8; 4]>::try_from(&image[(y * w + x) * 4..][..4]).unwrap();
            assert_eq!(at(&empty, 0, 0)[3], 0, "the corner lets the screen show through");
            assert!(at(&empty, w / 2, h / 3)[3] == 255, "the pad doesn't");
            // The ink is where the finger was: 65 mm along and 58 mm up is on the top of the S.
            let (x, y) = ((24.0 + 210.0 * 65.0 / 131.0) * scale, (24.0 + 210.0 * (82.0 - 58.0) / 131.0) * scale);
            assert_ne!(at(&inked, x as usize, y as usize), at(&empty, x as usize, y as usize), "ink at scale {scale}");
        }
    }
}

#[test]
fn long_messages_fit_the_screen() {
    let painter = Painter::new().unwrap();
    for text in ["Hi", "Not quite “v”. Once more links it to a-very-long-name.of-a-website.example.co.uk", &"wide ".repeat(60)] {
        let message = Message::new(text, glyph::PLUS, Tone::Understood);
        let (width, height) = painter.note_panel(&message);
        assert!(width <= 364.0 && height <= 130.0, "{width} x {height} for {} letters", text.len());
        paint(&painter, &scene(message, vec![], false), false, 1.5);
    }
}

/// Only looks. Every app offered in Settings has to be one that can be opened.
#[test]
fn installed_apps_can_be_opened() {
    let apps = system::installed_apps();
    println!("{} apps", apps.len());
    assert!(!apps.is_empty());
    for (name, path) in &apps {
        assert!(!name.is_empty() && std::path::Path::new(path).is_file(), "{name}: {path}");
    }
    let mut paths: Vec<String> = apps.iter().map(|a| a.1.to_lowercase()).collect();
    paths.sort();
    let all = paths.len();
    paths.dedup();
    assert_eq!(paths.len(), all, "no app is offered twice");
}
