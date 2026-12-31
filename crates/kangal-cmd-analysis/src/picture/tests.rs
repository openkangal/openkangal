// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures of a plate whose values are known at every point.

use super::values::Frame;
use super::*;
use crate::analysis::{Arrows, Beyond, Colours};
use crate::analysis_fields::{Fields, Skin, Step};
use glam::DMat3;
use kangal_analysis::Axes;
use std::sync::Arc;

/// A plate of 10 x 10 in 5 x 5 squares, 1 thick to the eye: von Mises
/// stress `stress(p)`, bent up by x² / 100.
fn plate(stress: impl Fn(DVec3) -> f64) -> Solved {
    let nodes: Vec<DVec3> = (0..36)
        .map(|i| DVec3::new((i % 6) as f64 * 2.0, (i / 6) as f64 * 2.0, 0.0))
        .collect();
    let mut triangles = Vec::new();
    for i in (0..30u32).filter(|i| i % 6 < 5) {
        triangles.push([i, i + 1, i + 7]);
        triangles.push([i, i + 7, i + 6]);
    }
    let von_mises: Vec<f64> = nodes.iter().map(|p| stress(*p)).collect();
    let step = Step {
        displacement: nodes.iter().map(|p| DVec3::Z * p.x * p.x / 100.0).collect(),
        // One-sided tension along X gives this von Mises stress.
        stress: von_mises
            .iter()
            .map(|s| [*s, 0.0, 0.0, 0.0, 0.0, 0.0])
            .collect(),
        von_mises,
        ..Step::default()
    };
    Solved {
        fields: Arc::new(Fields {
            skin: Arc::new(Skin {
                nodes,
                triangles,
                ..Skin::default()
            }),
            steps: vec![step],
        }),
        parts: vec![part(None, [0, 36], 0.0)],
        ..Solved::default()
    }
}

fn part(body: Option<u64>, nodes: [usize; 2], yields: f64) -> Part {
    Part {
        body,
        name: "Plate".into(),
        nodes,
        skin: nodes.map(|n| n * 50 / 36),
        solid: None,
        yields,
        inside: None,
    }
}

fn drawn(solved: &Solved, picture: &Picture, other: Option<&Solved>) -> Option<Scene> {
    let words = crate::test_words::words();
    draw(solved, picture, other, &words, Ground::Light)
}

fn area(scene: &Scene) -> f64 {
    let of = |t: &crate::command::Shaded| {
        let [a, b, c] = t.0;
        (b - a).cross(c - a).length() / 2.0
    };
    scene.shaded(0.0).iter().map(of).sum()
}

#[test]
fn bands_have_their_borders_at_their_values() {
    let solved = plate(|p| p.x * 10.0);
    let picture = Picture {
        colours: Colours {
            bands: Some(4),
            ..Colours::default()
        },
        ..Picture::default()
    };
    let scene = drawn(&solved, &picture, None).unwrap();
    assert!((area(&scene) - 100.0).abs() < 1e-9);
    // Each of the four colours covers a quarter, in one flat colour.
    let mut quarters = std::collections::BTreeMap::new();
    for (p, colours) in scene.shaded(0.0) {
        assert!(colours[0] == colours[1] && colours[1] == colours[2]);
        let own = (p[1] - p[0]).cross(p[2] - p[0]).length() / 2.0;
        *quarters.entry(colours[0]).or_insert(0.0) += own;
    }
    assert_eq!(quarters.len(), 4);
    assert!(quarters.values().all(|a: &f64| (a - 25.0).abs() < 1e-9));
    let legend = scene.legend.unwrap();
    assert_eq!((legend.bands.len(), legend.labels.len()), (4, 5));
}

#[test]
fn a_limit_keeps_what_is_beyond_it() {
    let solved = plate(|p| p.x * 10.0);
    let picture = Picture {
        beyond: Some(Beyond {
            value: 70.0,
            above: true,
        }),
        ..Picture::default()
    };
    let scene = drawn(&solved, &picture, None).unwrap();
    assert!((area(&scene) - 30.0).abs() < 1e-9);
    // Without the mesh the inside cannot be closed, and that is said.
    assert_eq!(scene.notes, ["ana_note_no_inside"]);
}

