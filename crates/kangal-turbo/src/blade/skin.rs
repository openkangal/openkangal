// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skin of a blade: the camber surface with half the thickness laid off
//! along its normal on both sides, closed at the leading edge by an
//! elliptic nose and at the trailing edge by a nose or a cut.
//!
//! The half thickness is a cubic of the way along the blade through the
//! values at the leading edge, at the thickest place and at the trailing
//! edge, times the ellipse `sqrt(1 - (1 - m/a)²)` over the length `a` of the
//! nose. A nose is run by the angle of its ellipse, so every piece of the
//! skin is a smooth function and neighbouring pieces share their tangents.

use super::camber::Camber;
use super::section::Section;
use crate::shaping::change::Change;
use glam::DVec3;
use std::f64::consts::FRAC_PI_2;

/// Step of the derivatives along the pieces (parameters of the order of 1).
const STEP: f64 = 1e-5;
/// The part of a known section that is run by the angle of its nose: the root it begins with.
const ROOT: f64 = 0.04;

/// Thickness of the blade (whole, mm) at the hub and at the casing.
#[derive(Clone, Debug, PartialEq)]
pub struct Thickness {
    pub leading: [f64; 2],
    pub largest: [f64; 2],
    pub trailing: [f64; 2],
    /// Where along the blade it is thickest, between 0 and 1.
    pub largest_at: f64,
    /// A known section takes the place of leading edge, thickest place and nose; the
    /// thickness at its trailing edge is added evenly along the blade.
    pub section: Section,
    /// By hand at the hub and at the casing, parts of the thickness.
    pub changes: [Option<Change>; 2],
}

impl Thickness {
    /// The same thickness along the whole blade.
    pub fn even(hub: f64, casing: f64) -> Thickness {
        Thickness {
            leading: [hub, casing],
            largest: [hub, casing],
            trailing: [hub, casing],
            largest_at: 0.5,
            section: Section::Typed,
            changes: [None, None],
        }
    }

    /// Half the thickness at `m`, before the noses.
    pub(crate) fn half(&self, m: f64, s: f64) -> f64 {
        let mix = |v: [f64; 2]| v[0] + (v[1] - v[0]) * s;
        let (a, t, b) = (mix(self.leading), mix(self.largest), mix(self.trailing));
        let p = self.largest_at;
        // t + (m - p)² (c + d m): `t` with no slope at p, `a` at 0, `b` at 1.
        let c = (a - t) / (p * p);
        let d = (b - t) / ((1.0 - p) * (1.0 - p)) - c;
        let [hub, casing] = &self.changes;
        let by = |c: &Option<Change>| c.as_ref().map_or(0.0, |c| c.at(m));
        let change = mix([by(hub), by(casing)]);
        if let Some(half) = self.section.half(m) {
            return (half * t + 0.5 * b * m.clamp(0.0, 1.0)) * (1.0 + change);
        }
        0.5 * (t + (m - p) * (m - p) * (c + d * m)) * (1.0 + change)
    }
}

/// The end of the blade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tail {
    /// Cut by the rim of the wheel.
    Cut,
    /// An elliptic nose this many half thicknesses long.
    Nose(f64),
}

#[derive(Clone, Debug)]
pub struct BladeShape {
    pub camber: Camber,
    pub thickness: Thickness,
    /// Length of the leading nose in half thicknesses: 1 is round.
    pub nose: f64,
    pub tail: Tail,
}

/// A place along the skin: on a side (`+1` or `-1`) by the way from the end
/// of the leading nose (0) to the start of the tail (1; for a cut blade to
/// the end of its camber), or on a nose by the angle of its ellipse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Station {
    Side { sign: f64, way: f64 },
    Nose(f64),
    Tail(f64),
}

impl Station {
    fn moved(self, d: f64) -> Station {
        match self {
            Station::Side { sign, way } => Station::Side { sign, way: way + d },
            Station::Nose(a) => Station::Nose(a + d),
            Station::Tail(a) => Station::Tail(a + d),
        }
    }

    /// Whether the station's own parameter runs against the round of the
    /// skin: plus side from tail to nose, nose, minus side, tail.
    fn backwards(self) -> bool {
        matches!(self, Station::Side { sign, .. } if sign > 0.0) || matches!(self, Station::Nose(_))
    }
}

/// The skin as a function of station and span.
#[derive(Clone, Debug)]
pub struct Skin {
    shape: BladeShape,
    /// +1 when the camber normal `dm x ds` points along +Z's turning.
    normal: f64,
    /// +1 when round x span points out of the blade.
    outward: f64,
}

