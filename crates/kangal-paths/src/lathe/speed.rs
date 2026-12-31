// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turns that keep the speed at the skin even, and how long cuts take
//! (docs/design/turning-paths.md, "Even speed").

use super::Step;
use glam::DVec2;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Speed {
    /// m/min at the skin, and no more turns a minute than so many.
    Even { speed: f64, most: f64 },
    /// Turns a minute.
    Turns(f64),
}

impl Speed {
    /// Turns a minute at the diameter `d`.
    pub fn turns(&self, d: f64) -> f64 {
        match *self {
            Speed::Even { speed, most } => (1000.0 * speed / (PI * d.max(1e-9))).min(most),
            Speed::Turns(n) => n,
        }
    }

    /// Minutes for a cut from `a` to `b` at `feed` mm a turn.
    pub fn minutes(&self, a: DVec2, b: DVec2, feed: f64) -> f64 {
        let long = a.distance(b);
        let (d, e) = (
            2.0 * a.y.abs().max(b.y.abs()),
            2.0 * a.y.abs().min(b.y.abs()),
        );
        let (speed, most) = match *self {
            Speed::Turns(n) => return long / (feed * n),
            Speed::Even { speed, most } => (speed, most),
        };
        // Through the axis: as good as from it.
        let e = if a.y * b.y < 0.0 { 0.0 } else { e };
        if d - e < 1e-9 {
            return long / (feed * self.turns(d));
        }
        let limit = (1000.0 * speed / (PI * most)).clamp(e, d);
        let per = long / (d - e) / feed;
        per * (PI * (d * d - limit * limit) / (2000.0 * speed) + (limit - e) / most)
    }
}

/// Minutes for `steps`; rapid moves at `rapid` mm a minute, no stops counted.
pub fn minutes(steps: &[Step], speed: &Speed, rapid: f64) -> f64 {
    let mut at: Option<DVec2> = None;
    let mut out = 0.0;
    for s in steps {
        let to = s.end();
        let from = at.unwrap_or(to);
        out += match s {
            Step::Rapid(_) => from.distance(to) / rapid,
            Step::Cut { feed, .. } => speed.minutes(from, to, *feed),
            Step::Thread { lead, .. } => (from.x - to.x).abs() / (lead * speed.turns(2.0 * to.y)),
        };
        at = Some(to);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_from_100_to_the_axis() {
        let even = Speed::Even {
            speed: 200.0,
            most: 3000.0,
        };
        let (a, b) = (DVec2::new(0.0, 50.0), DVec2::ZERO);
        assert!((even.minutes(a, b, 0.2) - 0.205_191).abs() < 5e-7);
        // The turns grow until here.
        assert!((even.turns(21.2207) - 3000.0).abs() < 0.01);
        let along = even.minutes(a, DVec2::new(-10.0, 50.0), 0.2);
        assert!((along - 10.0 / (0.2 * 2000.0 / PI)).abs() < 1e-9);
    }
}
