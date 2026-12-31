// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part bent against its warping, in rounds: a flat strip needs one, on a
//! bridge the rest falls every round.

use super::never;
use crate::{
    bend_in_rounds, build, Floor, Grid, Material, Plan, PrintError, Reading, Rounds, Stays,
};
use glam::DVec3;
use kangal_kernel::geom::Tri;

/// The skin of a box from `lo` to `hi`, cut into squares of about `step`.
fn skin(lo: DVec3, hi: DVec3, step: f64) -> Vec<[DVec3; 3]> {
    let mut out = Vec::new();
    for a in 0..3 {
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        let count = |i: usize| ((hi[i] - lo[i]) / step).ceil().max(1.0) as usize;
        let (nb, nc) = (count(b), count(c));
        for upper in [false, true] {
            let at = |i: usize, j: usize| {
                let mut p = if upper { hi } else { lo };
                p[b] = lo[b] + (hi[b] - lo[b]) * i as f64 / nb as f64;
                p[c] = lo[c] + (hi[c] - lo[c]) * j as f64 / nc as f64;
                p
            };
            for i in 0..nb {
                for j in 0..nc {
                    let [p, q, r, s] = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                    let both = [[p, q, r], [p, r, s]];
                    // Outwards on both sides.
                    out.extend(both.map(|[x, y, z]| if upper { [x, y, z] } else { [x, z, y] }));
                }
            }
        }
    }
    out
}

