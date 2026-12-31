// SPDX-License-Identifier: AGPL-3.0-or-later
//! Known answers of the edits of a control net.

use crate::freeform::{
    apply_edits, halve, moved, CpBox, CpEdit, CpHalf, CpLaw, CpMode, CpReach, Input,
};
use glam::{DVec2, DVec3};
use kangal_kernel::bspline::BsplineSurface;
use kangal_kernel::geom::Plane;

fn knots(n: usize) -> Vec<f64> {
    let mut k = vec![0.0; 4];
    k.extend((1..n - 3).map(|i| i as f64 / (n - 3) as f64));
    k.extend([1.0; 4]);
    k
}

/// A cubic net of `n` by `m` points with the heights `z`.
fn net(n: usize, m: usize, z: impl Fn(usize, usize) -> f64) -> BsplineSurface {
    let point = |i: usize, j: usize| DVec3::new(i as f64 * 10.0, j as f64 * 10.0, z(i, j));
    let points = (0..n * m).map(|k| point(k / m, k % m)).collect();
    BsplineSurface::new([3, 3], [knots(n), knots(m)], [n, m], points, None).unwrap()
}

fn edited(s: &BsplineSurface, edit: CpEdit) -> BsplineSurface {
    match apply_edits(&Input::Surface(s.clone(), true), &[edit], None) {
        Some(Ok(Input::Surface(s, _))) => s,
        other => panic!("{other:?}"),
    }
}

fn lift(index: [u32; 2], by: f64) -> CpEdit {
    CpEdit {
        index,
        mode: CpMode::Plane,
        vector: [0.0, 0.0, by],
        apart: true,
        radius: 1,
        ..CpEdit::default()
    }
}

#[test]
fn a_row_moves_whole_and_two_picks_do_not_add_up() {
    let s = net(8, 7, |i, j| 0.1 * (i * j) as f64);
    let row = CpEdit {
        also: vec![CpBox::over([4, 0], [4, 6])],
        ..lift([4, 3], 5.0)
    };
    let after = edited(&s, row.clone());
    for i in 0..8 {
        for j in 0..7 {
            let by = if i == 4 { 5.0 } else { 0.0 };
            assert_eq!(after.point(i, j).z, s.point(i, j).z + by, "{i},{j}");
        }
    }
    let soft = CpEdit {
        radius: 3,
        law: CpLaw::Bell,
        across: Some(CpReach::default()),
        ..row
    };
    let after = edited(&s, soft);
    for (i, share) in [0.0, 0.0, 0.25, 0.75, 1.0, 0.75, 0.25, 0.0]
        .iter()
        .enumerate()
    {
        let up = after.point(i, 2).z - s.point(i, 2).z;
        assert!((up - 5.0 * share).abs() < 1e-12, "{i}: {up}");
    }
    let pair = CpEdit {
        radius: 3,
        law: CpLaw::Bell,
        also: vec![CpBox::point([4, 4])],
        ..lift([4, 3], 1.0)
    };
    let after = edited(&s, pair);
    let most = (0..56).map(|k| after.point(k / 7, k % 7).z - s.point(k / 7, k % 7).z);
    assert!((most.fold(0.0, f64::max) - 1.0).abs() < 1e-12);
}

#[test]
fn held_rows_keep_place_slope_and_bend_exactly() {
    let s = net(8, 7, |i, j| 0.3 * (i * i) as f64 - 0.2 * j as f64);
    for held in 1..=3u32 {
        let after = edited(
            &s,
            CpEdit {
                radius: 8,
                law: CpLaw::Linear,
                held: [held, 0, 0, 0],
                ..lift([3, 3], 7.0)
            },
        );
        for k in 0..=10 {
            let uv = DVec2::new(0.0, f64::from(k) / 10.0);
            let (a, b) = (s.ders2(uv), after.ders2(uv));
            // Place, slope across, bend across.
            for (order, d) in [(1, 0), (2, 1), (3, 3)] {
                let same = a[d].distance(b[d]) < 1e-9;
                if held >= order {
                    assert!(same, "{held} rows, derivative {d}");
                } else if k == 5 {
                    assert!(!same, "{held} rows, derivative {d}");
                }
            }
        }
    }
    // All that is picked is held.
    let stuck = CpEdit {
        held: [4, 4, 0, 0],
        ..lift([3, 3], 7.0)
    };
    let made = apply_edits(&Input::Surface(s, true), &[stuck], None);
    assert_eq!(made.unwrap().unwrap_err().key, "err_ff_cp_held");
}

