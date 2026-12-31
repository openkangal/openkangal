// SPDX-License-Identifier: AGPL-3.0-or-later
//! The section of a volute in the half plane of its axis, `(r, z)`: a slit
//! between two walls that opens at the base radius into a room which grows
//! along the volute (docs/design/volute.md, section 2).
//!
//! The room is bounded by the belt, an arc or a line, and by the flanks,
//! straight pieces from the ends of the slit to the ends of the belt. The
//! flanks of every section lie on the same lines, so a small section always
//! lies inside a larger one. Everything runs from the back round the outside
//! to the front.

use glam::DVec2;
use std::f64::consts::{FRAC_PI_2, PI};

/// Points and weights of Gauss' rule of the ninth order on 0 to 1.
const GAUSS: [[f64; 2]; 5] = [
    [0.046_910_077_030_668, 0.118_463_442_528_094_5],
    [0.230_765_344_947_158_5, 0.239_314_335_249_683_2],
    [0.5, 0.284_444_444_444_444_4],
    [0.769_234_655_052_841_5, 0.239_314_335_249_683_2],
    [0.953_089_922_969_332, 0.118_463_442_528_094_5],
];
/// Cells an arc is parted into for its integral.
const CELLS: usize = 16;

/// The smallest room over what closes the slit: a round one of just that
/// size would change without end when it starts to grow.
const SMALLEST: f64 = 1.1;

/// A flank flatter than this lies in the plane of the wall, rad.
pub const FLAT: f64 = 0.02;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    Line(DVec2, DVec2),
    Arc {
        center: DVec2,
        radius: f64,
        /// Angles from the outward direction, growing towards the front.
        from: f64,
        to: f64,
    },
}

impl Piece {
    pub fn at(&self, u: f64) -> DVec2 {
        match *self {
            Piece::Line(a, b) => a.lerp(b, u),
            Piece::Arc {
                center,
                radius,
                from,
                to,
            } => center + DVec2::from_angle(from + (to - from) * u) * radius,
        }
    }

    /// The unit normal to the right of the way it runs, `(r, z)`: out of the
    /// room for a piece of its round.
    pub fn outward(&self, u: f64) -> DVec2 {
        -self.slope(u).perp().normalize_or_zero()
    }

    /// The derivative of [`Piece::at`].
    pub fn slope(&self, u: f64) -> DVec2 {
        match *self {
            Piece::Line(a, b) => b - a,
            Piece::Arc {
                radius, from, to, ..
            } => DVec2::from_angle(from + (to - from) * u).perp() * (radius * (to - from)),
        }
    }

    /// The integral of `f(r) dz` along it.
    fn integral(&self, f: impl Fn(f64) -> f64) -> f64 {
        let h = 1.0 / CELLS as f64;
        (0..CELLS)
            .flat_map(|k| GAUSS.map(|[x, w]| (h * (k as f64 + x), h * w)))
            .map(|(u, w)| w * f(self.at(u).x) * self.slope(u).y)
            .sum()
    }
}

/// How the room grows out of the slit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    /// A circle through both ends of the slit.
    Round,
    /// Flanks that open by this angle from the radial direction on both
    /// sides, and an outer wall along the axis.
    Trapezium { flank: f64 },
    /// A circle in the corner between the plane of the back wall and the
    /// cylinder at the end of the slit: all the room lies to the front.
    OneSided,
}

/// The side of the room between the end of the slit and the belt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flank {
    /// The belt starts at the slit.
    None,
    /// Outwards, away from the slit by this much for the way outwards.
    Slope(f64),
    /// Along the axis.
    Upright,
}

/// The slit and the way the room grows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// Radius of the ends of the slit.
    pub base: f64,
    /// The back and the front wall.
    pub walls: [f64; 2],
    pub form: Form,
}

/// The room at one place of the volute.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    pub belt: Piece,
    /// The ends of the belt, at the back and at the front.
    pub corners: [DVec2; 2],
    /// The ends of the slit.
    pub ends: [DVec2; 2],
}

impl Frame {
    /// Half the width of the slit.
    pub fn half(&self) -> f64 {
        0.5 * (self.walls[1] - self.walls[0])
    }

    pub fn flanks(&self) -> [Flank; 2] {
        match self.form {
            Form::Round => [Flank::None; 2],
            Form::Trapezium { flank } if flank >= FLAT => [Flank::Slope(flank.tan()); 2],
            Form::Trapezium { .. } => [Flank::Slope(0.0); 2],
            Form::OneSided => [Flank::Slope(0.0), Flank::Upright],
        }
    }

