// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dress-ups where the web of a robot arm link meets boss 2, driven through the
//! session like a user (docs/design/fillet-general.md, "Root loops";
//! docs/design/fillet.md, "Ends"): the web's root loop on the boss and the
//! convex flange edges that run out on the boss.

use crate::command::FieldValue;
use crate::commands::LIMIT_TYPES;
use crate::doc::{FeatureId, LimitType};
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec3;
use kangal_kernel::brep::Surface;
use kangal_kernel::geom::Plane;
use std::f64::consts::{FRAC_PI_2, PI};

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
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

/// Starts a sketch on the plane feature `on`, draws `curves` and leaves the
/// Sketcher.
fn sketch(s: &mut Session, on: FeatureId, curves: impl Fn(&Plane) -> Vec<SketchEntity>) {
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(on, false);
    let id = s.cx.active_sketch.expect("the support was accepted");
    let plane = s.cx.sketch_plane(id).unwrap();
    for c in curves(&plane) {
        s.cx.doc.sketch_mut(id).unwrap().add(c);
    }
    assert!(s.run("exit_sketch"));
}

fn line(p: &Plane, a: DVec3, b: DVec3) -> SketchEntity {
    SketchEntity::Line {
        a: p.project(a),
        b: p.project(b),
    }
}

fn ty(kind: LimitType) -> FieldValue {
    FieldValue::Choice {
        options: LIMIT_TYPES,
        selected: LimitType::ALL.iter().position(|k| *k == kind).unwrap(),
    }
}

/// Runs `command` on the selected sketch with these fields, then OK.
fn extrude(s: &mut Session, command: &str, fields: &[(&str, FieldValue)]) {
    assert!(s.run(command));
    for (key, value) in fields {
        s.set_field(key, *value);
    }
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    assert_eq!(s.active_id(), None);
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

/// Composite Simpson over [a, b] with `n` (even) pieces.
fn simpson(a: f64, b: f64, n: usize, f: impl Fn(f64) -> f64) -> f64 {
    let h = (b - a) / n as f64;
    let mut sum = f(a) + f(b);
    for i in 1..n {
        sum += f(a + h * i as f64) * if i % 2 == 1 { 4.0 } else { 2.0 };
    }
    sum * h / 3.0
}

/// Where the boss's cylinder (axis along y through x = 100) is at height z.
fn boss_x(z: f64) -> f64 {
    100.0 - (625.0 - z * z).sqrt()
}

/// The link's end at boss 2 (90 deg): boss Ø50 x 44 on the zx plane
/// (mirrored), its axis along y through x = 100; the web 30 x 40 on the yz
/// plane padded Up to next onto the boss.
fn link_end() -> Session {
    let mut s = Session::new();
    let zx = id_of(&s, "zx plane");
    sketch(&mut s, zx, |p| {
        vec![SketchEntity::Circle {
            center: p.project(d3(100.0, 0.0, 0.0)),
            radius: 25.0,
        }]
    });
    extrude(
        &mut s,
        "pad",
        &[
            ("f_length", FieldValue::Length(22.0)),
            ("f_mirrored", FieldValue::Bool(true)),
        ],
    );
    let boss = PI * 625.0 * 44.0;
    assert!(close(volume(&s), boss, 1e-9));
    let yz = id_of(&s, "yz plane");
    sketch(&mut s, yz, |p| {
        let q = [
            d3(0.0, -15.0, -20.0),
            d3(0.0, 15.0, -20.0),
            d3(0.0, 15.0, 20.0),
            d3(0.0, -15.0, 20.0),
        ];
        (0..4).map(|i| line(p, q[i], q[(i + 1) % 4])).collect()
    });
    extrude(&mut s, "pad", &[("f_type", ty(LimitType::UpToNext))]);
    let web = 30.0 * simpson(-20.0, 20.0, 2000, boss_x);
    assert!(close(volume(&s), boss + web, 1e-9), "{}", volume(&s));
    s
}

/// The root loop: the edges on the boss cylinder within the web.
fn root_loop(s: &Session) -> Vec<usize> {
    edges_where(s, |p| {
        let on_boss = (((p.x - 100.0).powi(2) + p.z * p.z).sqrt() - 25.0).abs() < 1e-6;
        on_boss && p.y.abs() <= 15.0 + 1e-6 && p.z.abs() <= 20.0 + 1e-6
    })
}

/// The four flange edges along x.
fn flange_edges(s: &Session) -> Vec<usize> {
    edges_where(s, |p| {
        (p.y.abs() - 15.0).abs() < 1e-9 && (p.z.abs() - 20.0).abs() < 1e-9 && p.x < 85.0 + 1e-6
    })
}

/// Undo, redo, save and open keep `after`; undo goes back to `before`.
fn undo_redo_save_open(s: &mut Session, before: f64, after: f64) {
    assert!(s.run("undo"));
    assert!(close(volume(s), before, 1e-12));
    assert!(s.run("redo"));
    assert!(close(volume(s), after, 1e-12));
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(close(volume(&t), after, 1e-12));
}

/// The web's root loop on boss 2 filleted R3 through the Edge Fillet dialog.
/// Part of the loop picked: the note asks for the rest; the whole loop: no
/// note, and it adds what the kernel's test of the same part adds (bounded
/// there by the exact ball volume along the runs).
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn link_web_root_loop_fillet() {
    let mut s = link_end();
    let before = volume(&s);
    let root = root_loop(&s);
    assert!(root.len() >= 4, "{root:?}");
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(3.0));
    let b = body(&s);
    s.click_sub(b, SubRef::Edge(root[0]), false);
    let state = s.field_text("f_fillet_state");
    assert!(state.contains("select every edge of the loop"), "{state}");
    for &e in &root[1..] {
        s.click_sub(b, SubRef::Edge(e), true);
    }
    assert_eq!(s.field_text("f_fillet_state"), "");
    s.ok();
    assert_eq!(s.error, None, "the root loop fillet was refused");
    let after = volume(&s);
    let added = after - before;
    assert!((added - 178.215).abs() < 1e-2, "{added}");
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid_deep(solid), Ok(()));
    let fillet = solid
        .faces
        .iter()
        .filter(|f| matches!(f.surface, Surface::Sweep(_)))
        .count();
    assert_eq!(fillet, 1);
    undo_redo_save_open(&mut s, before, after);
}

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

