// SPDX-License-Identifier: AGPL-3.0-or-later
//! Frames of lines in space, against lengths and volumes worked out by hand
//! (docs/design/frame.md, "Tests").

use super::lines::joined;
use super::make::of_layout;
use super::saw;
use super::*;
use crate::body::Failure;
use crate::doc::Document;
use crate::sketch::{Element, ElementId, ElementRole, Sketch, Support};
use glam::{DVec2, DVec3};
use kangal_kernel::check_solid;
use kangal_kernel::measure::solid_properties;
use kangal_kernel::profile::Curve2;

/// A document with a sketch of `curves`, and its id.
fn drawn(curves: Vec<Curve2>) -> (Document, FeatureId) {
    let mut doc = Document::default();
    let xy = FeatureId(1);
    let mut sketch = Sketch::new(Support::Plane(xy));
    sketch.elements = (curves.into_iter().zip(1..))
        .map(|(curve, id)| Element {
            id: ElementId(id),
            curve,
            role: ElementRole::Standard,
            infinite: false,
        })
        .collect();
    let id = doc.add("Sketch", crate::doc::FeatureKind::Sketch(sketch));
    (doc, id)
}

/// A rectangle `b` wide and `h` high about the middle.
fn block(b: f64, h: f64) -> (Document, Section) {
    let p = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];
    let p = p.map(|[x, y]| DVec2::new(x * b, y * h));
    let line = |k: usize| Curve2::Line {
        a: p[k],
        b: p[(k + 1) % 4],
    };
    let (doc, id) = drawn((0..4).map(line).collect());
    (doc, Section::new(Profile::Drawn(id)))
}

fn rod(radius: f64) -> (Document, Section) {
    let center = DVec2::ZERO;
    let (doc, id) = drawn(vec![Curve2::Circle { center, radius }]);
    (doc, Section::new(Profile::Drawn(id)))
}

fn made(doc: &Document, data: &Frame, lines: &[[DVec3; 2]]) -> Result<Made, Failure> {
    let found = lines
        .iter()
        .zip(1..)
        .map(|(l, id)| (vec![id], *l))
        .collect();
    let layout = joined(doc, data, (found, 0), None)?;
    let made = of_layout(doc, data, layout, FeatureId(9))?;
    for f in &made.found {
        assert_eq!(check_solid(&f.body.solid), Ok(()), "{:?}", f.behind);
    }
    Ok(made)
}

fn volumes(made: &Made) -> Vec<f64> {
    let one = |f: &crate::pieces::Found| solid_properties(&f.body.solid).unwrap().volume;
    made.found.iter().map(one).collect()
}

fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() < by, "{a} for {b}");
}

fn square() -> Vec<[DVec3; 2]> {
    let p = [[0.0, 0.0], [1000.0, 0.0], [1000.0, 1000.0], [0.0, 1000.0]];
    let p = p.map(|[x, y]| DVec3::new(x, y, 0.0));
    (0..4).map(|k| [p[k], p[(k + 1) % 4]]).collect()
}

/// The twelve edges of a cube of 1000, its corners on the middle lines.
fn cube() -> Vec<[DVec3; 2]> {
    let mut out = Vec::new();
    let axes = [DVec3::X, DVec3::Y, DVec3::Z];
    for k in 0..3 {
        let (along, one, two) = (axes[k], axes[(k + 1) % 3], axes[(k + 2) % 3]);
        for (a, b) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let from = (one * a + two * b) * 1000.0;
            out.push([from, from + along * 1000.0]);
        }
    }
    out
}

