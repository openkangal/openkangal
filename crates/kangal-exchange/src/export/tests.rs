// SPDX-License-Identifier: AGPL-3.0-or-later
use super::zip::{crc32, read_stored, write_stored};
use super::*;
use glam::DVec2;
use kangal_kernel::geom::{Frame, Plane};
use kangal_kernel::prism::prism;
use kangal_kernel::profile::{find_loops, regions, Curve2};
use kangal_kernel::{check_solid, primitive};
use std::collections::HashMap;

fn tri_mesh(tris: &[[DVec3; 3]]) -> Mesh {
    let mut mesh = Mesh::default();
    for t in tris {
        mesh.push_tri(t[0], t[1], t[2], 0);
    }
    mesh
}

fn one_triangle() -> Vec<Body> {
    vec![Body {
        name: "Pad 1".into(),
        mesh: tri_mesh(&[[
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ]]),
        beams: None,
        appearance: None,
    }]
}

/// A block of `x` by `y`, `z` high.
pub(super) fn block(x: f64, y: f64, z: f64) -> Solid {
    pad(&rect(x, y), z)
}

fn solid_box() -> Solid {
    let s = primitive::make_box(&Frame::WORLD, 4.0, 3.0, 2.0).unwrap();
    assert_eq!(check_solid(&s), Ok(()));
    s
}

fn pad(curves: &[Curve2], height: f64) -> Solid {
    let regions = regions(&find_loops(curves, 1e-6));
    let (solid, _) = prism(&Plane::XY, &regions, 0.0, height);
    assert_eq!(check_solid(&solid), Ok(()));
    solid
}

fn rect(w: f64, h: f64) -> Vec<Curve2> {
    let p = [
        DVec2::new(0.0, 0.0),
        DVec2::new(w, 0.0),
        DVec2::new(w, h),
        DVec2::new(0.0, h),
    ];
    (0..4)
        .map(|i| Curve2::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect()
}

pub(super) fn plate_with_hole() -> Solid {
    let mut c = rect(40.0, 20.0);
    c.push(Curve2::Circle {
        center: DVec2::new(20.0, 10.0),
        radius: 4.0,
    });
    pad(&c, 5.0)
}

fn slot_pad() -> Solid {
    // A slot 30 mm between the arc centres, end radius 6, centred at (20, 10).
    let (x, y, h, r) = (20.0, 10.0, 15.0, 6.0);
    let v = |x: f64, y: f64| DVec2::new(x, y);
    pad(
        &[
            Curve2::Line {
                a: v(x - h, y - r),
                b: v(x + h, y - r),
            },
            Curve2::Arc {
                center: v(x + h, y),
                start: v(x + h, y - r),
                end: v(x + h, y + r),
            },
            Curve2::Line {
                a: v(x + h, y + r),
                b: v(x - h, y + r),
            },
            Curve2::Arc {
                center: v(x - h, y),
                start: v(x - h, y + r),
                end: v(x - h, y - r),
            },
        ],
        5.0,
    )
}

fn cylinder() -> Solid {
    let s = primitive::make_cylinder(&Frame::WORLD, 10.0, 25.0).unwrap();
    assert_eq!(check_solid(&s), Ok(()));
    s
}

/// Every directed edge of the welded mesh occurs once and its reverse once:
/// the surface is closed and consistently oriented.
fn assert_watertight(mesh: &Mesh, what: &str) {
    let w = weld(mesh);
    let mut edges: HashMap<(u32, u32), usize> = HashMap::new();
    for t in &w.triangles {
        for k in 0..3 {
            *edges.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
        }
    }
    for (&(a, b), &n) in &edges {
        assert_eq!(n, 1, "{what}: edge {a}-{b} used {n} times in one direction");
        assert_eq!(
            edges.get(&(b, a)),
            Some(&1),
            "{what}: edge {a}-{b} has no opposite triangle"
        );
    }
    assert!(mesh.volume() > 0.0, "{what}: faces point inwards");
}

#[test]
fn crc32_matches_the_standard_check_value() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b""), 0);
}

#[test]
fn a_stored_zip_reads_back() {
    let zip = write_stored(&[("a.txt", b"hello"), ("dir/b.bin", &[0, 1, 2, 255])]);
    let entries = read_stored(&zip).unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].name, "a.txt");
    assert_eq!(entries[0].data, b"hello");
    assert_eq!(entries[1].name, "dir/b.bin");
    assert_eq!(entries[1].data, [0, 1, 2, 255]);
    // A damaged byte is caught by the CRC.
    let mut bad = zip.clone();
    bad[40] ^= 1;
    assert!(read_stored(&bad).is_err());
    // The empty archive is just the end record.
    assert_eq!(write_stored(&[]).len(), 22);
    assert_eq!(read_stored(&write_stored(&[])), Ok(vec![]));
}