#[test]
fn a_scale_in_even_factors_and_one_turned_for_safety() {
    let solved = Solved {
        parts: vec![part(None, [0, 36], 100.0)],
        ..plate(|p| 10f64.powf(p.x / 5.0))
    };
    let mut picture = Picture {
        colours: Colours {
            log: true,
            bands: Some(2),
            ..Colours::default()
        },
        ..Picture::default()
    };
    let scene = drawn(&solved, &picture, None).unwrap();
    // 1 to 100 MPa: the border stands at 10.
    assert_eq!(scene.scale.range, [1.0, 100.0]);
    let label = NumberFormat::default().result_number(crate::units::Quantity::Pressure, 10.0);
    assert_eq!(scene.legend.unwrap().labels[1], label);
    picture.colours = Colours::default();
    picture.shown = Shown::Safety;
    let safe = drawn(&solved, &picture, None).unwrap();
    assert_eq!(safe.scale.range[1], values::SAFE);
    let [r, _, b] = safe.legend.unwrap().bands[0];
    assert!(r > b, "a small factor is red");
    // No strength, no factor.
    assert!(drawn(&plate(|p| p.x), &picture, None).is_none());
}

#[test]
fn peaks_and_extremes_are_marked_where_they_are() {
    let hill = |p: DVec3, at: DVec3, high: f64| high * (-p.distance_squared(at) / 4.0).exp();
    let (one, two) = (DVec3::new(2.0, 2.0, 0.0), DVec3::new(8.0, 8.0, 0.0));
    let solved = plate(|p| 1.0 + hill(p, one, 50.0) + hill(p, two, 80.0));
    let step = &solved.fields.steps[0];
    let all = values(
        &solved,
        step,
        Shown::VonMises,
        &solved.frame(None, None),
        false,
    )
    .unwrap();
    let found = peaks_of(&solved.fields.skin, step, &all, 5);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!((found[0].place.at, found[1].place.at), (two, one));
    let picture = Picture {
        extremes: true,
        peaks: 2,
        ..Picture::default()
    };
    let scene = drawn(&solved, &picture, None).unwrap();
    assert_eq!(scene.marks.len(), 4);
    assert_eq!(scene.marks[0].place.at, two);
    // A mark moves with the part.
    let moved = scene.overlay(3.0).points[0];
    assert!((moved.z - 3.0 * 0.64).abs() < 1e-12);
}

