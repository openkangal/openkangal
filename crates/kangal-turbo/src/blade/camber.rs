// SPDX-License-Identifier: AGPL-3.0-or-later
//! The camber surface of a blade: between a line on the hub and a line on
//! the casing, turned about the axis as the blade angles ask.
//!
//! The angle `β` of a blade is measured from the meridional direction; along
//! a line of the flow path `dθ/dl = tan β / r`. It is integrated along three
//! lines (hub, mid-span, casing) and taken as a parabola of the span between
//! them, so twist, lean and sweep are all part of one smooth surface.

use super::course::Course;
use super::meridian::Meridian;
use crate::shaping::change::Change;
use glam::{DVec2, DVec3};

/// Cells of the table of the wrap angle, and how far it reaches past the
/// edges of the blade (the skin of a cut blade starts beyond the cut).
const CELLS: usize = 320;
const REACH: f64 = 0.6;

/// No blade angle beyond an edge is steeper than this, about 88 degrees.
const STEEPEST: f64 = 1.54;

/// The way along the blade, `m` between its edges. A little past them the
/// angle settles: the skin of a cut blade, laid out across the cut, still
/// goes on as it was.
fn settled(m: f64) -> f64 {
    const RUN: f64 = 0.05;
    let past = m - m.clamp(-0.05, 1.08);
    m - past + RUN * (past / RUN).tanh()
}

/// Blade angles of one line, signed: positive turns with +Z along the flow.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Angles {
    pub inlet: f64,
    pub outlet: f64,
}

/// How points of the hub and the casing are joined.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fibre {
    /// The angles hold on every line of the span.
    #[default]
    Free,
    /// Straight lines from the hub to the casing: the flank of a cutter
    /// follows them.
    Straight,
    /// Every section across the axis is radial: no bending from the
    /// centrifugal load. Only the inlet angle at the casing counts, and the
    /// blade ends radially.
    Radial,
}

/// How the sections of the span stand on each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stacking {
    /// Where along the blade the sections are lined up: 0 at the leading
    /// edge, 1 at the trailing edge.
    pub at: f64,
    /// Lean of that line from the radial direction (from the axis direction
    /// where the blade stands on a disc), positive with +Z.
    pub lean: f64,
}

/// The wrap angle along one line of the span, by cubic pieces.
#[derive(Clone, Debug)]
struct Wrap {
    /// Angle and slope at the nodes from `-REACH` to `1 + REACH`.
    nodes: Vec<[f64; 2]>,
}

impl Wrap {
    /// Integrates `slope(m)` with 0 at `zero`.
    fn integrate(slope: impl Fn(f64) -> f64, zero: f64) -> Wrap {
        let h = (1.0 + 2.0 * REACH) / CELLS as f64;
        let m = |k: usize| -REACH + h * k as f64;
        let mut nodes = vec![[0.0, slope(m(0))]];
        for k in 0..CELLS {
            // Three-point Gauss: exact to the fifth power.
            let mid = m(k) + h / 2.0;
            let d = h / 2.0 * 0.6f64.sqrt();
            let area = h / 18.0 * (5.0 * slope(mid - d) + 8.0 * slope(mid) + 5.0 * slope(mid + d));
            nodes.push([nodes[k][0] + area, slope(m(k + 1))]);
        }
        let mut w = Wrap { nodes };
        let shift = w.at(zero)[0];
        w.nodes.iter_mut().for_each(|n| n[0] -= shift);
        w
    }

    /// Angle and slope at `m`.
    fn at(&self, m: f64) -> [f64; 2] {
        let h = (1.0 + 2.0 * REACH) / CELLS as f64;
        let x = (m + REACH) / h;
        let k = (x.floor().max(0.0) as usize).min(CELLS - 1);
        let ([a, da], [b, db]) = (self.nodes[k], self.nodes[k + 1]);
        let t = x - k as f64;
        if !(0.0..=1.0).contains(&t) {
            let (end, d) = if t < 0.0 { (a, da) } else { (b, db) };
            return [end + d * h * if t < 0.0 { t } else { t - 1.0 }, d];
        }
        let (da, db) = (da * h, db * h);
        let c2 = 3.0 * (b - a) - 2.0 * da - db;
        let c3 = 2.0 * (a - b) + da + db;
        [
            a + t * (da + t * (c2 + t * c3)),
            (da + t * (2.0 * c2 + 3.0 * t * c3)) / h,
        ]
    }
}

