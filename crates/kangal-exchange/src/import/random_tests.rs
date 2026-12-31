// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small valid files, damaged at random, through every reader of foreign
//! files: each opens or is refused, without a panic, without end or an abort
//! (docs/design/import.md, "What a file may ask for"). Ignored: it takes
//! minutes. `cargo test -p kangal-exchange damaged_ -- --ignored`

#[path = "random_damage.rs"]
mod random_damage;

use super::{idf, iges, legacy, step, stl};
use crate::export::{self, dxf, dxf_import, sheet2d};
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::{Frame, Mesh};
use kangal_kernel::primitive::{make_box, make_cylinder, make_torus};
use random_damage::{read_damaged, rounds};

fn solids() -> Vec<(String, Solid)> {
    let at = |x: f64| Frame::new(DVec3::X * x, DVec3::Z, DVec3::X).unwrap();
    vec![
        ("box".into(), make_box(&at(0.0), 20.0, 10.0, 5.0).unwrap()),
        ("bar".into(), make_cylinder(&at(50.0), 4.0, 12.0).unwrap()),
        ("ring".into(), make_torus(&at(90.0), 9.0, 2.0).unwrap()),
    ]
}

/// Parts in a product, and one of a skin with free forms.
#[test]
#[ignore = "minutes: run by hand after a change to a reader"]
fn damaged_step_files_are_read_or_refused() {
    use export::step as out;
    let named = |(name, solid): (String, Solid)| out::Product {
        part_number: name.clone(),
        bodies: vec![out::Body::of(name, solid)],
        ..Default::default()
    };
    let parts: Vec<out::Product> = solids().into_iter().map(named).collect();
    let child = |k: usize| out::Occurrence {
        name: format!("Part.{k}"),
        product: k,
        placement: kangal_kernel::transform::Transform::identity(),
    };
    let root = out::Product {
        part_number: "All".into(),
        children: (1..=parts.len()).map(child).collect(),
        ..Default::default()
    };
    let products = [vec![root], parts].concat();
    let model = out::Model { products };
    let file = out::write(&model, &out::Options::default(), "a.stp").unwrap();
    let read = |b: &[u8]| drop(step::read(b, "a.stp"));
    read_damaged("product.stp", &file.bytes, rounds(6000), read);
    let free = step::gap_tests::file(&[("wavy", 3e-4)]);
    read_damaged("wavy.stp", &free, rounds(1500), read);
}

#[test]
#[ignore = "minutes: run by hand after a change to a reader"]
fn damaged_iges_files_are_read_or_refused() {
    for style in [export::iges::Style::Brep, export::iges::Style::Trimmed] {
        let file = export::iges::write(&solids(), style, "a.igs", 1e-3).unwrap();
        let read = |b: &[u8]| drop(iges::read(b, "a.igs").map(iges::Model::into_parts));
        read_damaged(&format!("{style:?}.igs"), &file, rounds(4000), read);
    }
}

#[test]
#[ignore = "minutes: run by hand after a change to a reader"]
fn damaged_meshes_are_read_or_refused() {
    let body = |(name, solid): (String, Solid)| export::Body {
        name,
        mesh: export::mesh_of(&solid, export::Tolerance::default()),
        beams: None,
        appearance: None,
    };
    let bodies: Vec<export::Body> = solids().into_iter().take(2).map(body).collect();
    let _: &Mesh = &bodies[0].mesh;
    for format in [export::Format::StlBinary, export::Format::StlAscii] {
        let file = export::encode(format, &bodies);
        let read = |b: &[u8]| drop(stl::read(b));
        read_damaged(&format!("{format:?}"), &file, rounds(10_000), read);
    }
}

#[test]
#[ignore = "minutes: run by hand after a change to a reader"]
fn damaged_drawings_and_boards_are_read_or_refused() {
    let sheet = dxf::write(&sheet2d::sample_sheet());
    let read = |b: &[u8]| drop(dxf_import::read(b));
    read_damaged("sheet.dxf", sheet.as_bytes(), rounds(10_000), read);
    let read = |b: &[u8]| {
        let made = idf::read(&legacy::text(b)).and_then(|f| idf::model(&f, "a"));
        drop(made);
    };
    let board = idf::tests::both();
    read_damaged("board.emn", board.as_bytes(), rounds(10_000), read);
}
