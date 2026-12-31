// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands keep every rule and count what they should.

use crate::cage::{Cage, CageError, ENDLESS};
use crate::edit::{bridge, cut_loop, delete, fill, mirrored, push_out, weld, LoopAt};
use crate::skin::skin;
use crate::start::block;
use glam::DVec3;

fn cube() -> Cage {
    block(DVec3::ZERO, DVec3::splat(2.0), [1; 3]).unwrap()
}

/// Points less edges plus faces: 2 for a closed cage without a way through.
fn round(cage: &Cage) -> i64 {
    cage.points.len() as i64 - cage.edges().len() as i64 + cage.faces.len() as i64
}

/// The face whose middle lies furthest along `way`.
fn towards(cage: &Cage, way: DVec3) -> usize {
    let far = |k: &usize| cage.middle(*k).dot(way);
    (0..cage.faces.len())
        .max_by(|a, b| far(a).total_cmp(&far(b)))
        .unwrap()
}

#[test]
fn a_face_pushed_out() {
    let mut cage = cube();
    let top = towards(&cage, DVec3::Z);
    let on_top = [cage.faces[top][0], cage.faces[top][1]];
    cage.set_sharp(on_top, 2.0);
    let out = push_out(&cage, &[top], 1.5).unwrap();
    assert_eq!((out.points.len(), out.faces.len()), (12, 10));
    assert_eq!(round(&out), 2);
    assert!(out.is_closed());
    assert!((out.middle(top).z - 2.5).abs() < 1e-12);
    // The sharp edge stays at the foot.
    assert_eq!(out.sharp(on_top), 2.0);
    assert!(skin(&out, 1).unwrap().sheet.free_edges().is_empty());
}

#[test]
fn a_sheet_pushed_out_is_a_body() {
    let cage = Cage {
        points: vec![DVec3::ZERO, DVec3::X, DVec3::new(1.0, 1.0, 0.0), DVec3::Y],
        faces: vec![vec![0, 1, 2, 3]],
        ..Cage::default()
    };
    let out = push_out(&cage, &[0], 1.0).unwrap();
    assert!(out.is_closed());
    assert_eq!((out.points.len(), out.faces.len()), (8, 6));
    let volume: f64 = (0..6).map(|k| out.area(k).dot(out.middle(k))).sum();
    assert!((volume / 3.0 - 1.0).abs() < 1e-12);
}

#[test]
fn a_loop_round_a_box() {
    let mut cage = cube();
    let up = (cage.edges().into_iter()).find(|e| {
        let [a, b] = e.map(|p| cage.points[p as usize]);
        a.z != b.z
    });
    let up = up.unwrap();
    cage.set_sharp(up, ENDLESS);
    let out = cut_loop(&cage, up, 0.25).unwrap();
    assert_eq!((out.points.len(), out.faces.len()), (12, 10));
    assert_eq!(round(&out), 2);
    let z = cage.points[up[0] as usize].z * 0.5;
    assert!(out.points[8..].iter().all(|p| (p.z - z).abs() < 1e-12));
    assert_eq!(out.creases.len(), 2);
    assert_eq!(cut_loop(&cage, up, 1.0), Err(CageError::BadValue));
}

#[test]
fn a_loop_ends_at_a_face_of_three_sides() {
    // Two squares and a triangle in a row.
    let p = [[0, 0], [1, 0], [2, 0], [0, 1], [1, 1], [2, 1], [3, 0]];
    let cage = Cage {
        points: p
            .map(|[x, y]| DVec3::new(f64::from(x), f64::from(y), 0.0))
            .to_vec(),
        faces: vec![vec![0, 1, 4, 3], vec![1, 2, 5, 4], vec![2, 6, 5]],
        ..Cage::default()
    };
    let out = cut_loop(&cage, [0, 3], 0.5).unwrap();
    assert_eq!(out.faces.len(), 5);
    assert_eq!(out.faces[2].len(), 4);
}

/// Two boxes joined by a band, and a way through one of them.
#[test]
fn bridges() {
    let (mut a, b) = (cube(), cube());
    let right = towards(&a, DVec3::X);
    let left = towards(&b, -DVec3::X) + a.faces.len();
    let n = a.points.len() as u32;
    a.points
        .extend(b.points.iter().map(|p| *p + DVec3::X * 5.0));
    a.faces
        .extend(b.faces.iter().map(|f| f.iter().map(|p| p + n).collect()));
    let one = bridge(&a, LoopAt::Face(right), LoopAt::Face(left)).unwrap();
    assert_eq!((one.points.len(), one.faces.len()), (16, 14));
    assert_eq!(round(&one), 2);
    // Straight across: no edge of the band is longer than the gap.
    for f in &one.faces[10..] {
        for (a, b) in crate::cage::sides(f) {
            let way = one.points[a as usize] - one.points[b as usize];
            assert!(way.length() <= 3.0 + 1e-12);
        }
    }
    let plate = block(DVec3::ZERO, DVec3::new(3.0, 3.0, 1.0), [3, 3, 1]).unwrap();
    let middle = |z: f64| {
        let at = DVec3::Z * z;
        LoopAt::Face(
            (0..plate.faces.len())
                .find(|k| plate.middle(*k).distance(at) < 1e-9)
                .unwrap(),
        )
    };
    let ring = bridge(&plate, middle(0.5), middle(-0.5)).unwrap();
    assert_eq!(round(&ring), 0);
    assert!(ring.is_closed());
}