/// How far the points of the skin `all` warp in cubes of `cell`, held below
/// up to `x = held`.
fn warps(all: &[DVec3], cell: f64, strain: f64, held: f64) -> Result<Vec<DVec3>, PrintError> {
    let tris: Vec<Tri> = all
        .chunks_exact(3)
        .map(|t| Tri {
            p: [t[0], t[1], t[2]],
            normal: (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero(),
            face: 0,
        })
        .collect();
    let grid = Grid::new(&tris, DVec3::Z, cell)?;
    let plan = Plan {
        material: Material {
            young: 200_000.0,
            poisson: 0.3,
            yields: None,
        },
        strain: [-strain, -strain, 0.0],
        keep: Vec::new(),
    };
    let built = build(&grid, &plan, &mut |_| {}, &never)?;
    let [nx, ny, _] = grid.frame.dims;
    let on = |n: &usize| {
        let i = n % (nx + 1);
        grid.frame.origin.x + i as f64 * grid.frame.cell <= held + 1e-9
    };
    let nodes: Vec<usize> = (0..(nx + 1) * (ny + 1)).filter(on).collect();
    let free = built.release(&grid, &Stays::At(nodes), &never)?;
    let own = Reading::new(&grid, &free.state);
    Ok(all.iter().map(|p| own.moved(*p)).collect())
}

const PLATE: Floor = Floor {
    up: DVec3::Z,
    at: 0.0,
};

/// Without the build: a way that hardly depends on the shape is taken away in
/// one round, one that does step by step.
#[test]
fn each_round_takes_away_what_was_left() {
    let points: Vec<DVec3> = {
        let at = |i| DVec3::new(f64::from(i), 0.0, 5.0);
        (0..11).map(at).collect()
    };
    let ask = Rounds {
        limit: 1e-3,
        most: 8,
        factor: 1.0,
    };
    let counts = vec![true; points.len()];
    let bow = |p: &DVec3| DVec3::Z * 0.02 * p.x * p.x;
    let mut same = |_: usize, s: &[DVec3]| Ok(s.iter().map(bow).collect());
    let one = bend_in_rounds(&points, &counts, Some(PLATE), &ask, &mut same).unwrap();
    assert_eq!((one.course.len(), one.best, one.reached), (2, 1, true));
    assert!((one.course[0].most - 2.0).abs() < 1e-12);
    assert!((one.moved[10].z + 2.0).abs() < 1e-12);
    // It warps more by 0.3 of what it is bent already.
    let mut more = |_: usize, s: &[DVec3]| {
        Ok(s.iter()
            .map(|p| bow(p) + DVec3::Z * 0.3 * (p.z - 5.0))
            .collect())
    };
    let some = bend_in_rounds(&points, &counts, Some(PLATE), &ask, &mut more).unwrap();
    let falls = some.course.windows(2).all(|w| w[1].most < 0.31 * w[0].most);
    assert!(falls && some.reached, "{:?}", some.course);
    // One that grows with each round is left at its best.
    let mut worse = |_: usize, s: &[DVec3]| {
        Ok(s.iter()
            .map(|p| bow(p) - DVec3::Z * 3.0 * (p.z - 5.0))
            .collect())
    };
    let none = bend_in_rounds(&points, &counts, Some(PLATE), &ask, &mut worse).unwrap();
    assert_eq!((none.best, none.course.len(), none.reached), (0, 3, false));
    assert!(none.moved.iter().all(|m| *m == DVec3::ZERO));
}

/// How a loose part lies is no error of it.
#[test]
fn a_turn_and_a_shift_do_not_count_for_a_loose_part() {
    let points = [
        DVec3::ZERO,
        DVec3::X * 10.0,
        DVec3::Y * 10.0,
        DVec3::new(3.0, 4.0, 5.0),
    ];
    let ask = Rounds {
        limit: 1e-6,
        most: 3,
        factor: 1.0,
    };
    let turn = DVec3::new(1e-3, -2e-3, 3e-3);
    let mut lies = |_: usize, s: &[DVec3]| {
        let way = |p: &DVec3| turn.cross(*p) + DVec3::ONE;
        Ok(s.iter().map(way).collect())
    };
    let own = bend_in_rounds(&points, &[true; 4], None, &ask, &mut lies).unwrap();
    assert_eq!((own.course.len(), own.reached), (1, true));
}

/// The skin of `boxes`, bent in rounds on their plate.
fn bent(boxes: &[[DVec3; 2]], strain: f64) -> crate::Bent {
    let all = boxes.iter().flat_map(|[lo, hi]| skin(*lo, *hi, 2.0));
    let points: Vec<DVec3> = all.flatten().collect();
    const CELL: f64 = 1.0;
    let ask = Rounds {
        limit: 0.1 * CELL,
        most: 6,
        factor: 1.0,
    };
    let counts = vec![true; points.len()];
    let mut own = |_: usize, s: &[DVec3]| warps(s, CELL, strain, 8.0);
    let out = bend_in_rounds(&points, &counts, Some(PLATE), &ask, &mut own).unwrap();
    let below = points
        .iter()
        .zip(&out.moved)
        .any(|(p, m)| p.z + m.z < -1e-9);
    assert!(!below, "nothing is printed below the plate");
    println!("{:?}", out.course);
    out
}

/// Flat on its plate a strip mostly gets shorter.
#[test]
fn a_strip_that_never_yields_needs_one_round() {
    let strip = [DVec3::ZERO, DVec3::new(40.0, 5.0, 4.0)];
    let own = bent(&[strip], 0.006);
    assert!(own.reached && own.course.len() == 2, "{:?}", own.course);
}

/// A beam on legs with a solid foot, of which only the foot stays.
#[test]
fn on_a_bridge_the_rest_falls_every_round() {
    let part = |from: f64, to: f64, low: f64, high: f64| {
        [DVec3::new(from, 0.0, low), DVec3::new(to, 5.0, high)]
    };
    let mut all = vec![part(0.0, 40.0, 5.0, 9.0), part(0.0, 8.0, 0.0, 5.5)];
    all.extend((0..7).map(|i| {
        let from = 12.0 + 4.0 * f64::from(i);
        part(from, from + 2.0, 0.0, 5.5)
    }));
    let own = bent(&all, 0.006);
    assert!(own.course[0].most > 0.3 && own.course.len() > 1);
    let falls = own.course.windows(2).all(|w| w[1].most < w[0].most);
    assert!(falls && own.reached, "{:?}", own.course);
}
