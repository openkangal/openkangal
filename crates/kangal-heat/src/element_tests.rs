// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces and rules of the elements of every shape against each other.

use super::*;
use crate::vec3::cross;

/// Twice the area vector of a flat triangle.
fn twice([a, b, c]: [V3; 3]) -> V3 {
    cross(sub(b, a), sub(c, a))
}

/// One element of `ty`, sheared, or with bent faces.
fn one(ty: ElementType, bend: f64) -> Mesh {
    let nodes = (0..ty.node_count()).map(|n| {
        let [r, s, t] = node_place(ty, n);
        [
            r + 0.2 * s + bend * s * t,
            1.3 * s - bend * r * t,
            t + 0.1 * r + bend * r * s,
        ]
    });
    Mesh {
        nodes: nodes.collect(),
        blocks: vec![kangal_field::ElementBlock {
            ty,
            conn: (0..ty.node_count() as u32).collect(),
        }],
        ..Mesh::default()
    }
}

#[test]
fn the_weights_of_every_rule_give_the_volume() {
    for ty in ElementType::ALL {
        let mesh = one(ty, 0.05);
        let element = Element::of(&mesh, 0);
        let want = kangal_field::element_volumes(&mesh)[0];
        let volume = |rule: &[(Bary, f64)]| -> f64 {
            let one = |(l, w): &(Bary, f64)| w * element.at(l).unwrap().volume;
            rule.iter().map(one).sum()
        };
        for rule in [element.conduction_rule(), element.product_rule()] {
            assert!((volume(rule) / want - 1.0).abs() < 1e-12, "{ty:?}");
        }
        assert!((element.volume().unwrap() / want - 1.0).abs() < 1e-12);
    }
}

/// The pieces of the faces close around the element: their area vectors add up
/// to nothing and point outwards, and what they enclose is its volume.
#[test]
fn the_pieces_of_the_faces_close() {
    for ty in ElementType::ALL {
        for (bend, allowed) in [(0.0, 1e-12), (0.05, 0.02)] {
            let mesh = one(ty, bend);
            let element = Element::of(&mesh, 0);
            let (mut sum, mut six) = ([0.0; 3], 0.0);
            for face in 0..ty.faces().len() {
                for piece in element.flat_pieces(face) {
                    let t = piece.map(|l| element.place(&l));
                    let area = twice(t);
                    (0..3).for_each(|k| sum[k] += area[k]);
                    six += (0..3).map(|k| area[k] * t[0][k]).sum::<f64>();
                }
            }
            let volume = element.volume().unwrap();
            assert!(norm(sum) < 1e-12, "{ty:?} {bend}: {sum:?}");
            assert!((six / 6.0 / volume - 1.0).abs() < allowed, "{ty:?} {bend}");
        }
    }
}

/// The weights on the halves of a face give the area of its pieces.
#[test]
fn the_area_of_a_flat_face_is_that_of_its_pieces() {
    for ty in ElementType::ALL {
        let mesh = one(ty, 0.0);
        let element = Element::of(&mesh, 0);
        for face in 0..ty.faces().len() {
            let mut area = 0.0;
            for half in element.halves(face) {
                for (l, w) in TRIANGLE {
                    let at = [0, 1, 2].map(|k| (0..3).map(|i| l[i] * half[i][k]).sum());
                    area += w * norm(element.area(face, at));
                }
            }
            let pieces = element.flat_pieces(face).into_iter();
            let flat = pieces.map(|t| 0.5 * norm(twice(t.map(|l| element.place(&l)))));
            let flat: f64 = flat.sum();
            assert!((area / flat - 1.0).abs() < 1e-12, "{ty:?} {face}");
        }
    }
}
