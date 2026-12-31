// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dress-ups at the roots of a fan hub, driven through the session like a user
//! (docs/design/fillet-general.md, "Root loops"): the bore chamfer after the
//! keyway and the blade root fillets, whose loops change their blade face at
//! every corner. A port root fillet that does not fit names the faces it would
//! cut.

use crate::command::FieldValue;
use crate::commands::{ANGULAR_MODES, LIMIT_TYPES, REF_PLANE_TYPES};
use crate::doc::{AngularMode, FeatureId, LimitType};
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Surface;
use kangal_kernel::geom::Plane;
use std::f64::consts::{PI, TAU};

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

fn d3(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn body(s: &Session) -> FeatureId {
    s.cx.build.shapes[0].feature
}

/// The exact volume of the single solid, which must be valid.
fn volume(s: &Session) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_eq!(s.cx.build.shapes.len(), 1);
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    crate::measure::solid_properties(solid)
        .expect("measurable")
        .volume
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1.0)
}

/// Starts a sketch on the plane feature `on` or (with `at`) on the face of
/// the body holding the point `at`, draws `curves` and leaves the Sketcher.
fn sketch(
    s: &mut Session,
    on: Option<FeatureId>,
    at: Option<DVec3>,
    curves: impl Fn(&Plane) -> Vec<SketchEntity>,
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    match (on, at) {
        (Some(f), _) => s.click(f, false),
        (None, Some(p)) => {
            let b = body(s);
            let f = face_at(s, p);
            s.click_sub(b, SubRef::Face(f), false);
        }
        _ => panic!("a plane or a face"),
    }
    let id = s.cx.active_sketch.expect("the support was accepted");
    let plane = s.cx.sketch_plane(id).unwrap();
    for c in curves(&plane) {
        s.cx.doc.sketch_mut(id).unwrap().add(c);
    }
    assert!(s.run("exit_sketch"));
    id
}

fn face_at(s: &Session, p: DVec3) -> usize {
    use kangal_kernel::measure::{closest, Target};
    let solid = &s.cx.build.shapes[0].solid;
    (0..solid.faces.len())
        .find(|&face| {
            closest(&Target::Point(p), &Target::Face { solid, face })
                .is_some_and(|c| c.distance < 1e-6)
        })
        .unwrap_or_else(|| panic!("no face at {p}"))
}

fn circle(p: &Plane, center: DVec3, radius: f64) -> SketchEntity {
    SketchEntity::Circle {
        center: p.project(center),
        radius,
    }
}

fn line(p: &Plane, a: DVec3, b: DVec3) -> SketchEntity {
    SketchEntity::Line {
        a: p.project(a),
        b: p.project(b),
    }
}

/// The arc about `c` from `a` through `mid` to `b`, stored
/// counter-clockwise as sketch arcs are.
fn arc(p: &Plane, c: DVec3, a: DVec3, mid: DVec3, b: DVec3) -> SketchEntity {
    let (c, a, mid, b) = (p.project(c), p.project(a), p.project(mid), p.project(b));
    let angle = |q: DVec2| (q - c).y.atan2((q - c).x);
    let through = (angle(mid) - angle(a)).rem_euclid(TAU) < (angle(b) - angle(a)).rem_euclid(TAU);
    let (start, end) = if through { (a, b) } else { (b, a) };
    SketchEntity::Arc {
        center: c,
        start,
        end,
    }
}

fn ty(kind: LimitType) -> FieldValue {
    FieldValue::Choice {
        options: LIMIT_TYPES,
        selected: LimitType::ALL.iter().position(|k| *k == kind).unwrap(),
    }
}

/// Runs `command` on the selected sketch with these fields, then OK.
fn extrude(s: &mut Session, command: &str, fields: &[(&str, FieldValue)]) -> FeatureId {
    assert!(s.run(command));
    for (key, value) in fields {
        s.set_field(key, *value);
    }
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    assert_eq!(s.active_id(), None);
    last(s)
}

