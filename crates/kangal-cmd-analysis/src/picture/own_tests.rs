// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::analysis::{Against, AgainstHow, Picture, Shown};
use crate::analysis_fields::{Fields, Skin};
use crate::picture::{apart, draw, values_of, Ground, Part};
use std::sync::Arc;

fn value(text: &str, unit: &str) -> OwnValue {
    OwnValue {
        text: text.into(),
        name: String::new(),
        unit: unit.into(),
    }
}

/// Points of a cube of 10 mm, `n` a side, moved by `grow` away from 0, turned
/// by a quarter about z when `turned`, with a stress that rises along x.
fn cloud(n: usize, grow: f64, turned: bool) -> Solved {
    let at = |i: usize| i as f64 * 10.0 / (n - 1) as f64;
    let places = (0..n * n * n).map(|i| DVec3::new(at(i % n), at(i / n % n), at(i / (n * n))));
    let nodes: Vec<DVec3> = places.collect();
    let go = |p: &DVec3| {
        let to = *p * (1.0 + grow);
        let to = if turned {
            DVec3::new(-to.y, to.x, to.z)
        } else {
            to
        };
        to - *p
    };
    let step = Step {
        displacement: nodes.iter().map(go).collect(),
        stress: (nodes.iter())
            .map(|p| [10.0 * p.x, 0.0, 0.0, 0.0, 0.0, 0.0])
            .collect(),
        ..Step::default()
    };
    let count = nodes.len();
    Solved {
        fields: Arc::new(Fields {
            skin: Arc::new(Skin {
                nodes,
                triangles: vec![[0, 1, n as u32]],
                ..Skin::default()
            }),
            steps: vec![step],
        }),
        parts: vec![Part {
            body: None,
            name: "Cube".into(),
            nodes: [0, count],
            skin: [0, 1],
            solid: None,
            yields: 200.0,
            inside: None,
        }],
        ..Solved::default()
    }
}

#[test]
fn a_formula_reads_the_fields_of_the_nodes() {
    let s = cloud(3, 0.0, false);
    let step = &s.fields.steps[0];
    let own = on_nodes(&s, step, &value("mises(S) / Yield", "")).unwrap();
    for (v, p) in own.iter().zip(&s.fields.skin.nodes) {
        assert!((v - 0.05 * p.x).abs() < 1e-12);
    }
    // What the result does not have is told by its name.
    let lacks = fault(&s, step, &value("T", "K")).unwrap();
    assert!(format!("{lacks:?}").contains("UnknownName"), "{lacks:?}");
    assert!(names(&s, step).contains("S, S.xx"));
    assert!(!names(&s, step).contains("Young"));
}

#[test]
fn a_point_without_a_value_stays_out_of_the_picture() {
    let s = cloud(3, 0.0, false);
    let picture = Picture {
        shown: Shown::Own,
        own: Some(value("1 MPa / S.xx", "")),
        ..Picture::default()
    };
    let all = values_of(&s, &picture).unwrap().on_nodes;
    assert!(all[0].is_nan() && (all[2] - 0.01).abs() < 1e-12);
    let words = crate::test_words::words();
    let scene = draw(&s, &picture, None, &words, Ground::Light).unwrap();
    // The one triangle has a corner at x = 0.
    assert!(scene.shaded(0.0).is_empty());
}

#[test]
fn another_mesh_is_read_between_its_nodes() {
    let (own, other) = (cloud(5, 0.0, false), cloud(8, 0.0, false));
    let mut picture = Picture {
        shown: Shown::Stress(0),
        against: Some(Against {
            study: 1,
            step: 0,
            how: AgainstHow::Difference,
        }),
        ..Picture::default()
    };
    // The same course over both, so nothing is left.
    let off = apart(&own, &picture, &other).unwrap();
    assert!(off.other_mesh && off.largest.abs() < 1e-9 && off.rms < 1e-9);
    let same = apart(&own, &picture, &own).unwrap();
    assert!(!same.other_mesh && same.largest == 0.0 && same.without == 0);
    picture.shown = Shown::Along(0);
    let grown = cloud(5, 0.01, false);
    let off = apart(&grown, &picture, &own).unwrap();
    assert!((off.largest - 0.1).abs() < 1e-12 && (off.at.x - 10.0).abs() < 1e-12);
    assert!((off.share.unwrap() - 1.0).abs() < 1e-9);
}

#[test]
fn the_movement_as_a_whole_is_taken_away() {
    let s = cloud(4, 0.001, true);
    let still = s.still(0).unwrap();
    let moved = &still.fields.steps[0].displacement;
    for (p, d) in s.fields.skin.nodes.iter().zip(moved) {
        // Growth about the middle is left, whatever the turn.
        assert!(d.distance(0.001 * (*p - DVec3::splat(5.0))) < 1e-9);
    }
    let (angle, axis) = crate::picture::turned(&s.whole_move(0).unwrap());
    assert!((angle - 90.0).abs() < 1e-9 && axis.z > 0.999_999);
}