#[derive(Clone, Debug)]
enum Turn {
    /// Hub, mid-span and casing.
    Lines(Box<[Wrap; 3]>),
    /// The angle as a function of z alone.
    Height { top: f64, bottom: f64, slope: f64 },
}

/// The camber surface, `m` along the flow (0 at the leading, 1 at the
/// trailing edge) and `s` across the span (0 on the hub, 1 on the casing).
#[derive(Clone, Debug)]
pub struct Camber {
    hub: (Meridian, [f64; 2]),
    casing: (Meridian, [f64; 2]),
    turn: Turn,
    /// Turn of the casing against the hub, from the lean.
    lean: f64,
    straight: bool,
    /// The blade starts this far along the full one it was made from.
    from: f64,
}

/// What [`Camber::new`] needs.
#[derive(Clone, Debug)]
pub struct CamberSpec {
    /// The hub and the parameters of the leading and trailing edge on it.
    pub hub: (Meridian, [f64; 2]),
    pub casing: (Meridian, [f64; 2]),
    /// At the hub, at mid-span and at the casing.
    pub angles: [Angles; 3],
    /// How each of them runs from edge to edge.
    pub courses: [Course; 3],
    /// By hand along the same three lines, rad.
    pub changes: [Option<Change>; 3],
    pub fibre: Fibre,
    pub stacking: Stacking,
}

/// A point of the surface and its derivatives along `m` and `s`.
#[derive(Clone, Copy, Debug)]
pub struct Jet {
    pub p: DVec3,
    pub dm: DVec3,
    pub ds: DVec3,
}

/// A point `(r, z)` turned by `angle` about the axis.
pub fn turned(q: DVec2, angle: f64) -> DVec3 {
    let (s, c) = angle.sin_cos();
    DVec3::new(q.x * c, q.x * s, q.y)
}

fn around(angle: f64) -> DVec3 {
    let (s, c) = angle.sin_cos();
    DVec3::new(-s, c, 0.0)
}

pub(super) fn local((line, [t0, t1]): &(Meridian, [f64; 2]), m: f64) -> [DVec2; 2] {
    let [p, d, _] = line.at(t0 + (t1 - t0) * m);
    [p, d * (t1 - t0)]
}

impl Camber {
    pub fn new(spec: CamberSpec) -> Camber {
        let CamberSpec {
            hub,
            casing,
            angles,
            courses,
            changes,
            fibre,
            stacking,
        } = spec;
        let line = |m: f64, s: f64| {
            let ([a, da], [b, db]) = (local(&hub, m), local(&casing, m));
            [a.lerp(b, s), da.lerp(db, s)]
        };
        let turn = if fibre == Fibre::Radial {
            let tip = local(&casing, 0.0)[0];
            let top = tip.y.max(local(&hub, 0.0)[0].y);
            Turn::Height {
                top,
                bottom: local(&casing, 1.0)[0].y,
                slope: angles[2].inlet.tan() / tip.x,
            }
        } else {
            let wrap = |k: usize| {
                let s = 0.5 * k as f64;
                let a = angles[k];
                Wrap::integrate(
                    |m| {
                        let w = settled(m);
                        let [q, d] = line(m, s);
                        let by = changes[k].as_ref().map_or(0.0, |c| c.at(w));
                        let angle = courses[k].angle(a, w) + by;
                        angle.clamp(-STEEPEST, STEEPEST).tan() * d.length() / q.x
                    },
                    stacking.at,
                )
            };
            Turn::Lines(Box::new([wrap(0), wrap(1), wrap(2)]))
        };
        let ([a, _], [b, _]) = (local(&hub, stacking.at), local(&casing, stacking.at));
        let lean = stacking.lean.tan() * a.distance(b) / (0.5 * (a.x + b.x));
        Camber {
            hub,
            casing,
            turn,
            lean,
            straight: fibre == Fibre::Straight,
            from: 0.0,
        }
    }

    /// How far along the full blade this one starts.
    pub fn start(&self) -> f64 {
        self.from
    }

    /// The way along the full blade and the angle at the hub, half way and
    /// at the casing beside the parameter `t` of both lines.
    pub fn across(&self, t: f64) -> [[f64; 2]; 3] {
        let along = |[t0, t1]: [f64; 2]| (t - t0) / (t1 - t0);
        let (a, b) = (along(self.hub.1), along(self.casing.1));
        [(a, 0.0), (0.5 * (a + b), 0.5), (b, 1.0)].map(|(m, s)| [m, self.angle(m, s)[0]])
    }

