// SPDX-License-Identifier: AGPL-3.0-or-later
//! The walls of a sheet part with its bends opened by a share
//! (docs/design/sheet-order.md, "Half open"): the strip of the neutral layer
//! keeps its length, so nothing jumps from flat to bent.

use super::*;

/// Below this turn the arc is told by its series.
const FLAT: f64 = 1e-4;

/// Where an arc of length 1 that turns by `a` ends: along and up.
fn arc_end(a: f64) -> (f64, f64) {
    if a.abs() < FLAT {
        return (1.0 - a * a / 6.0, a / 2.0);
    }
    (a.sin() / a, (1.0 - a.cos()) / a)
}

impl SheetPart {
    /// The plane of every wall when bend `i` is made by `shares[i]`, 0 flat to
    /// 1 as it is; bends without a share are made. The first wall stays.
    pub fn opened(&self, shares: &[f64]) -> Result<Vec<Plane>, SheetError> {
        self.validate()?;
        let mut planes: Vec<Plane> = self.walls.iter().map(|w| w.plane).collect();
        let mut placed = vec![false; planes.len()];
        placed[0] = true;
        // A wall that was split has bends made before its own.
        while let Some(i) = (0..self.bends.len())
            .find(|i| placed[self.bends[*i].parent] && !placed[self.bends[*i].child])
        {
            let b = &self.bends[i];
            let share = shares.get(i).copied().unwrap_or(1.0).clamp(0.0, 1.0);
            let was = self.bend_frame(i).child_plane();
            let now = self.opened_bend(b, &planes[b.parent], share);
            planes[b.child] = moved(&self.walls[b.child].plane, &was, &now);
            placed[b.child] = true;
        }
        Ok(planes)
    }

    /// What [`BendFrame::child_plane`] is with the parent on `plane` and the
    /// bend made by `share`.
    fn opened_bend(&self, b: &BendRecord, plane: &Plane, share: f64) -> Plane {
        let [pa, pb] = b.edge_points;
        let of = |v: DVec2| plane.x * v.x + plane.y * v.y;
        let (s, e, n) = (
            of(outward(pa, pb)),
            of((pb - pa).normalize()),
            plane.normal(),
        );
        let (turn, sgn) = (b.angle * share, b.side.sign());
        // The height of the neutral layer.
        let z = match b.side {
            BendSide::Positive => self.offset + b.thickness * (1.0 - b.k),
            BendSide::Negative => self.offset + b.thickness * b.k,
        };
        let (along, up) = arc_end(turn);
        let end = plane.point(pa, z) + (s * along + n * (sgn * up)) * b.allowance();
        let x = s * turn.cos() + n * (sgn * turn.sin());
        let normal = n * turn.cos() - s * (sgn * turn.sin());
        Plane {
            origin: end - normal * z,
            x,
            y: e,
        }
    }
}

/// `plane`, which goes with `was`, when that is `now`.
fn moved(plane: &Plane, was: &Plane, now: &Plane) -> Plane {
    let axes = |p: &Plane| [p.x, p.y, p.normal()];
    let (from, to) = (axes(was), axes(now));
    let turned = |v: DVec3| (0..3).map(|k| to[k] * v.dot(from[k])).sum::<DVec3>();
    Plane {
        origin: now.origin + turned(plane.origin - was.origin),
        x: turned(plane.x),
        y: turned(plane.y),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::Curve2;

    /// A plate 60 x 40, 2 thick, with a wall bent off its edge at R 4.
    fn bent(angle: f64, side: BendSide) -> SheetPart {
        let p = [(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)].map(DVec2::from);
        let sides: Vec<Curve2> = (0..4)
            .map(|i| Curve2::Line {
                a: p[i],
                b: p[(i + 1) % 4],
            })
            .collect();
        let params = SheetParams::new(2.0, 4.0).with_k_factor(KFactor::Din);
        let plate =
            plate_from_curves(&Plane::XY, &sides, 1e-9, &params, MaterialSide::Positive).unwrap();
        let edge = EdgeRef { wall: 0, edge: 1 };
        let spec = WallOnEdgeSpec::new(edge, 30.0, angle, side);
        wall_on_edge(&plate.part, &spec).unwrap().part
    }

    /// From the start to the end of the bend in the neutral layer.
    fn chord(part: &SheetPart, share: f64) -> f64 {
        let b = &part.bends[0];
        let z = match b.side {
            BendSide::Positive => part.offset + b.thickness * (1.0 - b.k),
            BendSide::Negative => part.offset + b.thickness * b.k,
        };
        let planes = part.opened(&[share]).unwrap();
        let outer = &part.walls[b.child].region.outer.points;
        let from = planes[0].point(b.edge_points[0], z);
        let ends = [b.child_edge, (b.child_edge + 1) % outer.len()];
        let far = ends.map(|i| planes[b.child].point(outer[i], z).distance(from));
        far[0].min(far[1])
    }

    /// T 2, R 4, 90 degrees by the DIN rule: at half the bend turns by 45
    /// about a radius of 9.602060 in the neutral layer.
    #[test]
    fn a_half_open_bend_keeps_its_length() {
        for side in [BendSide::Positive, BendSide::Negative] {
            let part = bent(PI / 2.0, side);
            assert!((part.bends[0].allowance() - 7.541440).abs() < 1e-6);
            assert!((chord(&part, 0.5) - 7.349099).abs() < 1e-6);
            assert!((chord(&part, 0.001) - 7.541440).abs() < 1e-5);
            assert!((chord(&part, 0.0) - 7.541440).abs() < 1e-6);
        }
    }

    #[test]
    fn made_it_is_the_part_and_open_it_is_level() {
        for side in [BendSide::Positive, BendSide::Negative] {
            let part = bent(2.0, side);
            let (own, made) = (&part.walls[1].plane, part.opened(&[1.0]).unwrap());
            assert!(own.origin.distance(made[1].origin) < 1e-9);
            assert!(own.x.distance(made[1].x) < 1e-12 && own.y.distance(made[1].y) < 1e-12);
            let flat = part.opened(&[0.0]).unwrap();
            assert!(flat[1].normal().distance(DVec3::Z) < 1e-12);
            assert!(flat[1].origin.z.abs() < 1e-9);
        }
    }
}
