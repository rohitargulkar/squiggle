use super::geometry::{Stroke, StrokeExt, p};
use super::model::Gesture;
use super::recognizer::{GestureId, Shape};

/// Says which gesture an unfinished drawing is heading for, by comparing it with the beginnings of saved ones.
#[derive(Clone, Default)]
pub struct Guesser {
    beginnings: Vec<Beginning>,
    scribble: Option<GestureId>,
}

#[derive(Clone, Debug)]
pub struct Guess {
    pub id: GestureId,
    /// How closely the line so far follows the beginning of this gesture, on the recognizer's scale.
    pub score: f64,
    /// Where the line would go from here to finish it, in millimetres. Empty when nothing is left.
    pub rest: Stroke,
}

/// A gesture up to some point along the way.
#[derive(Clone)]
struct Beginning {
    id: GestureId,
    shape: Shape,
    length: f64,
    full_extent: f64,
    /// What comes after, measured from where the beginning ends.
    rest: Stroke,
}

/// Shorter lines could be the start of anything.
const MINIMUM_EXTENT: f64 = 6.0;
/// About how big people draw. A beginning only suggests a size, so this settles how much is left.
const USUAL_EXTENT: f64 = 38.0;

impl Guesser {
    pub fn new<'a>(gestures: impl IntoIterator<Item = &'a Gesture>) -> Guesser {
        let mut guesser = Guesser::default();
        for gesture in gestures {
            if gesture.is_scribble {
                guesser.scribble = Some(gesture.id);
                continue;
            }
            for example in gesture.examples.iter().rev().take(4).filter(|e| e.len() > 1) {
                guesser.add(example, gesture.id);
                if gesture.either_direction {
                    guesser.add(&example.iter().rev().copied().collect(), gesture.id);
                }
            }
        }
        guesser
    }

    fn add(&mut self, stroke: &Stroke, id: GestureId) {
        let points = stroke.resampled(51);
        for last in (6..=50).step_by(4) {
            let end = points[last];
            self.beginnings.push(Beginning {
                id,
                shape: Shape::new(&points[..=last]),
                length: stroke.path_length() * last as f64 / 50.0,
                full_extent: stroke.extent(),
                rest: points[last..].iter().map(|q| p(q.x - end.x, q.y - end.y)).collect(),
            });
        }
    }

    /// Likeliest first, one per gesture. `current` is the guess on screen, which stays until another is clearly better.
    pub fn guesses(&self, stroke: &Stroke, current: Option<GestureId>) -> Vec<Guess> {
        let Some(finger) = stroke.last().copied().filter(|_| stroke.extent() >= MINIMUM_EXTENT) else { return vec![] };
        let (shape, length) = (Shape::new(stroke), stroke.path_length());
        // Rank, score, and which beginning it was.
        let mut best: Vec<(f64, f64, &Beginning)> = vec![];
        for beginning in &self.beginnings {
            let score = beginning.shape.similarity(&shape);
            let mut rank = score - 0.05 * (beginning.full_extent * length / beginning.length / USUAL_EXTENT).log2().abs();
            if Some(beginning.id) == current {
                rank += 0.02;
            }
            match best.iter_mut().find(|b| b.2.id == beginning.id) {
                Some(b) if rank > b.0 => *b = (rank, score, beginning),
                Some(_) => {}
                None => best.push((rank, score, beginning)),
            }
        }
        let mut guesses: Vec<(f64, Guess)> = best
            .into_iter()
            .map(|(rank, score, b)| {
                let scale = length / b.length;
                let rest = if b.rest.len() > 1 { b.rest.iter().map(|q| p(finger.x + q.x * scale, finger.y + q.y * scale)).collect() } else { vec![] };
                (rank, Guess { id: b.id, score, rest })
            })
            .collect();
        // An N or a W also goes back and forth a few times, so until the fifth pass those can win.
        let passes = stroke.scribble_passes();
        if let Some(id) = self.scribble.filter(|_| passes >= 3) {
            let score = if passes >= 5 { 1.0 } else { 0.62 + 0.06 * passes as f64 };
            guesses.push((score, Guess { id, score, rest: vec![] }));
        }
        guesses.sort_by(|a, b| b.0.total_cmp(&a.0));
        guesses.into_iter().map(|g| g.1).collect()
    }
}
