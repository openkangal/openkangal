// SPDX-License-Identifier: AGPL-3.0-or-later
//! False peaks on an L and a block whose stresses are written down.

use super::*;
use crate::skin::skin;
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;

/// The order of the stress at an inner corner of 90 degrees (Williams, 1952).
const ORDER: f64 = 0.4555;

struct Made {
    nodes: Vec<DVec3>,
    triangles: Vec<[u32; 3]>,
    /// 0 on the plane x = -1, else 1 to 3 by the axis square to it.
    faces: Vec<u32>,
}

impl Made {
    fn of(mesh: &Mesh) -> Made {
        let nodes: Vec<DVec3> = mesh.nodes.iter().map(|p| DVec3::from(*p)).collect();
        let triangles = skin(mesh);
        let on = |t: &[u32; 3]| t.iter().all(|n| nodes[*n as usize].x < -1.0 + 1e-9);
        let axis = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|n| nodes[n as usize]);
            let normal = (b - a).cross(c - a).abs();
            (0..3).fold(0, |m, k| if normal[k] > normal[m] { k } else { m })
        };
        let face = |t: &[u32; 3]| if on(t) { 0 } else { 1 + axis(t) as u32 };
        let faces = triangles.iter().map(face).collect();
        Made {
            triangles,
            faces,
            nodes,
        }
    }

    fn skin(&self) -> SkinOf<'_> {
        SkinOf {
            nodes: &self.nodes,
            triangles: &self.triangles,
            parabolic: false,
            faces: &self.faces,
        }
    }
}

/// The square from -1 to 1 without its quarter x > 0, y < 0, one layer thick,
/// `n` elements to a unit.
fn l_plate(n: usize) -> Made {
    let g = linspace(-1.0, 1.0, 2 * n);
    let mut mesh = box_tet4(&g, &g, &[0.0, 1.0 / n as f64]);
    let nodes = &mesh.nodes;
    let middle = |tet: &[u32], k: usize| tet.iter().map(|&i| nodes[i as usize][k]).sum::<f64>();
    let kept = mesh.blocks[0].conn.chunks(4);
    let kept = kept.filter(|t| !(middle(t, 0) > 0.0 && middle(t, 1) < 0.0));
    let kept: Vec<u32> = kept.flatten().copied().collect();
    mesh.blocks[0].conn = kept;
    Made::of(&mesh)
}

/// `even` everywhere, and what the corner at the origin adds.
fn cornered(made: &Made, even: f64) -> Vec<f64> {
    let of = |p: &DVec3| even + 100.0 * p.truncate().length().max(1e-3).powf(-ORDER);
    made.nodes.iter().map(of).collect()
}

#[test]
fn the_corner_is_false_and_the_peak_away_from_it_is_given() {
    let made = l_plate(16);
    let skin = made.skin();
    let lines = skin.endless_lines(None, &[]);
    assert!(!lines.is_empty());
    let mut values = cornered(&made, 50.0);
    let bump = DVec3::new(-0.75, 0.75, 0.0);
    let place = made.nodes.iter().position(|p| p.distance(bump) < 1e-9);
    let place = place.expect("a node there");
    values[place] = 400.0;
    let found = skin.highest(&values, &lines, 10);
    assert!(found.len() > 1 && found.len() <= 10);
    let cause = found[0].cause.expect("the corner");
    assert!(matches!(cause, Cause::InnerCorner { degrees } if (degrees - 270.0).abs() < 1e-6));
    let own = found.iter().find(|p| p.node == place);
    assert_eq!(own.expect("the other peak").cause, None);
    let away = skin.away(&values, &lines).unwrap();
    assert!(away.node == place && away.settled && away.left_out > 0.0);
}

/// The value at the corner grows by a third with each finer mesh; the one
/// away from it does not, and it is said whether it still falls.
/// The same angle inside one face of the part is only how its elements lie.
#[test]
fn a_face_has_no_corner_in_it() {
    let mut made = l_plate(4);
    made.faces.fill(7);
    assert!(made.skin().endless_lines(None, &[]).is_empty());
}

