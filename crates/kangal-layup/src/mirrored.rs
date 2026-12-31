// SPDX-License-Identifier: AGPL-3.0-or-later
//! The picture of plies in a plane (docs/design/composites.md, "A mirrored
//! layup"). What is turned round by a mirror: left and right, so contours run
//! the other way and an angle from a direction that is mirrored too changes its
//! sign. The order of the plies stays, counted from the skin.

use crate::area::{Area, Loop, Side};
use crate::rosette::{Rosette, Turns};
use crate::zones::LaidPly;
use kangal_kernel::transform::Transform;

impl Area {
    /// On the skin that `mirror` makes of its own.
    pub fn mirrored(&self, mirror: &Transform) -> Area {
        let side = |s: &Side| Side {
            points: s.points.iter().rev().map(|p| mirror.point(*p)).collect(),
        };
        // Inside is to the left again when it runs the other way.
        let ring = |l: &Loop| Loop {
            sides: l.sides.iter().rev().map(side).collect(),
        };
        Area::turned(self.loops.iter().map(ring).collect(), self.is_whole())
    }
}

impl LaidPly {
    pub fn mirrored(&self, mirror: &Transform) -> LaidPly {
        let mut layer = self.layer;
        // Not -0, which would be shown.
        layer.angle = 0.0 - layer.angle;
        LaidPly {
            layer,
            area: self.area.mirrored(mirror),
        }
    }
}

impl Rosette {
    /// Its zero at the picture of a place is the picture of its zero there.
    pub fn mirrored(&self, mirror: &Transform) -> Rosette {
        match self {
            Rosette::Direction(d) => Rosette::Direction(mirror.vector(*d)),
            Rosette::Along(pieces) => {
                let moved = pieces
                    .iter()
                    .map(|(c, ends)| (c.transformed(mirror), *ends));
                Rosette::Along(moved.collect())
            }
            // Round the other way.
            Rosette::Round { through, axis } => Rosette::Round {
                through: mirror.point(*through),
                axis: -mirror.vector(*axis),
            },
            Rosette::Radial { from, axis } => Rosette::Radial {
                from: mirror.point(*from),
                axis: axis.map(|a| mirror.vector(a)),
            },
            Rosette::Turned { base, table } => Rosette::Turned {
                base: Box::new(base.mirrored(mirror)),
                table: Turns(
                    (table.0.iter())
                        .map(|(at, by)| (mirror.point(*at), 0.0 - by))
                        .collect(),
                ),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_skins::{area, cylinder, skin, v};
    use glam::DVec3;
    use kangal_kernel::curve::{Curve, Line};
    use kangal_kernel::geom::Plane;

    fn tilted() -> Transform {
        let x = DVec3::new(1.0, 2.0, 0.5).normalize();
        Transform::mirror(&Plane {
            origin: v(-30.0, 5.0, 2.0),
            x,
            y: x.any_orthonormal_vector(),
        })
    }

    /// A ply at 30 degrees becomes one at -30 whose fibres are the picture of
    /// the first ones, whatever 0 degrees is measured by.
    #[test]
    fn angles_change_their_sign() {
        let (sheet, t) = (cylinder(50.0, 1.5, 100.0), tilted());
        let (own, other) = (skin(&sheet), skin(&sheet.transformed(&t)));
        let line = Line {
            origin: v(50.0, 0.0, 0.0),
            dir: v(0.0, 0.6, 0.8),
        };
        let round = Rosette::Round {
            through: v(20.0, 0.0, 0.0),
            axis: DVec3::Z,
        };
        let all = [
            Rosette::Direction(v(0.2, 0.1, 1.0)),
            Rosette::Along(vec![(Curve::Line(line), [0.0, 100.0])]),
            Rosette::Radial {
                from: v(0.0, 0.0, -10.0),
                axis: None,
            },
            Rosette::Turned {
                base: Box::new(round.clone()),
                table: Turns(vec![(v(50.0, 0.0, 0.0), 10.0), (v(0.0, 50.0, 90.0), 40.0)]),
            },
            round,
        ];
        for rosette in all {
            let picture = rosette.mirrored(&t);
            for at in [v(49.0, 9.0, 30.0), v(30.0, 40.0, 80.0)] {
                let here = own.at(at, None);
                let there = other.at(t.point(here.point), None);
                assert!(there.normal.distance(t.vector(here.normal)) < 1e-9);
                let wanted = t.vector(rosette.direction(&here, 30.0).unwrap());
                let got = picture.direction(&there, -30.0).unwrap();
                assert!(got.distance(wanted) < 1e-9, "{got} {wanted}");
            }
        }
    }

    #[test]
    fn inside_stays_inside() {
        let (sheet, t) = (cylinder(50.0, 1.5, 100.0), tilted());
        let (own, other) = (skin(&sheet), skin(&sheet.transformed(&t)));
        let at = |a: f64, z: f64| v(50.0 * f64::cos(a), 50.0 * f64::sin(a), z);
        let patch = area(
            &own,
            &[at(0.2, 10.0), at(1.0, 10.0), at(1.0, 60.0), at(0.2, 60.0)],
        );
        let picture = patch.mirrored(&t);
        for (p, inside) in [(at(0.6, 30.0), true), (at(1.2, 30.0), false)] {
            let spot = own.at(p, None);
            assert_eq!(patch.contains(spot.point, spot.normal), inside);
            let spot = other.at(t.point(p), None);
            assert_eq!(picture.contains(spot.point, spot.normal), inside);
        }
    }
}
