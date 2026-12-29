use super::geometry::{Stroke, StrokeExt, p, wrap};
use std::f64::consts::PI;

pub type GestureId = u64;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Match {
    pub id: GestureId,
    pub score: f64,
}

/// Compares a drawn stroke with saved examples.
///
/// Both are reduced to the direction of travel at evenly spaced steps, and the score is the
/// average angle between them. An average angle, unlike a cosine, still counts the moderate
/// errors that separate a gentle curve from ">". Rotation is only forgiven up to a small
/// tilt, so "^" never reads as ">" and an L is not a "v".
#[derive(Clone, Default)]
pub struct Recognizer {
    templates: Vec<(GestureId, Shape)>,
    /// The gesture that any scribble triggers. Scribbles never repeat exactly, so examples can't describe them.
    pub scribble: Option<GestureId>,
}

const SAMPLES: usize = 48;
const MAX_TILT: f64 = 15.0 * PI / 180.0;

impl Recognizer {
    /// Smaller drawings are treated as ordinary pointer movement.
    pub const MINIMUM_EXTENT: f64 = 14.0;
    /// Lowest accepted score: 1 is identical, 0 is at right angles on average, and 0.89 is about
    /// 10 degrees off. Lower values start to accept wandering pointer movement.
    pub const THRESHOLD: f64 = 0.89;
    /// How far the best match must beat the runner-up. Too close to call means do nothing.
    const MARGIN: f64 = 0.02;

    pub fn add(&mut self, id: GestureId, examples: &[Stroke], either_direction: bool) {
        for example in examples.iter().filter(|e| e.len() > 1) {
            // Narrow, as drawn and wide, since people repeat a shape at different proportions.
            for stretch in [0.75, 1.0, 1.33] {
                let mut stroke: Stroke = example.iter().map(|q| p(q.x * stretch, q.y)).collect();
                self.templates.push((id, Shape::new(&stroke)));
                if either_direction {
                    stroke.reverse();
                    self.templates.push((id, Shape::new(&stroke)));
                }
            }
        }
    }

    /// Best score per gesture, highest first, with no threshold applied.
    pub fn ranking(&self, stroke: &Stroke) -> Vec<Match> {
        if stroke.len() < 2 {
            return vec![];
        }
        let shape = Shape::new(stroke);
        let mut best: Vec<Match> = vec![];
        for (id, template) in &self.templates {
            let score = template.similarity(&shape);
            match best.iter_mut().find(|m| m.id == *id) {
                Some(m) => m.score = m.score.max(score),
                None => best.push(Match { id: *id, score }),
            }
        }
        if let Some(id) = self.scribble {
            best.push(Match { id, score: if stroke.is_scribble() { 1.0 } else { 0.0 } });
        }
        best.sort_by(|a, b| b.score.total_cmp(&a.score));
        best
    }

    pub fn recognize(&self, stroke: &Stroke) -> Option<Match> {
        if stroke.extent() < Self::MINIMUM_EXTENT {
            return None;
        }
        let ranked = self.ranking(stroke);
        let top = *ranked.first()?;
        let clear = ranked.get(1).is_none_or(|next| top.score - next.score >= Self::MARGIN);
        (top.score >= Self::THRESHOLD && clear).then_some(top)
    }
}

/// Direction of travel at each step, in radians.
#[derive(Clone)]
pub(super) struct Shape(Vec<f64>);

impl Shape {
    pub fn new(stroke: &[super::Point]) -> Shape {
        let points = stroke.resampled(SAMPLES);
        // Measured across several samples so finger jitter doesn't dominate.
        Shape(points.iter().zip(&points[5..]).map(|(a, b)| (b.y - a.y).atan2(b.x - a.x)).collect())
    }

    pub fn similarity(&self, other: &Shape) -> f64 {
        let (a, b) = (&self.0, &other.0);
        let (mut sin, mut cos) = (0.0, 0.0);
        for (x, y) in a.iter().zip(b) {
            sin += (y - x).sin();
            cos += (y - x).cos();
        }
        let tilt = sin.atan2(cos).clamp(-MAX_TILT, MAX_TILT);
        let mut error = 0.0;
        for i in 0..a.len() {
            // One step of slack, because corners never land at exactly the same point along the stroke.
            let nearby = &a[i.saturating_sub(1)..=(i + 1).min(a.len() - 1)];
            error += nearby.iter().map(|x| wrap(b[i] - x - tilt).abs()).fold(f64::INFINITY, f64::min);
        }
        1.0 - error / a.len() as f64 / (PI / 2.0)
    }
}