/// The edges of the body whose sample points all pass `on`.
fn edges_where(s: &Session, on: impl Fn(DVec3) -> bool) -> Vec<usize> {
    let solid = &s.cx.build.shapes[0].solid;
    (0..solid.edges.len())
        .filter(|&e| {
            let edge = &solid.edges[e];
            !edge.seam
                && (0..=8)
                    .all(|k| on(edge.eval(edge.t0 + (edge.t1 - edge.t0) * f64::from(k) / 8.0)))
        })
        .collect()
}

fn cylinder_faces(s: &Session, r: f64) -> Vec<usize> {
    let solid = &s.cx.build.shapes[0].solid;
    (0..solid.faces.len())
        .filter(|&f| {
            matches!(&solid.faces[f].surface,
                Surface::Cylinder(c) if (c.radius - r).abs() < 1e-9)
        })
        .collect()
}

/// Composite Simpson over [a, b] with `n` (even) pieces.
fn simpson(a: f64, b: f64, n: usize, f: impl Fn(f64) -> f64) -> f64 {
    let h = (b - a) / n as f64;
    let mut sum = f(a) + f(b);
    for i in 1..n {
        sum += f(a + h * i as f64) * if i % 2 == 1 { 4.0 } else { 2.0 };
    }
    sum * h / 3.0
}

// ---- Fan hub ----

const BLADES: i64 = 7;

/// The blade section on the plane x = 30 in (y, z): arcs R60 / R63 about
/// `c`, between the angles `t0` and `t1`, the chord turned 25 degrees from
/// the hub axis.
fn blade_section() -> (DVec2, f64, f64) {
    let a = 25f64.to_radians();
    let n = DVec2::new(a.cos(), -a.sin());
    let c = DVec2::new(0.0, 20.0) + n * 61.5;
    let th0 = (-n).y.atan2((-n).x);
    let half = (16.0f64 / 61.5).asin();
    (c, th0 - half, th0 + half)
}

/// The volume of one blade outside the hub: over the section, from the hub
/// cylinder out to x = 100 (polar coordinates about the arcs' centre).
fn blade_volume() -> f64 {
    let (c, t0, t1) = blade_section();
    simpson(60.0, 63.0, 200, |r| {
        r * simpson(t0, t1, 2000, |t| {
            let y = c.x + r * t.cos();
            100.0 - (900.0 - y * y).sqrt()
        })
    })
}

/// ∫ √(r² − x²) dx over [−a, a].
fn segment(r: f64, a: f64) -> f64 {
    a * (r * r - a * a).sqrt() + r * r * (a / r).asin()
}

/// What a bore chamfer `d` removes at both ends of the keyed bore: the 45
/// degree ring outside the keyway (whose walls are y = ±3).
fn bore_chamfer(d: f64) -> f64 {
    2.0 * simpson(10.0, 10.0 + d, 400, |rho| {
        (d - (rho - 10.0)) * (TAU - 2.0 * (3.0 / rho).asin()) * rho
    })
}

