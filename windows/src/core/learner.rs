use super::geometry::{Stroke, StrokeExt};
use super::recognizer::Recognizer;

/// Notices when someone draws the same unknown shape three times in a row, which saves it as a new gesture.
#[derive(Default)]
pub struct ShapeLearner {
    drawings: Vec<Stroke>,
    last_time: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    Nothing,
    /// Drawn twice. Once more saves it.
    OnceMore,
    Learned(Vec<Stroke>),
}

/// Longest gap between two drawings of the shape, in seconds.
const PATIENCE: f64 = 6.0;

impl ShapeLearner {
    /// Call with every drawing that matched nothing. `closest` is its best score against saved gestures.
    pub fn offer(&mut self, stroke: &Stroke, closest: f64, time: f64) -> Progress {
        // Big and bent enough not to be pointer movement, and not a near miss of a gesture they already have.
        let deliberate = stroke.extent() >= 20.0 && !stroke.is_straight() && stroke.total_turning() >= 75f64.to_radians();
        if !deliberate || closest >= 0.85 {
            return Progress::Nothing;
        }
        // The drawings must also be more like each other than like anything saved.
        let late = self.last_time.is_none_or(|last| time - last > PATIENCE);
        if late || self.similarity(stroke) < (closest + 0.03).max(0.86) {
            self.drawings.clear();
        }
        self.last_time = Some(time);
        self.drawings.push(stroke.clone());
        match self.drawings.len() {
            0 | 1 => Progress::Nothing,
            2 => Progress::OnceMore,
            _ => Progress::Learned(std::mem::take(&mut self.drawings)),
        }
    }

    fn similarity(&self, stroke: &Stroke) -> f64 {
        let mut recognizer = Recognizer::default();
        recognizer.add(1, &self.drawings, false);
        recognizer.ranking(stroke).first().map_or(0.0, |m| m.score)
    }
}