#[test]
fn a_hole_filled_and_points_as_one() {
    let cage = cube();
    let top = towards(&cage, DVec3::Z);
    let edge = [cage.faces[top][0], cage.faces[top][1]];
    let open = delete(&cage, &[top]).unwrap();
    assert!(!open.is_closed());
    let shut = fill(&open, edge).unwrap();
    assert!(shut.is_closed() && shut.faces.len() == 6);
    assert_eq!(fill(&shut, edge), Err(CageError::Loop));
    // The four points of the top as one: a pyramid.
    let all = cage.faces[top].clone();
    let tent = weld(&cage, &all).unwrap();
    assert_eq!((tent.points.len(), tent.faces.len()), (5, 5));
    assert!(tent.points.iter().any(|p| p.distance(DVec3::Z) < 1e-12));
}

#[test]
fn the_other_half() {
    let whole = block(DVec3::ZERO, DVec3::splat(2.0), [2, 1, 1]).unwrap();
    let gone: Vec<usize> = (0..whole.faces.len())
        .filter(|k| whole.middle(*k).x < 0.0)
        .collect();
    let half = delete(&whole, &gone).unwrap();
    let out = mirrored(&half, DVec3::ZERO, DVec3::X, 1e-3, false).unwrap();
    assert!(out.is_closed());
    assert_eq!((out.points.len(), out.faces.len()), (12, 10));
    assert!(out.creases.is_empty());
    let sharp = mirrored(&half, DVec3::ZERO, DVec3::X, 1e-3, true).unwrap();
    assert_eq!(sharp.creases.len(), 4);
    assert_eq!(
        mirrored(&whole, DVec3::ZERO, DVec3::X, 1e-3, true),
        Err(CageError::Across)
    );
}

/// What a file may hold: each a refusal, whichever way it is asked.
#[test]
fn a_cage_that_is_none_is_refused_everywhere() {
    let with = |f: &dyn Fn(&mut Cage)| {
        let mut c = cube();
        f(&mut c);
        c
    };
    let far = [f64::NAN, f64::INFINITY, 1e300];
    let mut bad: Vec<Cage> = (far.into_iter())
        .map(|x| with(&|c: &mut Cage| c.points[0].x = x))
        .collect();
    bad.extend([
        Cage::default(),
        with(&|c| c.points.clear()),
        with(&|c| c.points.truncate(1)),
        with(&|c| c.faces[0][0] = 99),
        with(&|c| c.corners = vec![99]),
        with(&|c| {
            let (edge, sharp) = ([0, 1], f64::INFINITY);
            c.creases = vec![crate::Crease { edge, sharp }];
        }),
    ]);
    let foot = |p: DVec3| p;
    for c in &bad {
        assert!(c.check().is_err(), "{c:?}");
        assert!(skin(c, 1).is_err() && crate::on_skin(c).is_err());
        assert!(crate::through_points(c).is_err() && crate::pull(c, 0).is_err());
        assert!(push_out(c, &[0], 1.0).is_err() && delete(c, &[0]).is_err());
        assert!(cut_loop(c, [0, 1], 0.5).is_err() && fill(c, [0, 1]).is_err());
        assert!(bridge(c, LoopAt::Face(0), LoopAt::Face(1)).is_err());
        assert!(weld(c, &[0, 1]).is_err());
        assert!(mirrored(c, DVec3::ZERO, DVec3::X, 0.1, false).is_err());
        assert!(crate::drawn_to(c, &foot).is_err() && crate::off(c, &foot).is_err());
    }
    // No size at all.
    let point = with(&|c| c.points.fill(DVec3::ONE));
    assert_eq!(skin(&point, 1).unwrap_err(), CageError::BadValue);
    // A point beside it is no harm to the skin, but nothing can be drawn to it.
    let more = with(&|c| c.points.push(DVec3::ZERO));
    assert!(skin(&more, 1).is_ok());
    assert_eq!(crate::drawn_to(&more, &foot), Err(CageError::BadValue));
    for few in 0..3 {
        assert!(crate::outline(&vec![DVec3::ONE; few]).is_err());
    }
}
