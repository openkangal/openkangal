// SPDX-License-Identifier: AGPL-3.0-or-later
//! The frame of a bend: its axis and the points of its cross-section.

use super::*;
use crate::profile::circle_points;

impl BendFrame {
    pub(super) fn new(parent: &Wall, b: &BendRecord, offset: f64) -> BendFrame {
        let [pa, pb] = b.edge_points;
        let o = outward(pa, pb);
        let e2 = (pb - pa).normalize();
        let plane = &parent.plane;
        let sgn = b.side.sign();
        let zi = match b.side {
            BendSide::Positive => offset + b.thickness,
            BendSide::Negative => offset,
        };
        BendFrame {
            origin: plane.point(pa, 0.0),
            s: plane.x * o.x + plane.y * o.y,
            n: plane.normal(),
            e: plane.x * e2.x + plane.y * e2.y,
            za: zi + sgn * b.radius,
            sgn,
            radius: b.radius,
            thickness: b.thickness,
            angle: b.angle,
            offset,
            length: pa.distance(pb),
        }
    }

    /// The point at turn `phi`, distance `r` from the axis, `t` along it.
    pub(super) fn point(&self, phi: f64, r: f64, t: f64) -> DVec3 {
        self.origin
            + self.e * t
            + self.s * (r * phi.sin())
            + self.n * (self.za - self.sgn * r * phi.cos())
    }

    /// `(phi, r, t)` of a point.
    pub(super) fn locate(&self, p: DVec3) -> (f64, f64, f64) {
        let d = p - self.origin;
        let (s, z, t) = (d.dot(self.s), d.dot(self.n) - self.za, d.dot(self.e));
        let r = s.hypot(z);
        let mut phi = s.atan2(-self.sgn * z);
        // A bend may turn past 180 degrees.
        if phi < -0.01 && self.angle > PI - 0.01 {
            phi += 2.0 * PI;
        }
        (phi, r, t)
    }

    /// The distance from the axis of the fibre at height `z` of the
    /// support (heights continue unchanged through the bend into the new
    /// wall).
    pub(super) fn r_of_z(&self, z: f64) -> f64 {
        if self.sgn > 0.0 {
            self.radius + (self.offset + self.thickness - z)
        } else {
            self.radius + (z - self.offset)
        }
    }

    pub(super) fn z_of_r(&self, r: f64) -> f64 {
        if self.sgn > 0.0 {
            self.offset + self.thickness - (r - self.radius)
        } else {
            self.offset + (r - self.radius)
        }
    }

    /// The bend body: its annular-sector section swept along the edge.
    pub(super) fn solid(&self) -> Solid {
        let (r0, r1, th) = (self.radius, self.radius + self.thickness, self.angle);
        // Section coordinates (z, s) in a plane whose normal is the edge.
        let plane = Plane {
            origin: self.origin,
            x: self.n,
            y: self.s,
        };
        // A closed ring has no ends.
        if th >= 2.0 * PI - 1e-9 {
            let center = DVec2::new(self.za, 0.0);
            let round = |radius: f64| Loop {
                points: circle_points(center, radius),
                kind: LoopKind::Circle { center, radius },
                src: vec![0],
                segs: Vec::new(),
            };
            let region = Region {
                outer: round(r1),
                holes: vec![round(r0)],
            };
            return prism(&plane, &[region], 0.0, self.length).0;
        }
        let at = |phi: f64, r: f64| DVec2::new(self.za - self.sgn * r * phi.cos(), r * phi.sin());
        let center = DVec2::new(self.za, 0.0);
        // Growing `phi` runs counter-clockwise in (z, s) when sgn < 0.
        let up = self.sgn < 0.0;
        let ring = Loop {
            points: vec![at(0.0, r0), at(0.0, r1), at(th, r1), at(th, r0)],
            kind: LoopKind::Chain,
            src: vec![0, 1, 2, 3],
            segs: vec![
                Seg::Line,
                Seg::Arc {
                    center,
                    radius: r1,
                    ccw: up,
                },
                Seg::Line,
                Seg::Arc {
                    center,
                    radius: r0,
                    ccw: !up,
                },
            ],
        };
        let ring = if ring.exact_area() < 0.0 {
            ring.reversed()
        } else {
            ring
        };
        let region = Region {
            outer: ring,
            holes: Vec::new(),
        };
        prism(&plane, &[region], 0.0, self.length).0
    }

    /// The plane of the wall the bend makes: the support's plane turned
    /// about the axis with the sheet. Its `x` runs away from the bend, its
    /// `y` along the edge.
    pub(super) fn child_plane(&self) -> Plane {
        let r = self.r_of_z(0.0);
        let th = self.angle;
        Plane {
            origin: self.point(th, r, 0.0),
            x: self.s * th.cos() + self.n * (self.sgn * th.sin()),
            y: self.e,
        }
    }
}
