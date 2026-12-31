// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a Tangent Chain may turn (docs/design/selection.md §1).

use crate::command::SelItem;
use crate::common::products::pad;
use crate::naming::SubRef;
use crate::options::RowValue;
use crate::selecting::going_on::CHAIN_TURN;
use crate::session::Session;
use glam::{DVec2, DVec3};

/// A block whose long side turns by `degrees` in its middle, at (50, 0).
fn bent_block(degrees: f64) -> Session {
    let mut s = Session::new();
    let on = DVec2::new(50.0, 0.0) + 50.0 * DVec2::from_angle(degrees.to_radians());
    let p = [
        DVec2::ZERO,
        DVec2::new(50.0, 0.0),
        on,
        DVec2::new(100.0, 40.0),
        DVec2::new(0.0, 40.0),
    ];
    let outline = move |s: &mut Session| {
        assert!(s.run("profile"));
        for i in 0..6 {
            s.point(p[i % 5], 0.0);
        }
    };
    pad(&mut s, false, outline, 10.0);
    s
}

/// How many edges and how many faces the chain has from the first half of the
/// bent side, with the setting at `turn` degrees.
fn chains(s: &mut Session, turn: f64) -> (usize, usize) {
    let mut options = s.options().clone();
    options.set(&CHAIN_TURN, &RowValue::Number(turn)).unwrap();
    s.set_options(options);
    let shape = &s.cx.build.shapes[0];
    let solid = &shape.solid;
    let near = |p: DVec3, q: DVec3| p.distance(q) < 1e-6;
    let edge = (0..solid.edges.len())
        .find(|&e| {
            let e = &solid.edges[e];
            near(e.eval(0.5 * (e.t0 + e.t1)), DVec3::new(25.0, 0.0, 10.0))
        })
        .expect("the upper edge of the first half");
    let top = |f: usize| solid.faces[f].normal(DVec2::ZERO).z.abs() > 0.5;
    let side = (solid.edge_faces(edge).into_iter())
        .find(|&f| !top(f))
        .expect("the face under it");
    let feature = shape.feature;
    let names = [SubRef::Edge(edge), SubRef::Face(side)].map(|sub| shape.name_of(sub));
    let [edges, faces] = names.map(|name| {
        s.neighbours("select_tangent", &[SelItem::Sub { feature, name }])
            .len()
    });
    (edges, faces)
}

#[test]
fn a_chain_goes_over_a_seam_that_turns_less_than_the_setting() {
    let mut s = bent_block(0.3);
    assert_eq!(chains(&mut s, 0.5), (2, 2));
    assert_eq!(chains(&mut s, 0.1), (1, 1));
    // Untouched, it goes as far as it always did.
    assert_eq!(chains(&mut s, 0.0), (2, 2));
}

#[test]
fn untouched_edges_go_on_up_to_one_degree_and_faces_up_to_half() {
    let mut s = bent_block(0.7);
    assert_eq!(chains(&mut s, 0.0), (2, 1));
    assert_eq!(chains(&mut s, 0.5), (1, 1));
    assert_eq!(chains(&mut s, 1.0), (2, 2));
}
