// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moves an imported mesh so that its datums lie on the axes and planes of the
//! part (docs/design/mesh-fit.md, *Align*).

use crate::doc::{Document, FeatureId, FeatureKind};
use crate::reference::{LineDef, PlaneDef, PointDef};
use crate::transformation::Geometry;
use glam::{DMat3, DVec3};
use kangal_kernel::transform::Transform;

/// The ways of the part a datum can be turned to, as the dialog lists them.
pub const WAYS: [DVec3; 6] = [
    DVec3::X,
    DVec3::Y,
    DVec3::Z,
    DVec3::NEG_X,
    DVec3::NEG_Y,
    DVec3::NEG_Z,
];

/// The sine of 5 degrees: a second datum nearer to the first than this gives no
/// turn about it. Datums fitted to a scan stand 0.001 to 0.002 rad off their
/// true directions (a bore 8 high with noise of 0.1: 0.0014), and the turn is
/// off by that over the sine: a degree here, any angle at all near 0.
const LEAST_ACROSS: f64 = 0.087;

fn direction(g: &Geometry) -> Option<DVec3> {
    match g {
        Geometry::Plane(p) => Some(p.normal()),
        Geometry::Line { dir, .. } | Geometry::Axis { dir, .. } => dir.try_normalize(),
        _ => None,
    }
}

/// The motion that turns the first datum along `ways[0]`, the second as near to
/// `ways[1]` as that allows, and then brings the datums in their order onto the
/// part's origin: a plane fixes the place along its normal, a line the two
/// across it, a point all three; what one fixed the next leaves.
pub fn motion(datums: [Option<Geometry>; 3], ways: [DVec3; 2]) -> Result<Transform, &'static str> {
    let main = datums[0].as_ref().ok_or("err_align_missing")?;
    let from = direction(main).ok_or("err_align_direction")?;
    let to = ways[0];
    let first = if from.dot(to) < -1.0 + 1e-12 {
        // Half a turn about any axis across.
        let across = to.any_orthonormal_vector();
        DMat3::from_axis_angle(across, std::f64::consts::PI)
    } else {
        DMat3::from_quat(glam::DQuat::from_rotation_arc(from, to))
    };
    let mut turn = first;
    if let Some(second) = datums[1].as_ref().and_then(direction) {
        let flat = |v: DVec3| (v - v.dot(to) * to).try_normalize();
        let want = flat(ways[1]).ok_or("err_align_same_way")?;
        let has = first * second;
        if has.cross(to).length() < LEAST_ACROSS {
            return Err("err_align_parallel");
        }
        let has = flat(has).ok_or("err_align_parallel")?;
        let angle = has.cross(want).dot(to).atan2(has.dot(want));
        turn = DMat3::from_axis_angle(to, angle) * first;
    }
    // Which of X, Y, Z are fixed, and the way there.
    let mut fixed = [false; 3];
    let mut by = DVec3::ZERO;
    for datum in datums.iter().flatten() {
        let (at, along) = match datum {
            Geometry::Plane(p) => (p.origin, Some((p.normal(), true))),
            Geometry::Line { origin, dir } | Geometry::Axis { origin, dir } => {
                (*origin, Some((*dir, false)))
            }
            Geometry::Point(p) => (*p, None),
            Geometry::Other => return Err("err_align_datum"),
        };
        // Where the datums before it brought it already: one that stands askew
        // is met there, not where the scan happened to lie.
        let at = turn * at + by;
        let main = along.map(|(way, plane)| (nearest_axis(turn * way), turn * way, plane));
        for k in 0..3 {
            let own = main.is_none_or(|(axis, _, plane)| (axis == k) == plane);
            if fixed[k] || !own {
                continue;
            }
            by[k] = match main {
                // Where a datum that stands askew meets the axis or the plane
                // through the origin.
                Some((axis, way, true)) => -at.dot(way) / way[axis],
                Some((axis, way, false)) => at[axis] / way[axis] * way[k] - at[k],
                None => -at[k],
            };
            fixed[k] = true;
        }
    }
    Transform::from_parts(turn, by).ok_or("err_align_datum")
}

fn nearest_axis(v: DVec3) -> usize {
    let a = v.abs();
    if a.x >= a.y && a.x >= a.z {
        0
    } else if a.y >= a.z {
        1
    } else {
        2
    }
}

/// The datums that go along with mesh `id`: those beside it, in its
/// geometrical set, that keep their own place.
/// The `picked` ones go along wherever they stand: the mesh is laid by them, so they
/// belong to it.
pub fn companions(doc: &Document, id: FeatureId, picked: &[FeatureId]) -> Vec<FeatureId> {
    let set = doc.container_of(id);
    let own = |k: &FeatureKind| {
        matches!(
            k,
            FeatureKind::RefPlane(PlaneDef::Explicit { link: None, .. })
                | FeatureKind::RefLine(LineDef::Explicit { link: None, .. })
                | FeatureKind::RefPoint(PointDef::Explicit { link: None, .. })
        )
    };
    let beside = |f: FeatureId| picked.contains(&f) || doc.container_of(f) == set;
    (doc.state.features.iter())
        .filter(|f| own(&f.kind) && beside(f.id))
        .map(|f| f.id)
        .collect()
}

