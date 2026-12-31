// SPDX-License-Identifier: AGPL-3.0-or-later
//! The STEP writer against our reader: primitives, voids, colours,
//! assemblies, meshes and the Part 21 syntax.

use super::*;
use crate::import::step;
use crate::test_support::check_part21;
use glam::DVec3;
use kangal_kernel::geom::Frame;
use kangal_kernel::measure::solid_properties;
use kangal_kernel::primitive;

fn round_trip(model: &Model, schema: Schema) -> (String, step::Model) {
    let options = Options {
        schema,
        ..Options::default()
    };
    let written = write(model, &options, "test.stp").expect("written");
    let text = String::from_utf8(written.bytes.clone()).unwrap();
    check_part21(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    let back = step::read(&written.bytes, "test.stp").expect("read back");
    (text, back)
}

fn same_solid(a: &Solid, b: &Solid) {
    assert_eq!(a.faces.len(), b.faces.len(), "faces");
    assert_eq!(a.edges.len(), b.edges.len(), "edges");
    assert_eq!(a.vertices.len(), b.vertices.len(), "vertices");
    let (pa, pb) = (solid_properties(a).unwrap(), solid_properties(b).unwrap());
    let rel = |x: f64, y: f64| (x - y).abs() / x.abs().max(1.0);
    assert!(
        rel(pa.volume, pb.volume) < 1e-6,
        "{} {}",
        pa.volume,
        pb.volume
    );
    assert!(rel(pa.area, pb.area) < 1e-6, "{} {}", pa.area, pb.area);
    assert!(
        pa.centroid.distance(pb.centroid) < 1e-6 * pa.volume.cbrt().max(1.0),
        "{} {}",
        pa.centroid,
        pb.centroid
    );
}

fn frame() -> Frame {
    Frame::new(
        DVec3::new(3.0, -2.0, 1.5),
        DVec3::new(0.2, 0.3, 1.0),
        DVec3::X,
    )
    .unwrap()
}

#[test]
fn primitives_round_trip_exactly_in_both_schemas() {
    let f = frame();
    let solids = [
        primitive::make_box(&f, 40.0, 25.0, 10.0).unwrap(),
        primitive::make_cylinder(&f, 12.0, 30.0).unwrap(),
        primitive::make_cone(&f, 12.0, 4.0, 20.0).unwrap(),
        primitive::make_cone(&f, 4.0, 12.0, 20.0).unwrap(),
        primitive::make_sphere(&f, 9.0).unwrap(),
        primitive::make_torus(&f, 20.0, 5.0).unwrap(),
    ];
    for schema in [Schema::Ap214, Schema::Ap242] {
        for s in &solids {
            let model = Model::part("P-100", "a part", vec![Body::of("Body", s.clone())]);
            let (text, back) = round_trip(&model, schema);
            assert_eq!(back.parts.len(), 1);
            assert_eq!(back.name, "P-100");
            same_solid(s, &back.parts[0].solid);
            let schema_name = match schema {
                Schema::Ap214 => "AUTOMOTIVE_DESIGN",
                Schema::Ap242 => "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF",
            };
            assert!(text.contains(schema_name));
        }
    }
}

#[test]
fn a_solid_with_a_void_is_a_brep_with_voids() {
    let outer = primitive::make_box(&Frame::WORLD, 40.0, 40.0, 40.0).unwrap();
    let inner = primitive::make_sphere(
        &Frame::new(DVec3::splat(20.0), DVec3::Z, DVec3::X).unwrap(),
        8.0,
    )
    .unwrap();
    let mut solid = outer.clone();
    // The sphere's faces, turned over, as the lump's second shell.
    let base_f = solid.faces.len();
    let base_e = solid.edges.len();
    let base_v = solid.vertices.len();
    solid.vertices.extend(inner.vertices.iter().copied());
    for e in &inner.edges {
        let mut e = e.clone();
        e.start += base_v;
        e.end += base_v;
        solid.edges.push(e);
    }
    let mut faces = Vec::new();
    for f in &inner.faces {
        let mut f = f.clone();
        for l in &mut f.loops {
            for ce in l.iter_mut() {
                ce.edge += base_e;
            }
        }
        f.invert();
        faces.push(solid.faces.len());
        solid.faces.push(f);
    }
    let _ = base_f;
    solid.shells.push(kangal_kernel::brep::Shell { faces });
    let sh = solid.shells.len() - 1;
    solid.lumps[0].shells.push(sh);
    let model = Model::part("Hollow", "", vec![Body::of("Body", solid.clone())]);
    let (text, back) = round_trip(&model, Schema::Ap214);
    assert!(text.contains("BREP_WITH_VOIDS("));
    assert!(text.contains("ORIENTED_CLOSED_SHELL("));
    same_solid(&solid, &back.parts[0].solid);
    let v = solid_properties(&back.parts[0].solid).unwrap().volume;
    let want = 64_000.0 - 4.0 / 3.0 * std::f64::consts::PI * 512.0;
    assert!((v - want).abs() < 1e-6 * want, "{v} {want}");
}

#[test]
fn body_and_face_colours_come_back() {
    let s = primitive::make_box(&Frame::WORLD, 10.0, 20.0, 30.0).unwrap();
    let body = Body {
        colour: Some([200, 30, 40]),
        face_colours: vec![(2, [10, 200, 90]), (4, [0, 0, 255])],
        ..Body::of("Body", s)
    };
    let model = Model::part("Painted", "", vec![body]);
    let (_, back) = round_trip(&model, Schema::Ap214);
    let look = &back.parts[0].look;
    assert_eq!(look.body, Some([200, 30, 40]));
    let mut faces = look.faces.clone();
    faces.sort();
    assert_eq!(faces, vec![(2, [10, 200, 90]), (4, [0, 0, 255])]);
}

#[test]
fn two_bodies_are_two_solids_of_one_part() {
    let a = primitive::make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let b = primitive::make_cylinder(
        &Frame::new(DVec3::new(30.0, 0.0, 0.0), DVec3::Z, DVec3::X).unwrap(),
        5.0,
        10.0,
    )
    .unwrap();
    let model = Model::part(
        "Two",
        "",
        vec![Body::of("A", a.clone()), Body::of("B", b.clone())],
    );
    let (text, back) = round_trip(&model, Schema::Ap214);
    assert_eq!(text.matches("MANIFOLD_SOLID_BREP(").count(), 2);
    let names: Vec<_> = back.parts[0].bodies().map(|b| b.0.unwrap()).collect();
    assert_eq!(names, ["A", "B"]);
    let s = &back.parts[0].whole();
    assert_eq!(s.lumps.len(), 2);
    let v = solid_properties(s).unwrap().volume;
    let want = solid_properties(&a).unwrap().volume + solid_properties(&b).unwrap().volume;
    assert!((v - want).abs() < 1e-6 * want);
}

#[test]
fn an_assembly_keeps_its_parts_and_placements() {
    let pin = primitive::make_cylinder(&Frame::WORLD, 3.0, 20.0).unwrap();
    let plate = primitive::make_box(&Frame::WORLD, 50.0, 30.0, 5.0).unwrap();
    let rot = Transform::rotation(DVec3::ZERO, DVec3::new(1.0, 1.0, 0.0), 0.7).unwrap();
    let placed = rot.then(&Transform::translation(DVec3::new(10.0, 5.0, -3.0)));
    let model = Model {
        products: vec![
            Product {
                part_number: "Assy".into(),
                children: vec![
                    Occurrence {
                        name: "Plate.1".into(),
                        product: 1,
                        placement: Transform::identity(),
                    },
                    Occurrence {
                        name: "Pin.1".into(),
                        product: 2,
                        placement: Transform::translation(DVec3::new(10.0, 10.0, 5.0)),
                    },
                    Occurrence {
                        name: "Pin.2".into(),
                        product: 2,
                        placement: placed,
                    },
                ],
                ..Product::default()
            },
            Product {
                part_number: "Plate".into(),
                bodies: vec![Body::of("Body", plate)],
                ..Product::default()
            },
            Product {
                part_number: "Pin".into(),
                bodies: vec![Body::of("Body", pin)],
                ..Product::default()
            },
        ],
    };
    let (text, back) = round_trip(&model, Schema::Ap214);
    assert_eq!(text.matches("NEXT_ASSEMBLY_USAGE_OCCURRENCE(").count(), 3);
    assert_eq!(back.name, "Assy");
    assert_eq!(back.parts.len(), 2);
    assert_eq!(back.instances.len(), 3);
    let pin2 = back.instances.iter().find(|i| i.name == "Pin.2").unwrap();
    assert_eq!(back.parts[pin2.part].name, "Pin");
    for p in [
        DVec3::ZERO,
        DVec3::new(1.0, 2.0, 3.0),
        DVec3::new(-4.0, 0.5, 9.0),
    ] {
        assert!(pin2.placement.point(p).distance(placed.point(p)) < 1e-9);
    }
}

#[test]
fn a_mesh_goes_out_as_a_faceted_solid_within_the_budget() {
    let s = primitive::make_sphere(&Frame::WORLD, 10.0).unwrap();
    let mesh = kangal_kernel::tess::tessellate(&s);
    let body = Body {
        mesh: Some(mesh.clone()),
        ..Body::of("Texture", Solid::default())
    };
    let model = Model::part("Mesh", "", vec![body.clone()]);
    let (_, back) = round_trip(&model, Schema::Ap214);
    let solid = &back.parts[0].solid;
    let welded = crate::export::weld(&mesh);
    assert_eq!(solid.faces.len(), welded.triangles.len());
    let v = solid_properties(solid).unwrap().volume;
    // The faceted sphere: a little less than the sphere.
    let sphere = 4.0 / 3.0 * std::f64::consts::PI * 1000.0;
    assert!(v < sphere && v > 0.95 * sphere, "{v}");
    // Past the budget the body is left out and named.
    let options = Options {
        mesh_budget: 10,
        ..Options::default()
    };
    let written = write(&model, &options, "m.stp").unwrap();
    assert_eq!(written.skipped, vec!["Texture".to_owned()]);
}

/// Triangles of no area (three corners on one line), as a mesh cut along
/// the middle of a side has them: the solid stays closed, and what is only
/// closed through one that cannot be turned is a sheet.
#[test]
fn a_mesh_with_triangles_of_no_area_is_closed_or_no_solid() {
    let p = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    let (o, x, y, z) = (
        p(0.0, 0.0, 0.0),
        p(20.0, 0.0, 0.0),
        p(0.0, 20.0, 0.0),
        p(0.0, 0.0, 20.0),
    );
    let m = p(10.0, 0.0, 0.0);
    // The front side knows the middle of its lower edge, the bottom does
    // not; a flat triangle joins them.
    let tris = [
        [o, y, x],
        [o, x, m],
        [o, m, z],
        [m, x, z],
        [o, z, y],
        [x, y, z],
    ];
    let model = |tris: &[[DVec3; 3]]| {
        let mut mesh = kangal_kernel::geom::Mesh::default();
        for t in tris {
            mesh.tris.push(kangal_kernel::geom::Tri {
                p: *t,
                normal: DVec3::Z,
                face: 0,
            });
        }
        let body = Body {
            mesh: Some(mesh),
            ..Body::of("Wedge", Solid::default())
        };
        Model::part("Mesh", "", vec![body])
    };
    let (text, back) = round_trip(&model(&tris), Schema::Ap214);
    assert_eq!(text.matches("ADVANCED_FACE").count(), 6);
    assert_eq!(text.matches("MANIFOLD_SOLID_BREP").count(), 1);
    let volume = solid_properties(&back.parts[0].solid).unwrap().volume;
    assert!((volume - 8000.0 / 6.0).abs() < 1e-6, "{volume}");
    let open = write(&model(&tris[1..]), &Options::default(), "m.stp").unwrap();
    let open = String::from_utf8(open.bytes).unwrap();
    assert_eq!(open.matches("MANIFOLD_SOLID_BREP").count(), 0);
    assert_eq!(open.matches("ADVANCED_FACE").count(), 4);
}

#[test]
fn a_cycle_is_refused() {
    let model = Model {
        products: vec![Product {
            part_number: "Loop".into(),
            children: vec![Occurrence {
                name: "Loop.1".into(),
                product: 0,
                placement: Transform::identity(),
            }],
            ..Product::default()
        }],
    };
    assert_eq!(
        write(&model, &Options::default(), "x.stp").unwrap_err(),
        StepError::Cycle
    );
}

#[test]
fn bodies_painted_differently_keep_their_colours_on_their_faces() {
    let a = primitive::make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let b = primitive::make_box(
        &Frame::new(DVec3::new(20.0, 0.0, 0.0), DVec3::Z, DVec3::X).unwrap(),
        5.0,
        5.0,
        5.0,
    )
    .unwrap();
    let model = Model::part(
        "Two",
        "",
        vec![
            Body {
                colour: Some([255, 0, 0]),
                ..Body::of("A", a)
            },
            Body {
                colour: Some([0, 255, 0]),
                face_colours: vec![(0, [0, 0, 255])],
                ..Body::of("B", b)
            },
        ],
    );
    let (_, back) = round_trip(&model, Schema::Ap214);
    // Each solid is a body of its own, with its own colours.
    let looks: Vec<_> = back.parts[0]
        .bodies()
        .map(|b| (b.0.unwrap(), b.2))
        .collect();
    let [("A", a), ("B", b)] = looks[..] else {
        panic!("{looks:?}");
    };
    assert_eq!((a.body, a.faces.len()), (Some([255, 0, 0]), 0));
    assert_eq!((b.body, b.faces.len()), (Some([0, 255, 0]), 1));
    assert_eq!(b.faces[0].1, [0, 0, 255]);
}

#[test]
fn names_with_quotes_and_wide_characters_come_back() {
    let s = primitive::make_box(&Frame::WORLD, 1.0, 1.0, 1.0).unwrap();
    let model = Model::part("Kapak'ğü\\1", "", vec![Body::of("Body", s)]);
    let (_, back) = round_trip(&model, Schema::Ap242);
    assert_eq!(back.name, "Kapak'ğü\\1");
}

/// `solid` with every plane and cylinder face as its exact NURBS form
/// (as other systems write them).
fn as_bsplines(solid: &Solid) -> Solid {
    use kangal_kernel::bspline::BsplineSurface;
    use kangal_kernel::surface::Surface;
    let mut s = solid.clone();
    for f in &mut s.faces {
        let range = match f.surface {
            Surface::Plane(_) => ([-100.0, 100.0], [-100.0, 100.0]),
            Surface::Cylinder(_) => ([0.0, std::f64::consts::TAU], [-100.0, 100.0]),
            // The test cones are 20 high from their frame.
            Surface::Cone(_) => ([0.0, std::f64::consts::TAU], [0.0, 20.0]),
            Surface::Torus(_) => ([0.0, std::f64::consts::TAU], [0.0, std::f64::consts::TAU]),
            _ => continue,
        };
        let patch = BsplineSurface::from_surface(&f.surface, range.0, range.1).unwrap();
        f.surface = Surface::Bspline(std::sync::Arc::new(patch.surface));
    }
    s
}

#[test]
fn exact_bspline_planes_and_cylinders_come_back_analytic() {
    use kangal_kernel::surface::Surface;
    let f = frame();
    let cyl = primitive::make_cylinder(&f, 12.0, 30.0).unwrap();
    let b = as_bsplines(&cyl);
    assert!(b
        .faces
        .iter()
        .all(|f| matches!(f.surface, Surface::Bspline(_))));
    let model = Model::part("Cyl", "", vec![Body::of("Body", b.clone())]);
    let (text, back) = round_trip(&model, Schema::Ap214);
    assert!(text.contains("B_SPLINE_SURFACE"));
    let got = &back.parts[0].solid;
    let kinds: Vec<&str> = got
        .faces
        .iter()
        .map(|f| match f.surface {
            Surface::Plane(_) => "plane",
            Surface::Cylinder(_) => "cylinder",
            Surface::Bspline(_) => "bspline",
            _ => "other",
        })
        .collect();
    assert!(!kinds.contains(&"bspline"), "{kinds:?}");
    assert_eq!(kinds.iter().filter(|k| **k == "cylinder").count(), 1);
    same_solid(&cyl, got);
}

#[test]
fn exact_bspline_cones_and_tori_come_back_analytic() {
    use kangal_kernel::surface::Surface;
    let f = frame();
    for (what, solid, want) in [
        (
            "cone narrowing",
            primitive::make_cone(&f, 12.0, 4.0, 20.0).unwrap(),
            "cone",
        ),
        (
            "cone widening",
            primitive::make_cone(&f, 4.0, 12.0, 20.0).unwrap(),
            "cone",
        ),
        (
            "torus",
            primitive::make_torus(&f, 20.0, 5.0).unwrap(),
            "torus",
        ),
    ] {
        let b = as_bsplines(&solid);
        assert!(
            b.faces
                .iter()
                .any(|f| matches!(f.surface, Surface::Bspline(_))),
            "{what}"
        );
        let model = Model::part("P", "", vec![Body::of("Body", b)]);
        let (_, back) = round_trip(&model, Schema::Ap214);
        let got = &back.parts[0].solid;
        let kinds: Vec<&str> = got
            .faces
            .iter()
            .map(|f| match f.surface {
                Surface::Plane(_) => "plane",
                Surface::Cone(_) => "cone",
                Surface::Torus(_) => "torus",
                Surface::Bspline(_) => "bspline",
                _ => "other",
            })
            .collect();
        assert!(!kinds.contains(&"bspline"), "{what}: {kinds:?}");
        assert_eq!(kinds.iter().filter(|k| **k == want).count(), 1, "{what}");
        same_solid(&solid, got);
    }
}
