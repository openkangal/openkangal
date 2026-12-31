// SPDX-License-Identifier: AGPL-3.0-or-later

//! Symmetry of whole curves and point equidistance, driven like a user
//! (docs/design/symmetry.md).

use crate::command::FieldValue;
use crate::session::Session;
use crate::sketch::{ConstraintKind, ElementId, Ref, Sketch, SketchEntity};
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn sketcher() -> Session {
    let mut s = Session::new();
    let plane =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == "xy plane")
            .unwrap()
            .id;
    assert!(s.run("sketch"));
    s.click(plane, false);
    s
}

fn sketch(s: &Session) -> &Sketch {
    s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap()
}

fn draw(s: &mut Session, command: &str, points: &[DVec2]) -> ElementId {
    assert!(s.run(command), "{command}");
    for &p in points {
        s.point(p, 0.0);
    }
    if command == "spline" {
        s.cancel();
    }
    let id = sketch(s).elements.last().unwrap().id;
    s.cancel();
    id
}

fn count(s: &Session, f: impl Fn(&ConstraintKind) -> bool) -> usize {
    sketch(s).constraints.iter().filter(|c| f(&c.kind)).count()
}

#[test]
fn a_mirrored_key_profile_has_one_symmetry_per_element() {
    let mut s = sketcher();
    let line = draw(&mut s, "line", &[v(3.0, 2.0), v(20.0, 4.0)]);
    let spline = draw(
        &mut s,
        "spline",
        &[v(20.0, 4.0), v(28.0, 12.0), v(24.0, 22.0), v(12.0, 25.0)],
    );
    let circle = draw(&mut s, "circle", &[v(10.0, 12.0), v(13.0, 12.0)]);
    // Several elements are selected first: with one in the box, the next
    // click is the mirror line.
    for id in [line, spline, circle] {
        s.click_element(id, true);
    }
    assert!(s.run("mirror"));
    s.click_point(Ref::V_AXIS, false);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Symmetric { .. })),
        3
    );
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Equal { .. })), 0);
    s.run("sketch_status");
    s.cancel();
    let solved = s.sketch_solved.as_ref().unwrap();
    assert_ne!(solved.status, kangal_solve::Status::Inconsistent);
}

#[test]
fn three_points_and_two_circles_take_equidistance_and_symmetry() {
    let mut s = sketcher();
    let a = draw(&mut s, "point", &[v(-20.0, 5.0)]);
    let b = draw(&mut s, "point", &[v(14.0, 9.0)]);
    let c = draw(&mut s, "point", &[v(1.0, 30.0)]);
    let m = draw(&mut s, "circle", &[v(-15.0, -12.0), v(-11.0, -12.0)]);
    let n = draw(&mut s, "circle", &[v(17.0, -10.0), v(23.0, -10.0)]);
    for (refs, key) in [
        (
            [Ref::start(a), Ref::start(b), Ref::start(c)],
            "c_equidistant",
        ),
        ([Ref::curve(m), Ref::curve(n), Ref::V_AXIS], "c_symmetric"),
    ] {
        assert!(s.run("constraint_dialog"));
        for r in refs {
            s.click_point(r, false);
        }
        s.set_field(key, FieldValue::Bool(true));
        s.ok();
        assert_eq!(s.error, None);
    }
    let point = |id| match sketch(&s).element(id).unwrap().curve {
        SketchEntity::Point { p } => p,
        ref c => panic!("{c:?}"),
    };
    let (pa, pb, pc) = (point(a), point(b), point(c));
    assert!((pa.distance(pc) - pb.distance(pc)).abs() < 1e-8);
    let ring = |id| match sketch(&s).element(id).unwrap().curve {
        SketchEntity::Circle { center, radius } => (center, radius),
        ref c => panic!("{c:?}"),
    };
    let ((c1, r1), (c2, r2)) = (ring(m), ring(n));
    assert!(c1.distance(v(-c2.x, c2.y)) < 1e-8 && (r1 - r2).abs() < 1e-8);
}
