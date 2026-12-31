// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wall of the flow path (a surface of revolution) and where the skin of
//! a blade meets it: directly, or over a fillet, the arc of a ball that
//! touches both.

use super::meridian::Meridian;
use super::skin::{Skin, Station};
use glam::{DVec2, DVec3};

const STEPS: usize = 40;

#[derive(Clone, Debug)]
pub struct Wall {
    pub line: Meridian,
    /// +1 when the passage lies on the left of the line, seen along its
    /// run in `(r, z)`; -1 on the right.
    pub side: f64,
    /// Radius of the fillet, 0 for none.
    pub fillet: f64,
}

/// Where a station of the skin stands on a wall.
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    /// The span at which the skin leaves the fillet (or the wall).
    pub s: f64,
    /// Parameter of the wall's line at the foot.
    pub t: f64,
    pub foot: DVec3,
    pub on_blade: DVec3,
    pub centre: DVec3,
}

impl Wall {
    /// Distance into the passage and the parameter of the closest point.
    fn distance(&self, q: DVec2, near: f64) -> (f64, f64) {
        let t = self.line.closest_from(q, near);
        let [p, d, _] = self.line.at(t);
        (d.normalize_or_zero().perp_dot(q - p) * self.side, t)
    }

    fn meridian(p: DVec3) -> DVec2 {
        DVec2::new(p.truncate().length(), p.z)
    }

    /// The contact at a station, searched from the span `s` and the
    /// parameter `t` of a neighbour. `None`: the ball fits nowhere.
    pub fn contact(&self, skin: &Skin, at: Station, s: f64, t: f64) -> Option<Contact> {
        let mut near = t;
        let mut gap = |s: f64| {
            let (on_blade, centre) = if self.fillet > 0.0 {
                let (p, n) = skin.point_and_normal(at, s);
                (p, p + n * self.fillet)
            } else {
                let p = skin.point(at, s);
                (p, p)
            };
            let (d, t) = self.distance(Self::meridian(centre), near);
            near = t;
            (d - self.fillet, on_blade, centre, t)
        };
        // Secant steps: the gap is nearly linear in the span.
        let (mut s0, mut s1) = (s, s + 1e-3);
        let mut g0 = gap(s0).0;
        let mut last = gap(s1);
        for _ in 0..STEPS {
            let slope = (last.0 - g0) / (s1 - s0);
            if !slope.is_finite() || slope == 0.0 {
                break;
            }
            let step = (last.0 / slope).clamp(-0.25, 0.25);
            (s0, g0) = (s1, last.0);
            s1 -= step;
            last = gap(s1);
            if last.0.abs() < 1e-9 || step.abs() < 1e-14 {
                break;
            }
        }
        let (g, on_blade, centre, t) = last;
        if g.abs() > 1e-8 || !(-0.5..=1.5).contains(&s1) {
            return None;
        }
        let q = self.line.point(t);
        let c = centre.truncate();
        let foot = (c * (q.x / c.length())).extend(q.y);
        Some(Contact {
            s: s1,
            t,
            foot,
            on_blade,
            centre,
        })
    }
}

impl Contact {
    /// The point at `f` of the fillet's arc, 0 on the wall and 1 on the
    /// blade.
    pub fn arc(&self, f: f64) -> DVec3 {
        if f <= 0.0 {
            return self.foot;
        }
        if f >= 1.0 {
            return self.on_blade;
        }
        let (a, b) = (self.foot - self.centre, self.on_blade - self.centre);
        let angle = a.angle_between(b);
        let s = angle.sin();
        if s < 1e-9 {
            return self.foot.lerp(self.on_blade, f);
        }
        self.centre + (a * ((1.0 - f) * angle).sin() + b * (f * angle).sin()) / s
    }
}