/// The fan hub: hub Ø60 x 40 along z, bore Ø20, keyway 6 wide to 12.8 from the
/// axis, bore chamfer 0.5, Plane.1 tangent to the hub at x = 30, the blade
/// (arcs R60 / R63, 3 thick, chord at 25 degrees) padded 70 out with the second
/// limit Up to next onto the hub, and a complete crown of `BLADES`. Each step's
/// volume is checked.
fn fan_hub() -> Session {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    sketch(&mut s, Some(xy), None, |p| {
        vec![circle(p, d3(0.0, 0.0, 0.0), 30.0)]
    });
    extrude(&mut s, "pad", &[("f_length", FieldValue::Length(40.0))]);
    let top = d3(20.0, 0.0, 40.0);
    sketch(&mut s, None, Some(top), |p| {
        vec![circle(p, d3(0.0, 0.0, 40.0), 10.0)]
    });
    extrude(&mut s, "pocket", &[("f_type", ty(LimitType::UpToLast))]);
    let mut want = PI * (900.0 - 100.0) * 40.0;
    assert!(close(volume(&s), want, 1e-9));
    sketch(&mut s, None, Some(top), |p| {
        let q = [
            d3(0.0, -3.0, 40.0),
            d3(12.8, -3.0, 40.0),
            d3(12.8, 3.0, 40.0),
            d3(0.0, 3.0, 40.0),
        ];
        (0..4).map(|i| line(p, q[i], q[(i + 1) % 4])).collect()
    });
    extrude(&mut s, "pocket", &[("f_type", ty(LimitType::UpToLast))]);
    want -= 40.0 * (6.0 * 12.8 - segment(10.0, 3.0));
    assert!(close(volume(&s), want, 1e-9));

    // The bore arcs end on the keyway walls.
    let arcs = edges_where(&s, |p| {
        (p.x.hypot(p.y) - 10.0).abs() < 1e-6 && (p.z.abs() < 1e-6 || (p.z - 40.0).abs() < 1e-6)
    });
    assert_eq!(arcs.len(), 2);
    s.click_empty();
    assert!(s.run("edge_chamfer"));
    s.set_field("f_chamfer_length1", FieldValue::Length(0.5));
    let b = body(&s);
    for &e in &arcs {
        s.click_sub(b, SubRef::Edge(e), true);
    }
    assert_eq!(s.field_text("f_chamfer_state"), "");
    s.ok();
    assert_eq!(s.error, None, "the bore chamfer was refused");
    want -= bore_chamfer(0.5);
    assert!(close(volume(&s), want, 1e-7), "{} vs {want}", volume(&s));
    let b = body(&s);

    // Plane.1 tangent to the hub at x = 30.
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(30.0));
    s.set_field("f_pt_y", FieldValue::Length(0.0));
    s.set_field("f_pt_z", FieldValue::Length(20.0));
    s.ok();
    let at = last(&s);
    s.click_empty();
    assert!(s.run("ref_plane"));
    let tangent = REF_PLANE_TYPES
        .iter()
        .position(|t| *t == "pl_type_tangent")
        .unwrap();
    s.set_field(
        "f_pl_type",
        FieldValue::Choice {
            options: REF_PLANE_TYPES,
            selected: tangent,
        },
    );
    let hub = cylinder_faces(&s, 30.0)[0];
    s.click_sub(b, SubRef::Face(hub), false);
    s.click(at, false);
    s.ok();
    assert_eq!(s.error, None);
    let plane_1 = last(&s);

    // The blade.
    let (c, t0, t1) = blade_section();
    let w = |r: f64, t: f64| {
        let q = c + DVec2::new(t.cos(), t.sin()) * r;
        d3(30.0, q.x, q.y)
    };
    let cw = d3(30.0, c.x, c.y);
    let tm = 0.5 * (t0 + t1);
    sketch(&mut s, Some(plane_1), None, |p| {
        vec![
            arc(p, cw, w(63.0, t0), w(63.0, tm), w(63.0, t1)),
            line(p, w(63.0, t1), w(60.0, t1)),
            arc(p, cw, w(60.0, t0), w(60.0, tm), w(60.0, t1)),
            line(p, w(60.0, t0), w(63.0, t0)),
        ]
    });
    let blade = extrude(
        &mut s,
        "pad",
        &[
            ("f_length", FieldValue::Length(70.0)),
            ("f_type2", ty(LimitType::UpToNext)),
        ],
    );
    let one = blade_volume();
    want += one;
    assert!(close(volume(&s), want, 1e-7), "{} vs {want}", volume(&s));

    // The crown of blades about the hub's axis.
    s.click(blade, false);
    assert!(s.run("circ_pattern"));
    let b = body(&s);
    let hub = cylinder_faces(&s, 30.0)[0];
    s.click_sub(b, SubRef::Face(hub), false);
    s.set_field(
        "f_cp_mode",
        FieldValue::Choice {
            options: ANGULAR_MODES,
            selected: AngularMode::ALL
                .iter()
                .position(|x| *x == AngularMode::CompleteCrown)
                .unwrap(),
        },
    );
    s.set_field(
        "f_cp_instances",
        FieldValue::Integer {
            value: BLADES,
            min: 1,
            max: 1000,
        },
    );
    s.ok();
    assert_eq!(s.error, None, "the pattern was refused");
    want += (BLADES - 1) as f64 * one;
    assert!(close(volume(&s), want, 1e-7), "{} vs {want}", volume(&s));
    s
}

