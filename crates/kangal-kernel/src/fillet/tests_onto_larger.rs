// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges that end on larger earlier rounds
//! (docs/design/fillet-corners.md §2b).

use super::tests::*;
use super::*;

const TOP: f64 = 30.0;

/// A block of 60 x 40 x 30 with the edges of its top rounded at 6.
fn rounded_block() -> (Solid, Solid) {
    let block = bx([0.0; 3], [60.0, 40.0, TOP]);
    let rounded = fillet(&block, &top_edges(&block), 6.0).unwrap().solid;
    (block, rounded)
}

fn ends(s: &Solid, e: EdgeId) -> [DVec3; 2] {
    let e = &s.edges[e];
    [s.vertices[e.start], s.vertices[e.end]]
}

fn top_edges(s: &Solid) -> Vec<EdgeId> {
    (0..s.edges.len())
        .filter(|&e| ends(s, e).iter().all(|p| (p.z - TOP).abs() < 1e-9))
        .collect()
}

fn upright_edges(s: &Solid) -> Vec<EdgeId> {
    (0..s.edges.len())
        .filter(|&e| {
            let [p, q] = ends(s, e);
            (p - q).cross(DVec3::Z).length() < 1e-9
        })
        .collect()
}

/// The volume of the block with its top at 6 and the edges `upright` at 2 in
/// one fillet.
fn at_once(block: &Solid, upright: &[EdgeId]) -> f64 {
    let own: Vec<(EdgeId, f64)> = (top_edges(block).into_iter().map(|e| (e, 6.0)))
        .chain(upright.iter().map(|&e| (e, 2.0)))
        .collect();
    let all: Vec<EdgeId> = own.iter().map(|o| o.0).collect();
    let spec = FilletSpec {
        own_size: own,
        ..FilletSpec::new(2.0)
    };
    integrated(&fillet_spec(block, &all, &spec).unwrap().solid)
}

/// The upright edges at 2 after the top at 6 give the body that all of them
/// in one fillet give, and the rounds of the top keep their faces.
#[test]
fn a_smaller_fillet_ends_in_a_corner_on_larger_earlier_ones() {
    let (block, rounded) = rounded_block();
    let upright = upright_edges(&rounded);
    assert_eq!(upright.len(), 4);
    let r = fillet(&rounded, &upright, 2.0).unwrap();
    let expected = at_once(&block, &upright_edges(&block));
    close(exact(&rounded, &r), expected, 1e-6);

    assert_eq!(fillets(&r), 4);
    let kept = (0..rounded.faces.len())
        .filter(|&f| matches!(rounded.faces[f].surface, Surface::Cylinder(_)))
        .filter(|&f| {
            let is = |x: &FilletFace| matches!(x, FilletFace::Input { face, .. } if *face == f);
            r.faces.iter().filter(|x| is(x)).count() == 1
        })
        .count();
    assert_eq!(kept, 4);
}

/// One edge of the four: the other corners of the top stay the mitres they
/// were, and only one corner is new.
#[test]
fn the_other_corners_keep_their_mitres() {
    let (block, rounded) = rounded_block();
    let r = fillet(&rounded, &upright_edges(&rounded)[..1], 2.0).unwrap();
    assert_eq!((fillets(&r), corners(&r)), (1, 1));
    // Every corner of the block is alike.
    let expected = at_once(&block, &upright_edges(&block)[..1]);
    close(exact(&rounded, &r), expected, 1e-6);
}