#[test]
fn ascii_stl_of_one_triangle_is_byte_exact() {
    let text = String::from_utf8(encode(Format::StlAscii, &one_triangle())).unwrap();
    let expected = concat!(
        "solid Pad_1\n",
        "  facet normal 0.0000000e0 0.0000000e0 1.0000000e0\n",
        "    outer loop\n",
        "      vertex 0.0000000e0 0.0000000e0 0.0000000e0\n",
        "      vertex 1.0000000e0 0.0000000e0 0.0000000e0\n",
        "      vertex 0.0000000e0 1.0000000e0 0.0000000e0\n",
        "    endloop\n",
        "  endfacet\n",
        "endsolid Pad_1\n"
    );
    assert_eq!(text, expected);
}

#[test]
fn binary_stl_of_one_triangle_is_byte_exact() {
    let bytes = encode(Format::StlBinary, &one_triangle());
    assert_eq!(bytes.len(), 84 + 50);
    assert!(bytes[..80].starts_with(b"OpenKangal"));
    assert_eq!(&bytes[80..84], &1u32.to_le_bytes());
    let f = |at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let floats: Vec<f32> = (0..12).map(|k| f(84 + 4 * k)).collect();
    assert_eq!(
        floats,
        [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]
    );
    assert_eq!(&bytes[84 + 48..], &[0, 0]);
}

#[test]
fn obj_of_one_triangle_is_byte_exact() {
    let text = String::from_utf8(encode(Format::Obj, &one_triangle())).unwrap();
    let expected = "# OpenKangal OBJ export, units: millimetres\n\
o Pad_1\n\
v 0 0 0\n\
v 1 0 0\n\
v 0 1 0\n\
vn 0 0 1\n\
f 1//1 2//1 3//1\n";
    assert_eq!(text, expected);
}

#[test]
fn obj_of_a_box_shares_vertices_and_normals_and_counts_across_bodies() {
    let mesh = mesh_of(&solid_box(), Tolerance::default());
    let bodies = vec![
        Body {
            name: "A".into(),
            mesh: mesh.clone(),
            beams: None,
            appearance: None,
        },
        Body {
            name: "B".into(),
            mesh,
            beams: None,
            appearance: None,
        },
    ];
    let text = String::from_utf8(encode(Format::Obj, &bodies)).unwrap();
    let count = |prefix: &str| text.lines().filter(|l| l.starts_with(prefix)).count();
    assert_eq!(count("o "), 2);
    assert_eq!(count("v "), 16, "eight welded vertices per box");
    assert_eq!(count("vn "), 12, "six directions per box");
    assert_eq!(count("f "), 24, "two triangles on each of six faces, twice");
    // The second body's faces refer to its own vertices (9..=16) and normals.
    let last = text.lines().last().unwrap();
    let ids: Vec<usize> = last
        .split_whitespace()
        .skip(1)
        .map(|c| c.split("//").next().unwrap().parse().unwrap())
        .collect();
    assert!(ids.iter().all(|i| (9..=16).contains(i)), "{last}");
}

fn xml_attr(line: &str, name: &str) -> f64 {
    let key = format!("{name}=\"");
    let start = line.find(&key).unwrap() + key.len();
    let end = line[start..].find('"').unwrap();
    line[start..start + end].parse().unwrap()
}