#[test]
fn a_square_with_mitres_is_1040_outside_and_960_inside() {
    let (doc, section) = block(40.0, 40.0);
    let data = Frame::new(section);
    let made = made(&doc, &data, &square()).unwrap();
    let v = volumes(&made);
    // The middle lines times the section.
    near(v.iter().sum(), 6_400_000.0, 1.0);
    let (rows, plates) = saw::list(&data, &made).unwrap();
    assert_eq!((rows.len(), rows[0].bars.len(), plates.len()), (1, 4, 0));
    near(rows[0].length, 1040.0, 1e-6);
    for end in rows[0].ends {
        near(end.unwrap().to_degrees(), 45.0, 1e-9);
    }
    // A trapeze: both ends lean to each other.
    near(rows[0].twist.unwrap(), 0.0, 1e-9);
}

/// The point of a 40 deep bar at a mitre lies 20 / tan(g / 2) beyond the node.
#[test]
fn the_tip_of_a_mitre_and_the_angle_of_the_saw() {
    let (doc, section) = block(40.0, 40.0);
    let data = Frame::new(section);
    for (angle, tip, saw) in [
        (90.0f64, 20.0, 45.0),
        (60.0, 34.641016, 60.0),
        (120.0, 11.547005, 30.0),
    ] {
        let (sin, cos) = angle.to_radians().sin_cos();
        let to = DVec3::new(cos, sin, 0.0) * 500.0;
        let lines = [[DVec3::ZERO, DVec3::X * 500.0], [DVec3::ZERO, to]];
        let made = made(&doc, &data, &lines).unwrap();
        let (rows, _) = saw::list(&data, &made).unwrap();
        assert_eq!(rows.len(), 1, "{rows:?}");
        near(rows[0].length, 500.0 + tip, 1e-5);
        near(rows[0].ends[0].unwrap().to_degrees(), saw, 1e-6);
        near(rows[0].ends[1].unwrap(), 0.0, 1e-12);
    }
    // 10 degrees: a needle.
    let to = DVec3::new(10f64.to_radians().cos(), 10f64.to_radians().sin(), 0.0) * 500.0;
    let lines = [[DVec3::ZERO, DVec3::X * 500.0], [DVec3::ZERO, to]];
    assert_eq!(
        made(&doc, &data, &lines).unwrap_err().key,
        "err_frame_sharp"
    );
}

#[test]
fn a_cube_of_twelve_bars() {
    let (doc, section) = block(40.0, 40.0);
    let mut data = Frame::new(section);
    // One goes through at every corner.
    let whole = made(&doc, &data, &cube()).unwrap();
    assert_eq!((whole.layout.bars.len(), whole.layout.nodes.len()), (12, 8));
    near(volumes(&whole).iter().sum(), 18_944_000.0, 1.0);
    let (rows, _) = saw::list(&data, &whole).unwrap();
    let mut lengths: Vec<(f64, usize)> = rows
        .iter()
        .map(|r| (r.length.round(), r.bars.len()))
        .collect();
    lengths.sort_by(|a, b| b.0.total_cmp(&a.0));
    assert_eq!(lengths, [(1040.0, 4), (960.0, 8)]);
    let long: f64 = rows.iter().map(|r| r.length * r.bars.len() as f64).sum();
    near(long * 1600.0, 18_944_000.0, 1.0);
    // Three mitres at every corner: all bars are alike.
    data.more = CornerKind::Mitre;
    let made = made(&doc, &data, &cube()).unwrap();
    for v in volumes(&made) {
        near(v, 1_578_666.667, 0.01);
    }
}

#[test]
fn one_after_the_other_runs_to_the_far_side() {
    let (doc, section) = block(40.0, 40.0);
    let mut data = Frame::new(section);
    data.two = CornerKind::InTurn;
    let lines = [
        [DVec3::ZERO, DVec3::X * 1000.0],
        [DVec3::ZERO, DVec3::Y * 1000.0],
    ];
    let v = volumes(&made(&doc, &data, &lines).unwrap());
    near(v[0], 1020.0 * 1600.0, 1e-3);
    near(v[1], 980.0 * 1600.0, 1e-3);
    // With a gap the second is shorter, and the other one goes first when asked to.
    data.gap = 2.0;
    data.corners = vec![Corner {
        bar: vec![1],
        end: false,
        kind: CornerKind::InTurn,
        order: vec![vec![2]],
    }];
    let v = volumes(&made(&doc, &data, &lines).unwrap());
    near(v[0], 978.0 * 1600.0, 1e-3);
    near(v[1], 1020.0 * 1600.0, 1e-3);
}