#[test]
fn smoothing_takes_out_the_short_waves_and_leaves_the_border() {
    let zig = |i: usize, j: usize| if (i + j) % 2 == 0 { 0.4 } else { -0.4 };
    let s = net(21, 21, zig);
    let smooth = |held| CpEdit {
        index: [10, 10],
        mode: CpMode::Smooth,
        also: vec![CpBox::over([0, 0], [20, 20])],
        held: [held; 4],
        rounds: 10,
        ..CpEdit::default()
    };
    let after = edited(&s, smooth(2));
    for k in 0..21 {
        assert_eq!(after.point(0, k), s.point(0, k));
        assert_eq!(after.point(k, 19), s.point(k, 19));
    }
    // Of a zigzag both ways 0.0075 of it is left far from the held rows.
    let left = after.point(10, 10).z.abs();
    assert!(left < 0.004, "{left}");
    // An unevenly spaced net on a slanted plane stays where it is.
    let x = [0.0, 3.0, 10.0, 11.0, 25.0, 40.0, 42.0, 60.0];
    let points = (0..64)
        .map(|k| (x[k / 8], x[k % 8]))
        .map(|(a, b)| DVec3::new(a, b, 0.3 * a - 0.7 * b))
        .collect();
    let slanted = BsplineSurface::new([3, 3], [knots(8), knots(8)], [8, 8], points, None).unwrap();
    let all = CpEdit {
        index: [3, 3],
        also: vec![CpBox::over([1, 1], [6, 6])],
        ..smooth(1)
    };
    let after = edited(&slanted, all);
    for (p, q) in after.points().iter().zip(slanted.points()) {
        assert!(p.distance(*q) < 1e-9, "{p} {q}");
    }
}

#[test]
fn one_point_pushed_by_ten_moves_the_skin_by_four_ninths_of_it() {
    let s = net(8, 8, |_, _| 0.0);
    let after = edited(&s, lift([3, 4], 10.0));
    let (old, new) = (Input::Surface(s.clone(), true), Input::Surface(after, true));
    let read = moved(&old, &new).unwrap();
    assert!(
        (read.out.0.max(read.inward.0) - 40.0 / 9.0).abs() < 1e-3,
        "{:?}",
        read.out
    );
    assert!(read.out.0.min(read.inward.0) < 1e-9);
    assert_eq!(read.net, 10.0);
    // Points that slide in the plane do not change the shape.
    let slid = edited(
        &s,
        CpEdit {
            vector: [4.0, 0.0, 0.0],
            ..lift([3, 4], 0.0)
        },
    );
    let read = moved(&old, &Input::Surface(slid, true)).unwrap();
    assert!(read.out.0 < 1e-9 && read.inward.0 < 1e-9);
    assert_eq!(read.net, 4.0);
}

#[test]
fn a_box_is_laid_between_the_points_around_it() {
    // Straight borders with corner heights 10, 0, 20 and 0 (rows 1 to 6).
    let ruled = |i: usize, j: usize| {
        let place = |k: usize| [0.0, 1.0, 3.0, 6.0, 9.0, 12.0, 14.0, 15.0][k] / 15.0;
        let (x, y) = (place(i), place(j));
        10.0 * x * (1.0 - y) + 20.0 * (1.0 - x) * y
    };
    let bumped = |i: usize, j: usize| {
        let inside = (2..=5).contains(&i) && (2..=5).contains(&j);
        ruled(i, j) + if inside { 5.0 } else { 0.0 }
    };
    let laid = CpEdit {
        index: [2, 2],
        mode: CpMode::Between,
        also: vec![CpBox::over([2, 2], [5, 5])],
        ..CpEdit::default()
    };
    let after = edited(&net(8, 8, bumped), laid.clone());
    for i in 0..8 {
        for j in 0..8 {
            assert!((after.point(i, j).z - ruled(i, j)).abs() < 1e-9, "{i},{j}");
        }
    }
    let edge = CpEdit {
        also: vec![CpBox::over([0, 2], [5, 5])],
        ..laid
    };
    let made = apply_edits(&Input::Surface(net(8, 8, bumped), true), &[edge], None);
    assert_eq!(made.unwrap().unwrap_err().key, "err_ff_cp_between");
}