#[test]
fn a_3mf_package_has_the_required_parts_and_a_closed_mesh() {
    let solid = plate_with_hole();
    let mesh = mesh_of(&solid, Tolerance::default());
    let bytes = encode(
        Format::ThreeMf,
        &[Body {
            name: "Pad <1> & \"co\"".into(),
            mesh: mesh.clone(),
            beams: None,
            appearance: None,
        }],
    );
    // A ZIP whose first bytes are a local header.
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entries = read_stored(&bytes).expect("a valid stored zip with correct CRCs");
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        ["[Content_Types].xml", "_rels/.rels", "3D/3dmodel.model"]
    );
    let text = |i: usize| String::from_utf8(entries[i].data.clone()).unwrap();
    assert!(text(0).contains("application/vnd.ms-package.3dmanufacturing-3dmodel+xml"));
    assert!(text(1).contains("Target=\"/3D/3dmodel.model\""));
    let model = text(2);
    assert!(model.contains("unit=\"millimeter\""));
    assert!(model.contains("name=\"Pad &lt;1&gt; &amp; &quot;co&quot;\""));
    assert!(model.contains("<item objectid=\"1\"/>"));

    // Rebuild the mesh from the XML: indices in range, closed, same volume.
    let vertices: Vec<DVec3> = model
        .lines()
        .filter(|l| l.starts_with("<vertex "))
        .map(|l| DVec3::new(xml_attr(l, "x"), xml_attr(l, "y"), xml_attr(l, "z")))
        .collect();
    let triangles: Vec<[usize; 3]> = model
        .lines()
        .filter(|l| l.starts_with("<triangle "))
        .map(|l| {
            [
                xml_attr(l, "v1") as usize,
                xml_attr(l, "v2") as usize,
                xml_attr(l, "v3") as usize,
            ]
        })
        .collect();
    assert!(triangles.iter().flatten().all(|&i| i < vertices.len()));
    let rebuilt = tri_mesh(
        &triangles
            .iter()
            .map(|t| t.map(|i| vertices[i]))
            .collect::<Vec<_>>(),
    );
    assert_watertight(&rebuilt, "3mf");
    assert_eq!(rebuilt.tris.len(), weld(&mesh).triangles.len());
    assert!((rebuilt.volume() - mesh.volume()).abs() < 1e-9);
}

/// A beam lattice body: the skin's triangles and the beams after them,
/// read back with the extension's namespace, indices and radii.
#[test]
fn a_3mf_beam_lattice_reads_back_with_its_beams_and_radii() {
    use kangal_implicit::lattice::{beams, Cap};
    use kangal_implicit::{Graph, LatticeKind, Tape};
    let mut g = Graph::new();
    let r = g.constant(0.8).unwrap();
    let box_ = g
        .cuboid_between(DVec3::ZERO, DVec3::new(20.0, 20.0, 10.0))
        .unwrap();
    let clip = Tape::new(&g, box_).unwrap();
    let radius = Tape::new(&g, r).unwrap();
    let lattice = beams(
        LatticeKind::Bcc,
        5.0,
        DVec3::ZERO,
        DVec3::new(20.0, 20.0, 10.0),
        Some(&clip),
        0.0,
        &radius,
        1e-3,
        Default::default(),
    )
    .unwrap();
    assert!(!lattice.beams.is_empty());
    let skin = tri_mesh(&[[DVec3::ZERO, DVec3::X, DVec3::Y]]);
    let body = Body {
        name: "Lattice Fill.1".into(),
        mesh: skin.clone(),
        beams: Some(std::sync::Arc::new(Beams {
            skin,
            lattice: lattice.clone(),
            balls: Vec::new(),
        })),
        appearance: None,
    };
    let bytes = encode(Format::ThreeMf, &[body]);
    let entries = read_stored(&bytes).unwrap();
    let model = String::from_utf8(entries[2].data.clone()).unwrap();
    assert!(model.contains(&format!("xmlns:b=\"{}\"", threemf::BEAM_NS)));
    assert!(model.contains("requiredextensions=\"b\""));
    let vertices = model.lines().filter(|l| l.starts_with("<vertex ")).count();
    assert_eq!(vertices, 3 + lattice.vertices.len());
    assert_eq!(model.matches("<triangle ").count(), 1);
    let read: Vec<(usize, usize, f64, f64, bool)> = model
        .lines()
        .filter(|l| l.starts_with("<b:beam "))
        .map(|l| {
            let r1 = xml_attr(l, "r1");
            let r2 = if l.contains(" r2=") {
                xml_attr(l, "r2")
            } else {
                r1
            };
            (
                xml_attr(l, "v1") as usize,
                xml_attr(l, "v2") as usize,
                r1,
                r2,
                l.contains("butt"),
            )
        })
        .collect();
    assert_eq!(read.len(), lattice.beams.len());
    for ((v1, v2, r1, r2, butt), b) in read.iter().zip(&lattice.beams) {
        assert_eq!((*v1, *v2), (b.v[0] as usize + 3, b.v[1] as usize + 3));
        assert!(v1 != v2 && *v1 < vertices && *v2 < vertices);
        assert_eq!([*r1, *r2], [0.8, 0.8]);
        assert_eq!(*butt, b.cap.contains(&Cap::Butt));
    }
    // Cut ends lie on the box.
    assert!(lattice.beams.iter().any(|b| b.cap.contains(&Cap::Butt)));
    // Without a skin the mesh has no triangles element.
    let bare = Body {
        name: "bare".into(),
        mesh: Mesh::default(),
        beams: Some(std::sync::Arc::new(Beams {
            skin: Mesh::default(),
            lattice,
            balls: Vec::new(),
        })),
        appearance: None,
    };
    let entries = read_stored(&encode(Format::ThreeMf, &[bare])).unwrap();
    let model = String::from_utf8(entries[2].data.clone()).unwrap();
    assert!(!model.contains("<triangles>"));
    assert!(model.contains("<b:beamlattice minlength="));
}

