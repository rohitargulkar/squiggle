use super::geometry::{Point, Stroke, StrokeExt, wrap};
use super::model::EdgeSettings;
use super::recognizer::Recognizer;
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub id: u32,
    pub position: Point,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyState {
    Up,
    /// Down on its own, and nothing else has happened since.
    Armed,
    /// Down but already used for something, such as a shortcut or a click.
    Spent,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    StrokeMoved(Stroke),
    StrokeFinished(Stroke),
    StrokeCancelled,
    /// The finger is resting at the end of a drawing. Call `begin_hold` to keep it until the finger lifts.
    StrokeHeld(Stroke),
    HoldEnded,
    DialBegan,
    /// Turns since the last event, clockwise is positive.
    DialTurned(f64),
    DialEnded,
    EdgeTouched,
    EdgeBegan,
    /// Fraction of the touchpad's height moved since the last event, positive is up.
    EdgeMoved(f64),
    /// The finger left the strip's control: a slide finished, or it never became one.
    EdgeEnded,
}

enum State {
    Idle,
    Drawing(Drawing),
    Holding(u32),
    Dialing(u32, TurnMeter),
    /// Down in the strip, but not yet clear whether it is a slide or something else.
    EdgeCandidate(u32, Stroke),
    EdgeSliding(u32, f64),
    /// Ignore everything until all fingers lift.
    Ignoring,
}

struct Drawing {
    id: u32,
    stroke: Stroke,
    rest_point: Point,
    resting_since: f64,
    is_held: bool,
    turns: TurnMeter,
}

impl Drawing {
    fn new(id: u32, stroke: Stroke, time: f64) -> Drawing {
        let end = stroke[stroke.len() - 1];
        Drawing { id, stroke, rest_point: end, resting_since: time, is_held: false, turns: TurnMeter::new(end) }
    }
}

/// A finger that stays within this many millimetres is resting.
const REST_RADIUS: f64 = 1.2;
/// A stop this long starts a new drawing, so two pointer moves in a row aren't read as one shape.
const PAUSE_TIME: f64 = 0.25;
const HOLD_TIME: f64 = 0.4;
/// More than one circle, so that a single circle can still be a gesture.
const DIAL_START: f64 = 1.25;
const SLIDE_START: f64 = 4.0;
const SIDEWAYS_LIMIT: f64 = 4.0;

/// Turns raw touches into drawings and edge slides.
pub struct TouchEngine {
    pub pad_size: Point,
    pub edge: EdgeSettings,
    /// Whether circling turns a drawing into a dial.
    pub dial_enabled: bool,
    state: State,
    previous: Vec<u32>,
}

fn after(touches: &[Touch]) -> State {
    if touches.is_empty() { State::Idle } else { State::Ignoring }
}

impl TouchEngine {
    pub fn new(pad_size: Point, edge: EdgeSettings) -> TouchEngine {
        TouchEngine { pad_size, edge, dial_enabled: false, state: State::Idle, previous: vec![] }
    }

    fn edge_accepts(&self, hotkey: HotkeyState) -> bool {
        hotkey != HotkeyState::Up || !self.edge.needs_hotkey
    }

    /// Keeps a held drawing going until the finger lifts, whatever happens to the hotkey meanwhile.
    pub fn begin_hold(&mut self) {
        if let State::Drawing(drawing) = &self.state {
            self.state = State::Holding(drawing.id);
        }
    }

    /// `time` is in seconds, from any starting point.
    pub fn process(&mut self, touches: &[Touch], hotkey: HotkeyState, is_typing: bool, time: f64) -> Option<Event> {
        let event = self.step(touches, hotkey, is_typing, time);
        self.previous = touches.iter().map(|t| t.id).collect();
        event
    }