impl Skin {
    pub fn new(shape: BladeShape) -> Skin {
        let j = shape.camber.at(0.5, 0.5);
        let around = DVec3::new(-j.p.y, j.p.x, 0.0);
        let normal = if j.dm.cross(j.ds).dot(around) < 0.0 {
            -1.0
        } else {
            1.0
        };
        // On the plus side the round runs against `m`.
        Skin {
            shape,
            normal,
            outward: -normal,
        }
    }

    /// Whether round x span points out of the blade.
    pub fn round_points_out(&self) -> bool {
        self.outward > 0.0
    }

    pub fn shape(&self) -> &BladeShape {
        &self.shape
    }

    fn is_known(&self) -> bool {
        self.shape.thickness.section != Section::Typed
    }

    /// Length of a nose of the given ratio at one edge, as a part of `m`.
    fn nose_length(&self, m: f64, ratio: f64, s: f64) -> f64 {
        if m == 0.0 && self.is_known() {
            return ROOT;
        }
        let half = self.shape.thickness.half(m, s);
        ratio * half / self.shape.camber.at(m, s).dm.length()
    }

    /// Where on the camber a station lies, and the half thickness there
    /// with its sign.
    fn place(&self, at: Station, s: f64) -> (f64, f64) {
        let shape = &self.shape;
        let nose = self.nose_length(0.0, shape.nose, s);
        let tail = match shape.tail {
            Tail::Cut => 0.0,
            Tail::Nose(ratio) => self.nose_length(1.0, ratio, s),
        };
        match at {
            Station::Side { sign, way } => {
                let m = nose + (1.0 - tail - nose) * way;
                (m, sign * shape.thickness.half(m, s))
            }
            // The root of a known section is a smooth function of the angle.
            Station::Nose(a) if self.is_known() => {
                let m = nose * (1.0 - a.cos());
                (m, shape.thickness.half(m, s) * a.signum())
            }
            Station::Nose(a) => {
                let m = nose * (1.0 - a.cos());
                (m, shape.thickness.half(m, s) * a.sin())
            }
            Station::Tail(a) => {
                let m = 1.0 - tail * (1.0 - a.cos());
                (m, shape.thickness.half(m, s) * a.sin())
            }
        }
    }

    pub fn point(&self, at: Station, s: f64) -> DVec3 {
        let (m, half) = self.place(at, s);
        let j = self.shape.camber.at(m, s);
        j.p + j.dm.cross(j.ds).normalize_or_zero() * (self.normal * half)
    }

    /// The point and the unit normal pointing out of the blade.
    pub fn point_and_normal(&self, at: Station, s: f64) -> (DVec3, DVec3) {
        let along = self.point(at.moved(STEP), s) - self.point(at.moved(-STEP), s);
        let up = self.point(at, s + STEP) - self.point(at, s - STEP);
        let sign = if at.backwards() {
            -self.outward
        } else {
            self.outward
        };
        (
            self.point(at, s),
            along.cross(up).normalize_or_zero() * sign,
        )
    }

    /// Longest part of the camber a nose takes, for a check that both fit.
    pub fn noses(&self) -> f64 {
        [0.0, 0.5, 1.0]
            .map(|s| {
                let tail = match self.shape.tail {
                    Tail::Cut => 0.0,
                    Tail::Nose(ratio) => self.nose_length(1.0, ratio, s),
                };
                self.nose_length(0.0, self.shape.nose, s) + tail
            })
            .into_iter()
            .fold(0.0, f64::max)
    }

    /// The pieces of the skin in the order of the round.
    pub fn pieces(&self) -> Vec<Piece> {
        let mut out = vec![Piece::Side(1.0), Piece::Nose, Piece::Side(-1.0)];
        if self.shape.tail != Tail::Cut {
            out.push(Piece::Tail);
        }
        out
    }
}

/// One smooth piece of the skin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    Side(f64),
    Nose,
    Tail,
}

impl Piece {
    /// The station at `u` (0 to 1) of the piece, along the round.
    pub fn station(self, u: f64) -> Station {
        match self {
            Piece::Side(sign) => Station::Side {
                sign,
                way: if sign > 0.0 { 1.0 - u } else { u },
            },
            Piece::Nose => Station::Nose(FRAC_PI_2 * (1.0 - 2.0 * u)),
            Piece::Tail => Station::Tail(FRAC_PI_2 * (2.0 * u - 1.0)),
        }
    }
}