fn point_at(s: &mut Session, p: DVec3) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// The link's end at boss 2 tilted to `deg`: a Line along x through two Points,
/// Plane.1 at `deg` about it from xy, boss Ø50 on it padded mirrored `half`
/// each way about (100, 0, 0), the web 30 x 40 on the yz plane padded Up to
/// next onto the boss. Volumes by hand: the boss π 25² 2·half, the web the
/// integral of the distance to the boss over its section.
fn tilted_link_end(deg: f64, half: f64) -> Session {
    let mut s = Session::new();
    let (xy, yz) = (id_of(&s, "xy plane"), id_of(&s, "yz plane"));
    let a = point_at(&mut s, DVec3::ZERO);
    let b = point_at(&mut s, DVec3::X * 10.0);
    s.click_empty();
    assert!(s.run("ref_line"));
    s.click(a, false);
    s.click(b, false);
    s.ok();
    assert_eq!(s.error, None);
    let axis = last(&s);
    s.click_empty();
    assert!(s.run("ref_plane"));
    let types = crate::commands::REF_PLANE_TYPES;
    let angle = types.iter().position(|t| *t == "pl_type_angle").unwrap();
    s.set_field(
        "f_pl_type",
        FieldValue::Choice {
            options: types,
            selected: angle,
        },
    );
    s.click(axis, false);
    s.click(xy, false);
    s.set_field("f_pl_angle", FieldValue::Angle(deg.to_radians()));
    s.ok();
    assert_eq!(s.error, None);
    let plane = last(&s);
    sketch(&mut s, plane, |p| {
        vec![SketchEntity::Circle {
            center: p.project(d3(100.0, 0.0, 0.0)),
            radius: 25.0,
        }]
    });
    extrude(
        &mut s,
        "pad",
        &[
            ("f_length", FieldValue::Length(half)),
            ("f_mirrored", FieldValue::Bool(true)),
        ],
    );
    let boss = PI * 625.0 * 2.0 * half;
    assert!(close(volume(&s), boss, 1e-9));
    sketch(&mut s, yz, |p| {
        let q = [
            d3(0.0, -15.0, -20.0),
            d3(0.0, 15.0, -20.0),
            d3(0.0, 15.0, 20.0),
            d3(0.0, -15.0, 20.0),
        ];
        (0..4).map(|i| line(p, q[i], q[(i + 1) % 4])).collect()
    });
    extrude(&mut s, "pad", &[("f_type", ty(LimitType::UpToNext))]);
    // The boss axis lies in the yz plane, turned `deg` from z: a point
    // (0, y, z) is at distance |y cos t ± z sin t| from it (either sense of
    // the turn gives the same web, which is symmetric in y).
    let t = deg.to_radians();
    let to_boss = |y: f64, z: f64| {
        let d = y * t.cos() - z * t.sin();
        100.0 - (625.0 - d * d).sqrt()
    };
    let web = simpson(-15.0, 15.0, 600, |y| {
        simpson(-20.0, 20.0, 600, |z| to_boss(y, z))
    });
    assert!(
        close(volume(&s), boss + web, 1e-8),
        "{} vs {}",
        volume(&s),
        boss + web
    );
    s
}