    fn step(&mut self, touches: &[Touch], hotkey: HotkeyState, is_typing: bool, time: f64) -> Option<Event> {
        let only = if touches.len() == 1 { Some(touches[0]) } else { None };
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Holding(id) => {
                if touches.iter().any(|t| t.id == id) {
                    self.state = State::Holding(id);
                    return None;
                }
                self.state = after(touches);
                Some(Event::HoldEnded)
            }
            State::Dialing(id, mut turns) => {
                let Some(touch) = only.filter(|t| t.id == id) else {
                    self.state = after(touches);
                    return Some(Event::DialEnded);
                };
                let turned = turns.move_to(touch.position);
                self.state = State::Dialing(id, turns);
                (turned != 0.0).then_some(Event::DialTurned(turned))
            }
            State::Drawing(drawing) => self.draw(drawing, touches, hotkey, time),
            State::EdgeSliding(id, last_y) => {
                let Some(touch) = only.filter(|t| t.id == id) else {
                    self.state = after(touches);
                    return Some(Event::EdgeEnded);
                };
                let y = touch.position.y;
                self.state = State::EdgeSliding(id, y);
                (y != last_y).then(|| Event::EdgeMoved((y - last_y) / self.pad_size.y))
            }
            State::EdgeCandidate(id, mut path) => {
                let Some(touch) = only.filter(|t| t.id == id) else {
                    self.state = after(touches);
                    return Some(Event::EdgeEnded);
                };
                if !self.edge_accepts(hotkey) {
                    return Some(Event::EdgeEnded);
                }
                let (dx, dy) = ((touch.position.x - path[0].x).abs(), (touch.position.y - path[0].y).abs());
                // A straight up or down start is a slide even with the hotkey held, since every other gesture needs it.
                if dy >= SLIDE_START && dy > dx * 2.0 {
                    self.state = State::EdgeSliding(id, touch.position.y);
                    return Some(Event::EdgeBegan);
                }
                path.push(touch.position);
                if dx <= SIDEWAYS_LIMIT {
                    self.state = State::EdgeCandidate(id, path);
                    return None;
                }
                // Drawings can start in the strip too, so nothing drawn so far is lost.
                if hotkey != HotkeyState::Armed {
                    return Some(Event::EdgeEnded);
                }
                self.state = State::Drawing(Drawing::new(id, path.clone(), time));
                Some(Event::StrokeMoved(path))
            }
            State::Ignoring if !touches.is_empty() => {
                self.state = State::Ignoring;
                None
            }
            State::Idle | State::Ignoring => {
                let Some(touch) = only else {
                    self.state = after(touches);
                    return None;
                };
                // Without the hotkey to go by, only a finger that lands in the strip counts. With it, the finger may be there first.
                let counts = self.edge.needs_hotkey || !self.previous.contains(&touch.id);
                if self.edge.enabled && !is_typing && self.edge_accepts(hotkey) && counts && touch.position.x >= self.pad_size.x - self.edge.width {
                    self.state = State::EdgeCandidate(touch.id, vec![touch.position]);
                    return Some(Event::EdgeTouched);
                }
                if hotkey == HotkeyState::Armed {
                    self.state = State::Drawing(Drawing::new(touch.id, vec![touch.position], time));
                }
                None
            }
        }
    }

    fn draw(&mut self, mut drawing: Drawing, touches: &[Touch], hotkey: HotkeyState, time: f64) -> Option<Event> {
        if hotkey == HotkeyState::Spent || touches.len() > 1 {
            self.state = if touches.len() > 1 { State::Ignoring } else { State::Idle };
            return Some(Event::StrokeCancelled);
        }
        let Some(touch) = touches.first().filter(|t| t.id == drawing.id && hotkey == HotkeyState::Armed) else {
            return Some(Event::StrokeFinished(drawing.stroke));
        };
        let position = touch.position;
        let mut event = None;
        if position.distance(drawing.rest_point) < REST_RADIUS {
            if !drawing.is_held && time - drawing.resting_since >= HOLD_TIME && drawing.stroke.extent() >= Recognizer::MINIMUM_EXTENT {
                drawing.is_held = true;
                event = Some(Event::StrokeHeld(drawing.stroke.clone()));
            }
        } else {
            if time - drawing.resting_since >= PAUSE_TIME {
                drawing = Drawing::new(drawing.id, vec![drawing.rest_point], time);
            }
            drawing.rest_point = position;
            drawing.resting_since = time;
        }
        // Skip sub-half-millimetre jitter from a resting finger.
        if event.is_none() && drawing.stroke[drawing.stroke.len() - 1].distance(position) >= 0.5 {
            drawing.stroke.push(position);
            drawing.turns.move_to(position);
            if self.dial_enabled && drawing.turns.total.abs() >= DIAL_START && drawing.turns.is_round() {
                self.state = State::Dialing(drawing.id, drawing.turns);
                return Some(Event::DialBegan);
            }
            event = Some(Event::StrokeMoved(drawing.stroke.clone()));
        }
        self.state = State::Drawing(drawing);
        event
    }
}

/// Follows how far a finger has gone round, clockwise positive, whatever the size of the circles.
struct TurnMeter {
    /// Turns since the last sharp corner.
    total: f64,
    anchor: Point,
    heading: Option<f64>,
    trail: Vec<(Point, f64)>,
}

impl TurnMeter {
    fn new(at: Point) -> TurnMeter {
        TurnMeter { total: 0.0, anchor: at, heading: None, trail: vec![] }
    }

    /// Returns the turns added by this move.
    fn move_to(&mut self, point: Point) -> f64 {
        // Directions between closer points are mostly jitter.
        if self.anchor.distance(point) < 2.0 {
            return 0.0;
        }
        let new = (point.y - self.anchor.y).atan2(point.x - self.anchor.x);
        self.anchor = point;
        let Some(heading) = self.heading.replace(new) else { return 0.0 };
        let change = -wrap(new - heading) / TAU;
        // A circle never turns this sharply in 2 mm. A scribble does at each end.
        if change.abs() >= 0.28 {
            self.total = 0.0;
            self.trail.clear();
            return 0.0;
        }
        self.total += change;
        self.trail.push((point, self.total));
        change
    }

    /// Whether the last full turn was a circle rather than a flattened loop.
    fn is_round(&self) -> bool {
        let last: Stroke = self.trail.iter().filter(|t| (t.1 - self.total).abs() <= 1.0).map(|t| t.0).collect();
        let b = last.bounds();
        b.width.min(b.height) >= (0.45 * b.width.max(b.height)).max(6.0)
    }
}
