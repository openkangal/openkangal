// SPDX-License-Identifier: AGPL-3.0-or-later
//! Constraints that place by what the faces mean together (docs/design/
//! quick-joining.md): the middle of two faces, a frame on a frame, and seats
//! of cones and balls.

use crate::asm_constraint::{v3, ConstraintKind, Element, Orientation};
use crate::asm_relations::relations;
use glam::DVec3;
use kangal_kernel::surface::Cone;
use kangal_solve::rigid::Relation;

/// Half angles this near are the same (0.01 degree).
const SAME_ANGLE: f64 = 0.01 * std::f64::consts::PI / 180.0;
/// Normals this near to one another look the same way.
const SAME_WAY: f64 = 1e-3;

/// The cone of a face as an element: its tip, the way it opens, and between
/// which distances from the tip the face lies (`points` of it).
pub fn cone(c: &Cone, points: impl Iterator<Item = DVec3>) -> Option<Element> {
    let z = c.frame.z.try_normalize()?;
    let dir = if c.half_angle < 0.0 { -z } else { z };
    let tip = c.frame.origin + z * c.apex_v();
    let reach = points.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], p| {
        let along = (p - tip).dot(dir);
        [lo.min(along), hi.max(along)]
    });
    let reach = match reach[0] <= reach[1] {
        true => reach,
        false => [0.0, f64::INFINITY],
    };
    Some(Element::Cone {
        tip,
        dir,
        half_angle: c.half_angle.abs(),
        reach,
    })
}

/// The plane in the middle of two: as far from one as from the other, on
/// the side between them. For a wedge it halves the angle.
pub fn middle(a: &Element, b: &Element) -> Option<Element> {
    let plane = |e: &Element| match *e {
        Element::Plane { origin, normal } => Some((origin, normal.try_normalize()?)),
        _ => None,
    };
    let ((oa, na), (ob, nb)) = (plane(a)?, plane(b)?);
    let (da, db) = (na.dot(oa), nb.dot(ob));
    let (mut n, mut d) = (na - nb, da - db);
    // Both look the same way: one is turned round.
    if n.length() < SAME_WAY {
        (n, d) = (na + nb, da + db);
    }
    let size = n.length();
    let (normal, d) = (n / size, d / size);
    let between = (oa + ob) / 2.0;
    Some(Element::Plane {
        origin: between + normal * (d - normal.dot(between)),
        normal,
    })
}

/// The sides of a Middle as they are stored (the first element, the two
/// faces of the other component, and if there is one the other face of the
/// first), made into the two elements that meet.
pub(crate) fn middle_sides(
    sides: &[(usize, Element)],
) -> Result<Vec<(usize, Element)>, &'static str> {
    let (a, b1, b2) = match sides {
        [a, b1, b2] | [a, b1, b2, _] => (a, b1, b2),
        _ => return Err("asm_broken_element"),
    };
    let halved = |p: &(usize, Element), q: &(usize, Element)| {
        if p.0 != q.0 {
            return Err("err_asm_middle_two");
        }
        let m = middle(&p.1, &q.1).ok_or("err_asm_middle_types")?;
        Ok((p.0, m))
    };
    let first = match sides.get(3) {
        Some(other) => halved(a, other)?,
        None => *a,
    };
    Ok(vec![first, halved(b1, b2)?])
}

/// The relations of a Middle between element `a` and the plane `b` halfway.
pub(crate) fn on_middle(
    orientation: Orientation,
    (ba, a): (usize, Element),
    (bb, b): (usize, Element),
) -> Result<Vec<Relation>, &'static str> {
    if !matches!(b, Element::Plane { .. }) || matches!(a, Element::Frame { .. }) {
        return Err("err_asm_middle_types");
    }
    let kind = ConstraintKind::Coincidence { orientation };
    relations(&kind, None, ba, a, bb, b).map_err(|_| "err_asm_middle_types")
}

/// The relations that put frame `a` on frame `b`: origin on origin, z along
/// z, and x along x by a turn that has a sign, so that it cannot end half a
/// turn off. Seven equations of rank six.
pub(crate) fn on_frame(
    (ba, a): (usize, Element),
    (bb, b): (usize, Element),
) -> Result<Vec<Relation>, &'static str> {
    let (
        Element::Frame {
            origin: oa,
            x: xa,
            z: za,
        },
        Element::Frame {
            origin: ob,
            x: xb,
            z: zb,
        },
    ) = (a, b)
    else {
        return Err("err_asm_frame_types");
    };
    Ok(vec![
        Relation::PointPoint {
            a: (ba, v3(oa)),
            b: (bb, v3(ob)),
        },
        Relation::Parallel {
            a: (ba, v3(za)),
            b: (bb, v3(zb)),
            sign: Some(1.0),
        },
        Relation::Turned {
            a: (ba, v3(xa)),
            b: (bb, v3(xb)),
            axis: v3(zb),
            angle: 0.0,
        },
    ])
}