    /// The size of the smallest room: its radius, or for a trapezium the
    /// radius of its outer wall from the axis.
    pub fn smallest(&self) -> f64 {
        match self.form {
            Form::Round => SMALLEST * self.half(),
            Form::Trapezium { .. } => self.base + self.half(),
            // The circle ends beyond the front wall.
            Form::OneSided => 2.1 * self.half(),
        }
    }

    pub fn section(&self, size: f64) -> Section {
        let (h, [z0, z1]) = (self.half(), self.walls);
        let ends = [DVec2::new(self.base, z0), DVec2::new(self.base, z1)];
        let arc = |center: DVec2, from: f64, to: f64| Piece::Arc {
            center,
            radius: size,
            from,
            to,
        };
        let belt = match self.form {
            Form::Round => {
                let out = (size * size - h * h).max(0.0).sqrt();
                let half = h.atan2(-out);
                arc(DVec2::new(self.base + out, 0.5 * (z0 + z1)), -half, half)
            }
            Form::Trapezium { .. } => {
                let up = match self.flanks()[0] {
                    Flank::Slope(slope) => (size - self.base) * slope,
                    _ => 0.0,
                };
                Piece::Line(DVec2::new(size, z0 - up), DVec2::new(size, z1 + up))
            }
            Form::OneSided => arc(DVec2::new(self.base, z0) + size, -FRAC_PI_2, PI),
        };
        let on_end = |k: usize, u: f64| match self.flanks()[k] {
            Flank::None => ends[k],
            _ => belt.at(u),
        };
        Section {
            belt,
            corners: [on_end(0, 0.0), on_end(1, 1.0)],
            ends,
        }
    }

    /// How far a point is off the line of a flank, or off the end of the
    /// slit where there is none.
    pub fn off(&self, side: usize, q: DVec2) -> f64 {
        let end = DVec2::new(self.base, self.walls[side]);
        match self.flanks()[side] {
            Flank::None => q.distance(end),
            Flank::Slope(slope) => {
                let sign = [-1.0, 1.0][side];
                (q.y - end.y - sign * slope * (q.x - end.x)).abs()
            }
            Flank::Upright => (q.x - end.x).abs(),
        }
    }

    /// The size of the smallest room for which `measure`, which grows with
    /// it, is `wanted`.
    pub fn size_for(&self, wanted: f64, measure: impl Fn(&Section) -> f64) -> Option<f64> {
        let least = self.smallest();
        let of = |size: f64| measure(&self.section(size));
        if wanted <= of(least) {
            return Some(least);
        }
        let mut most = 2.0 * least;
        while of(most) < wanted {
            most *= 2.0;
            if most > 1e7 {
                return None;
            }
        }
        let (mut lo, mut hi) = (least, most);
        for _ in 0..80 {
            let mid = 0.5 * (lo + hi);
            if of(mid) < wanted {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Some(0.5 * (lo + hi))
    }
}

impl Section {
    /// The pieces around the room, back to front, and the closing one across
    /// the slit.
    fn round(&self) -> [Piece; 4] {
        [
            self.flank(0),
            self.belt,
            self.flank(1),
            Piece::Line(self.ends[1], self.ends[0]),
        ]
    }

    /// The flank as the round runs it: outwards at the back, inwards at the
    /// front.
    pub fn flank(&self, side: usize) -> Piece {
        match side {
            0 => Piece::Line(self.ends[0], self.corners[0]),
            _ => Piece::Line(self.corners[1], self.ends[1]),
        }
    }

    /// How far a corner is from the slit.
    pub fn way(&self, side: usize) -> f64 {
        self.ends[side].distance(self.corners[side])
    }

    fn integral(&self, f: impl Fn(f64) -> f64) -> f64 {
        self.round().iter().map(|p| p.integral(&f)).sum()
    }

    /// Its area.
    pub fn area(&self) -> f64 {
        self.integral(|r| r)
    }

    /// The integral of `1/r` over it: what flow it takes from a swirl that
    /// falls with the radius, over the swirl times the radius.
    pub fn by_swirl(&self) -> f64 {
        self.integral(f64::ln)
    }

    /// The integral of `r` over it: the volume of a turn by one radian.
    pub fn turned(&self) -> f64 {
        self.integral(|r| 0.5 * r * r)
    }

    /// The largest radius it reaches.
    pub fn outside(&self) -> f64 {
        match self.belt {
            Piece::Line(a, _) => a.x,
            Piece::Arc { center, radius, .. } => center.x + radius,
        }
    }

    /// A point well inside, seen from which the round is run once.
    pub fn eye(&self) -> DVec2 {
        match self.belt {
            Piece::Line(a, b) => DVec2::new(0.5 * (self.ends[0].x + a.x), 0.5 * (a.y + b.y)),
            Piece::Arc { center, .. } => center,
        }
    }
}