/// The root loop of the blade `k` (0 the padded one): the edges on the hub
/// cylinder beside it.
fn root_loop(s: &Session, k: i64) -> Vec<usize> {
    let a = -TAU * k as f64 / BLADES as f64;
    edges_where(s, |p| {
        let q = DVec2::new(p.x, p.y).rotate(DVec2::from_angle(a));
        (q.length() - 30.0).abs() < 1e-6 && q.x > 25.0 && p.z > 1.0 && p.z < 39.0
    })
}

/// The blade roots filleted R1.5 through the Edge Fillet dialog, the first
/// blade's loop (split by the hub's seam) and the second blade's together. Each
/// loop adds what the kernel's own test of the same blade adds (bounded there
/// by an independent integration).
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn fan_hub_blade_root_fillets() {
    let mut s = fan_hub();
    let before = volume(&s);
    let first = root_loop(&s, 0);
    let second = root_loop(&s, 1);
    // The hub's seam splits the first blade's loop.
    assert_eq!((first.len(), second.len()), (6, 4));

    // One edge alone: refused in words, naming the edge, until the whole
    // loop is in the box.
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(1.5));
    let b = body(&s);
    s.click_sub(b, SubRef::Edge(second[0]), false);
    let state = s.field_text("f_fillet_state");
    // The note names the picked edge's own faces: the hub and the blade face it
    // lies on, not another face of the loop.
    let shape = &s.cx.build.shapes[0];
    let blade_face = shape
        .solid
        .edge_faces(second[0])
        .into_iter()
        .find(|&f| !matches!(shape.solid.faces[f].surface, Surface::Cylinder(c) if (c.radius - 30.0).abs() < 1e-9))
        .unwrap();
    let element = shape.faces[blade_face].element;
    let curve = &s
        .cx
        .doc
        .sketch(id_of(&s, "Sketch.4"))
        .unwrap()
        .element(element)
        .unwrap()
        .curve;
    let SketchEntity::Arc { center, start, .. } = curve else {
        panic!("{curve:?}")
    };
    let radius = (*start - *center).length();
    match &shape.solid.faces[blade_face].surface {
        Surface::Cylinder(c) => assert!((c.radius - radius).abs() < 1e-9),
        other => panic!("{other:?}"),
    }
    let words = format!(
        "CircPattern.1 side face (element {}) (instance 2 of Pad.2)",
        element.0
    );
    assert!(
        state.contains("Pad.1 side face") && state.contains(&words),
        "{state}"
    );
    assert!(state.contains("select every edge of the loop"), "{state}");
    for &e in &second[1..] {
        s.click_sub(b, SubRef::Edge(e), true);
    }
    assert_eq!(s.field_text("f_fillet_state"), "");
    for &e in &first {
        s.click_sub(b, SubRef::Edge(e), true);
    }
    assert_eq!(s.field_text("f_fillet_state"), "");
    s.ok();
    assert_eq!(s.error, None, "the root fillets were refused");
    let after = volume(&s);
    let added = (after - before) / 2.0;
    assert!((added - 30.7264).abs() < 1e-3, "{added}");
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid_deep(solid), Ok(()));

    // Undo, redo, save and open.
    assert!(s.run("undo"));
    assert!(close(volume(&s), before, 1e-12));
    assert!(s.run("redo"));
    assert!(close(volume(&s), after, 1e-12));
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(close(volume(&t), after, 1e-12));
}

// ---- Valve body: port roots ----

