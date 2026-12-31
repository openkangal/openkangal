// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turned parts for textures: the grip handle, drawn through the commands.

use super::plates::{id_of, v};
use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::{ElementRole, SketchEntity};
use glam::DVec2;
use kangal_kernel::surface::Surface;

fn length(s: &mut Session, key: &str, value: f64) {
    s.set_field(key, FieldValue::Length(value));
}

fn no_errors(s: &Session) {
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
}

/// A turned part: the closed polygon `pts` (along the axis, radius) in
/// the zx plane, turned about the sketch's first axis.
pub(crate) fn turned(s: &mut Session, pts: &[DVec2]) {
    s.click_empty();
    assert!(s.run("sketch"));
    let zx = id_of(s, "zx plane");
    s.click(zx, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..pts.len() {
        sk.add(SketchEntity::Line {
            a: pts[i],
            b: pts[(i + 1) % pts.len()],
        });
    }
    let axis = sk.add(SketchEntity::Line {
        a: v(0.0, 0.0),
        b: v(100.0, 0.0),
    });
    sk.set_role(axis, ElementRole::Axis);
    assert!(s.run("exit_sketch"));
    assert!(s.run("shaft"));
    s.ok();
    assert_eq!(s.error, None);
}

/// The last feature's shape and the index of its first face for which
/// `f` holds.
pub(crate) fn face_where(s: &Session, f: impl Fn(&Surface) -> bool) -> (FeatureId, usize) {
    let shape = s.cx.build.shapes.last().expect("a shape");
    let i = shape
        .solid
        .faces
        .iter()
        .position(|x| f(&x.surface))
        .expect("the face");
    (shape.feature, i)
}

/// The index of the last shape's circular edge of radius `r` at height `z`.
fn circle_edge(s: &Session, r: f64, z: f64) -> (FeatureId, usize) {
    let shape = s.cx.build.shapes.last().expect("a shape");
    let solid = &shape.solid;
    let i = solid
        .edges
        .iter()
        .position(|e| {
            let a = solid.vertices[e.start];
            e.start == e.end
                && (a.z - z).abs() < 1e-6
                && ((a.x * a.x + a.y * a.y).sqrt() - r).abs() < 1e-6
        })
        .unwrap_or_else(|| panic!("no circle of radius {r} at z = {z}"));
    (shape.feature, i)
}

/// The grip handle: a 40 x 40 x 6 base plate (Pad), a grip of radius 12 up
/// to z = 96 on it (Shaft), its top rim and its foot filleted, hollowed 2
/// mm open at the bottom of the plate (Shell).
pub(crate) fn grip_handle() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(v(-20.0, -20.0), 0.0);
    s.point(v(20.0, 20.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    length(&mut s, "f_length", 6.0);
    s.ok();
    no_errors(&s);
    // The grip: turned about the part's Z (the zx plane's first axis).
    turned(
        &mut s,
        &[v(6.0, 0.0), v(6.0, 12.0), v(96.0, 12.0), v(96.0, 0.0)],
    );
    no_errors(&s);
    // Fillets of 3: the top rim (more than the 2 mm wall of the shell below,
    // which a rim of 2 would leave without an inner round) and the foot
    // where the grip meets the plate.
    for (r, z, radius) in [(12.0, 96.0, 3.0), (12.0, 6.0, 3.0)] {
        let (f, edge) = circle_edge(&s, r, z);
        s.click_empty();
        assert!(s.run("edge_fillet"));
        length(&mut s, "f_fillet_radius", radius);
        s.click_sub(f, SubRef::Edge(edge), false);
        s.ok();
        no_errors(&s);
    }
    // Shell 2 mm inside, open at the plate's bottom.
    let (f, bottom) = face_where(
        &s,
        |x| matches!(x, Surface::Plane(p) if p.origin.z.abs() < 1e-9 && p.x.cross(p.y).z.abs() > 0.99),
    );
    s.click_empty();
    assert!(s.run("shell"));
    length(&mut s, "f_shell_inside", 2.0);
    s.click_sub(f, SubRef::Face(bottom), false);
    s.ok();
    no_errors(&s);
    let solid = s.cx.build.body(id_of(&s, "PartBody")).expect("a solid");
    assert!(kangal_kernel::check_solid(&solid.solid).is_ok());
    s
}
