// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corners cut on the mitre, bent and in several cuts, closed frames, and
//! profiles that change their size (docs/design/tubes.md §6).

use super::*;
use crate::check::check_solid_deep;
use crate::measure::solid_properties;
use crate::profile::{find_loops, regions, Curve2};
use std::f64::consts::FRAC_PI_2;

fn rect(w: f64, h: f64, middle: DVec2) -> Vec<Curve2> {
    let p = [(-w, -h), (w, -h), (w, h), (-w, h)];
    let p = p.map(|(x, y)| DVec2::new(x, y) / 2.0 + middle);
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

fn volume(s: &Swept) -> f64 {
    assert_eq!(check_solid(&s.solid), Ok(()));
    assert!(check_solid_deep(&s.solid).is_ok());
    assert_eq!(s.tags.len(), s.solid.faces.len());
    solid_properties(&s.solid).unwrap().volume
}

fn close(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs(), "{a} != {b}");
}

/// The path through points, with the plane of the profile at its start: x to
/// the left of the travel, y up.
fn path(points: &[[f64; 3]], closed: bool) -> (CenterCurve, Plane) {
    let points: Vec<DVec3> = points.iter().map(|p| DVec3::from(*p)).collect();
    let (path, left_out) = through(&points, closed).unwrap();
    assert_eq!(left_out, 0);
    let (at, t) = path.segs[0].start();
    let x = DVec3::Z.cross(t).normalize();
    let plane = Plane {
        origin: at,
        x,
        y: t.cross(x),
    };
    (path, plane)
}

fn mitred() -> SweepSpec {
    SweepSpec::new(Control::KeepAngle).with_mitre(true)
}

#[test]
fn a_square_goes_over_corners_with_its_area_times_the_length() {
    // 50 along x, then 50 along y (a turn to the left).
    let (l, plane) = path(&[[0.0; 3], [50.0, 0.0, 0.0], [50.0, 50.0, 0.0]], false);
    let of = |x: f64| {
        let profile = regs(&rect(10.0, 10.0, DVec2::new(x, 0.0)));
        volume(&sweep(&plane, &profile, &l, &mitred()).unwrap())
    };
    close(of(0.0), 10000.0, 1e-9);
    // Its middle 3 to the outer side, and to the inner side.
    close(of(-3.0), 10600.0, 1e-9);
    close(of(3.0), 9400.0, 1e-9);
    // Without the mitre a corner is refused as ever.
    let plain = SweepSpec::new(Control::KeepAngle);
    let square = regs(&rect(10.0, 10.0, DVec2::ZERO));
    assert_eq!(
        sweep(&plane, &square, &l, &plain).unwrap_err(),
        SweepError::NotTangent { joint: 0 }
    );
}

#[test]
fn a_tube_goes_over_corners_in_space() {
    let points = [
        [0.0, 0.0, 0.0],
        [60.0, 0.0, 0.0],
        [60.0, 50.0, 0.0],
        [60.0, 70.0, 40.0],
    ];
    let (l, plane) = path(&points, false);
    let ring = |r| Curve2::Circle {
        center: DVec2::ZERO,
        radius: r,
    };
    let tube = sweep(&plane, &regs(&[ring(5.0), ring(4.0)]), &l, &mitred()).unwrap();
    let long = 110.0 + (400.0f64 + 1600.0).sqrt();
    close(volume(&tube), 9.0 * PI * long, 1e-6);
}

#[test]
fn a_frame_of_hollow_section_is_closed() {
    // Hand value: 444 x 600.
    let corners = [
        [0.0, 0.0, 0.0],
        [200.0, 0.0, 0.0],
        [200.0, 100.0, 0.0],
        [0.0, 100.0, 0.0],
    ];
    let (l, plane) = path(&corners, true);
    let mut curves = rect(40.0, 40.0, DVec2::ZERO);
    curves.extend(rect(34.0, 34.0, DVec2::ZERO));
    let frame = sweep(&plane, &regs(&curves), &l, &mitred()).unwrap();
    close(volume(&frame), 266400.0, 1e-9);
    assert_eq!(frame.solid.lumps.len(), 1);
    assert_eq!(frame.solid.lumps[0].shells.len(), 2);
}

#[test]
fn a_closed_path_in_space_that_turns_its_profile_is_refused() {
    let corners = [
        [0.0, 0.0, 0.0],
        [100.0, 0.0, 0.0],
        [100.0, 100.0, 0.0],
        [100.0, 100.0, 80.0],
    ];
    let (l, plane) = path(&corners, true);
    let square = regs(&rect(10.0, 10.0, DVec2::ZERO));
    assert_eq!(
        sweep(&plane, &square, &l, &mitred()).unwrap_err(),
        SweepError::Twisted
    );
}

