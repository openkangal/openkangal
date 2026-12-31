// SPDX-License-Identifier: AGPL-3.0-or-later
//! IGES read and write: kernel bodies written in both styles come back
//! with their volume and kind; units, free curves and refusals.

use super::*;
use crate::export::iges::{write, Style};
use glam::DVec3;
use kangal_kernel::brep::BodyKind;
use kangal_kernel::geom::Frame;
use kangal_kernel::primitive::{make_box, make_cone, make_cylinder, make_sphere, make_torus};

fn volume(s: &Solid) -> f64 {
    kangal_kernel::measure::solid_properties(s).unwrap().volume
}

fn round_trip(name: &str, solid: &Solid, style: Style) -> Model {
    let bytes = write(&[("Body".into(), solid.clone())], style, "part.igs", 1e-3).unwrap();
    read(&bytes, "part.igs").unwrap_or_else(|e| panic!("{name} {style:?}: {e:?}"))
}

fn solids() -> Vec<(&'static str, Solid)> {
    let f = Frame::new(
        DVec3::new(5.0, -3.0, 2.0),
        DVec3::new(0.0, 0.3, 1.0),
        DVec3::X,
    )
    .unwrap();
    vec![
        ("box", make_box(&f, 20.0, 10.0, 5.0).unwrap()),
        ("cylinder", make_cylinder(&f, 4.0, 12.0).unwrap()),
        ("cone", make_cone(&f, 6.0, 2.0, 8.0).unwrap()),
        ("sphere", make_sphere(&f, 7.0).unwrap()),
        ("torus", make_torus(&f, 10.0, 3.0).unwrap()),
    ]
}

/// Every primitive written as trimmed surfaces and as a B-rep object comes
/// back as one valid solid of the same volume.
#[test]
fn primitives_round_trip_in_both_styles() {
    for (name, solid) in solids() {
        let v = volume(&solid);
        for style in [Style::Trimmed, Style::Brep] {
            let m = round_trip(name, &solid, style);
            assert_eq!(m.solids.len(), 1, "{name} {style:?}: {:?}", m.left_out());
            assert!(
                m.sheets.is_empty() && m.wires.is_empty(),
                "{name} {style:?}"
            );
            let back = volume(&m.solids[0]);
            assert!(
                (back - v).abs() <= 1e-3 * v.abs(),
                "{name} {style:?}: {back} against {v}"
            );
            assert_eq!(
                m.solids[0].faces.len(),
                solid.faces.len(),
                "{name} {style:?}"
            );
        }
    }
}

/// A box with a hole through it (a seamed cylinder face in a planar
/// one) keeps its volume both ways.
#[test]
fn a_block_with_a_hole_round_trips() {
    let block = make_box(&Frame::WORLD, 40.0, 30.0, 10.0).unwrap();
    let hole = make_cylinder(
        &Frame::new(DVec3::new(20.0, 15.0, -1.0), DVec3::Z, DVec3::X).unwrap(),
        5.0,
        12.0,
    )
    .unwrap();
    let solid = kangal_kernel::boolean::subtract(&block, &hole)
        .unwrap()
        .solid()
        .unwrap()
        .clone();
    let v = volume(&solid);
    assert!((v - (12000.0 - 250.0 * std::f64::consts::PI)).abs() < 1e-3);
    for style in [Style::Trimmed, Style::Brep] {
        let m = round_trip("block", &solid, style);
        assert_eq!(m.solids.len(), 1, "{style:?}");
        assert!((volume(&m.solids[0]) - v).abs() < 1e-2, "{style:?}");
    }
}

/// A wire comes back as a wire beside the solid; it makes no part and is
/// named in the notice.
#[test]
fn wires_come_back_beside_the_solids() {
    let block = make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let mut wire = kangal_kernel::brep::Solid::default();
    let a = wire.add_vertex(DVec3::ZERO);
    let c = wire.add_vertex(DVec3::new(10.0, 0.0, 0.0));
    wire.add_edge(
        kangal_kernel::curve::Curve::Line(kangal_kernel::curve::Line::through(
            DVec3::ZERO,
            DVec3::new(10.0, 0.0, 0.0),
        )),
        [0.0, 10.0],
        a,
        c,
        false,
    );
    let bytes = write(
        &[("Wire".into(), wire), ("Box".into(), block)],
        Style::Trimmed,
        "mixed.igs",
        1e-3,
    )
    .unwrap();
    let m = read(&bytes, "mixed.igs").unwrap();
    assert_eq!(m.solids.len(), 1);
    assert_eq!(m.wires.len(), 1);
    assert_eq!(m.wires[0].kind(), Some(BodyKind::Wire));
    assert_eq!(m.left_out(), None);
    let parts = m.into_parts().unwrap();
    assert_eq!(parts.parts.len(), 1);
    assert_eq!(parts.parts[0].loose.len(), 1);
    // Switched off, the wire is told and not read.
    let how = Taking {
        skip_curves: true,
        ..Taking::default()
    };
    let m = read_as(&bytes, "mixed.igs", how).unwrap();
    assert!(m.left_out().unwrap().contains("1 surfaces or curves"));
    assert!(m.into_parts().unwrap().parts[0].loose.is_empty());
}

