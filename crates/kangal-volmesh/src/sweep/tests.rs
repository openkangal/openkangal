// SPDX-License-Identifier: AGPL-3.0-or-later
//! The thickness of layers.

use super::*;
use kangal_geom::brep::CoEdge;

/// Eight layers, the last four times as thick as the first: `q = 4^(1/7)`, the first
/// `(q - 1) / (q^8 - 1)` of the way.
#[test]
fn crowded_layers_grow_evenly() {
    let steps = fractions(8, Bias::Start(4.0));
    assert!((growth(&steps) - 1.219_014).abs() < 1e-6);
    assert!((2.0 * steps[1] - 0.113_009).abs() < 1e-6, "{}", steps[1]);
    assert_eq!((steps.len(), steps[8]), (9, 1.0));
    assert_eq!(growth(&fractions(1, Bias::Even)), 1.0);
}

/// The far side of each face runs as its side on the start does: from where the first
/// way up ends to where the last one ends. Run backwards, all layers were twisted.
#[test]
fn both_sides_of_a_face_run_the_same_way() {
    use kangal_geom::geom::Frame;
    use kangal_geom::primitive::{make_box, make_cylinder};
    let solids = [
        make_box(&Frame::WORLD, 4.0, 3.0, 2.0).unwrap(),
        make_cylinder(&Frame::WORLD, 2.0, 5.0).unwrap(),
    ];
    for s in solids {
        let far = |c| {
            let CoEdge { edge, reversed } = c;
            s.coedge_start(CoEdge {
                edge,
                reversed: !reversed,
            })
        };
        let way = way::find(&s, None).unwrap();
        for l in way.links() {
            let [first, last] = l.ups;
            assert_eq!(s.coedge_start(l.low), s.coedge_start(first));
            assert_eq!(far(l.low), s.coedge_start(last));
            assert_eq!(s.coedge_start(l.high), far(first));
            assert_eq!(far(l.high), far(last));
        }
    }
}