/// A cone in a cone or a ball in a cone. `None`: the elements are no such
/// pair.
pub(crate) fn seat(
    (ba, a): (usize, Element),
    (bb, b): (usize, Element),
) -> Option<Result<Vec<Relation>, &'static str>> {
    use Element::{Cone as C, Sphere as S};
    Some(match (a, b) {
        (
            C {
                tip: ta,
                dir: da,
                half_angle: ha,
                reach: ra,
            },
            C {
                tip: tb,
                dir: db,
                half_angle: hb,
                reach: rb,
            },
        ) => {
            // Cones of one angle meet where their radii are equal: tip on
            // tip. The faces must then lie over one another.
            if (ha - hb).abs() > SAME_ANGLE {
                Err("err_asm_seat_angle")
            } else if ra[0].max(rb[0]) >= ra[1].min(rb[1]) {
                Err("err_asm_seat_reach")
            } else {
                Ok(vec![
                    Relation::Parallel {
                        a: (ba, v3(da)),
                        b: (bb, v3(db)),
                        sign: Some(1.0),
                    },
                    Relation::PointPoint {
                        a: (ba, v3(ta)),
                        b: (bb, v3(tb)),
                    },
                ])
            }
        }
        (S { center, radius }, c @ C { .. }) => {
            ball(&c, radius).map(|at| vec![ball_at((ba, center), (bb, at))])
        }
        (c @ C { .. }, S { center, radius }) => {
            ball(&c, radius).map(|at| vec![ball_at((bb, center), (ba, at))])
        }
        _ => return None,
    })
}

fn ball_at(center: (usize, DVec3), at: (usize, DVec3)) -> Relation {
    Relation::PointPoint {
        a: (center.0, v3(center.1)),
        b: (at.0, v3(at.1)),
    }
}

