// SPDX-License-Identifier: AGPL-3.0-or-later
//! STEP export round trips (docs/design/step-export.md): realistic parts built
//! through the session (or opened from the fixtures) are exported with File >
//! Export, read back with our STEP reader, and compared: volume, area, centre
//! of gravity (1e-6 relative) and the counts of faces, edges and vertices.
//! STEP files of another CAD program are read, written again and read back the same way
//! (their B-spline faces exact).
//!
//! With `KANGAL_STEP_OUT` set to a folder, the exported files are written
//! there (to be measured in another CAD program, see
//! `reference_values/reference/step_export.json`).

#[path = "support/complex.rs"]
mod complex;
#[path = "support/parts.rs"]
mod parts;

use kangal_core::export::step as writer;
use kangal_core::export::Format;
use kangal_core::graphics::Graphics;
use kangal_core::import::step;
use kangal_core::session::Session;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::measure::solid_properties;
use std::path::PathBuf;

kangal_commands::install_for_tests!();

/// What the round trip compares.
#[derive(Debug)]
struct Measures {
    volume: f64,
    area: f64,
    cog: glam::DVec3,
    faces: usize,
    edges: usize,
    vertices: usize,
}

fn measures<'a>(solids: impl IntoIterator<Item = &'a Solid>) -> Measures {
    let mut m = Measures {
        volume: 0.0,
        area: 0.0,
        cog: glam::DVec3::ZERO,
        faces: 0,
        edges: 0,
        vertices: 0,
    };
    for s in solids {
        let p = solid_properties(s).expect("a solid");
        m.volume += p.volume;
        m.area += p.area;
        m.cog += p.centroid * p.volume;
        m.faces += s.faces.len();
        m.edges += s.edges.len();
        m.vertices += s.vertices.len();
    }
    m.cog /= m.volume;
    m
}

fn same(what: &str, a: &Measures, b: &Measures) {
    let rel = |x: f64, y: f64| (x - y).abs() / x.abs().max(1e-300);
    eprintln!(
        "[step] {what}: volume {:.9} / {:.9} ({:.1e}), area {:.9} / {:.9} ({:.1e}), cog {:.9} / {:.9}, faces {}/{}, edges {}/{}, vertices {}/{}",
        a.volume,
        b.volume,
        rel(a.volume, b.volume),
        a.area,
        b.area,
        rel(a.area, b.area),
        a.cog,
        b.cog,
        a.faces,
        b.faces,
        a.edges,
        b.edges,
        a.vertices,
        b.vertices
    );
    assert!(rel(a.volume, b.volume) < 1e-6, "{what}: volume");
    assert!(rel(a.area, b.area) < 1e-6, "{what}: area");
    let size = a.volume.cbrt();
    assert!(a.cog.distance(b.cog) < 1e-6 * size, "{what}: cog");
    assert_eq!(
        (a.faces, a.edges, a.vertices),
        (b.faces, b.edges, b.vertices),
        "{what}: counts"
    );
}

fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("KANGAL_STEP_OUT") {
        let mut p = PathBuf::from(dir);
        std::fs::create_dir_all(&p).unwrap();
        p.push(format!("{name}.stp"));
        std::fs::write(&p, bytes).unwrap();
    }
}

/// The visible solids of the part.
fn solids(s: &Session) -> Vec<&Solid> {
    s.cx.build
        .shapes
        .iter()
        .filter(|shape| shape.solid.kind() == Some(BodyKind::Solid))
        .filter(|shape| !s.cx.doc.feature(shape.feature).is_some_and(|f| f.hidden))
        .map(|shape| &shape.solid)
        .collect()
}

