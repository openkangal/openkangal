// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::{make_box, make_cylinder};

fn joining(faces: Vec<FaceId>) -> MeshOptions {
    let mut o = MeshOptions::new(5.0);
    o.joined.faces = vec![faces];
    o
}

#[test]
fn conditions_alone_join_nothing() {
    let mut j = Joined {
        conditions: vec![vec![0]],
        ..Joined::default()
    };
    assert!(!j.is_set());
    j.by_rule = true;
    assert!(j.is_set());
}

#[test]
fn what_the_part_does_not_have_is_refused() {
    let s = make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let with = |faces: Vec<FaceId>, edges: Vec<EdgeId>, length: f64| Joined {
        lengths: vec![DetailLength {
            faces,
            edges,
            length,
        }],
        ..Joined::default()
    };
    assert!(with(vec![5], vec![11], 0.0).check(&s).is_ok());
    assert!(with(vec![6], vec![], 1.0).check(&s).is_err());
    assert!(with(vec![], vec![12], 1.0).check(&s).is_err());
    assert!(with(vec![1], vec![], -1.0).check(&s).is_err());
}

/// A face 2 wide is to go at 5, and how it bends no longer counts; a face as wide
/// as an element stays, and so does the wall of a thin pin, which would close up.
#[test]
fn only_narrow_faces_go_and_no_round_ones() {
    let s = make_box(&Frame::WORLD, 40.0, 40.0, 2.0).unwrap();
    let tess = kangal_geom::tess::tessellate(&s);
    let o = joining((0..6).collect());
    let went = going(&s, &tess, &o);
    assert_eq!(went.iter().filter(|g| **g).count(), 4);
    let pin = make_cylinder(&Frame::WORLD, 1.0, 30.0).unwrap();
    let tess = kangal_geom::tess::tessellate(&pin);
    let round = (0..pin.faces.len()).filter(|f| pin.faces[*f].plane().is_none());
    let went = going(&pin, &tess, &joining(round.collect()));
    assert!(!went.contains(&true));
    // Nothing joined, nothing worked out.
    assert!(going(
        &s,
        &kangal_geom::tess::tessellate(&s),
        &MeshOptions::new(5.0)
    )
    .is_empty());
}