#[test]
fn the_value_away_does_not_grow_with_the_mesh() {
    let value = |n: usize, even: f64| {
        let made = l_plate(n);
        let values = cornered(&made, even);
        let skin = made.skin();
        let away = skin.away(&values, &skin.endless_lines(None, &[])).unwrap();
        (values[away.node], away.settled)
    };
    for (even, settled) in [(2000.0, true), (0.0, false)] {
        let (coarse, fine) = (value(16, even), value(32, even));
        assert_eq!((coarse.1, fine.1), (settled, settled));
        assert!(
            (coarse.0 / fine.0 - 1.0).abs() < 0.05,
            "{coarse:?} {fine:?}"
        );
    }
}

#[test]
fn a_part_without_a_corner_has_its_largest_value() {
    let g = linspace(-1.0, 1.0, 4);
    let made = Made::of(&box_tet4(&g, &g, &g));
    let values: Vec<f64> = made.nodes.iter().map(|p| 5.0 + p.y).collect();
    let skin = made.skin();
    let away = skin.away(&values, &skin.endless_lines(None, &[])).unwrap();
    assert!(away.settled && away.left_out == 0.0 && values[away.node] == 6.0);
}

/// A clamp has a border without a limit. A face that only slides is a plane
/// of symmetry: the peak of half a hole lies on its border and is real.
#[test]
fn a_mirror_has_no_false_border() {
    let g = linspace(-1.0, 1.0, 4);
    let made = Made::of(&box_tet4(&g, &g, &g));
    let empty = |hold: Hold| {
        let support = Restraint {
            hold,
            faces: vec![0],
            narrow: Vec::new(),
        };
        made.skin().endless_lines(None, &[support]).is_empty()
    };
    let directions = |values| Hold::Directions {
        axes: crate::Axes::Part,
        values,
    };
    assert!(!empty(Hold::Clamp));
    assert!(empty(Hold::Slide));
    // Square to the face alone, and along it alone.
    assert!(empty(directions([Some(0.0), None, None])));
    assert!(!empty(directions([None, Some(0.0), None])));
    let bed = Hold::Elastic {
        across: 1.0,
        along: 1.0,
    };
    assert!(empty(bed));
    assert!(ends_sharply(Held::Square, 135.0) && !ends_sharply(Held::Square, 90.0));
}

#[test]
fn the_nearest_line_is_the_one_a_search_of_all_finds() {
    let line = |i: usize| {
        let t = i as f64;
        let at = DVec3::new((7.0 * t) % 31.0, (3.0 * t) % 11.0, (5.0 * t) % 13.0);
        EndlessLine {
            ends: [at, at + DVec3::new(1.0, 0.5 * (t % 3.0), 0.0)],
            size: 0.5 + (t % 4.0),
            cause: Cause::SupportBorder,
        }
    };
    let all: Vec<EndlessLine> = (0..60).map(line).collect();
    let lines = EndlessLines::of(all.clone());
    for i in 0..40 {
        let t = i as f64;
        let p = DVec3::new((3.7 * t) % 33.0, (2.3 * t) % 12.0, (1.9 * t) % 14.0);
        let reaches = |l: &EndlessLine| {
            let [a, b] = l.ends.map(|p| p.to_array());
            segment_distance(p.to_array(), a, b) / (REACH * l.size)
        };
        let least = all.iter().map(reaches).fold(f64::INFINITY, f64::min);
        assert!((lines.nearest(p).unwrap().reaches() - least).abs() < 1e-12);
    }
}

#[test]
fn the_largest_of_several_steps_knows_its_step() {
    let steps: [&[f64]; 4] = [&[], &[1.0, 5.0], &[2.0, 4.0], &[]];
    let (most, of) = largest_of(steps.into_iter());
    assert_eq!((most, of), (vec![2.0, 5.0], vec![2, 1]));
}
