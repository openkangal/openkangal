// SPDX-License-Identifier: AGPL-3.0-or-later
//! Skins, curves and points of a file (docs/design/import.md, "Surfaces,
//! curves and points").

use super::*;
use crate::export::step as out;
use glam::DVec3;
use kangal_kernel::body::{extract_faces, point_body, wire};
use kangal_kernel::brep::BodyKind;
use kangal_kernel::curve::{Circle, Curve, Line};
use kangal_kernel::measure::{edge_length, sheet_properties};
use kangal_kernel::primitive::{make_box, make_cylinder};
use std::f64::consts::PI;

fn written(bodies: Vec<out::Body>) -> String {
    let part = out::Product {
        part_number: "Skin".to_owned(),
        bodies,
        ..Default::default()
    };
    let model = out::Model {
        products: vec![part],
    };
    let file = out::write(&model, &out::Options::default(), "a.stp").unwrap();
    String::from_utf8(file.bytes).unwrap()
}

fn opened(text: &str) -> Model {
    read(text.as_bytes(), "a.stp").unwrap_or_else(|e| panic!("{e:?}"))
}

fn area(s: &Solid) -> f64 {
    sheet_properties(s).unwrap().area
}

fn sheet(solid: &Solid, faces: &[usize]) -> Solid {
    extract_faces(solid, faces).unwrap().sheet
}

#[test]
fn a_cube_without_a_lid_is_a_surface_of_five_faces() {
    let block = make_box(&Frame::WORLD, 100.0, 100.0, 100.0).unwrap();
    let open = sheet(&block, &[0, 1, 2, 3, 4]);
    let text = written(vec![out::Body::of("Open", open)]);
    let m = opened(&text);
    let part = &m.parts[0];
    assert_eq!(part.bodies().count(), 0, "it is no solid");
    let [skin] = &part.loose[..] else {
        panic!("{} bodies", part.loose.len());
    };
    assert_eq!(skin.body.kind(), Some(BodyKind::Sheet));
    assert_eq!((skin.body.faces.len(), skin.body.shells.len()), (5, 1));
    assert!((area(&skin.body) - 5e4).abs() < 1e-6);
    assert_eq!(m.remark(), None);
}

/// Every face of a sheet of planes and round faces comes back with its area.
#[test]
fn a_skin_goes_out_and_comes_back_face_by_face() {
    let tube = make_cylinder(&Frame::WORLD, 10.0, 30.0).unwrap();
    let open = sheet(&tube, &[0, 1]);
    let text = written(vec![out::Body::of("Cup", open.clone())]);
    let back = opened(&text).parts[0].loose[0].body.clone();
    assert_eq!(back.faces.len(), open.faces.len());
    assert!((area(&back) / area(&open) - 1.0).abs() < 1e-9);
}

#[test]
fn a_solid_and_a_skin_of_one_product_are_both_there() {
    let block = make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let bodies = vec![
        out::Body::of("Skin", sheet(&block, &[0, 1])),
        out::Body::of("Block", block),
    ];
    let m = opened(&written(bodies));
    assert_eq!(
        (m.parts[0].bodies().count(), m.parts[0].loose.len()),
        (1, 1)
    );
}

#[test]
fn a_closed_skin_stays_a_surface_and_is_told() {
    let block = make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let skin = sheet(&block, &[0, 1, 2, 3, 4, 5]);
    let m = opened(&written(vec![out::Body::of("Skin", skin)]));
    assert_eq!(m.parts[0].loose[0].body.faces.len(), 6);
    let note = m.remark().unwrap();
    assert!(note.detail.contains("Close Surface"), "{}", note.detail);
}

#[test]
fn a_face_turned_in_the_file_is_turned_back_and_told() {
    let block = make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let text = written(vec![out::Body::of("Skin", sheet(&block, &[0, 1, 2, 3, 4]))]);
    // The bounds and the sense of one face the other way.
    let line = text.lines().find(|l| l.contains("ADVANCED_FACE")).unwrap();
    let other = match line.contains(",.T.);") {
        true => line.replace(",.T.);", ",.F.);"),
        false => line.replace(",.F.);", ",.T.);"),
    };
    let bound = line.split("((#").nth(1);
    let bound = bound.or_else(|| line.split(",(#").nth(1)).unwrap();
    let id: String = bound.chars().take_while(char::is_ascii_digit).collect();
    let old = text
        .lines()
        .find(|l| l.starts_with(&format!("#{id}=")) || l.starts_with(&format!("#{id} =")))
        .unwrap();
    let turned = match old.contains(".T.") {
        true => old.replace(".T.", ".F."),
        false => old.replace(".F.", ".T."),
    };
    let m = opened(&text.replace(line, &other).replace(old, &turned));
    assert_eq!(m.parts[0].loose[0].body.faces.len(), 5);
    let note = m.remark().unwrap();
    assert!(note.detail.contains("turned to agree"), "{}", note.detail);
}

#[test]
fn curves_and_points_come_back() {
    let circle = Curve::Circle(Circle {
        center: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
        radius: 10.0,
    });
    let line = Curve::Line(Line::through(DVec3::X * 10.0, DVec3::X * 30.0));
    let bent = wire(&[(line, [0.0, 20.0]), (circle, [0.0, 1.5 * PI])]).unwrap();
    let points = point_body(&[DVec3::X, DVec3::new(1.0, 2.0, 3.0)]).unwrap();
    let bodies = vec![out::Body::of("Bow", bent), out::Body::of("Marks", points)];
    let m = opened(&written(bodies));
    let of = |kind| {
        let mut all = m.parts[0].loose.iter();
        all.find(|l| l.body.kind() == Some(kind)).unwrap()
    };
    let bow = &of(BodyKind::Wire).body;
    let long: f64 = bow.edges.iter().map(|e| edge_length(e).value).sum();
    assert!((long - 20.0 - 15.0 * PI).abs() < 1e-9, "{long}");
    assert_eq!((bow.edges.len(), bow.vertices.len()), (2, 3));
    assert_eq!(of(BodyKind::Point).body.vertices.len(), 2);
}