/// Where the centre of a ball of `radius` lies in a cone. The ring they
/// touch at must lie on the face.
fn ball(cone: &Element, radius: f64) -> Result<DVec3, &'static str> {
    let Element::Cone {
        tip,
        dir,
        half_angle,
        reach,
    } = *cone
    else {
        return Err("err_asm_contact_types");
    };
    let (sin, cos) = half_angle.sin_cos();
    let ring = radius * cos * cos / sin;
    if ring < reach[0] - 1e-9 || ring > reach[1] + 1e-9 {
        return Err("err_asm_seat_reach");
    }
    Ok(tip + dir * (radius / sin))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asm_constraint::{options, pose_of, transform_of};
    use kangal_kernel::transform::Transform;
    use kangal_solve::rigid::{Pose, Rigid};

    fn plane(origin: DVec3, normal: DVec3) -> Element {
        Element::Plane { origin, normal }
    }

    /// Solves `list` with body 0 free and body 1 fixed; the free one's place
    /// and the freedom it keeps.
    fn solved(start: &Transform, list: Vec<Relation>) -> (Transform, usize) {
        let mut s = Rigid::new();
        s.body(pose_of(start), false);
        s.body(Pose::IDENTITY, true);
        list.into_iter().for_each(|r| s.relate(r, 0));
        let report = s.solve(&options());
        assert!(report.converged, "{report:?}");
        (transform_of(&s.bodies[0].pose), report.dof[0])
    }

    /// A tongue of 18 with one side at 0 in slots of 20 and 24.
    #[test]
    fn a_tongue_stays_in_the_middle_of_its_slot() {
        let tongue = [
            plane(DVec3::ZERO, DVec3::NEG_X),
            plane(DVec3::X * 18.0, DVec3::X),
        ];
        for (width, moved) in [(20.0, 1.0), (24.0, 3.0)] {
            let slot = [
                plane(DVec3::ZERO, DVec3::X),
                plane(DVec3::X * width, DVec3::NEG_X),
            ];
            let sides = [(0, tongue[0]), (1, slot[0]), (1, slot[1]), (0, tongue[1])];
            let two = middle_sides(&sides).unwrap();
            let list = on_middle(Orientation::Undefined, two[0], two[1]).unwrap();
            let (at, dof) = solved(&Transform::identity(), list);
            assert!(
                (at.translation - DVec3::X * moved).length() < 1e-9,
                "{at:?}"
            );
            assert_eq!(dof, 3);
        }
    }

    #[test]
    fn the_middle_of_a_wedge_is_as_far_from_both() {
        let tilt = DVec3::new(-(0.2f64.cos()), 0.2f64.sin(), 0.0);
        let (a, b) = (plane(DVec3::ZERO, DVec3::X), plane(DVec3::X * 20.0, tilt));
        let Some(Element::Plane { origin, normal }) = middle(&a, &b) else {
            panic!("a plane")
        };
        for step in [0.0, 7.0, -30.0] {
            let p = origin + normal.cross(DVec3::Z) * step;
            let (da, db) = (p.dot(DVec3::X), (p - DVec3::X * 20.0).dot(tilt));
            assert!((da - db).abs() < 1e-9, "{da} {db}");
        }
        // Two faces that look the same way.
        let (a, b) = (
            plane(DVec3::ZERO, DVec3::X),
            plane(DVec3::X * 8.0, DVec3::X),
        );
        let Some(Element::Plane { origin, .. }) = middle(&a, &b) else {
            panic!("a plane")
        };
        assert!((origin.x - 4.0).abs() < 1e-12);
    }

    #[test]
    fn a_frame_on_a_frame_leaves_nothing_free_and_never_ends_turned() {
        let frame = Element::Frame {
            origin: DVec3::new(5.0, 0.0, 3.0),
            x: DVec3::X,
            z: DVec3::Z,
        };
        let to = Element::Frame {
            origin: DVec3::new(100.0, 50.0, 20.0),
            x: DVec3::Y,
            z: DVec3::X,
        };
        let half = Transform::rotation(DVec3::ZERO, DVec3::Z, 3.1).unwrap();
        let over = Transform::rotation(DVec3::ZERO, DVec3::Y, 2.0).unwrap();
        for start in [Transform::identity(), half, over, over.then(&half)] {
            let (at, dof) = solved(&start, on_frame((0, frame), (1, to)).unwrap());
            assert_eq!(dof, 0);
            assert!(
                at.point(DVec3::new(5.0, 0.0, 3.0))
                    .distance(DVec3::new(100.0, 50.0, 20.0))
                    < 1e-8
            );
            assert!(at.direction(DVec3::X).dot(DVec3::Y) > 1.0 - 1e-9);
            assert!(at.direction(DVec3::Z).dot(DVec3::X) > 1.0 - 1e-9);
        }
    }

    fn cone_of(radius: f64, half_angle: f64, reach: [f64; 2]) -> Element {
        // Its circle of `radius` lies in the plane z = 0; it opens along z.
        Element::Cone {
            tip: DVec3::NEG_Z * (radius / half_angle.tan()),
            dir: DVec3::Z,
            half_angle,
            reach,
        }
    }

    /// Taper 1:10: a seat 0.05 larger in diameter lets it in by 0.5.
    #[test]
    fn a_taper_goes_in_until_the_radii_meet() {
        let half = 0.05f64.atan();
        let (plug, seat_) = (
            cone_of(10.0, half, [100.0, 220.0]),
            cone_of(10.025, half, [100.0, 220.0]),
        );
        let list = seat((0, plug), (1, seat_)).unwrap().unwrap();
        let (at, dof) = solved(&Transform::identity(), list);
        assert!(
            (at.translation - DVec3::NEG_Z * 0.5).length() < 1e-7,
            "{at:?}"
        );
        assert_eq!(dof, 1, "it still turns");
        let other = cone_of(10.0, half + 0.01, [100.0, 220.0]);
        assert_eq!(seat((0, plug), (1, other)), Some(Err("err_asm_seat_angle")));
    }

    /// A ball of 12 in a cone of 90 degrees.
    #[test]
    fn a_ball_rests_in_a_cone() {
        let c = |reach| Element::Cone {
            tip: DVec3::ZERO,
            dir: DVec3::Z,
            half_angle: std::f64::consts::FRAC_PI_4,
            reach,
        };
        let at = ball(&c([0.0, 10.0]), 6.0).unwrap();
        assert!((at.z - 8.485_281_374).abs() < 1e-8);
        // The ring has a diameter of 8.485281: 4.242641 from the tip.
        assert!(ball(&c([0.0, 4.25]), 6.0).is_ok());
        assert_eq!(ball(&c([0.0, 4.24]), 6.0), Err("err_asm_seat_reach"));
    }

    #[test]
    fn a_cone_face_opens_the_way_its_radius_grows() {
        let c = Cone {
            frame: kangal_kernel::geom::Frame {
                origin: DVec3::Z * 5.0,
                x: DVec3::X,
                y: DVec3::Y,
                z: DVec3::Z,
            },
            radius: 3.0,
            half_angle: -std::f64::consts::FRAC_PI_4,
        };
        let points = [DVec3::new(3.0, 0.0, 5.0), DVec3::new(1.0, 0.0, 7.0)];
        let Some(Element::Cone {
            tip, dir, reach, ..
        }) = cone(&c, points.into_iter())
        else {
            panic!("a cone")
        };
        assert!((tip - DVec3::Z * 8.0).length() < 1e-12);
        assert_eq!(dir, DVec3::NEG_Z);
        assert!((reach[0] - 1.0).abs() < 1e-12 && (reach[1] - 3.0).abs() < 1e-12);
    }
}
