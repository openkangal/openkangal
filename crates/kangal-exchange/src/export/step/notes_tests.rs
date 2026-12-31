// SPDX-License-Identifier: AGPL-3.0-or-later
//! Check values and notes in a written file, on a plate 100 x 60 x 10 with a
//! bore of 25 at (30, 30).

use super::notes::{Off, Says, StepNote};
use super::*;
use crate::import::step;
use crate::test_support::check_part21;
use glam::DVec3;
use kangal_kernel::boolean::{boolean, Operation};
use kangal_kernel::geom::Frame;
use kangal_kernel::primitive;
use kangal_kernel::surface::Surface;

fn plate() -> Solid {
    let at = |p: DVec3| Frame::new(p, DVec3::Z, DVec3::X).unwrap();
    let block = primitive::make_box(&at(DVec3::ZERO), 100.0, 60.0, 10.0).unwrap();
    let pin = at(DVec3::new(30.0, 30.0, -5.0));
    let pin = primitive::make_cylinder(&pin, 12.5, 20.0).unwrap();
    let made = boolean(Operation::Subtract, &block, &pin).unwrap();
    made.solid().unwrap().clone()
}

fn model(notes: Vec<StepNote>) -> Model {
    let mut model = Model::part("Plate", "", vec![Body::of("Plate", plate())]);
    model.products[0].notes = notes;
    model
}

fn text_of(model: &Model, schema: Schema) -> String {
    let options = Options {
        schema,
        ..Options::default()
    };
    let bytes = write(model, &options, "plate.stp").unwrap().bytes;
    let text = String::from_utf8(bytes).unwrap();
    check_part21(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    text
}

fn face(solid: &Solid, wanted: impl Fn(&Surface) -> bool) -> usize {
    let is = |f: &kangal_kernel::brep::Face| wanted(&f.surface);
    solid.faces.iter().position(is).expect("the face is there")
}

/// The number after `before`.
fn number(text: &str, before: &str) -> f64 {
    let from = text.find(before).expect(before) + before.len();
    let rest = &text[from..];
    let end = rest.find(')').unwrap();
    rest[..end].parse().unwrap()
}

#[test]
fn a_file_states_volume_area_and_centre() {
    let text = text_of(&model(Vec::new()), Schema::Ap214);
    let volume = number(&text, "VOLUME_MEASURE(");
    let area = number(&text, "AREA_MEASURE(");
    // 60000 - 1562.5 pi and 15200 - 312.5 pi + 250 pi.
    assert!((volume - 55091.2615).abs() < 1e-4, "{volume}");
    assert!((area - 15003.6505).abs() < 1e-4, "{area}");
    let centre = text
        .split("CARTESIAN_POINT('centre point',(")
        .nth(1)
        .unwrap();
    let x: f64 = centre.split(',').next().unwrap().parse().unwrap();
    assert!((x - 51.782039).abs() < 1e-6, "{x}");
    // Read back it is the same solid; a volume 20 mm3 off is told.
    let read = |text: &str| step::read(text.as_bytes(), "plate.stp").unwrap();
    assert!(read(&text).parts[0].notes.is_empty());
    let wrong = text.replace(
        &format!("VOLUME_MEASURE({volume}"),
        "VOLUME_MEASURE(55111.2",
    );
    assert_ne!(wrong, text);
    let notes = read(&wrong).parts[0].notes.clone();
    assert!(notes.iter().any(|n| n.contains("volume")), "{notes:?}");
}

#[test]
fn notes_are_bound_to_faces_once() {
    let solid = plate();
    let bore = (0, face(&solid, |s| matches!(s, Surface::Cylinder(_))));
    let plane = |n: DVec3| {
        let is =
            |s: &Surface| matches!(s, Surface::Plane(p) if p.normal().cross(n).length() < 1e-9);
        (0, face(&solid, is))
    };
    let datum = |letter: &str, n| StepNote {
        faces: vec![plane(n)],
        says: Says::Datum {
            letter: letter.into(),
        },
    };
    let frame = |characteristic: &str, letters: &[&str]| StepNote {
        faces: vec![bore],
        says: Says::Tolerance {
            characteristic: characteristic.into(),
            value: 0.1,
            round: true,
            modifier: (characteristic == "Position").then_some('M'),
            datums: letters
                .iter()
                .map(|l| (vec![l.to_string()], None))
                .collect(),
        },
    };
    let class = Off::Class("H".into(), true, "7".into());
    let size = |off| StepNote {
        faces: vec![bore],
        says: Says::Diameter { value: 25.0, off },
    };
    let notes = vec![
        frame("Position", &["A", "B"]),
        frame("Perpendicularity", &["A"]),
        // The same datums in the same order: one system.
        frame("Position", &["A", "B"]),
        // No note gives C: left out.
        frame("Position", &["A", "C"]),
        size(class),
        size(Off::Limits(0.0, 0.021)),
        datum("A", DVec3::Z),
        datum("B", DVec3::X),
    ];
    let text = text_of(&model(notes.clone()), Schema::Ap242);
    let count = |what: &str| text.matches(what).count();
    assert_eq!(count("=DATUM('"), 2);
    assert_eq!(count("=DATUM_SYSTEM("), 2);
    assert_eq!(count("=DATUM_REFERENCE_COMPARTMENT("), 3);
    // The bore is one aspect, whatever refers to it.
    assert_eq!(count("=SHAPE_ASPECT("), 1);
    assert_eq!(count("=DATUM_FEATURE("), 2);
    assert_eq!(count("POSITION_TOLERANCE()"), 2);
    assert_eq!(count("=PERPENDICULARITY_TOLERANCE("), 1);
    assert_eq!(count("LIMITS_AND_FITS('H','hole','7','')"), 1);
    assert_eq!(count("LENGTH_MEASURE(0.021)"), 1);
    // The older schema has no place for them.
    assert!(!text_of(&model(notes), Schema::Ap214).contains("DATUM"));
}