#[test]
fn a_mean_plane_a_turn_and_a_scale() {
    let s = net(8, 7, |i, j| if (i + j) % 2 == 0 { 0.5 } else { -0.5 });
    let flat = CpEdit {
        index: [2, 2],
        mode: CpMode::Flatten,
        also: vec![CpBox::over([2, 2], [5, 5])],
        ..CpEdit::default()
    };
    let after = edited(&s, flat.clone());
    for (i, j) in [(2, 2), (3, 4), (5, 5)] {
        // The zigzag leans the plane a little; the points lie on one plane.
        let p = |i, j| after.point(i, j);
        let n = (p(5, 2) - p(2, 2)).cross(p(2, 5) - p(2, 2)).normalize();
        assert!((p(i, j) - p(2, 2)).dot(n).abs() < 1e-9);
    }
    let line = CpEdit {
        also: vec![CpBox::over([2, 2], [5, 2])],
        ..flat
    };
    let even = Input::Surface(net(8, 7, |_, _| 0.0), true);
    let made = apply_edits(&even, &[line.clone()], None);
    assert_eq!(made.unwrap().unwrap_err().key, "err_ff_cp_flat_few");
    // The middle of the row is (35, 20, 0).
    let turned = CpEdit {
        mode: CpMode::Turn,
        angle: std::f64::consts::FRAC_PI_2,
        about: crate::freeform::CpAxis::Z,
        ..line.clone()
    };
    let Some(Ok(Input::Surface(after, _))) = apply_edits(&even, &[turned], None) else {
        panic!("turned");
    };
    assert!(after.point(5, 2).distance(DVec3::new(35.0, 35.0, 0.0)) < 1e-9);
    assert_eq!(after.point(5, 3), DVec3::new(50.0, 30.0, 0.0));
    let wider = CpEdit {
        mode: CpMode::Scale,
        factors: [2.0, 1.0, 1.0],
        ..line
    };
    let Some(Ok(Input::Surface(after, _))) = apply_edits(&even, &[wider], None) else {
        panic!("scaled");
    };
    assert!(after.point(5, 2).distance(DVec3::new(65.0, 20.0, 0.0)) < 1e-9);
}

#[test]
fn a_half_meets_its_image_without_a_kink() {
    // The half rises to the plane x = 0 with a slope of one degree.
    let slope = 1f64.to_radians().tan();
    let s = net(8, 7, |i, j| {
        10.0 * slope * i as f64 + 0.3 * (j * j - j) as f64
    });
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::Y,
        y: DVec3::Z,
    };
    let kink = |s: &BsplineSurface, v: f64| {
        let n = s.normal(DVec2::new(0.0, v));
        2.0 * n.dot(DVec3::X).abs().asin()
    };
    // At v = 0 the row runs along y: the slope is all of the tilt.
    let before = kink(&s, 0.0).to_degrees();
    assert!((before - 2.0).abs() < 1e-3, "{before}");
    let input = Input::Surface(s, true);
    let Ok(Input::Surface(half, _)) = halve(input.clone(), &plane, true) else {
        panic!("halved");
    };
    for k in 0..=10 {
        assert!(kink(&half, f64::from(k) / 10.0) < 1e-7);
    }
    let off = Plane {
        origin: DVec3::X * 30.0,
        ..plane
    };
    let made = halve(input, &off, true);
    assert_eq!(made.unwrap_err().key, "err_ff_half_border");
}

#[test]
fn what_an_edit_stores_reads_back() {
    let edit = CpEdit {
        held: [1, 2, 3, 0],
        across: Some(CpReach {
            radius: 4,
            law: CpLaw::Bell,
        }),
        ..lift([1, 2], 0.1)
    };
    let text = serde_json::to_string(&edit).unwrap();
    assert_eq!(serde_json::from_str::<CpEdit>(&text).unwrap(), edit);
    // One stored before the sets of points keeps its square reach.
    let old = r#"{"index":[1,1],"mode":"Normal","law":"Bell","radius":2,"distance":3.0}"#;
    let old: CpEdit = serde_json::from_str(old).unwrap();
    assert!(!old.apart && old.also.is_empty() && old.factors == [1.0; 3]);
    let half: CpHalf = serde_json::from_str(r#"{"plane":{"Plane":3}}"#).unwrap();
    assert!(!half.smooth);
}