#[test]
fn components_follow_the_axes_around_a_line() {
    // Tension along X, seen from a line along Z through the corner: radial
    // on the X axis, tangential on the Y axis, shear in between.
    let axes = Axes::Around {
        point: DVec3::ZERO,
        direction: DVec3::Z,
    };
    let frame = Frame::from(axes);
    let solved = plate(|_| 40.0);
    let step = &solved.fields.steps[0];
    let of = |i, n: usize| {
        let all = values(&solved, step, Shown::Stress(i), &frame, false).unwrap();
        all.on_nodes[n]
    };
    assert!((of(0, 5) - 40.0).abs() < 1e-9 && of(1, 5).abs() < 1e-9);
    assert!((of(1, 30) - 40.0).abs() < 1e-9 && of(0, 30).abs() < 1e-9);
    assert!((of(0, 35) - 20.0).abs() < 1e-9 && (of(5, 35) + 20.0).abs() < 1e-9);
    let s = [40.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    assert_eq!(of_stress(Shown::VonMises, 0.0, &s, &DMat3::IDENTITY), 40.0);
}

#[test]
fn two_studies_side_by_side_share_a_scale_and_subtract() {
    let (low, high) = (plate(|p| p.x), plate(|p| p.x * 3.0 + 1.0));
    let mut picture = Picture {
        against: Some(Against {
            study: 7,
            step: 0,
            how: AgainstHow::Beside,
        }),
        ..Picture::default()
    };
    let both = drawn(&low, &picture, Some(&high)).unwrap();
    assert!((area(&both) - 200.0).abs() < 1e-9);
    assert_eq!(both.scale.range, [0.0, 31.0]);
    picture.against.as_mut().unwrap().how = AgainstHow::Difference;
    let less = drawn(&low, &picture, Some(&high)).unwrap();
    assert!((area(&less) - 100.0).abs() < 1e-9);
    assert_eq!(less.scale.range, [-21.0, -1.0]);
    // Between the nodes of another mesh nothing is read when all lie in a plane.
    let mut other = plate(|p| p.x);
    let fields = Arc::make_mut(&mut other.fields);
    Arc::make_mut(&mut fields.skin).nodes[3].x += 0.5;
    assert!(drawn(&low, &picture, Some(&other)).is_none());
}

#[test]
fn each_body_has_its_own_strength_and_can_be_shown_alone() {
    // The lower half yields at 100 MPa, the upper one at 400.
    let solved = Solved {
        parts: vec![
            part(Some(4), [0, 18], 100.0),
            part(Some(5), [18, 36], 400.0),
        ],
        ..plate(|_| 50.0)
    };
    let mut picture = Picture {
        shown: Shown::Safety,
        ..Picture::default()
    };
    let step = &solved.fields.steps[0];
    let all = values(
        &solved,
        step,
        Shown::Safety,
        &solved.frame(None, None),
        false,
    )
    .unwrap();
    assert_eq!((all.on_nodes[0], all.on_nodes[35]), (2.0, 8.0));
    assert_eq!(solved.largest(&solved.parts[1], step), [1.0, 50.0]);
    picture.bodies = vec![5];
    let scene = drawn(&solved, &picture, None).unwrap();
    assert!((area(&scene) - 50.0).abs() < 1e-9);
    // Only the smaller number of the shown body counts.
    assert_eq!(scene.scale.range[1], 8.0);
}

#[test]
fn arrows_show_where_it_moves_and_is_pulled() {
    let solved = plate(|p| p.x);
    let plain = drawn(&solved, &Picture::default(), None).unwrap();
    for what in [Arrows::Displacement, Arrows::Principal] {
        let picture = Picture {
            arrows: Some(what),
            ..Picture::default()
        };
        let scene = drawn(&solved, &picture, None).unwrap();
        assert!(scene.shaded(1.0).len() > plain.shaded(1.0).len() + 100);
    }
}

#[test]
fn components_follow_an_axis_system_and_go_round_it() {
    use crate::analysis::SystemAxes;
    use crate::analysis_reference::{ReferenceGeometry, System};
    use crate::doc::FeatureId;
    // Tension along X of the part, looked at from a system whose X is Y of
    // the part, at the corner (0, 10).
    let system = System {
        id: FeatureId(7),
        name: "Axis System.1".into(),
        origin: DVec3::new(0.0, 10.0, 0.0),
        axes: [DVec3::Y, DVec3::NEG_X, DVec3::Z],
    };
    let mut solved = plate(|_| 8.0);
    solved.reference = Arc::new(ReferenceGeometry {
        systems: vec![system],
        ..ReferenceGeometry::default()
    });
    let first = |axes: SystemAxes, node: usize| {
        let frame = solved.frame(None, Some(axes));
        let step = &solved.fields.steps[0];
        let all = values(&solved, step, Shown::Stress(0), &frame, false).unwrap();
        all.on_nodes[node]
    };
    let own = |system, about| SystemAxes { system, about };
    assert!((first(own(None, None), 3) - 8.0).abs() < 1e-12);
    let here = Some(FeatureId(7));
    assert!(first(own(here, None), 3).abs() < 1e-12);
    // Radial about its Z: along X of the part at (10, 10), node 35 of the
    // last row, and across it at (0, 0), the first node.
    assert!((first(own(here, Some(2)), 35) - 8.0).abs() < 1e-12);
    assert!(first(own(here, Some(2)), 0).abs() < 1e-12);
    // A system that is gone: the axes of the part.
    assert!((first(own(Some(FeatureId(9)), None), 3) - 8.0).abs() < 1e-12);
}

/// Grains have a speed, the walls beside them have none: only what has a
/// value is drawn and marked.
#[test]
fn what_has_no_value_is_left_out() {
    let solved = plate(|p| if p.x > 6.5 { f64::NAN } else { p.x * 10.0 });
    let picture = Picture {
        extremes: true,
        ..Picture::default()
    };
    let scene = drawn(&solved, &picture, None).unwrap();
    assert!((area(&scene) - 60.0).abs() < 1e-9);
    assert_eq!(scene.scale.range[1], 60.0);
    assert_eq!(scene.marks.len(), 2);
    assert!(scene.marks.iter().all(|m| !m.text.contains("NaN")));
    let step = &solved.fields.steps[0];
    let frame = solved.frame(None, None);
    let all = values(&solved, step, Shown::VonMises, &frame, false).unwrap();
    let found = peaks_of(&solved.fields.skin, step, &all, 5);
    assert!(!found.is_empty() && found.iter().all(|p| p.value.is_finite()));
}
