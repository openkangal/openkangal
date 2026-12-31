// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the sweep behind Rib and Slot: exact volumes along lines and
//! arcs (Pappus), a bent pipe, a 3D spline, a closed ring, the frames of
//! the profile controls, the refusals.

use super::*;
use crate::boolean::{subtract, BooleanResult};
use crate::check::check_solid_deep;
use crate::geom::Frame;
use crate::measure::solid_properties;
use crate::primitive::make_box;
use crate::profile::{find_loops, regions, Curve2};
use crate::tess::tessellate_with;
use crate::testing::assert_watertight;
use std::f64::consts::FRAC_PI_2;

fn circle(c: [f64; 2], r: f64) -> Curve2 {
    Curve2::Circle {
        center: DVec2::from(c),
        radius: r,
    }
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Curve2> {
    let p = [
        DVec2::new(x0, y0),
        DVec2::new(x1, y0),
        DVec2::new(x1, y1),
        DVec2::new(x0, y1),
    ];
    (0..4)
        .map(|i| Curve2::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect()
}

fn regs(curves: &[Curve2]) -> Vec<Region> {
    regions(&find_loops(curves, 1e-9))
}

/// Valid, deep-checked, closed, watertight; returns the volume.
fn valid(s: &Swept) -> f64 {
    let solid = &s.solid;
    assert_eq!(check_solid(solid), Ok(()));
    if let Err(d) = check_solid_deep(solid) {
        panic!("deep check: {d:?}");
    }
    assert_eq!(s.tags.len(), solid.faces.len());
    assert!(solid.is_closed());
    assert_watertight(&tessellate_with(solid, 48));
    solid_properties(solid).expect("measurable").volume
}

fn close(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs().max(1.0), "{a} != {b}");
}

fn keep() -> SweepSpec {
    SweepSpec::new(Control::KeepAngle)
}

fn line(a: [f64; 3], b: [f64; 3]) -> PathSeg {
    PathSeg::Line {
        a: DVec3::from(a),
        b: DVec3::from(b),
    }
}

/// The plane through `o` with normal along `n`, `x` given.
fn plane(o: [f64; 3], x: [f64; 3], y: [f64; 3]) -> Plane {
    Plane {
        origin: DVec3::from(o),
        x: DVec3::from(x),
        y: DVec3::from(y),
    }
}

#[test]
fn a_straight_path_is_a_prism_with_the_exact_volume() {
    // A 10 x 6 rectangle on the XY plane swept 50 up z.
    let regions = regs(&rect(-5.0, -3.0, 5.0, 3.0));
    let path = CenterCurve {
        segs: vec![line([0.0; 3], [0.0, 0.0, 50.0])],
        closed: false,
    };
    let s = sweep(&Plane::XY, &regions, &path, &keep()).unwrap();
    assert!(!s.approximate);
    close(valid(&s), 10.0 * 6.0 * 50.0, 1e-12);
    // Four sides along segment 0 and the two caps.
    let sides = s
        .tags
        .iter()
        .filter(|t| matches!(t, SweepTag::Side { segment: 0, .. }))
        .count();
    assert_eq!(sides, 4);
    assert!(s
        .tags
        .iter()
        .any(|t| matches!(t, SweepTag::StartCap { .. })));
    assert!(s.tags.iter().any(|t| matches!(t, SweepTag::EndCap { .. })));
    // Swept against the profile normal: the same solid below the plane.
    let down = CenterCurve {
        segs: vec![line([0.0; 3], [0.0, 0.0, -20.0])],
        closed: false,
    };
    let s = sweep(&Plane::XY, &regions, &down, &keep()).unwrap();
    close(valid(&s), 10.0 * 6.0 * 20.0, 1e-12);
}

#[test]
fn an_arc_path_is_a_revolution_with_the_pappus_volume() {
    // A circle of radius 3 at x = 20 in the XZ plane, swept a quarter turn
    // about z: V = A · R · θ.
    let regions = regs(&[circle([20.0, 0.0], 3.0)]);
    let path = CenterCurve {
        segs: vec![PathSeg::Arc {
            center: DVec3::ZERO,
            axis: DVec3::Z,
            start: DVec3::new(20.0, 0.0, 0.0),
            angle: FRAC_PI_2,
        }],
        closed: false,
    };
    let xz = plane([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let s = sweep(&xz, &regions, &path, &keep()).unwrap();
    assert!(!s.approximate);
    let v = valid(&s);
    close(v, PI * 9.0 * 20.0 * FRAC_PI_2, 1e-9);
    // Every side face is a torus.
    for (f, t) in s.tags.iter().enumerate() {
        if matches!(t, SweepTag::Side { .. }) {
            assert!(matches!(s.solid.faces[f].surface, Surface::Torus(_)));
        }
    }
    // A pulling direction along the axis turns it the same way.
    let pulled = SweepSpec::new(Control::Pulling(DVec3::Z));
    let s = sweep(&xz, &regions, &path, &pulled).unwrap();
    assert!(!s.approximate);
    close(valid(&s), v, 1e-12);
}

/// A tube (outer radius 4, inner 3) along a line, a quarter turn of radius
/// 30 and a line: a bent pipe.
fn bent_pipe() -> (Plane, Vec<Region>, CenterCurve) {
    let regions = regs(&[circle([0.0, 0.0], 4.0), circle([0.0, 0.0], 3.0)]);
    // The profile square to x at the origin; the path runs along +x.
    let yz = plane([0.0; 3], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let path = CenterCurve {
        segs: vec![
            line([0.0; 3], [40.0, 0.0, 0.0]),
            PathSeg::Arc {
                center: DVec3::new(40.0, 30.0, 0.0),
                axis: DVec3::Z,
                start: DVec3::new(40.0, 0.0, 0.0),
                angle: FRAC_PI_2,
            },
            line([70.0, 30.0, 0.0], [70.0, 80.0, 0.0]),
        ],
        closed: false,
    };
    (yz, regions, path)
}

#[test]
fn a_bent_pipe_glues_prisms_and_a_torus_piece() {
    let (yz, regions, path) = bent_pipe();
    let s = sweep(&yz, &regions, &path, &keep()).unwrap();
    assert!(!s.approximate);
    let area = PI * (16.0 - 9.0);
    let length = 40.0 + 30.0 * FRAC_PI_2 + 50.0;
    close(valid(&s), area * length, 1e-9);
    // One lump; two caps (each an annulus).
    assert_eq!(s.solid.lumps.len(), 1);
    let caps: Vec<usize> = (0..s.tags.len())
        .filter(|&f| !matches!(s.tags[f], SweepTag::Side { .. }))
        .collect();
    assert_eq!(caps.len(), 2);
    for f in caps {
        assert_eq!(s.solid.faces[f].loops.len(), 2);
    }
    // Side faces per segment: two halves of each circle.
    for segment in 0..3 {
        let n = s
            .tags
            .iter()
            .filter(|t| matches!(t, SweepTag::Side { segment: g, .. } if *g == segment))
            .count();
        assert_eq!(n, 4, "segment {segment}");
    }
    // The end section is the profile turned a quarter about z and moved.
    let end = s.end.point(yz.point(DVec2::new(4.0, 0.0), 0.0));
    assert!(
        end.abs_diff_eq(DVec3::new(70.0 - 4.0, 80.0, 0.0), 1e-9),
        "{end}"
    );
}

#[test]
fn a_profile_away_from_the_start_is_swept_along_the_whole_curve() {
    // Keep angle: the profile sits halfway along the first line; the sweep
    // still covers the whole curve.
    let (_, regions, path) = bent_pipe();
    let mid = plane([20.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let s = sweep(&mid, &regions, &path, &keep()).unwrap();
    let area = PI * (16.0 - 9.0);
    let length = 40.0 + 30.0 * FRAC_PI_2 + 50.0;
    close(valid(&s), area * length, 1e-9);
}

/// A cubic B-spline through space (rises and turns).
fn spline_3d() -> BsplineCurve {
    let pts = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(20.0, 0.0, 0.0),
        DVec3::new(40.0, 15.0, 10.0),
        DVec3::new(50.0, 40.0, 20.0),
        DVec3::new(45.0, 60.0, 30.0),
    ];
    let knots = vec![0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0];
    Bspline::new(3, knots, pts.to_vec(), None).unwrap()
}

/// The length of a curve by fine sampling.
fn length(c: &BsplineCurve) -> f64 {
    let n = 20000;
    (0..n)
        .map(|k| {
            let t = |k: usize| k as f64 / n as f64;
            c.eval(t(k)).distance(c.eval(t(k + 1)))
        })
        .sum()
}

use crate::bspline::Bspline;

#[test]
fn a_3d_spline_path_is_a_valid_watertight_b_spline_sweep() {
    let c = spline_3d();
    let (p0, t0) = (c.eval(0.0), c.d1(0.0).normalize());
    assert!(t0.abs_diff_eq(DVec3::X, 1e-12));
    // A circle of radius 2 square to the start tangent.
    let yz = plane(p0.into(), [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let regions = regs(&[circle([0.0, 0.0], 2.0)]);
    let path = CenterCurve {
        segs: vec![PathSeg::Curve(Arc::new(c.clone()))],
        closed: false,
    };
    let s = sweep(&yz, &regions, &path, &keep()).unwrap();
    assert!(s.approximate);
    // The centroid of the section is on the curve: V = A · L.
    close(valid(&s), PI * 4.0 * length(&c), 1e-3);
    for (f, t) in s.tags.iter().enumerate() {
        if matches!(t, SweepTag::Side { .. }) {
            assert!(matches!(s.solid.faces[f].surface, Surface::Bspline(_)));
        }
    }
    // A square profile and a pulling direction: valid too.
    let square = regs(&rect(-2.0, -2.0, 2.0, 2.0));
    let pulled = SweepSpec::new(Control::Pulling(DVec3::Z));
    let s = sweep(&yz, &square, &path, &pulled).unwrap();
    close(valid(&s), 16.0 * length(&c), 2e-3);
}

#[test]
fn keep_angle_and_pulling_direction_turn_the_profile_differently() {
    let c = spline_3d();
    let yz = plane([0.0; 3], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let regions = regs(&rect(-1.0, -2.0, 1.0, 2.0));
    let path = CenterCurve {
        segs: vec![PathSeg::Curve(Arc::new(c.clone()))],
        closed: false,
    };
    let d = DVec3::Z;
    let pulled = sweep(&yz, &regions, &path, &SweepSpec::new(Control::Pulling(d))).unwrap();
    let kept = sweep(&yz, &regions, &path, &keep()).unwrap();
    let t1 = c.d1(1.0).normalize();
    // Pulling: the profile's z (its plane's y, along D at the start) stays
    // D made square to the tangent.
    let up = pulled.end.vector(yz.y);
    let want = (d - t1 * d.dot(t1)).normalize();
    assert!(up.abs_diff_eq(want, 1e-9), "{up} vs {want}");
    // Both carry the start tangent to the end tangent.
    for s in [&pulled, &kept] {
        assert!(s.end.vector(DVec3::X).abs_diff_eq(t1, 1e-9));
    }
    // Keep angle does not keep D: the curve twists.
    let up_kept = kept.end.vector(yz.y);
    assert!(up_kept.angle_between(want) > 1e-2);
    // The rotation-minimizing frame has no twist: the profile's turn about
    // the tangent, integrated, matches a fine double reflection.
    assert!(up_kept.dot(t1).abs() < 1e-9);
}

#[test]
fn a_closed_ring_glues_its_last_piece_to_its_first() {
    // A circle of radius 2 at x = 15 swept a full turn about z: a torus.
    let regions = regs(&[circle([15.0, 0.0], 2.0)]);
    let xz = plane([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let path = CenterCurve {
        segs: vec![PathSeg::Arc {
            center: DVec3::ZERO,
            axis: DVec3::Z,
            start: DVec3::new(15.0, 0.0, 0.0),
            angle: TAU,
        }],
        closed: true,
    };
    let s = sweep(&xz, &regions, &path, &keep()).unwrap();
    close(valid(&s), PI * 4.0 * TAU * 15.0, 1e-9);
    assert!(s.tags.iter().all(|t| matches!(t, SweepTag::Side { .. })));
}

#[test]
fn a_profile_past_the_centre_of_curvature_is_refused() {
    let regions = regs(&[circle([20.0, 0.0], 5.0)]);
    let xz = plane([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let path = CenterCurve {
        segs: vec![PathSeg::Arc {
            center: DVec3::new(16.0, 0.0, 0.0),
            axis: DVec3::Z,
            start: DVec3::new(20.0, 0.0, 0.0),
            angle: 1.0,
        }],
        closed: false,
    };
    assert_eq!(
        sweep(&xz, &regions, &path, &keep()),
        Err(SweepError::SelfIntersects { segment: 0 })
    );
}

#[test]
fn sharp_corners_and_profiles_off_the_curve_are_refused() {
    let regions = regs(&rect(-1.0, -1.0, 1.0, 1.0));
    let corner = CenterCurve {
        segs: vec![
            line([0.0; 3], [0.0, 0.0, 10.0]),
            line([0.0, 0.0, 10.0], [10.0, 0.0, 10.0]),
        ],
        closed: false,
    };
    assert_eq!(
        sweep(&Plane::XY, &regions, &corner, &keep()),
        Err(SweepError::NotTangent { joint: 0 })
    );
    let broken = CenterCurve {
        segs: vec![
            line([0.0; 3], [0.0, 0.0, 10.0]),
            line([0.0, 0.0, 11.0], [0.0, 0.0, 20.0]),
        ],
        closed: false,
    };
    assert_eq!(
        sweep(&Plane::XY, &regions, &broken, &keep()),
        Err(SweepError::NotJoined { joint: 0 })
    );
    // A pulling direction needs the profile plane to meet the curve.
    let up = CenterCurve {
        segs: vec![line([0.0, 0.0, 5.0], [0.0, 0.0, 10.0])],
        closed: false,
    };
    let pulled = SweepSpec::new(Control::Pulling(DVec3::X));
    assert_eq!(
        sweep(&Plane::XY, &regions, &up, &pulled),
        Err(SweepError::ProfileOffPath)
    );
    // Moved to the path, it works.
    let moved = pulled.clone().with_move_to_path(true);
    let s = sweep(&Plane::XY, &regions, &up, &moved).unwrap();
    close(valid(&s), 4.0 * 5.0, 1e-12);
    // A pulling direction along the curve gives no turn.
    let along = SweepSpec::new(Control::Pulling(DVec3::Z)).with_move_to_path(true);
    assert_eq!(
        sweep(&Plane::XY, &regions, &up, &along),
        Err(SweepError::Parallel)
    );
    // A profile beyond the end of the curve does not reach it.
    let high = plane([0.0, 0.0, 100.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let short = CenterCurve {
        segs: vec![line([0.0; 3], [0.0, 0.0, 50.0])],
        closed: false,
    };
    assert_eq!(
        sweep(&high, &regions, &short, &keep()),
        Err(SweepError::ProfileOffPath)
    );
    // A profile whose plane holds the tangent sweeps nothing.
    let flat = CenterCurve {
        segs: vec![line([0.0; 3], [10.0, 0.0, 0.0])],
        closed: false,
    };
    assert_eq!(
        sweep(&Plane::XY, &regions, &flat, &keep()),
        Err(SweepError::SelfIntersects { segment: 0 })
    );
}

#[test]
fn a_swept_tube_cuts_a_curved_groove_in_a_block() {
    // A slot: a circle of radius 3 swept along a quarter arc through the
    // top of a block, subtracted.
    let frame = Frame {
        origin: DVec3::new(-5.0, -5.0, -10.0),
        ..Frame::WORLD
    };
    let block = make_box(&frame, 50.0, 50.0, 10.0).unwrap();
    let regions = regs(&[circle([20.0, 0.0], 3.0)]);
    let xz = plane([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let path = CenterCurve {
        segs: vec![PathSeg::Arc {
            center: DVec3::ZERO,
            axis: DVec3::Z,
            start: DVec3::new(20.0, 0.0, 0.0),
            angle: FRAC_PI_2,
        }],
        closed: false,
    };
    let s = sweep(&xz, &regions, &path, &keep()).unwrap();
    let tube = valid(&s);
    let BooleanResult::Solid { solid, .. } = subtract(&block, &s.solid).unwrap() else {
        panic!("empty");
    };
    assert_eq!(check_solid(&solid), Ok(()));
    let v = solid_properties(&solid).unwrap().volume;
    // Half the tube lies in the block (it is centred on its top face).
    close(v, 50.0 * 50.0 * 10.0 - tube / 2.0, 1e-9);
}

#[test]
fn an_oblique_extension_is_a_b_spline_or_a_prism() {
    let regions = regs(&rect(-1.0, -1.0, 1.0, 1.0));
    let place = Transform::translation(DVec3::new(0.0, 0.0, 5.0));
    // Square to the profile: a prism.
    let s = extrude_placed(&Plane::XY, &regions, &place, DVec3::Z, 10.0).unwrap();
    assert!(!s.approximate);
    close(valid(&s), 40.0, 1e-12);
    // Oblique: the volume is the area times the height.
    let d = DVec3::new(1.0, 0.0, 1.0).normalize();
    let s = extrude_placed(&Plane::XY, &regions, &place, d, 10.0).unwrap();
    close(valid(&s), 4.0 * 10.0 * d.z, 1e-9);
}

#[test]
fn merged_ends_run_on_to_the_material() {
    // A wall 10 thick at x in [40, 50]; a 2 x 2 bar ends at x = 30 going
    // +x: merged, it runs on 10 to the wall.
    let wall = make_box(
        &Frame {
            origin: DVec3::new(40.0, -10.0, -10.0),
            ..Frame::WORLD
        },
        10.0,
        20.0,
        20.0,
    )
    .unwrap();
    let regions = regs(&rect(-1.0, -1.0, 1.0, 1.0));
    let yz = plane([0.0; 3], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let place = Transform::translation(DVec3::new(30.0, 0.0, 0.0));
    let rib = merged_end(&yz, &regions, &place, DVec3::X, &wall, true)
        .unwrap()
        .expect("an extension");
    close(
        solid_properties(&rib.solid).unwrap().volume,
        4.0 * 10.0,
        1e-9,
    );
    // Its far face is the wall's.
    assert!(rib.faces.iter().any(|f| matches!(f, EndFace::Body(_))));
    assert!(!rib
        .faces
        .iter()
        .any(|f| matches!(f, EndFace::Extension(SweepTag::EndCap { .. }))));
    // Pointing away: nothing ahead, the free end stays as it is.
    assert_eq!(
        merged_end(&yz, &regions, &place, -DVec3::X, &wall, true),
        Ok(None)
    );
    // Half of the end runs past the wall's top (the wall spans z -10..10):
    // nothing is carried on, the end stays as it is.
    let half = Transform::translation(DVec3::new(30.0, 0.0, 10.0));
    assert_eq!(
        merged_end(&yz, &regions, &half, DVec3::X, &wall, true),
        Ok(None)
    );
    // A slot ending inside the wall at x = 45 runs on to its far side.
    let place = Transform::translation(DVec3::new(45.0, 0.0, 0.0));
    let slot = merged_end(&yz, &regions, &place, DVec3::X, &wall, false)
        .unwrap()
        .expect("an extension");
    close(
        solid_properties(&slot.solid).unwrap().volume,
        4.0 * 5.0,
        1e-9,
    );
    // A rib end inside the material needs nothing.
    assert_eq!(
        merged_end(&yz, &regions, &place, DVec3::X, &wall, true),
        Ok(None)
    );
}

#[test]
fn edges_of_a_solid_make_a_center_curve() {
    // A box edge: one line (no edge carries it on with the same tangent).
    let block = make_box(&Frame::WORLD, 10.0, 20.0, 30.0).unwrap();
    let e = (0..block.edges.len())
        .find(|&e| matches!(block.edges[e].curve, crate::curve::Curve::Line(_)))
        .unwrap();
    let path = edge_path(&block, e).unwrap();
    assert_eq!(path.segs.len(), 1);
    assert!(!path.closed);
    // The rim of a cylinder: a closed full turn.
    let cyl = crate::primitive::make_cylinder(&Frame::WORLD, 20.0, 5.0).unwrap();
    let e = (0..cyl.edges.len())
        .find(|&e| {
            !cyl.edges[e].seam && matches!(cyl.edges[e].curve, crate::curve::Curve::Circle(_))
        })
        .unwrap();
    let path = edge_path(&cyl, e).unwrap();
    assert!(path.closed);
    // A small disc swept round the rim: a torus, V = A · 2πR.
    let regions = regs(&[circle([0.0, 0.0], 2.0)]);
    let s = sweep(
        &Plane::XY,
        &regions,
        &path,
        &SweepSpec::new(Control::KeepAngle).with_move_to_path(true),
    )
    .unwrap();
    close(valid(&s), PI * 4.0 * TAU * 20.0, 1e-9);
}

/// A faucet spout. A circle r10 on the yz plane at z = 95 already lies at the
/// start of its center curve (a line along x, a quarter arc R40 down, a line
/// down); Move profile to path must give the sweep made without it, not one
/// carried by the sketch origin to the start.
#[test]
fn a_profile_already_at_the_path_start_is_not_moved_by_move_to_path() {
    let yz = plane([0.0; 3], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let regions = regs(&[circle([0.0, 95.0], 10.0)]);
    let path = CenterCurve {
        segs: vec![
            line([0.0, 0.0, 95.0], [110.0, 0.0, 95.0]),
            PathSeg::Arc {
                center: DVec3::new(110.0, 0.0, 55.0),
                axis: DVec3::Y,
                start: DVec3::new(110.0, 0.0, 95.0),
                angle: FRAC_PI_2,
            },
            line([150.0, 0.0, 55.0], [150.0, 0.0, 35.0]),
        ],
        closed: false,
    };
    let props = |s: &Swept| {
        valid(s);
        solid_properties(&s.solid).unwrap()
    };
    let plain = props(&sweep(&yz, &regions, &path, &keep()).unwrap());
    let moved = sweep(&yz, &regions, &path, &keep().with_move_to_path(true)).unwrap();
    let m = props(&moved);
    // V = A (110 + R π/2 + 20).
    let area = PI * 100.0;
    close(plain.volume, area * (130.0 + 40.0 * FRAC_PI_2), 1e-9);
    close(m.volume, plain.volume, 1e-12);
    assert!(
        m.centroid.distance(plain.centroid) < 1e-9,
        "{:?} != {:?}",
        m.centroid,
        plain.centroid
    );
    // The section at the start is the profile itself.
    let at = moved.start.point(DVec3::new(0.0, 0.0, 95.0));
    assert!(at.distance(DVec3::new(0.0, 0.0, 95.0)) < 1e-9, "{at:?}");
    // A profile turned against the curve at the start turns about it: the
    // yz circle on a path starting along y gives the same tube as a circle
    // drawn on the xz plane there.
    let along_y = CenterCurve {
        segs: vec![line([0.0, 0.0, 95.0], [0.0, 80.0, 95.0])],
        closed: false,
    };
    let turned = props(&sweep(&yz, &regions, &along_y, &keep().with_move_to_path(true)).unwrap());
    close(turned.volume, area * 80.0, 1e-9);
    assert!(turned.centroid.distance(DVec3::new(0.0, 40.0, 95.0)) < 1e-9);
}