/// The 70 cube centred on the origin with bosses of radius `r` x 30 on its +x
/// and +z faces (Ø(Dn + 30)).
fn cube_with_ports(r: f64) -> Session {
    let mut s = Session::new();
    let (xy, yz) = (id_of(&s, "xy plane"), id_of(&s, "yz plane"));
    sketch(&mut s, Some(xy), None, |p| {
        let q = [
            d3(-35.0, -35.0, 0.0),
            d3(35.0, -35.0, 0.0),
            d3(35.0, 35.0, 0.0),
            d3(-35.0, 35.0, 0.0),
        ];
        (0..4).map(|i| line(p, q[i], q[(i + 1) % 4])).collect()
    });
    extrude(
        &mut s,
        "pad",
        &[
            ("f_length", FieldValue::Length(35.0)),
            ("f_mirrored", FieldValue::Bool(true)),
        ],
    );
    for (base, axis) in [(yz, DVec3::X), (xy, DVec3::Z)] {
        s.click_empty();
        assert!(s.run("ref_plane"));
        s.click(base, false);
        s.set_field("f_pl_offset", FieldValue::Length(35.0));
        s.ok();
        assert_eq!(s.error, None);
        let plane = last(&s);
        sketch(&mut s, Some(plane), None, |p| {
            vec![circle(p, axis * 35.0, r)]
        });
        extrude(&mut s, "pad", &[("f_length", FieldValue::Length(30.0))]);
    }
    let want = 70f64.powi(3) + 2.0 * PI * r * r * 30.0;
    assert!(close(volume(&s), want, 1e-9));
    s
}

/// The root circle of the boss along `axis` (radius `r` on the cube face).
fn port_root(s: &Session, axis: DVec3, r: f64) -> Vec<usize> {
    edges_where(s, |p| {
        (p.dot(axis) - 35.0).abs() < 1e-6 && ((p - axis * 35.0).length() - r).abs() < 1e-6
    })
}

/// What a concave root fillet `f` adds around a boss of radius `a` on a
/// plane: the section r²(1 − π/4) turned about the axis (Pappus).
fn root_ring(a: f64, f: f64) -> f64 {
    let square = f * f * (a + f / 2.0);
    let quarter = PI * f * f / 4.0 * (a + f - 4.0 * f / (3.0 * PI));
    TAU * (square - quarter)
}

/// The port roots filleted R4 (Dn = 25, bosses R27.5) through the dialog: two
/// exact torus rings.
#[test]
fn valve_port_root_fillets() {
    let mut s = cube_with_ports(27.5);
    let before = volume(&s);
    let mut roots = port_root(&s, DVec3::X, 27.5);
    roots.extend(port_root(&s, DVec3::Z, 27.5));
    assert_eq!(roots.len(), 2);
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(4.0));
    let b = body(&s);
    for &e in &roots {
        s.click_sub(b, SubRef::Edge(e), true);
    }
    assert_eq!(s.field_text("f_fillet_state"), "");
    s.ok();
    assert_eq!(s.error, None, "the port root fillets were refused");
    let after = volume(&s);
    assert!(close(after - before, 2.0 * root_ring(27.5, 4.0), 1e-9));
    assert!(s.run("undo"));
    assert!(close(volume(&s), before, 1e-12));
    assert!(s.run("redo"));
    assert!(close(volume(&s), after, 1e-12));
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(close(volume(&t), after, 1e-12));
}

/// At Dn = 32 (bosses R31) a root fillet R4 reaches the cube's edges: the note
/// names the four side faces it would cut, not the face it runs on; R3 fits.
#[test]
fn valve_port_root_fillet_that_does_not_fit_names_the_faces_it_cuts() {
    let mut s = cube_with_ports(31.0);
    let before = volume(&s);
    let root = port_root(&s, DVec3::Z, 31.0);
    assert_eq!(root.len(), 1);
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(4.0));
    let b = body(&s);
    s.click_sub(b, SubRef::Edge(root[0]), false);
    let state = s.field_text("f_fillet_state");
    assert_eq!(
        state,
        concat!(
            "The fillet does not fit: it would consume or cut through these faces. ",
            "Make the radius smaller, or make this fillet before the ones beside it ",
            "(Pad.1\\Side.1; Pad.1\\Side.2; Pad.1\\Side.3; Pad.1\\Side.4)"
        )
    );
    s.set_field("f_fillet_radius", FieldValue::Length(3.0));
    assert_eq!(s.field_text("f_fillet_state"), "");
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s) - before, root_ring(31.0, 3.0), 1e-9));
}