/// Exports the part in both schemas and checks what comes back.
fn round_trip(what: &str, s: &mut Session) -> step::Model {
    let before = measures(solids(s));
    let mut last = None;
    for format in [Format::Step, Format::StepAp242] {
        let bytes = parts::export(s, format);
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.starts_with("ISO-10303-21;"));
        keep(&format!("{what}_{}", format.id()), &bytes);
        let m =
            step::read(&bytes, &format!("{what}.stp")).unwrap_or_else(|e| panic!("{what}: {e:?}"));
        assert_eq!(m.parts.len(), 1);
        // Every body of the file: one of its own for each solid of the part.
        let after = measures(m.parts[0].bodies().map(|b| b.1));
        same(&format!("{what} ({})", format.id()), &before, &after);
        last = Some(m);
    }
    reference_agrees(what, &before);
    last.unwrap()
}

/// What another CAD program measured on the file it read
/// (tests/reference_values/reference/step_export.json), where it was checked:
/// within 2e-6 relative, that measuring being approximate.
fn reference_agrees(what: &str, ours: &Measures) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/reference_values/reference/step_export.json");
    let text = std::fs::read_to_string(path).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let Some(r) = json["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["part"] == what)
    else {
        return;
    };
    let f = |v: &serde_json::Value| v.as_f64().unwrap();
    let (volume, area) = (f(&r["volume"]), f(&r["area"]));
    let cog = glam::DVec3::new(f(&r["cog"][0]), f(&r["cog"][1]), f(&r["cog"][2]));
    let rel = |x: f64, y: f64| (x - y).abs() / x.abs();
    eprintln!(
        "[reference] {what}: volume {volume:.6} ({:.1e}), area {area:.6} ({:.1e}), cog {:.1e} mm off",
        rel(volume, ours.volume),
        rel(area, ours.area),
        cog.distance(ours.cog)
    );
    assert!(rel(volume, ours.volume) < 2e-6, "{what}: reference volume");
    assert!(rel(area, ours.area) < 2e-6, "{what}: reference area");
    assert!(
        cog.distance(ours.cog) < 2e-6 * volume.cbrt(),
        "{what}: reference cog"
    );
}

fn open(text: &str) -> Session {
    let mut s = Session::new();
    assert!(s.opened(text, None));
    assert!(s.cx.build.errors.is_empty());
    s
}

#[test]
fn a_flange_with_a_hole_pattern_and_fillets_round_trips() {
    let mut s = Session::new();
    complex::flange(&mut s);
    round_trip("flange", &mut s);
}

#[test]
fn a_flanged_tee_round_trips() {
    let mut s = open(include_str!(
        "../../kangal-core/tests/fixtures/flanged_tee.kpart"
    ));
    round_trip("flanged_tee", &mut s);
}

/// A housing with shell, drafts and fillets.
#[test]
fn a_gearbox_housing_round_trips() {
    let mut s = open(include_str!(
        "../../kangal-core/tests/fixtures/gearbox_housing.kpart"
    ));
    round_trip("gearbox_housing", &mut s);
}

/// A rib (swept B-spline faces), shell, draft and threads.
#[test]
fn a_swept_faucet_body_round_trips() {
    let mut s = open(include_str!(
        "../../kangal-core/tests/fixtures/faucet_body.kpart"
    ));
    round_trip("faucet_body", &mut s);
}

/// Lofted blades (multi-sections) in a circular pattern.
#[test]
fn an_impeller_round_trips() {
    let mut s = open(include_str!(
        "../../kangal-core/tests/fixtures/impeller.kpart"
    ));
    round_trip("impeller", &mut s);
}