#[test]
fn exported_meshes_are_watertight_and_outward() {
    for (name, solid) in [
        ("box", solid_box()),
        ("cylinder", cylinder()),
        ("pad with a hole", plate_with_hole()),
        ("slot pad", slot_pad()),
    ] {
        for tol in [
            Tolerance::default(),
            Tolerance {
                linear: 0.5,
                angular: 0.5,
            },
        ] {
            assert_watertight(&mesh_of(&solid, tol), name);
        }
    }
}

/// The volume of an inscribed polygon prism falls short of the true one by at
/// most the perimeter of the curved boundary times the sag times the height.
#[test]
fn mesh_volume_agrees_with_the_solid_within_the_tolerance() {
    let tol = Tolerance {
        linear: 0.01,
        angular: 10f64.to_radians(),
    };
    let pi = std::f64::consts::PI;
    let cases = [
        ("box", solid_box(), 24.0, 0.0),
        (
            "cylinder",
            cylinder(),
            pi * 100.0 * 25.0,
            2.0 * pi * 10.0 * 25.0,
        ),
        (
            "plate with a hole",
            plate_with_hole(),
            (40.0 * 20.0 - pi * 16.0) * 5.0,
            2.0 * pi * 4.0 * 5.0,
        ),
        (
            "slot pad",
            slot_pad(),
            (30.0 * 12.0 + pi * 36.0) * 5.0,
            2.0 * pi * 6.0 * 5.0,
        ),
    ];
    for (name, solid, exact, curved_area) in cases {
        let v = mesh_of(&solid, tol).volume();
        assert!(
            (v - exact).abs() <= curved_area * tol.linear + 1e-9,
            "{name}: mesh {v}, exact {exact}"
        );
        // A polygon inscribed in an outer boundary only loses material; a
        // hole's polygon only gains it.
        if name != "plate with a hole" {
            assert!(v <= exact + 1e-9, "{name}: {v} > {exact}");
        }
    }
}

#[test]
fn a_finer_tolerance_gives_more_triangles_and_a_smaller_error() {
    let solid = cylinder();
    let exact = std::f64::consts::PI * 100.0 * 25.0;
    let mut last: Option<(usize, f64)> = None;
    for linear in [1.0, 0.1, 0.01, 0.001] {
        let tol = Tolerance {
            linear,
            angular: 0.0,
        };
        let mesh = mesh_of(&solid, tol);
        let error = (mesh.volume() - exact).abs();
        if let Some((tris, err)) = last {
            assert!(mesh.tris.len() > tris, "{linear}: not finer");
            assert!(error < err, "{linear}: error {error} not below {err}");
        }
        last = Some((mesh.tris.len(), error));
    }
    // The angular tolerance alone also refines.
    let coarse = Tolerance {
        linear: 1e9,
        angular: 1.0,
    };
    let fine = Tolerance {
        linear: 1e9,
        angular: 0.1,
    };
    assert!(segments_for(&solid, fine) > segments_for(&solid, coarse));
    assert!(mesh_of(&solid, fine).tris.len() > mesh_of(&solid, coarse).tris.len());
}

#[test]
fn segments_follow_the_sag_formula() {
    let solid = cylinder(); // radius 10
    let n = segments_for(
        &solid,
        Tolerance {
            linear: 0.01,
            angular: 0.0,
        },
    );
    let sag = |n: usize| 10.0 * (1.0 - (std::f64::consts::PI / n as f64).cos());
    assert!(sag(n) <= 0.01, "n = {n}");
    assert!(sag(n - 1) > 0.01, "n = {n} is more than needed");
    // A box has nothing curved: the minimum.
    assert_eq!(segments_for(&solid_box(), Tolerance::default()), 36);
}

