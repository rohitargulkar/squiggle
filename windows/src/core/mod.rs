//! Shapes, touches and settings. No Windows calls, so all of it can be tested directly.
//! Ported from the Mac version's SquiggleCore, and meant to behave the same.
pub mod engine;
pub mod geometry;
pub mod guesser;
pub mod learner;
pub mod model;
pub mod recognizer;

pub use engine::{Event, HotkeyState, Touch, TouchEngine};
pub use geometry::{Point, Stroke, StrokeExt, p};
pub use guesser::Guesser;
pub use learner::{Progress, ShapeLearner};
pub use model::*;
pub use recognizer::{Match, Recognizer};