#[test]
fn a_line_through_a_node_is_not_cut() {
    let (doc, section) = block(40.0, 40.0);
    let mut data = Frame::new(section);
    let lines = [
        [DVec3::ZERO, DVec3::X * 1000.0],
        [DVec3::X * 1000.0, DVec3::X * 2000.0],
        [DVec3::X * 1000.0, DVec3::new(1000.0, 500.0, 0.0)],
    ];
    let one = made(&doc, &data, &lines).unwrap();
    assert_eq!(one.layout.bars.len(), 2);
    assert_eq!(one.layout.bars[0].took, [vec![2]]);
    let v = volumes(&one);
    near(v[0], 2000.0 * 1600.0, 1e-3);
    near(v[1], 480.0 * 1600.0, 1e-3);
    // A bar for every line: they meet at the node, the third ends on both.
    data.parted = true;
    let v = volumes(&made(&doc, &data, &lines).unwrap());
    near(v[0], 1000.0 * 1600.0, 1e-3);
    near(v[2], 480.0 * 1600.0, 1e-3);
}

/// Round 20 on round 30, both by radius: the cope is highest where the bar is
/// widest across the other, z² + (20 sin f)² = 30².
#[test]
fn a_cope_follows_the_round() {
    let (mut doc, thin) = rod(20.0);
    let thick = doc.add(
        "Sketch",
        doc.feature(match thin.profile {
            Profile::Drawn(id) => id,
            Profile::Library(_) => unreachable!(),
        })
        .unwrap()
        .kind
        .clone(),
    );
    if let Some(crate::doc::FeatureKind::Sketch(s)) = doc.feature_mut(thick).map(|f| &mut f.kind) {
        s.elements[0].curve = Curve2::Circle {
            center: DVec2::ZERO,
            radius: 30.0,
        };
    }
    let mut data = Frame::new(thin);
    data.others = vec![OwnSection {
        bar: vec![1],
        section: Section::new(Profile::Drawn(thick)),
    }];
    let lines = [
        [DVec3::X * -500.0, DVec3::X * 500.0],
        [DVec3::ZERO, DVec3::Z * 500.0],
    ];
    let one = made(&doc, &data, &lines).unwrap();
    let bar = &one.found[1].body.solid;
    let (low, _) = crate::body::extents(bar).unwrap();
    near(low.z, 500f64.sqrt(), 1e-5);
    let (rows, _) = saw::list(&data, &one).unwrap();
    assert_eq!(rows[1].ends[0], None);
    // The saw cuts flat: the bar ends on the top of the other one.
    data.flat = true;
    let flat = made(&doc, &data, &lines).unwrap();
    near(
        volumes(&flat)[1],
        std::f64::consts::PI * 400.0 * 470.0,
        1e-2,
    );
}