/// Moves mesh `id` and `others` by `t`. False when `id` is no imported mesh.
pub fn move_mesh(doc: &mut Document, id: FeatureId, others: &[FeatureId], t: &Transform) -> bool {
    let Some(FeatureKind::Mesh(m)) = doc.feature_mut(id).map(|f| &mut f.kind) else {
        return false;
    };
    let scale = m.scale();
    let mut moved = (*m.mesh).clone();
    for p in &mut moved.vertices {
        *p = t.point(*p * scale) / scale;
    }
    m.mesh = moved.into();
    let point = |p: &mut [f64; 3]| *p = t.point(DVec3::from_array(*p)).to_array();
    let way = |p: &mut [f64; 3]| *p = t.vector(DVec3::from_array(*p)).to_array();
    for other in others {
        match doc.feature_mut(*other).map(|f| &mut f.kind) {
            Some(FeatureKind::RefPlane(PlaneDef::Explicit { origin, x, y, .. })) => {
                point(origin);
                way(x);
                way(y);
            }
            Some(FeatureKind::RefLine(LineDef::Explicit { start, end, .. })) => {
                point(start);
                point(end);
            }
            Some(FeatureKind::RefPoint(PointDef::Explicit { at, .. })) => point(at),
            _ => {}
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh_tools::datums::plane_across;

    fn tilted() -> Transform {
        let turn = Transform::rotation(DVec3::ZERO, DVec3::new(1.0, 2.0, -0.5), 0.7).unwrap();
        turn.then(&Transform::translation(DVec3::new(30.0, -8.0, 12.0)))
    }

    #[test]
    fn a_plane_a_line_and_a_point_bring_a_part_back() {
        let t = tilted();
        let base = plane_across(DVec3::new(4.0, 5.0, 0.0), DVec3::NEG_Z);
        let datums = [
            Some(Geometry::Plane(base.transformed(&t))),
            Some(Geometry::Line {
                origin: t.point(DVec3::new(9.0, 0.0, 6.0)),
                dir: t.vector(DVec3::X),
            }),
            Some(Geometry::Point(t.point(DVec3::new(0.0, 7.0, 3.0)))),
        ];
        let back = motion(datums, [DVec3::NEG_Z, DVec3::X]).unwrap();
        for p in [DVec3::ZERO, DVec3::new(10.0, 20.0, 30.0)] {
            assert!(back.point(t.point(p)).distance(p) < 1e-9);
        }
    }

    #[test]
    fn three_planes_that_are_not_quite_square_meet_at_the_origin() {
        let t = tilted();
        let askew = DVec3::new(1.0, 0.004, -0.003).normalize();
        let planes = [
            plane_across(DVec3::new(3.0, 3.0, 0.0), DVec3::Z),
            plane_across(DVec3::new(0.0, 60.0, 20.0), askew),
            plane_across(DVec3::new(50.0, 0.0, 9.0), DVec3::Y),
        ];
        let moved = planes.map(|p| p.transformed(&t));
        let back = motion(
            moved.map(|p| Some(Geometry::Plane(p))),
            [DVec3::Z, DVec3::X],
        )
        .unwrap();
        for p in moved {
            let p = p.transformed(&back);
            assert!(p.origin.dot(p.normal()).abs() < 1e-9, "{p:?}");
        }
        assert!(back.vector(moved[0].normal()).distance(DVec3::Z) < 1e-9);
    }

    #[test]
    fn what_gives_no_way_is_refused() {
        let line = |dir| {
            Some(Geometry::Line {
                origin: DVec3::ONE,
                dir,
            })
        };
        let point = Some(Geometry::Point(DVec3::ONE));
        let ways = [DVec3::Z, DVec3::X];
        assert_eq!(motion([None, None, None], ways), Err("err_align_missing"));
        assert_eq!(
            motion([point, None, None], ways),
            Err("err_align_direction")
        );
        let twice = [line(DVec3::Y), line(DVec3::NEG_Y), None];
        assert_eq!(motion(twice, ways), Err("err_align_parallel"));
        // Fitted to a scan, the axis of a bore and the face it is square to
        // are never quite along each other; 10 degrees are a real slope.
        let off = |angle: f64| {
            let dir = DVec3::new(0.0, angle.cos(), angle.sin());
            motion([line(DVec3::Y), line(dir), None], ways)
        };
        assert_eq!(off(0.0014), Err("err_align_parallel"));
        assert!(off(10f64.to_radians()).is_ok());
        let same = [line(DVec3::Y), line(DVec3::X), None];
        assert_eq!(
            motion(same, [DVec3::Z, DVec3::NEG_Z]),
            Err("err_align_same_way")
        );
        // Turned right round, and the line then runs through the origin.
        let over = motion([line(DVec3::NEG_Z), None, None], ways).unwrap();
        assert!(over.vector(DVec3::NEG_Z).distance(DVec3::Z) < 1e-9);
        assert!(over.point(DVec3::ONE).truncate().length() < 1e-9);
    }
}
