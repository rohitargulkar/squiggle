//! Simulated messy drawings, ported from the Mac version's CoreChecks with the same limits.
use squiggle::core::*;
use std::f64::consts::TAU;

struct Random(u64);
impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        (z ^ (z >> 31)) as f64 / u64::MAX as f64
    }
    fn within(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }

    /// Tilted, stretched and wobbly, with rounded corners.
    fn humanize(&mut self, clean: &Stroke, mess: f64) -> Stroke {
        let mut points = clean.resampled(70);
        for _ in 0..(self.within(1.0, 4.0) * mess) as usize {
            let old = points.clone();
            for i in 1..old.len() - 1 {
                points[i] = p((old[i - 1].x + old[i].x + old[i + 1].x) / 3.0, (old[i - 1].y + old[i].y + old[i + 1].y) / 3.0);
            }
        }
        let tilt = (self.within(-14.0, 14.0) * mess).to_radians();
        let (stretch, scale, skew) = (self.within(0.75, 1.35), self.within(0.5, 1.4), self.within(-0.18, 0.18) * mess);
        let (p1, p2, a1, a2) = (self.within(0.0, TAU), self.within(0.0, TAU), self.within(0.0, 1.6) * mess, self.within(0.0, 1.6) * mess);
        let mut out = vec![];
        for (i, q) in points.iter().enumerate() {
            let t = i as f64 / 70.0 * TAU;
            let x = (q.x + q.y * skew) * stretch + a1 * (t * 1.5 + p1).sin() + self.within(-0.25, 0.25);
            let y = q.y + a2 * (t * 1.5 + p2).sin() + self.within(-0.25, 0.25);
            out.push(p((x * tilt.cos() - y * tilt.sin()) * scale + 50.0, (x * tilt.sin() + y * tilt.cos()) * scale + 20.0));
        }
        out
    }

    /// Also cuts corners by up to 4 mm and leaves small hooks at the ends.
    fn hurry(&mut self, clean: &Stroke, mess: f64) -> Stroke {
        let drawn = self.humanize(clean, mess);
        let old = drawn.resampled(20.max((drawn.path_length() * 2.0) as usize));
        let rounding = (self.within(0.0, 8.0) * mess) as usize;
        let mut points: Stroke = (0..old.len())
            .map(|i| {
                let reach = rounding.min(i).min(old.len() - 1 - i);
                let window = &old[i - reach..=i + reach];
                let n = window.len() as f64;
                p(window.iter().map(|q| q.x).sum::<f64>() / n, window.iter().map(|q| q.y).sum::<f64>() / n)
            })
            .collect();
        for at_start in [true, false] {
            if self.next() < 0.4 {
                let (angle, length) = (self.within(0.0, TAU), self.within(0.0, 3.0) * mess);
                let end = if at_start { points[0] } else { points[points.len() - 1] };
                let hook = p(end.x + length * angle.cos(), end.y + length * angle.sin());
                if at_start { points.insert(0, hook) } else { points.push(hook) }
            }
        }
        points
    }
}

fn starters() -> Vec<(&'static str, Stroke)> {
    vec![("S", shapes::s()), (">", shapes::right()), ("<", shapes::left()), ("^", shapes::up()), ("v", shapes::down())]
}

fn letters() -> Vec<(&'static str, Stroke)> {
    vec![("C", shapes::c()), ("Y", shapes::y()), ("N", shapes::n())]
}