/// Entities of a curve set and what stands around it, angles in degrees.
fn set_of(curves: &str, items: &str) -> String {
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('','',(''),(''),'','','');\n\
         FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\n\
         #1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n\
         #2=(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.));\n\
         #3=PLANE_ANGLE_MEASURE_WITH_UNIT(PLANE_ANGLE_MEASURE(0.017453292519943295),#2);\n\
         #4=(CONVERSION_BASED_UNIT('DEGREE',#3)NAMED_UNIT(#5)PLANE_ANGLE_UNIT());\n\
         #5=DIMENSIONAL_EXPONENTS(0.,0.,0.,0.,0.,0.,0.);\n\
         #6=(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT((#1,#4))REPRESENTATION_CONTEXT('',''));\n\
         #10=CARTESIAN_POINT('',(0.,0.,0.));\n#11=DIRECTION('',(0.,0.,1.));\n#12=DIRECTION('',(1.,0.,0.));\n\
         #13=AXIS2_PLACEMENT_3D('',#10,#11,#12);\n#14=CIRCLE('',#13,10.);\n\
         #15=VECTOR('',#12,5.);\n#16=LINE('',#10,#15);\n\
         #17=CARTESIAN_POINT('',(0.,10.,0.));\n#18=CARTESIAN_POINT('',(10.,0.,0.));\n\
         {curves}\n#90=GEOMETRIC_CURVE_SET('Set',({items}));\n\
         #91=GEOMETRICALLY_BOUNDED_WIREFRAME_SHAPE_REPRESENTATION('',(#90),#6);\n\
         #92=PRESENTATION_LAYER_ASSIGNMENT('Axes','',(#90));\nENDSEC;\nEND-ISO-10303-21;\n"
    )
}

fn length_of(curve: &str) -> f64 {
    let m = opened(&set_of(curve, "#20"));
    let edges = &m.parts[0].loose[0].body.edges;
    edges.iter().map(|e| edge_length(e).value).sum()
}

#[test]
fn trimmed_curves_run_from_trim_to_trim() {
    let near = |curve: &str, long: f64| {
        let is = length_of(curve);
        assert!((is - long).abs() < 1e-9, "{curve}: {is}, not {long}");
    };
    let arc = |a: &str, b: &str, sense: &str| {
        format!("#20=TRIMMED_CURVE('',#14,({a}),({b}),.{sense}.,.PARAMETER.);")
    };
    // A quarter in degrees, and the other three against the circle.
    let (zero, right) = ("PARAMETER_VALUE(0.)", "PARAMETER_VALUE(90.)");
    near(&arc(zero, right, "T"), 5.0 * PI);
    near(&arc(zero, right, "F"), 15.0 * PI);
    near(&arc(right, zero, "T"), 15.0 * PI);
    // By points; and where the parameter is in another unit, the point counts.
    near(&arc("#18", "#17", "T"), 5.0 * PI);
    near(
        &arc(
            "#18,PARAMETER_VALUE(0.)",
            "#17,PARAMETER_VALUE(1.5707963)",
            "T",
        ),
        5.0 * PI,
    );
    // A whole turn, and the circle itself.
    near(&arc(zero, "PARAMETER_VALUE(360.)", "T"), 20.0 * PI);
    near("#20=CIRCLE('',#13,10.);", 20.0 * PI);
    // A line counts in lengths of its vector: 1 to 3 is 10 mm.
    let line =
        "#20=TRIMMED_CURVE('',#16,(PARAMETER_VALUE(1.)),(PARAMETER_VALUE(3.)),.T.,.PARAMETER.);";
    near(line, 10.0);
    near("#20=POLYLINE('',(#10,#17,#18));", 10.0 + 200f64.sqrt());
}

#[test]
fn a_set_has_its_layer_and_says_what_has_no_end() {
    let m = opened(&set_of("#20=CIRCLE('',#13,4.);", "#20,#16,#17"));
    let loose = &m.parts[0].loose;
    assert_eq!(loose.len(), 2, "a wire and a point");
    assert!(loose.iter().all(|l| l.layer.as_deref() == Some("Axes")));
    let note = m.remark().unwrap();
    assert!(note.detail.contains("LINE (1)"), "{}", note.detail);
}

#[test]
fn what_the_person_does_not_want_is_counted() {
    let text = set_of("#20=CIRCLE('',#13,4.);", "#20");
    let how = Taking {
        skip_curves: true,
        ..Taking::default()
    };
    let e = read_telling(text.as_bytes(), "a.stp", how, &|_| ()).unwrap_err();
    assert_eq!((e.key, e.detail.as_str()), ("err_import_switched_off", "1"));
    let block = make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let bodies = vec![
        out::Body::of("Skin", sheet(&block, &[0, 1])),
        out::Body::of("Block", block),
    ];
    let how = Taking {
        skip_surfaces: true,
        ..Taking::default()
    };
    let m = read_telling(written(bodies).as_bytes(), "a.stp", how, &|_| ()).unwrap();
    assert!(m.parts[0].loose.is_empty());
    assert!(m.remark().unwrap().detail.starts_with("1 surfaces"));
}