#[test]
fn a_leg_between_two_corners_has_a_least_length() {
    // Turns of 90 and 120 degrees: 5 tan 45 + 5 tan 60 = 13.660254.
    let made = |leg: f64| {
        // To the left, then up and back: the inner upper edge gives to both.
        let (sin, cos) = 120f64.to_radians().sin_cos();
        let end = [50.0, leg + 60.0 * cos, 60.0 * sin];
        let points = [[0.0; 3], [50.0, 0.0, 0.0], [50.0, leg, 0.0], end];
        let (l, plane) = path(&points, false);
        let square = regs(&rect(10.0, 10.0, DVec2::ZERO));
        sweep(&plane, &square, &l, &mitred())
    };
    assert_eq!(made(13.6).unwrap_err(), SweepError::ShortLeg { segment: 1 });
    volume(&made(15.0).unwrap());
}

#[test]
fn bends_and_cuts_take_their_lengths() {
    let (l, _) = path(&[[0.0; 3], [200.0, 0.0, 0.0], [200.0, 200.0, 0.0]], false);
    let bent = with_corners(&l, Corner::Round(100.0)).unwrap();
    close(bent.length(), 200.0 + 100.0 * FRAC_PI_2, 1e-12);
    let cut = |cuts| {
        let corner = Corner::Segments {
            radius: 100.0,
            cuts,
        };
        let path = with_corners(&l, corner).unwrap();
        let lengths: Vec<f64> = path.segs.iter().map(PathSeg::length).collect();
        (lengths, path.corners())
    };
    // The straight 100 before the bend and the end leg are one piece.
    let (lengths, corners) = cut(2);
    close(lengths[0], 141.421356, 1e-8);
    close(lengths[1], 82.842712, 1e-8);
    assert!(corners.iter().all(|c| (c.to_degrees() - 45.0).abs() < 1e-9));
    let (lengths, corners) = cut(3);
    assert_eq!((lengths.len(), corners.len()), (4, 3));
    close(lengths[0], 126.794919, 1e-8);
    close(lengths[1], 53.589838, 1e-8);
    // One cut is the corner itself.
    assert_eq!(cut(1).0.len(), 2);
    // No room for the bend.
    assert!(matches!(
        with_corners(&l, Corner::Round(201.0)),
        Err(SweepError::ShortLeg { .. })
    ));
}

#[test]
fn ends_are_made_longer_and_shorter() {
    let (l, _) = path(&[[0.0; 3], [50.0, 0.0, 0.0], [50.0, 50.0, 0.0]], false);
    let on = lengthened(&l, [10.0, -20.0]).unwrap();
    assert_eq!(on.segs[0].start().0, DVec3::new(-10.0, 0.0, 0.0));
    assert_eq!(on.segs[1].end().0, DVec3::new(50.0, 30.0, 0.0));
    assert!(lengthened(&l, [0.0, -50.0]).is_err());
}

#[test]
fn points_twice_or_on_a_line_are_left_out() {
    let points = [0.0, 0.0, 30.0, 100.0].map(|x| DVec3::new(x, 0.0, 0.0));
    let (l, left_out) = through(&points, false).unwrap();
    assert_eq!((l.segs.len(), left_out), (1, 2));
    assert!(through(&points[..2], false).is_err());
}

#[test]
fn a_profile_shrinks_evenly() {
    let square = regs(&rect(10.0, 10.0, DVec2::ZERO));
    let half = SweepSpec::new(Control::KeepAngle).with_grow(Grow::End(0.5));
    // Straight: 7/12 of the whole.
    let (l, plane) = path(&[[0.0; 3], [100.0, 0.0, 0.0]], false);
    let s = sweep(&plane, &square, &l, &half).unwrap();
    close(volume(&s), 10000.0 * 7.0 / 12.0, 1e-5);
    assert!((s.sizes[1] - 0.5).abs() < 1e-9);
    // Along an arc of radius 50 over 90 degrees.
    let arc = CenterCurve {
        segs: vec![PathSeg::Arc {
            center: DVec3::new(0.0, 50.0, 0.0),
            axis: DVec3::Z,
            start: DVec3::ZERO,
            angle: FRAC_PI_2,
        }],
        closed: false,
    };
    let s = sweep(&plane, &square, &arc, &half).unwrap();
    close(volume(&s), 4581.489286, 1e-5);
}

#[test]
fn a_second_line_leads_the_size() {
    // The guide begins 10 above the path and ends 5 above it.
    let (l, plane) = path(&[[0.0; 3], [100.0, 0.0, 0.0]], false);
    let guide = CenterCurve {
        segs: vec![PathSeg::Line {
            a: DVec3::new(0.0, 0.0, 10.0),
            b: DVec3::new(100.0, 0.0, 5.0),
        }],
        closed: false,
    };
    let led = SweepSpec::new(Control::KeepAngle).with_grow(Grow::Guide(Arc::new(guide.clone())));
    let square = regs(&rect(10.0, 10.0, DVec2::ZERO));
    let s = sweep(&plane, &square, &l, &led).unwrap();
    close(volume(&s), 10000.0 * 7.0 / 12.0, 1e-5);
    // Too short a guide.
    let short = lengthened(&guide, [0.0, -30.0]).unwrap();
    let led = SweepSpec::new(Control::KeepAngle).with_grow(Grow::Guide(Arc::new(short)));
    assert_eq!(
        sweep(&plane, &square, &l, &led).unwrap_err(),
        SweepError::GuideMissed
    );
}