    /// How far the full blade runs round the axis at the hub, half way and
    /// at the casing.
    pub fn wrap(&self) -> [f64; 3] {
        [0.0, 0.5, 1.0].map(|s| self.angle(1.0, s)[0] - self.angle(0.0, s)[0])
    }

    /// The lean of the line from hub to casing at `m` of the full blade from
    /// their shortest way, positive with +Z.
    pub fn lean_at(&self, m: f64) -> f64 {
        let (a, b) = (local(&self.hub, m)[0], local(&self.casing, m)[0]);
        let turn = self.angle(m, 1.0)[0] - self.angle(m, 0.0)[0];
        (0.5 * (a.x + b.x) * turn).atan2(a.distance(b))
    }

    /// The camber of a splitter: this one from `start` on.
    pub fn starting_at(&self, start: f64) -> Camber {
        Camber {
            from: self.from + (1.0 - self.from) * start,
            ..self.clone()
        }
    }

    /// The wrap angle on the line `s` and its derivatives along `m`, `s`.
    fn angle(&self, m: f64, s: f64) -> [f64; 3] {
        let base = self.lean * s;
        match &self.turn {
            Turn::Lines(w) => {
                let [a, b, c] = [w[0].at(m), w[1].at(m), w[2].at(m)];
                let n = [
                    (1.0 - s) * (1.0 - 2.0 * s),
                    4.0 * s * (1.0 - s),
                    s * (2.0 * s - 1.0),
                ];
                let d = [4.0 * s - 3.0, 4.0 - 8.0 * s, 4.0 * s - 1.0];
                let sum = |k: usize, w: [f64; 3]| w[0] * a[k] + w[1] * b[k] + w[2] * c[k];
                [base + sum(0, n), sum(1, n), self.lean + sum(0, d)]
            }
            Turn::Height { top, bottom, slope } => {
                let ([a, da], [b, db]) = (local(&self.hub, m), local(&self.casing, m));
                let (z, zm, zs) = (a.lerp(b, s).y, da.lerp(db, s).y, b.y - a.y);
                let depth = top - bottom;
                let left = ((z - bottom) / depth).max(0.0);
                // The slope dies away as the cube of the way to the outlet.
                let angle = slope * depth / 4.0 * (1.0 - left.powi(4));
                let dz = -slope * left.powi(3);
                [base + angle, dz * zm, dz * zs + self.lean]
            }
        }
    }

    /// The way along the full blade and the angle about the axis on the hub
    /// (`s` = 0) or the casing (1) where its line has the parameter `t`.
    pub fn on_wall(&self, s: f64, t: f64) -> [f64; 2] {
        let [t0, t1] = if s < 0.5 { self.hub.1 } else { self.casing.1 };
        let m = (t - t0) / (t1 - t0);
        [m, self.angle(m, s)[0]]
    }

    pub fn at(&self, m: f64, s: f64) -> Jet {
        let part = 1.0 - self.from;
        let j = self.full(self.from + part * m, s);
        Jet {
            dm: j.dm * part,
            ..j
        }
    }

    /// The point of the full blade.
    fn full(&self, m: f64, s: f64) -> Jet {
        let ([a, da], [b, db]) = (local(&self.hub, m), local(&self.casing, m));
        if self.straight {
            let ([ta, tam, _], [tb, tbm, _]) = (self.angle(m, 0.0), self.angle(m, 1.0));
            let (pa, pb) = (turned(a, ta), turned(b, tb));
            let along = |d: DVec2, q: DVec2, t: f64, tm: f64| turned(d, t) + around(t) * (q.x * tm);
            return Jet {
                p: pa.lerp(pb, s),
                dm: along(da, a, ta, tam).lerp(along(db, b, tb, tbm), s),
                ds: pb - pa,
            };
        }
        let (q, dq) = (a.lerp(b, s), da.lerp(db, s));
        let [t, tm, ts] = self.angle(m, s);
        Jet {
            p: turned(q, t),
            dm: turned(dq, t) + around(t) * (q.x * tm),
            ds: turned(b - a, t) + around(t) * (q.x * ts),
        }
    }

    /// The blade angle (from the meridional direction) at a point.
    pub fn blade_angle(&self, m: f64, s: f64) -> f64 {
        let j = self.at(m, s);
        let r = j.p.truncate().length();
        let e = DVec3::new(-j.p.y / r, j.p.x / r, 0.0);
        let across = j.dm.dot(e);
        across.atan2((j.dm - e * across).length())
    }
}
