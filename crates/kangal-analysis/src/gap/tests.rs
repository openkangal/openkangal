// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gaps between walls laid out by hand.

use super::plane::Walls;
use super::*;

const LINE: TurningLine = TurningLine {
    point: DVec3::ZERO,
    along: DVec3::Z,
};
const AROUND: usize = 24;

/// A tube of radius `r` from 0 to `high` as nodes and triangles, looking out or in.
fn tube(r: f64, high: f64, out: bool, first: usize) -> (Vec<DVec3>, Vec<[usize; 3]>) {
    let at = |i: usize, z: f64| {
        let a = std::f64::consts::TAU * i as f64 / AROUND as f64;
        DVec3::new(r * a.cos(), r * a.sin(), z)
    };
    let nodes = [0.0, high].into_iter();
    let nodes = nodes.flat_map(|z| (0..AROUND).map(move |i| at(i, z)));
    let mut triangles = Vec::new();
    for i in 0..AROUND {
        let j = (i + 1) % AROUND;
        let [a, b, c, d] = [i, j, j + AROUND, i + AROUND].map(|n| n + first);
        triangles.extend([[a, b, c], [a, c, d]]);
    }
    if !out {
        triangles.iter_mut().for_each(|t| t.swap(1, 2));
    }
    (nodes.collect(), triangles)
}

/// A shaft of 10 mm in a housing of 10.5 mm.
fn shaft() -> GapWatch {
    let (mut nodes, turning) = tube(10.0, 20.0, true, 0);
    let (others, standing) = tube(10.5, 30.0, false, nodes.len());
    nodes.extend(others);
    let side = |triangles: Vec<[usize; 3]>| {
        let all: BTreeSet<usize> = triangles.iter().flatten().copied().collect();
        Side {
            triangles,
            nodes: all.into_iter().collect(),
        }
    };
    let mut out = GapWatch {
        line: LINE,
        nodes,
        turning: side(turning),
        standing: side(standing),
        places: Vec::new(),
    };
    out.places = [true, false]
        .into_iter()
        .flat_map(|t| out.look(t))
        .collect();
    out
}

/// The shaft grows by `shaft` and the housing by `housing`, along the radius.
fn grown(w: &GapWatch, shaft: f64, housing: f64) -> Vec<DVec3> {
    let of = |(i, p): (usize, &DVec3)| {
        let by = if i < 2 * AROUND { shaft } else { housing };
        p.truncate().normalize().extend(0.0) * by
    };
    w.nodes.iter().enumerate().map(of).collect()
}

fn least(all: &[f64]) -> f64 {
    all.iter().copied().fold(f64::INFINITY, f64::min)
}

#[test]
fn a_round_gap_closes_by_the_growth_of_both() {
    let w = shaft();
    let still = w.at(&vec![DVec3::ZERO; w.nodes.len()], 0.0);
    assert!((least(&still) - 0.5).abs() < 1e-9);
    // The flats of a coarse round do not count: only how far the nodes are out.
    let moved = grown(&w, 0.2, 0.05);
    let gaps = w.at(&moved, 0.0);
    assert!((least(&gaps) - 0.35).abs() < 1e-9, "{}", least(&gaps));
    assert!((least(&w.at(&moved, 0.1)) - 0.25).abs() < 1e-9);
    let first = w.places().iter().position(|p| p.turns).unwrap();
    assert!((w.closes(first, &moved) - 0.2).abs() < 1e-9);
}

#[test]
fn an_overlap_is_below_zero() {
    let w = shaft();
    let gaps = w.at(&grown(&w, 0.6, 0.0), 0.0);
    assert!((least(&gaps) + 0.1).abs() < 1e-9, "{}", least(&gaps));
}

/// One turned node far out rubs all the way round.
#[test]
fn every_angle_of_the_housing_is_passed() {
    let w = shaft();
    let mut moved = vec![DVec3::ZERO; w.nodes.len()];
    // The housing is dented at the angle opposite to a bulge of the shaft.
    moved[0] = DVec3::X * 0.3;
    let dent = 2 * AROUND + AROUND / 2;
    moved[dent] = DVec3::X * 0.3;
    assert!(w.nodes[dent].x < 0.0);
    let gaps = w.at(&moved, 0.0);
    assert!((least(&gaps) + 0.1).abs() < 1e-6, "{}", least(&gaps));
}

/// A wall straight ahead, one behind that looks the same way, and one that
/// looks away.
#[test]
fn only_the_wall_ahead_counts() {
    let laid = [
        DVec2::new(0.0, 1.0),
        DVec2::new(0.0, -1.0),
        DVec2::new(-9.0, 1.0),
        DVec2::new(-9.0, -1.0),
        DVec2::new(-0.5, 1.0),
        DVec2::new(-0.5, -1.0),
    ];
    let away = DVec2::new(-1.0, 0.0);
    let all = [([0, 1, 1], away), ([2, 3, 3], away), ([4, 5, 5], -away)];
    let walls = Walls::new(all.into_iter(), &laid);
    let p = DVec2::new(-1.0, 0.0);
    assert_eq!(walls.nearest_to(p, DVec2::X), Some(DVec2::X));
    assert_eq!(walls.nearest_to(p, -DVec2::X), None);
    assert!((walls.along(p, DVec2::X, 1.0, 0.1) - 1.0).abs() < 1e-12);
    // Beyond the end of the wall: to its end.
    let beside = DVec2::new(-1.0, 2.0);
    let found = walls.along(beside, DVec2::X, 1.0, 1.0);
    assert!((found - 2f64.sqrt()).abs() < 1e-12, "{found}");
}

/// A node the mesh left on the chord of its edge is taken where the bore is drawn;
/// from its own place the housing would reach into the shaft.
#[test]
fn a_node_on_a_chord_is_no_dent() {
    let mut w = shaft();
    let pulled = 2 * AROUND + 3;
    w.nodes[pulled].x *= 0.97;
    w.nodes[pulled].y *= 0.97;
    let look = |w: &GapWatch| [true, false].into_iter().flat_map(|t| w.look(t)).collect();
    w.places = look(&w);
    let still = vec![DVec3::ZERO; w.nodes.len()];
    assert!(least(&w.at(&still, 0.0)) < 0.4);
    let bore = Surface::Cylinder(kangal_geom::surface::Cylinder {
        frame: kangal_geom::geom::Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap(),
        radius: 10.5,
    });
    onto(&bore, 2 * AROUND..4 * AROUND, &mut w.nodes);
    w.places = look(&w);
    assert!((least(&w.at(&still, 0.0)) - 0.5).abs() < 1e-9);
}