#[test]
fn two_bodies_with_face_colours_round_trip() {
    let mut s = Session::new();
    let block = complex::mb_block(&mut s);
    let cylinder = complex::mb_cylinder(&mut s);
    s.click_empty();
    let shape = |s: &Session, f| {
        let body = s.cx.build.shape(f).map_or(f, |sh| sh.feature);
        s.cx.build
            .shapes
            .iter()
            .position(|sh| sh.feature == body)
            .unwrap()
    };
    let (kb, kc) = (shape(&s, block), shape(&s, cylinder));
    let (fb, fc) = (s.cx.build.shapes[kb].feature, s.cx.build.shapes[kc].feature);
    let face = s.cx.build.shapes[kb].faces[0];
    let g = &mut s.cx.doc.state.graphics;
    let paint = |c: [u8; 3]| Graphics {
        fill: Some(c),
        ..Graphics::default()
    };
    g.set(fb, paint([180, 40, 40]));
    g.set(fc, paint([40, 160, 60]));
    g.set_face(face, paint([30, 60, 220]));
    let m = round_trip("two_bodies", &mut s);
    // Two bodies overlap in the part and stay two: 60 x 40 x 30 and 50 of a round bar.
    let bodies: Vec<_> = m.parts[0].bodies().collect();
    assert_eq!(bodies.len(), 2);
    let looks: Vec<_> = bodies.iter().map(|b| b.2.body).collect();
    assert_eq!(looks, [Some([180, 40, 40]), Some([40, 160, 60])]);
    // The faces that show `c`: painted so, or of a body of that colour.
    let n = |c: [u8; 3]| -> usize {
        let of = |(_, solid, look): &(Option<&str>, &Solid, &step::Look)| {
            let own = look.faces.iter().filter(|f| f.1 == c).count();
            let plain = solid.faces.len() - look.faces.len();
            own + if look.body == Some(c) { plain } else { 0 }
        };
        bodies.iter().map(of).sum()
    };
    let (nb, nc) = (
        s.cx.build.shapes[kb].solid.faces.len(),
        s.cx.build.shapes[kc].solid.faces.len(),
    );
    assert_eq!(n([30, 60, 220]), 1);
    assert_eq!(n([180, 40, 40]), nb - 1);
    assert_eq!(n([40, 160, 60]), nc);
}

/// Another program's files: read, written again, read back the same.
#[test]
fn foreign_files_written_again_read_back_the_same() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../kangal-core/tests/step");
    for file in [
        "block_hole.stp",
        "revolved.stp",
        "loft.stp",
        "sweep.stp",
        "variable_fillet.stp",
        "two_part_product.stp",
    ] {
        let bytes = std::fs::read(dir.join(file)).unwrap();
        let first = step::read(&bytes, file).unwrap();
        let model = writer::Model {
            products: if first.instances.is_empty() {
                vec![writer::Product {
                    part_number: first.name.clone(),
                    bodies: vec![writer::Body::of("Body", first.parts[0].solid.clone())],
                    ..writer::Product::default()
                }]
            } else {
                let mut root = writer::Product {
                    part_number: first.name.clone(),
                    ..writer::Product::default()
                };
                let mut products = vec![];
                for p in &first.parts {
                    products.push(writer::Product {
                        part_number: p.name.clone(),
                        bodies: vec![writer::Body::of("Body", p.solid.clone())],
                        ..writer::Product::default()
                    });
                }
                root.children = first
                    .instances
                    .iter()
                    .map(|i| writer::Occurrence {
                        name: i.name.clone(),
                        product: i.part + 1,
                        placement: i.placement,
                    })
                    .collect();
                let mut all = vec![root];
                all.extend(products);
                all
            },
        };
        let written = writer::write(&model, &writer::Options::default(), file).unwrap();
        let name = file.trim_end_matches(".stp");
        keep(&format!("foreign_{name}"), &written.bytes);
        let second = step::read(&written.bytes, file).unwrap();
        assert_eq!(first.parts.len(), second.parts.len());
        assert_eq!(first.instances.len(), second.instances.len());
        // Parts are written children first: matched by name.
        for a in &first.parts {
            let b = second.parts.iter().find(|b| b.name == a.name).unwrap();
            same(
                &format!("foreign {file} {}", a.name),
                &measures([&a.solid]),
                &measures([&b.solid]),
            );
        }
        for a in &first.instances {
            let b = second.instances.iter().find(|b| b.name == a.name).unwrap();
            assert_eq!(first.parts[a.part].name, second.parts[b.part].name);
            for p in [glam::DVec3::ZERO, glam::DVec3::new(10.0, -5.0, 7.0)] {
                assert!(a.placement.point(p).distance(b.placement.point(p)) < 1e-9);
            }
        }
    }
}