/// The root loop on the tilted boss: the edges on the boss cylinder within
/// the web.
fn tilted_root_loop(s: &Session) -> Vec<usize> {
    let solid = &s.cx.build.shapes[0].solid;
    let boss = solid
        .faces
        .iter()
        .find_map(|f| match &f.surface {
            Surface::Cylinder(c) if (c.radius - 25.0).abs() < 1e-9 => Some(*c),
            _ => None,
        })
        .expect("the boss");
    edges_where(s, |p| {
        let w = p - boss.frame.origin;
        let d = (w - boss.frame.z * w.dot(boss.frame.z)).length();
        (d - 25.0).abs() < 1e-6 && p.y.abs() <= 15.0 + 1e-6 && p.z.abs() <= 20.0 + 1e-6
    })
}

/// At 75 deg, built through features: the root loop of the web on the tilted
/// boss (60 long, so the web ends inside it) is filleted R3 through the dialog.
/// Two of its corners fold (the rolling ball's contact runs back down the
/// corner edge) and are blended; the fillet is no longer refused. It adds what
/// the kernel's test of the same part adds (bounded there by the exact ball
/// volume along the runs); deep check, one fillet face; undo, redo, save and
/// open.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn link_web_root_loop_fillet_on_a_tilted_boss() {
    let mut s = tilted_link_end(75.0, 30.0);
    let before = volume(&s);
    let root = tilted_root_loop(&s);
    assert!(root.len() >= 4, "{root:?}");
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(3.0));
    let b = body(&s);
    for &e in &root {
        s.click_sub(b, SubRef::Edge(e), true);
    }
    assert_eq!(s.field_text("f_fillet_state"), "");
    s.ok();
    assert_eq!(s.error, None, "the root loop fillet was refused");
    let after = volume(&s);
    let added = after - before;
    assert!((added - TILTED_ADDED).abs() < 1e-2, "{added}");
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid_deep(solid), Ok(()));
    let fillet = solid
        .faces
        .iter()
        .filter(|f| matches!(f.surface, Surface::Sweep(_)))
        .count();
    assert_eq!(fillet, 1);
    undo_redo_save_open(&mut s, before, after);
}

/// What the root loop R3 adds at 75 deg in the kernel's test of the same
/// part (`fillet::tests_link`).
const TILTED_ADDED: f64 = 169.4112;

/// The volume a convex fillet `r` removes along one flange edge, from the
/// web's start (x = 0) to the boss: the section between the corner and the
/// arc, at u = r - r cos φ from the side face down to h = r - r sin φ
/// below the top face, du = r sin φ dφ) times the length to the boss at
/// each height (the boss's axis is along y; the same for all four edges).
fn flange_removed(r: f64) -> f64 {
    simpson(0.0, FRAC_PI_2, 400, |phi| {
        let h = r - r * phi.sin();
        r * phi.sin() * simpson(0.0, h, 400, |v| boss_x(20.0 - v))
    })
}

/// The four convex flange edges along x end on boss 2; Edge Fillet runs them
/// out on the boss (trimmed by its cylinder). Removed: the exact integral of
/// the section up to the boss. The web's sides are square to the boss axis
/// here, the hard case of small radii (R1, R0.5).
#[test]
fn link_flange_edges_run_out_on_the_boss() {
    for r in [2.0, 1.0, 0.5] {
        let mut s = link_end();
        let before = volume(&s);
        let flange = flange_edges(&s);
        assert_eq!(flange.len(), 4);
        s.click_empty();
        assert!(s.run("edge_fillet"));
        s.set_field("f_fillet_radius", FieldValue::Length(r));
        let b = body(&s);
        for &e in &flange {
            s.click_sub(b, SubRef::Edge(e), true);
        }
        assert_eq!(s.field_text("f_fillet_state"), "");
        s.ok();
        assert_eq!(s.error, None, "the flange fillets R{r} were refused");
        let after = volume(&s);
        let removed = before - after;
        let want = 4.0 * flange_removed(r);
        // The removed volume is a difference of two body volumes, each
        // measured to a few 1e-4 mm³ (the trimmed faces).
        let tol = (1e-5 * want).max(5e-4);
        assert!((removed - want).abs() <= tol, "R{r}: {removed} vs {want}");
        let solid = &s.cx.build.shapes[0].solid;
        assert_eq!(kangal_kernel::check_solid_deep(solid), Ok(()));
        undo_redo_save_open(&mut s, before, after);
    }
}