fn configuration(with: Vec<(&'static str, Stroke)>, either: bool) -> Configuration {
    let mut gestures: Vec<Gesture> = with
        .into_iter()
        .map(|(name, shape)| {
            let mut g = Gesture::new(name, shapes::variants(shape), Action::Mute);
            g.either_direction = either;
            g
        })
        .collect();
    let mut scribble = Gesture::new("Scribble", vec![shapes::scribble()], Action::Nothing);
    scribble.is_scribble = true;
    gestures.push(scribble);
    Configuration { gestures, edge: EdgeSettings::default(), dial_enabled: true, shows_mini_pad: true, hotkey: Hotkey::Alt, paused: false }
}

fn name(c: &Configuration, m: Option<Match>) -> String {
    m.and_then(|m| c.gesture(m.id)).map_or("none".into(), |g| g.name.clone())
}

fn reversed(s: &Stroke) -> Stroke {
    s.iter().rev().copied().collect()
}

#[test]
fn starter_shapes_are_recognised() {
    let (c, mut r) = (configuration(starters(), true), Random(7));
    let recognizer = c.recognizer(None);
    for (label, shape) in starters() {
        for shape in [shape.clone(), reversed(&shape)] {
            let (mut right, mut wrong) = (0, 0);
            for i in 0..2000 {
                let drawn = if i % 2 == 0 { r.humanize(&shape, 1.0) } else { r.hurry(&shape, 1.0) };
                match name(&c, recognizer.recognize(&drawn)).as_str() {
                    n if n == label => right += 1,
                    "none" => {}
                    _ => wrong += 1,
                }
            }
            println!("{label}: {}%", right as f64 / 20.0);
            assert!(right >= 1900 && wrong == 0, "{label} {right}/2000, wrong {wrong}");
        }
    }
}

#[test]
fn the_users_own_set_is_recognised() {
    let mut set = letters();
    set.push(("S", shapes::s()));
    let (c, mut r) = (configuration(set.clone(), false), Random(11));
    let recognizer = c.recognizer(None);
    for (label, shape) in set {
        let (mut right, mut wrong) = (0, 0);
        for i in 0..2000 {
            let drawn = if i % 2 == 0 { r.humanize(&shape, 1.0) } else { r.hurry(&shape, 1.0) };
            match name(&c, recognizer.recognize(&drawn)).as_str() {
                n if n == label => right += 1,
                "none" => {}
                _ => wrong += 1,
            }
        }
        println!("{label}: {}% wrong {wrong}", right as f64 / 20.0);
        assert!(right >= 1850 && wrong <= 4, "{label} {right}/2000, wrong {wrong}");
    }
}

fn wander(r: &mut Random) -> Stroke {
    let (mut q, mut heading, mut turn) = (p(50.0, 40.0), r.within(0.0, TAU), 0.0);
    (0..60)
        .map(|_| {
            turn = turn * 0.8 + r.within(-0.12, 0.12);
            heading += turn;
            q = p(q.x + heading.cos(), q.y + heading.sin());
            q
        })
        .collect()
}

fn arc(from: f64, to: f64, radius: f64) -> Stroke {
    (0..=40).map(|i| { let a = (from + (to - from) * i as f64 / 40.0).to_radians(); p(20.0 + radius * a.cos(), 20.0 + radius * a.sin()) }).collect()
}

#[test]
fn pointer_movement_is_not() {
    let (c, mut r) = (configuration(starters(), true), Random(7));
    let recognizer = c.recognizer(None);
    let mut rate = |label: &str, limit: usize, make: &mut dyn FnMut(&mut Random) -> Stroke| {
        let hits = (0..2000).filter(|_| recognizer.recognize(&make(&mut r)).is_some()).count();
        println!("{label} fires {}%", hits as f64 / 20.0);
        assert!(hits <= limit, "{label} fires {hits}/2000");
    };
    rate("straight move", 40, &mut |r| { let a = r.within(0.0, TAU); r.hurry(&vec![p(20.0, 20.0), p(20.0 + 40.0 * a.cos(), 20.0 + 40.0 * a.sin())], 1.0) });
    rate("gentle curve", 40, &mut |r| { let a = r.within(0.0, 360.0); let b = a + r.within(30.0, 80.0); r.hurry(&arc(a, b, 40.0), 1.0) });
    rate("wandering pointer", 40, &mut wander);
    rate("circle", 40, &mut |r| { let a = r.within(0.0, 360.0); r.humanize(&arc(a, a + 360.0, 20.0), 1.0) });
    rate("L", 40, &mut |r| r.humanize(&vec![p(8.0, 38.0), p(8.0, 4.0), p(30.0, 4.0)], 1.0));
    assert!(recognizer.recognize(&shapes::s().iter().map(|q| p(q.x / 5.0, q.y / 5.0)).collect()).is_none());
}

/// Plays a stroke through the engine at 125 frames a second, resting `pause.1` seconds at `pause.0` of the way.
fn play(r: &mut Random, engine: &mut TouchEngine, stroke: &Stroke, seconds: f64, pause: (f64, f64), rest_at_end: f64, lift: bool) -> Vec<Event> {
    let points = stroke.resampled(4.max((seconds * 125.0) as usize));
    let (mut time, mut events, mut waiting) = (100.0, vec![], pause.1 > 0.0);
    let mut send = |r: &mut Random, q: Point, engine: &mut TouchEngine| {
        time += 0.008;
        let touch = Touch { id: 1, position: p(q.x + r.within(-0.1, 0.1), q.y + r.within(-0.1, 0.1)) };
        events.extend(engine.process(&[touch], HotkeyState::Armed, false, time));
    };
    for (i, q) in points.iter().enumerate() {
        send(r, *q, engine);
        if waiting && i as f64 / points.len() as f64 >= pause.0 {
            waiting = false;
            for _ in 0..(pause.1 * 125.0) as usize {
                send(r, *q, engine);
            }
        }
    }
    for _ in 0..(rest_at_end * 125.0) as usize {
        send(r, points[points.len() - 1], engine);
    }
    if lift {
        events.extend(engine.process(&[], HotkeyState::Armed, false, time + 0.008));
    }
    events
}

fn big_engine(dial: bool) -> TouchEngine {
    let mut e = TouchEngine::new(p(400.0, 400.0), EdgeSettings::default());
    e.dial_enabled = dial;
    e
}

fn finished(events: &[Event]) -> Vec<Stroke> {
    events.iter().filter_map(|e| if let Event::StrokeFinished(s) = e { Some(s.clone()) } else { None }).collect()
}

fn moved(s: &Stroke, x: f64, y: f64) -> Stroke {
    s.iter().map(|q| p(q.x + x, q.y + y)).collect()
}

#[test]
fn pauses_and_holds() {
    let (c, mut r) = (configuration(starters(), true), Random(3));
    let recognizer = c.recognizer(None);
    for (label, shape) in starters() {
        let hits = (0..500)
            .filter(|_| {
                let drawn = moved(&r.hurry(&shape, 1.0), 60.0, 60.0);
                let (seconds, linger) = (r.within(0.35, 1.3), r.within(0.0, 0.15));
                let events = play(&mut r, &mut big_engine(true), &drawn, seconds, (0.5, linger), 0.0, true);
                name(&c, finished(&events).last().and_then(|s| recognizer.recognize(s))) == label
            })
            .count();
        assert!(hits >= 475, "{label} at a natural pace {hits}/500");
    }
    // Two pointer moves with a stop between them.
    let fired = (0..1000)
        .filter(|_| {
            let (a, b, l, m) = (r.within(0.0, TAU), r.within(0.0, TAU), r.within(15.0, 50.0), r.within(15.0, 50.0));
            let corner = p(100.0 + l * a.cos(), 100.0 + l * a.sin());
            let moves = vec![p(100.0, 100.0), corner, p(corner.x + m * b.cos(), corner.y + m * b.sin())];
            let (seconds, stop) = (r.within(0.4, 1.0), r.within(0.3, 0.6));
            let events = play(&mut r, &mut big_engine(false), &moves, seconds, (l / (l + m), stop), 0.0, true);
            finished(&events).last().and_then(|s| recognizer.recognize(s)).is_some()
        })
        .count();
    assert!(fired <= 20, "two moves with a stop fire {fired}/1000");

    let s = moved(&shapes::s(), 60.0, 60.0);
    let mut engine = big_engine(false);
    let held = play(&mut r, &mut engine, &s, 0.8, (0.0, 0.0), 0.6, false);
    assert_eq!(held.iter().filter(|e| matches!(e, Event::StrokeHeld(_))).count(), 1);
    engine.begin_hold();
    let drift = [Touch { id: 1, position: p(90.0, 90.0) }];
    assert_eq!(engine.process(&drift, HotkeyState::Up, false, 200.0), None);
    assert_eq!(engine.process(&[], HotkeyState::Up, false, 201.0), Some(Event::HoldEnded));
    assert!(!play(&mut r, &mut big_engine(false), &s, 0.8, (0.0, 0.0), 0.0, true).iter().any(|e| matches!(e, Event::StrokeHeld(_))));
}

#[test]
fn circling_dials() {
    let mut r = Random(5);
    let circles = |r: &mut Random, turns: f64, radius: f64, clockwise: bool| -> Stroke {
        let (start, way) = (r.within(0.0, TAU), if clockwise { -1.0 } else { 1.0 });
        (0..=(turns * 60.0) as usize).map(|i| { let a = start + way * i as f64 / 60.0 * TAU; p(100.0 + radius * a.cos(), 100.0 + radius * a.sin()) }).collect()
    };
    let turned = |events: &[Event]| events.contains(&Event::DialBegan).then(|| events.iter().map(|e| if let Event::DialTurned(t) = e { *t } else { 0.0 }).sum::<f64>());
    for _ in 0..200 {
        let (radius, turns) = (r.within(6.0, 18.0), r.within(2.5, 5.0));
        for clockwise in [true, false] {
            let stroke = circles(&mut r, turns, radius, clockwise);
            let seconds = turns * r.within(0.4, 1.0);
            let events = play(&mut r, &mut big_engine(true), &stroke, seconds, (0.0, 0.0), 0.0, true);
            let total = turned(&events).expect("dial starts");
            assert!((total - (turns - 1.25) * if clockwise { 1.0 } else { -1.0 }).abs() < 0.4, "{turns} turns gave {total}");
            assert_eq!(events.last(), Some(&Event::DialEnded));
        }
        let turns = r.within(0.9, 1.12);
        let single = circles(&mut r, turns, radius, true);
        assert_eq!(turned(&play(&mut r, &mut big_engine(true), &single, 0.7, (0.0, 0.0), 0.0, true)), None);
    }
}

#[test]
fn scribbles() {
    let mut r = Random(9);
    let hits = (0..2000)
        .filter(|_| {
            let (legs, angle, length, drift) = (r.within(6.0, 10.99) as usize, r.within(0.0, TAU), r.within(18.0, 40.0), r.within(0.0, 4.0));
            let corners: Stroke = (0..=legs)
                .map(|i| {
                    let (along, across) = (if i % 2 == 0 { 0.0 } else { length } * r.within(0.8, 1.2), i as f64 * drift);
                    p(100.0 + along * angle.cos() - across * angle.sin(), 100.0 + along * angle.sin() + across * angle.cos())
                })
                .collect();
            r.hurry(&corners, 0.6).is_scribble()
        })
        .count();
    println!("scribbles recognised {}%", hits as f64 / 20.0);
    assert!(hits >= 1900);
    let z = vec![p(5.0, 38.0), p(33.0, 38.0), p(5.0, 4.0), p(33.0, 4.0)];
    let w = vec![p(0.0, 35.0), p(10.0, 5.0), p(20.0, 30.0), p(30.0, 5.0), p(40.0, 35.0)];
    for (label, shape) in starters().into_iter().chain(letters()).chain([("Z", z), ("W", w)]) {
        assert!(!(0..1000).any(|_| r.hurry(&shape, 1.0).is_scribble()), "{label} counts as a scribble");
    }
    assert!(!(0..2000).any(|_| wander(&mut r).is_scribble()));
}

#[test]
fn edge_slides() {
    let slide = |from_edge: f64, from: f64, to: f64, hotkey: HotkeyState, edge: EdgeSettings| -> (f64, Vec<Event>) {
        let mut engine = TouchEngine::new(p(120.0, 80.0), edge);
        let mut events: Vec<Event> = (0..=40)
            .filter_map(|i| {
                let t = i as f64 / 40.0;
                engine.process(&[Touch { id: 1, position: p(120.0 - from_edge - 2.0 * t, from + (to - from) * t) }], hotkey, false, t)
            })
            .collect();
        events.extend(engine.process(&[], hotkey, false, 1.1));
        (events.iter().map(|e| if let Event::EdgeMoved(d) = e { *d } else { 0.0 }).sum(), events)
    };
    let edge = EdgeSettings::default();
    for from_edge in [0.1, 2.9, 8.3, 11.0] {
        assert!(slide(from_edge, 25.0, 59.0, HotkeyState::Armed, edge).0 > 0.3);
        assert!(slide(from_edge, 59.0, 25.0, HotkeyState::Armed, edge).0 < -0.3);
        assert!(slide(from_edge, 25.0, 59.0, HotkeyState::Up, edge).1.is_empty());
        assert!(slide(from_edge, 25.0, 59.0, HotkeyState::Up, EdgeSettings { needs_hotkey: false, ..edge }).0 > 0.3);
    }
    assert_eq!(slide(20.0, 25.0, 59.0, HotkeyState::Armed, edge).0, 0.0);
    assert_eq!(slide(2.9, 25.0, 59.0, HotkeyState::Armed, EdgeSettings { width: 2.0, ..edge }).0, 0.0);
    // Drawings that start in the strip are still drawings.
    let (c, mut r) = (configuration(starters(), true), Random(1));
    let recognizer = c.recognizer(None);
    for (label, shape) in starters() {
        let mut engine = TouchEngine::new(p(120.0, 80.0), edge);
        let events = play(&mut r, &mut engine, &moved(&shape, 117.0 - shape[0].x, 20.0), 0.6, (0.0, 0.0), 0.0, true);
        assert_eq!(name(&c, finished(&events).last().and_then(|s| recognizer.recognize(s))), label);
    }
}

#[test]
fn learning_a_new_shape() {
    let (c, mut r) = (configuration(starters(), true), Random(13));
    let recognizer = c.recognizer(None);
    let offer = |strokes: &[Stroke], gap: f64| -> Vec<Progress> {
        let mut learner = ShapeLearner::default();
        strokes.iter().enumerate().map(|(i, s)| learner.offer(s, recognizer.ranking(s).first().map_or(0.0, |m| m.score), i as f64 * gap)).collect()
    };
    let triangle = vec![p(5.0, 5.0), p(20.0, 35.0), p(35.0, 5.0), p(5.0, 5.0)];
    let tick = vec![p(5.0, 20.0), p(15.0, 5.0), p(38.0, 38.0)];
    for shape in [&triangle, &tick] {
        let learned = (0..500).filter(|_| matches!(offer(&[r.humanize(shape, 0.6), r.humanize(shape, 0.6), r.humanize(shape, 0.6)], 2.0).last(), Some(Progress::Learned(k)) if k.len() == 3)).count();
        println!("learned {}%", learned / 5);
        assert!(learned >= 425);
    }
    let same = [triangle.clone(), triangle.clone(), triangle.clone()];
    assert_eq!(offer(&same, 2.0)[1], Progress::OnceMore);
    assert!(offer(&same, 8.0).iter().all(|x| *x == Progress::Nothing));
    let bothered = (0..2000).filter(|_| offer(&[wander(&mut r), wander(&mut r), wander(&mut r)], 2.0).iter().any(|x| *x != Progress::Nothing)).count();
    assert!(bothered <= 24, "three wandering moves get a message {bothered}/2000");
}

#[test]
fn guessing_while_drawing() {
    let mut r = Random(17);
    let mut set = letters();
    set.push(("S", shapes::s()));
    let c = configuration(set.clone(), false);
    let guesser = c.guesser();
    let (mut first, mut top_two, mut total) = ([0; 3], [0; 3], 0);
    for (label, shape) in &set {
        for _ in 0..300 {
            let whole = r.hurry(shape, 1.0);
            total += 1;
            for (i, share) in [0.5, 0.75, 0.9].into_iter().enumerate() {
                let guesses = guesser.guesses(&whole[..(whole.len() as f64 * share) as usize].to_vec(), None);
                let names: Vec<String> = guesses.iter().map(|g| c.gesture(g.id).unwrap().name.clone()).collect();
                first[i] += (names.first().map(String::as_str) == Some(*label)) as usize;
                top_two[i] += names.iter().take(2).any(|n| n == label) as usize;
            }
        }
    }
    println!("first guess right at 50/75/90%: {:?}, in the first two: {:?}, of {total}", first, top_two);
    assert!(top_two[0] * 100 >= total * 85 && first[1] * 100 >= total * 85 && first[2] * 100 >= total * 93);
    assert!(guesser.guesses(&vec![p(5.0, 5.0), p(8.0, 5.0)], None).is_empty());
}

#[test]
fn places_and_addresses() {
    let mut g = Gesture::new("<", vec![shapes::left()], Action::PreviousTrack);
    g.places.push(PlaceAction { place: Place::Browsers, action: Action::Keystroke(KeyCombo::BACK), title: Some("Back".into()) });
    assert_eq!(g.action_in("MSEdge.exe"), (&Action::Keystroke(KeyCombo::BACK), Some("Back")));
    assert_eq!(g.action_in("Spotify.exe").0, &Action::PreviousTrack);
    assert_eq!(g.label_in("chrome.exe"), "< · Back");
    assert_eq!(Gesture::new("Open Netflix", vec![], Action::Mute).short_name(), "Netflix");
    for (typed, expected) in [
        ("youtube.com", Some("https://youtube.com")), (" http://a.b/c?d=e ", Some("http://a.b/c?d=e")), ("localhost:3000", Some("https://localhost:3000")),
        ("file:///C:/Windows", None), ("C:\\Windows\\notepad.exe", None), ("hello world", None), ("", None), ("ms-settings://x", None),
    ] {
        assert_eq!(web_address(typed).as_deref(), expected, "{typed}");
    }
    let c = configuration(starters(), true);
    let json = serde_json::to_string(&c).unwrap();
    assert!(serde_json::from_str::<Configuration>(&json).unwrap() == c, "settings change when saved and loaded");
}