#[test]
fn plates_shorten_the_bar_and_have_their_weight() {
    let (doc, section) = block(40.0, 40.0);
    let mut data = Frame::new(section);
    let lines = [
        [DVec3::ZERO, DVec3::X * 1000.0],
        [DVec3::ZERO, DVec3::Y * 1000.0],
    ];
    let plate = |id, bar, kind| Plate {
        id,
        bar,
        end: true,
        kind,
        thickness: 5.0,
    };
    data.plates = vec![
        plate(1, vec![1], PlateKind::Cap),
        plate(
            2,
            vec![2],
            PlateKind::Foot {
                border: 30.0,
                hole: 10.0,
                edge: 15.0,
            },
        ),
        Plate {
            end: false,
            ..plate(
                3,
                vec![1],
                PlateKind::Gusset {
                    other: vec![2],
                    legs: [100.0, 80.0],
                    clear: 20.0,
                },
            )
        },
    ];
    let one = made(&doc, &data, &lines).unwrap();
    let v = volumes(&one);
    near(v[0], 995.0 * 1600.0, 1e-3);
    // 40 x 40 x 5 is 62.8 g of steel.
    near(v[2] * 7.85e-9, 6.28e-5, 1e-12);
    let holes = std::f64::consts::PI * 25.0 * 4.0;
    near(v[3], (100.0 * 100.0 - holes) * 5.0, 1e-3);
    near(v[4], 0.5 * (100.0 * 80.0 - 20.0 * 20.0) * 5.0, 1e-3);
    let (_, plates) = saw::list(&data, &one).unwrap();
    assert_eq!(plates.len(), 3);
    // Its corner is where the inner sides meet.
    let (low, _) = crate::body::extents(&one.found[4].body.solid).unwrap();
    near(low.x, 20.0, 1e-6);
    near(low.y, 20.0, 1e-6);
    // Where another bar stands there is no room for a cap.
    data.plates[0].end = false;
    assert_eq!(
        made(&doc, &data, &lines).unwrap_err().key,
        "err_frame_plate_end"
    );
}

#[test]
fn what_cannot_be_is_refused_or_told() {
    let (doc, section) = block(40.0, 40.0);
    let data = Frame::new(section);
    // Shorter than its corners are wide.
    let lines = [
        [DVec3::ZERO, DVec3::X * 30.0],
        [DVec3::ZERO, DVec3::Y * 500.0],
        [DVec3::X * 30.0, DVec3::new(30.0, 500.0, 0.0)],
    ];
    assert!(
        made(&doc, &data, &lines).is_ok(),
        "a mitre leaves a triangle"
    );
    let mut butt = data.clone();
    butt.two = CornerKind::InTurn;
    butt.corners = vec![
        Corner {
            bar: vec![2],
            end: false,
            kind: CornerKind::InTurn,
            order: vec![vec![2]],
        },
        Corner {
            bar: vec![3],
            end: false,
            kind: CornerKind::InTurn,
            order: vec![vec![3]],
        },
    ];
    assert_eq!(
        made(&doc, &butt, &lines).unwrap_err().key,
        "err_frame_short"
    );
    // Two lines cross without a node.
    let lines = [
        [DVec3::X * -100.0, DVec3::X * 100.0],
        [DVec3::Y * -100.0, DVec3::Y * 100.0],
    ];
    let crossed = made(&doc, &data, &lines).unwrap();
    assert_eq!(crossed.note.unwrap().key, "warn_frame_crossing");
    let twice = [lines[0], [lines[0][1], lines[0][0]]];
    assert_eq!(
        made(&doc, &data, &twice).unwrap_err().key,
        "err_frame_twice"
    );
}

/// An angle and its mirror image are two pieces; turned end for end it is the same.
#[test]
fn mirror_images_are_two_pieces() {
    let library = |mirrored| Section {
        mirrored,
        ..Section::new(Profile::Library(Choice::new("angle_equal", "40x40x4")))
    };
    let doc = Document::default();
    let mut data = Frame::new(library(false));
    data.two = CornerKind::Mitre;
    let all = made(&doc, &data, &square()).unwrap();
    let (rows, _) = saw::list(&data, &all).unwrap();
    assert_eq!(rows.len(), 1, "all four lean alike: {rows:?}");
    data.others = vec![OwnSection {
        bar: vec![1],
        section: library(true),
    }];
    data.two = CornerKind::InTurn;
    data.flat = true;
    let all = made(&doc, &data, &square()).unwrap();
    let (rows, _) = saw::list(&data, &all).unwrap();
    assert!(rows
        .iter()
        .all(|r| !r.bars.contains(&vec![1]) || r.bars.len() == 1));
}