#[test]
fn format_names_and_extensions() {
    for f in Format::ALL {
        assert_eq!(Format::from_id(f.id()), Some(f));
    }
    assert_eq!(Format::from_path("a/b/part.STL"), Some(Format::StlBinary));
    assert_eq!(Format::from_path("part.3mf"), Some(Format::ThreeMf));
    assert_eq!(Format::from_path("part.obj"), Some(Format::Obj));
    assert_eq!(Format::from_path("part.step"), Some(Format::Step));
    assert_eq!(Format::from_path("part.STP"), Some(Format::Step));
    assert_eq!(Format::from_path("part.glb"), Some(Format::Glb));
    assert_eq!(Format::from_path("part.html"), Some(Format::Page));
    assert_eq!(Format::StepAp242.extension(), "stp");
    assert!(Format::Step.is_brep() && Format::StepAp242.is_brep());
    assert_eq!(Format::from_path("part.IGS"), Some(Format::Iges));
    assert_eq!(Format::from_path("part.iges"), Some(Format::Iges));
    assert_eq!(Format::IgesBrep.extension(), "igs");
    assert!(Format::Iges.is_brep() && !Format::Obj.is_brep());
    assert_eq!(Format::ThreeMf.extension(), "3mf");
}

#[test]
fn a_3mf_names_each_material_once_with_its_display_colour() {
    let mesh = mesh_of(&plate_with_hole(), Tolerance::default());
    let body = |name: &str, colour: Option<[u8; 3]>, material: Option<&str>| Body {
        name: name.into(),
        mesh: mesh.clone(),
        beams: None,
        appearance: Some(super::Appearance {
            colour,
            material: material.map(Into::into),
        }),
    };
    let model = threemf::model_xml(&[
        body("Plate", Some([158, 163, 170]), Some("Steel")),
        body("Plate 2", Some([158, 163, 170]), Some("Steel")),
        body("Cover", Some([20, 40, 230]), None),
        Body {
            appearance: None,
            ..body("Bare", None, None)
        },
    ]);
    // One group after the four objects' ids, two bases: Steel and Cover.
    assert_eq!(model.matches("<basematerials id=\"5\">").count(), 1);
    assert_eq!(model.matches("<base ").count(), 2);
    assert!(model.contains("<base name=\"Steel\" displaycolor=\"#9EA3AA\"/>"));
    assert!(model.contains("<base name=\"Cover\" displaycolor=\"#1428E6\"/>"));
    assert_eq!(model.matches("pid=\"5\" pindex=\"0\"").count(), 2);
    assert_eq!(model.matches("pid=\"5\" pindex=\"1\"").count(), 1);
    assert!(
        model.contains("name=\"Bare\">"),
        "no material on a bare body"
    );
    // The group comes before the objects that point to it.
    assert!(model.find("<basematerials").unwrap() < model.find("<object").unwrap());
}

#[test]
fn a_node_blend_is_written_as_balls_at_the_nodes() {
    use kangal_implicit::lattice::{Beam, BeamLattice, Cap};
    // Three struts meeting at one node.
    let lattice = BeamLattice {
        vertices: vec![DVec3::ZERO, DVec3::X * 5.0, DVec3::Y * 5.0, DVec3::Z * 5.0],
        beams: (1..4)
            .map(|k| Beam {
                v: [0, k],
                r: [0.5, 0.5],
                cap: [Cap::Sphere, Cap::Sphere],
            })
            .collect(),
    };
    let body = |balls: Vec<(u32, f64)>| Body {
        name: "Lattice Fill.1".into(),
        mesh: Mesh::default(),
        beams: Some(std::sync::Arc::new(Beams {
            skin: Mesh::default(),
            lattice: lattice.clone(),
            balls,
        })),
        appearance: None,
    };
    let model = threemf::model_xml(&[body(vec![(0, 0.75)])]);
    assert!(model.contains(&format!("xmlns:b2=\"{}\"", threemf::BALLS_NS)));
    assert!(
        model.contains("requiredextensions=\"b\""),
        "balls are not required"
    );
    assert!(model.contains("b2:ballmode=\"mixed\""));
    assert!(model.contains("<b2:balls><b2:ball vindex=\"0\" r=\"0.75\"/></b2:balls>"));
    // The balls after the beams, inside the lattice.
    let (beams, balls) = (
        model.find("</b:beams>").unwrap(),
        model.find("<b2:balls>").unwrap(),
    );
    assert!(beams < balls && balls < model.find("</b:beamlattice>").unwrap());
    // No blend: no balls, no namespace.
    let plain = threemf::model_xml(&[body(Vec::new())]);
    assert!(!plain.contains("b2"));
}