/// Fixed-column records of a file, numbered by section.
pub(super) fn file(global: &str, entities: &[(u32, i32, &str)]) -> Vec<u8> {
    let mut out = String::new();
    let mut put = |text: &str, s: char, n: usize| out.push_str(&format!("{text:<72}{s}{n:>7}\n"));
    put("test", 'S', 1);
    put(global, 'G', 1);
    for (i, (kind, form, _)) in entities.iter().enumerate() {
        let de = 2 * i + 1;
        put(
            &format!(
                "{kind:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}",
                i + 1,
                0,
                0,
                0,
                0,
                0,
                0,
                "00000000"
            ),
            'D',
            de,
        );
        put(
            &format!("{kind:>8}{:>8}{:>8}{:>8}{form:>8}", 0, 0, 1),
            'D',
            de + 1,
        );
    }
    let mut n = 0;
    for (i, (_, _, params)) in entities.iter().enumerate() {
        for line in params.as_bytes().chunks(64) {
            n += 1;
            let line = String::from_utf8_lossy(line);
            put(&format!("{line:<64} {:>7}", 2 * i + 1), 'P', n);
        }
    }
    put("S      1G      1", 'T', 1);
    out.into_bytes()
}

/// An inch file's lines are read in millimetres; those that meet are one
/// curve; a file with neither is refused.
#[test]
fn inch_curves_are_scaled_and_joined_and_an_empty_file_is_refused() {
    let g = "1H,,1H;,,,,,,,,,,,1.0,1,2HIN,,,,0.0001,,,,11;";
    let bytes = file(g, &[(110, 0, "110,0.,0.,0.,1.,0.,0.;")]);
    let m = read(&bytes, "line.igs").unwrap();
    assert_eq!(m.wires.len(), 1);
    let e = &m.wires[0].edges[0];
    assert!((e.t1 - e.t0 - 25.4).abs() < 1e-9);
    let parts = m.into_parts().unwrap().parts;
    assert_eq!((parts.len(), parts[0].loose.len()), (1, 1));
    assert_eq!(parts[0].bodies().count(), 0);
    let two = [
        (110, 0, "110,0.,0.,0.,1.,0.,0.;"),
        (110, 0, "110,1.,1.,0.,1.,0.,0.;"),
        (110, 0, "110,5.,5.,0.,6.,5.,0.;"),
    ];
    let loose = read(&file(g, &two), "l.igs").unwrap().into_parts().unwrap();
    let edges: Vec<usize> = (loose.parts[0].loose.iter())
        .map(|l| l.body.edges.len())
        .collect();
    assert_eq!(edges, [2, 1]);
    let none = read(&file(g, &[(116, 0, "116,0.,0.,0.;")]), "p.igs").unwrap();
    let err = none.into_parts().unwrap_err();
    assert_eq!(err.key, "err_iges_no_solid");
    assert!(err.detail.contains("116"), "{}", err.detail);
}

#[test]
fn a_file_that_is_not_iges_is_refused() {
    assert_eq!(
        read(b"ISO-10303-21;\nHEADER;\n", "x.igs").unwrap_err().key,
        "err_iges_not_iges"
    );
}

/// Faces that meet only to a few ten-thousandths: the file says so, the edge
/// keeps its gap in the solid sewn again, and the notice tells it.
#[test]
fn a_gap_goes_out_and_comes_back_and_is_said() {
    let up = 6e-4;
    let bytes = crate::import::step::gap_tests::file(&[("near", up)]);
    let solid = step::read(&bytes, "near.stp").unwrap().parts[0]
        .solid
        .clone();
    assert!(solid.accuracy() > 0.4 * up);
    for style in [Style::Trimmed, Style::Brep] {
        // Fits far finer than the gap: what the file states is the gap.
        let bytes = write(&[("near".into(), solid.clone())], style, "near.igs", 1e-5).unwrap();
        let m = read(&bytes, "near.igs").unwrap_or_else(|e| panic!("{style:?}: {e:?}"));
        let stated = m.limit.stated.unwrap();
        assert!(
            (stated - solid.accuracy()).abs() < 1e-10,
            "{style:?}: {stated:e}"
        );
        assert_eq!(m.solids.len(), 1, "{style:?}");
        let gap = m.solids[0].accuracy();
        assert!(
            gap > 0.4 * up && gap < 1.3 * solid.accuracy(),
            "{style:?}: {gap:e}"
        );
        assert!(m.healed.gaps > 0, "{style:?}");
        let note = m.remark().unwrap();
        assert_eq!(note.key, "note_step_healed");
        assert!(
            note.detail.contains("mm off their faces"),
            "{}",
            note.detail
        );
    }
    // And through a STEP file of our own.
    use crate::export::step as out;
    let model = out::Model::part("near", "", vec![out::Body::of("near", solid.clone())]);
    let file = out::write(&model, &out::Options::default(), "near.stp").unwrap();
    let back = step::read(&file.bytes, "near.stp").unwrap();
    assert!(back.parts[0].solid.accuracy() > 0.4 * up);
    assert_eq!(back.parts[0].solid.faces.len(), solid.faces.len());
}
