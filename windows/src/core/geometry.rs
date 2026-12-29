use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// A finger position in millimetres, origin at the touchpad's bottom-left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

pub fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}

impl Point {
    pub fn distance(self, other: Point) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

pub type Stroke = Vec<Point>;

#[derive(Clone, Copy, Debug, Default)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The same angle, between -π and π.
pub fn wrap(angle: f64) -> f64 {
    angle - (angle / TAU).round() * TAU
}

pub trait StrokeExt {
    fn path_length(&self) -> f64;
    fn bounds(&self) -> Bounds;
    /// Diagonal of the bounding box.
    fn extent(&self) -> f64;
    fn is_straight(&self) -> bool;
    /// Quickly back and forth at least five times along one line. A W has four legs and a Z has
    /// three, so neither counts, and it is hard to do by accident.
    fn is_scribble(&self) -> bool;
    /// How many times this has gone back and forth along one line, or 0 if it isn't doing that.
    fn scribble_passes(&self) -> usize;
    /// Total change of direction in radians, however it is shared between left and right.
    fn total_turning(&self) -> f64;
    /// `count` points evenly spaced along the path.
    fn resampled(&self, count: usize) -> Stroke;
}

impl StrokeExt for [Point] {
    fn path_length(&self) -> f64 {
        self.windows(2).map(|w| w[0].distance(w[1])).sum()
    }

    fn bounds(&self) -> Bounds {
        let Some(first) = self.first() else { return Bounds::default() };
        let (mut x0, mut x1, mut y0, mut y1) = (first.x, first.x, first.y, first.y);
        for q in self {
            x0 = x0.min(q.x);
            x1 = x1.max(q.x);
            y0 = y0.min(q.y);
            y1 = y1.max(q.y);
        }
        Bounds { x: x0, y: y0, width: x1 - x0, height: y1 - y0 }
    }

    fn extent(&self) -> f64 {
        let b = self.bounds();
        b.width.hypot(b.height)
    }

    fn is_straight(&self) -> bool {
        match (self.first(), self.last()) {
            (Some(a), Some(b)) => a.distance(*b) > 0.95 * self.path_length(),
            _ => false,
        }
    }

    fn is_scribble(&self) -> bool {
        self.scribble_passes() >= 5
    }

    fn scribble_passes(&self) -> usize {
        let length = self.path_length();
        if self.extent() < 12.0 || length < 2.0 * self.extent() {
            return 0;
        }
        let points = self.resampled(((length / 1.5) as usize).clamp(24, 400));
        let steps: Vec<Point> = points.windows(2).map(|w| p(w[1].x - w[0].x, w[1].y - w[0].y)).collect();
        // Doubling each angle makes opposite directions agree. They cancel out for circles.
        let n = steps.len() as f64;
        let c = steps.iter().map(|s| (2.0 * s.y.atan2(s.x)).cos()).sum::<f64>() / n;
        let s = steps.iter().map(|s| (2.0 * s.y.atan2(s.x)).sin()).sum::<f64>() / n;
        if c.hypot(s) < 0.55 {
            return 0;
        }
        let axis = s.atan2(c) / 2.0;
        let (mut legs, mut direction, mut turning_point, mut along) = (1, 0.0, 0.0, 0.0_f64);
        for step in &steps {
            along += step.x * axis.cos() + step.y * axis.sin();
            if direction == 0.0 {
                if along.abs() >= 5.0 {
                    direction = along.signum();
                    turning_point = along;
                }
            } else if (along - turning_point) * direction > 0.0 {
                turning_point = along;
            } else if (along - turning_point).abs() >= 5.0 {
                direction = -direction;
                turning_point = along;
                legs += 1;
            }
        }
        legs
    }

    fn total_turning(&self) -> f64 {
        let points = self.resampled(16);
        let headings: Vec<f64> = points.windows(2).map(|w| (w[1].y - w[0].y).atan2(w[1].x - w[0].x)).collect();
        headings.windows(2).map(|w| wrap(w[1] - w[0]).abs().min(PI)).sum()
    }

    fn resampled(&self, count: usize) -> Stroke {
        let total = self.path_length();
        if self.len() < 2 || total <= 0.0 {
            return vec![self.first().copied().unwrap_or_default(); count];
        }
        let step = total / (count - 1) as f64;
        let mut result = vec![self[0]];
        let (mut travelled, mut target) = (0.0, step);
        for w in self.windows(2) {
            let length = w[0].distance(w[1]);
            while length > 0.0 && travelled + length >= target && result.len() < count - 1 {
                let t = (target - travelled) / length;
                result.push(p(w[0].x + (w[1].x - w[0].x) * t, w[0].y + (w[1].y - w[0].y) * t));
                target += step;
            }
            travelled += length;
        }
        while result.len() < count {
            result.push(self[self.len() - 1]);
        }
        result
    }
}
