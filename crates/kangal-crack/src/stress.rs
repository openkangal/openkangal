// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stress that opens a crack: what would act on its plane if it were not
//! there (docs/design/cracks.md, "Stress").

use crate::crack::{Crack, Shape, Wall};

/// Places at which a course of stress is read for the straight line.
const PLACES: usize = 17;

/// An even and a bending part, MPa: at the depth `x` in a wall `t` thick
/// `membrane + bending (1 - 2 x / t)`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Split {
    pub membrane: f64,
    pub bending: f64,
}

impl Split {
    pub fn times(self, factor: f64) -> Split {
        Split {
            membrane: factor * self.membrane,
            bending: factor * self.bending,
        }
    }

    /// The larger one of the stresses at the two faces.
    pub fn largest(self) -> f64 {
        self.membrane + self.bending.abs()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stress {
    Split(Split),
    /// Depth from the face the crack is at (mm) and stress (MPa), by rising
    /// depth. Between the points it is straight, outside them it stays.
    Course(Vec<[f64; 2]>),
}

impl Stress {
    pub fn even(membrane: f64) -> Stress {
        Stress::Split(Split {
            membrane,
            bending: 0.0,
        })
    }

    /// The largest value anywhere in the wall.
    pub fn largest(&self) -> f64 {
        match self {
            Stress::Split(s) => s.largest(),
            Stress::Course(all) => all.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max),
        }
    }

    /// With `pressure`, MPa, on the faces of the crack: it opens it as an even
    /// pull of that size across the wall does (H. F. Bueckner 1958).
    #[must_use]
    pub fn opened_by(self, pressure: f64) -> Stress {
        match self {
            Stress::Split(s) => Stress::Split(Split {
                membrane: s.membrane + pressure,
                ..s
            }),
            Stress::Course(all) => {
                Stress::Course(all.into_iter().map(|[x, s]| [x, s + pressure]).collect())
            }
        }
    }

    /// At the depth `x` in a wall that is `thickness` thick.
    pub(crate) fn at(&self, x: f64, thickness: f64) -> f64 {
        match self {
            Stress::Split(s) => s.membrane + s.bending * (1.0 - 2.0 * x / thickness),
            Stress::Course(all) => read(all, x),
        }
    }

    pub(crate) fn is_sound(&self) -> bool {
        match self {
            Stress::Split(s) => s.membrane.is_finite() && s.bending.is_finite(),
            Stress::Course(all) => {
                !all.is_empty()
                    && all.iter().flatten().all(|v| v.is_finite())
                    && all.windows(2).all(|w| w[0][0] < w[1][0])
            }
        }
    }

    /// The straight line over the crack alone, which decides how hard its
    /// front is pulled: beside a notch the stress falls fast, and a line
    /// through the whole wall would miss that.
    pub(crate) fn on_crack(&self, crack: &Crack, wall: &Wall) -> Split {
        let t = wall.thickness;
        let [from, to] = match crack.shape {
            Shape::Embedded | Shape::HoleSurface => [t / 2.0 - crack.depth, t / 2.0 + crack.depth],
            s if s.is_curved() => [0.0, crack.depth],
            _ => [0.0, t],
        };
        self.line(from.max(0.0), to.min(t), t)
    }

    /// The line through the whole wall, which decides when it yields.
    pub(crate) fn on_wall(&self, wall: &Wall) -> Split {
        self.line(0.0, wall.thickness, wall.thickness)
    }

    /// The straight line that comes closest between two depths.
    fn line(&self, from: f64, to: f64, thickness: f64) -> Split {
        let course = match self {
            Stress::Split(s) => return *s,
            Stress::Course(all) => all,
        };
        let middle = 0.5 * (from + to);
        let (mut sum, mut turn, mut square, mut weights) = (0.0, 0.0, 0.0, 0.0);
        for i in 0..PLACES {
            let x = from + (to - from) * i as f64 / (PLACES - 1) as f64;
            let end = i == 0 || i == PLACES - 1;
            let weight = if end { 0.5 } else { 1.0 };
            let s = read(course, x);
            sum += weight * s;
            turn += weight * s * (x - middle);
            square += weight * (x - middle).powi(2);
            weights += weight;
        }
        let slope = if square > 0.0 { turn / square } else { 0.0 };
        let at_face = sum / weights - slope * middle;
        let bending = -0.5 * slope * thickness;
        Split {
            membrane: at_face - bending,
            bending,
        }
    }
}

/// The stress at depth `x`.
fn read(course: &[[f64; 2]], x: f64) -> f64 {
    let next = course.partition_point(|p| p[0] <= x);
    match (next.checked_sub(1).map(|i| course[i]), course.get(next)) {
        (Some([x0, s0]), Some([x1, s1])) => s0 + (s1 - s0) * (x - x0) / (x1 - x0),
        (Some(p), None) => p[1],
        (None, Some(p)) => p[1],
        (None, None) => 0.0,
    }
}
