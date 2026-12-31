// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces that coincide in the shaded picture: the shape made later is seen,
//! without spots of the one it was made from (docs/design/renderer.md §2).

use super::*;
use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureId;
use kangal_core::face_layers::layers;
use kangal_core::graphics::Graphics;
use kangal_core::kernel::brep::BodyKind;
use kangal_core::sketch::SketchEntity;

/// A tube of radius 5 and height 20 as a surface, closed into a cylinder;
/// the surface is red.
fn closed_tube() -> (Session, FeatureId) {
    let mut s = Session::new();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("a sketch");
    (s.cx.doc.sketch_mut(sketch))
        .expect("the sketch")
        .add(SketchEntity::Circle {
            center: kangal_core::DVec2::ZERO,
            radius: 5.0,
        });
    s.run("exit_sketch");
    s.click_empty();
    s.click(sketch, false);
    s.run("gsd_extrude");
    s.set_field("f_gsd_limit1", FieldValue::Length(20.0));
    s.ok();
    let tube = s.cx.build.shapes.last().expect("the tube").feature;
    s.click_empty();
    s.run("pd_close_surface");
    s.click(tube, false);
    s.ok();
    s.click_empty();
    let red = Graphics {
        fill: Some([230, 0, 0]),
        ..Graphics::default()
    };
    s.cx.doc.state.graphics.set(tube, red);
    (s, tube)
}

#[test]
fn a_solid_hides_the_surface_it_was_closed_from() {
    let (s, tube) = closed_tube();
    let shown = s.visible();
    assert_eq!(shown.solids.len(), 2, "the surface and the solid are shown");
    let layers = layers(&s.cx.doc, &shown.solids);
    for (shape, layer) in shown.solids.iter().zip(&layers) {
        let sheet = shape.solid.kind() == Some(BodyKind::Sheet);
        assert_eq!(sheet, shape.feature == tube);
        assert_eq!(*layer, u8::from(sheet));
    }
    for view in ["iso", "front", "top"] {
        let canvas = canvas(&s, view, 300).expect("a picture");
        // The outline of the tube may reach past that of the solid by the
        // height of a flat piece of the round wall: beside the background
        // nothing is asked.
        let (n, white) = (canvas.n, [255.0; 3]);
        let inside = |i: usize| {
            let at = [i.wrapping_sub(3), i + 3, i.wrapping_sub(3 * n), i + 3 * n];
            at.iter()
                .all(|&k| canvas.colour.get(k).is_some_and(|c| *c != white))
        };
        let red = (canvas.colour.iter().enumerate())
            .filter(|&(i, c)| c[0] > 2.0 * c[1] && inside(i))
            .count();
        assert_eq!(red, 0, "{view}");
    }
}

/// Two triangles that cross each other by less than half a pixel, as those
/// of a round face divided in two ways do: the one in front is seen whole.
#[test]
fn a_layer_is_more_than_two_divisions_of_a_face_differ_by() {
    let drawn = |back: f64| {
        let mut canvas = Canvas::new(100, [0.0; 3]);
        let q = |a: f64, b: f64| [(0.0, 0.0, a), (200.0, 0.0, b), (0.0, 200.0, a)];
        let front = q(0.0, 0.0);
        // Nearer by 0.2 on one side, further by 0.2 on the other.
        let behind = q(0.2, -0.6).map(|(x, y, z)| (x, y, z - back));
        canvas.triangle(front, [0.0, 200.0, 0.0], [1.0; 3], 1.0);
        canvas.triangle(behind, [200.0, 0.0, 0.0], [1.0; 3], 1.0);
        canvas.colour.iter().filter(|c| c[0] > 0.0).count()
    };
    assert!(drawn(0.0) > 0, "without a layer both are seen");
    assert_eq!(drawn(pixels_back(1, 0.0)), 0);
}
