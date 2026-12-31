// SPDX-License-Identifier: AGPL-3.0-or-later
//! Round shapes before and after they follow the zoom (docs/design/
//! view-display.md §7): Smoothness Fast, as it was, beside Automatic, on a
//! dark and on a light background. Each picture says its triangles and the
//! time of a frame (`--nocapture`).

use super::backgrounds::on_background;
use super::*;
use kangal_core::build::{Shape, ShapeData};
use kangal_core::command::{FieldValue, ViewRequest};
use kangal_core::doc::FeatureId;
use kangal_core::kernel::transform::Transform;
use kangal_core::options::Background;
use kangal_core::session::Session;
use kangal_core::sketch::SketchEntity;
use kangal_core::{DVec2, DVec3};

fn circle(x: f64, y: f64, radius: f64) -> SketchEntity {
    SketchEntity::Circle {
        center: DVec2::new(x, y),
        radius,
    }
}

fn rectangle(w: f64, h: f64) -> Vec<SketchEntity> {
    let p = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(x, y)| DVec2::new(x, y));
    (0..4)
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect()
}

fn wave() -> SketchEntity {
    let points = [
        (0.0, 0.0),
        (30.0, 25.0),
        (70.0, 10.0),
        (60.0, -30.0),
        (20.0, -25.0),
    ];
    SketchEntity::Spline {
        points: points.map(|(x, y)| DVec2::new(x, y)).to_vec(),
        closed: true,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    }
}

fn sketched(s: &mut Session, curves: Vec<SketchEntity>) {
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let id = s.cx.active_sketch.unwrap();
    for c in curves {
        s.cx.doc.sketch_mut(id).unwrap().add(c);
    }
}

fn padded(s: &mut Session, curves: Vec<SketchEntity>, length: f64) {
    sketched(s, curves);
    s.run("exit_sketch");
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    s.click_empty();
    s.run("fit_all");
}

/// 150 places of the body, as a product shows its parts.
fn in_rows(s: &mut Session) {
    let first = s.cx.build.shapes[0].clone();
    for k in 1..150u64 {
        let to = DVec3::new((k % 15) as f64, (k / 15) as f64, 0.0) * 30.0;
        let t = Transform::translation(to);
        s.cx.build.shapes.push(Shape::new(ShapeData {
            feature: FeatureId(90_000 + k),
            solid: first.solid.transformed(&t),
            mesh: first.mesh.placed(&t),
            faces: first.faces.clone(),
            merged: Vec::new(),
            lone: Vec::new(),
            index: first.index.placed(&t),
            moved: Some(t),
            from: Some(first.moved_from(&t)),
        }));
    }
    s.generation += 1;
    s.run("fit_all");
}

/// Looks at `p`, `times` closer.
fn closer(s: &mut Session, p: DVec3, times: f64) {
    s.cx.view_requests.push(ViewRequest::LookAt(p));
    s.cx.view_requests.push(ViewRequest::Zoom(times));
}

/// The four pictures of a scene.
fn pictures(name: &str, make: impl Fn(&mut Session)) {
    let _gpu = gpu();
    let mut h = harness();
    make(&mut h.state_mut().session);
    h.run_steps(60);
    let grounds = [("dark", Background::Gradient), ("light", Background::Light)];
    for (ground, background) in grounds {
        on_background(&mut h, background);
        for step in ["fast", "automatic"] {
            h.state_mut().session.run(&format!("view_smooth_{step}"));
            h.run_steps(3);
            let begun = std::time::Instant::now();
            h.run_steps(20);
            let frame = begun.elapsed().as_secs_f64() * 1000.0 / 20.0;
            let (faces, _) = h.state().viewport.cached_scene().unwrap();
            println!(
                "{name}, {step}, {ground}: {} triangles, {frame:.2} ms",
                faces / 3
            );
            snap(&mut h, &format!("smooth_{name}_{step}_{ground}"));
        }
    }
}

#[test]
fn a_large_ring() {
    pictures("ring", |s| {
        padded(
            s,
            vec![circle(0.0, 0.0, 480.0), circle(0.0, 0.0, 500.0)],
            20.0,
        );
        closer(s, DVec3::new(500.0, 0.0, 20.0), 6.0);
    });
}

#[test]
fn a_small_hole_in_a_large_plate() {
    pictures("hole", |s| {
        let mut curves = rectangle(800.0, 500.0);
        curves.push(circle(400.0, 250.0, 3.0));
        padded(s, curves, 5.0);
        closer(s, DVec3::new(400.0, 250.0, 5.0), 90.0);
    });
}

#[test]
fn a_spline_body() {
    pictures("spline", |s| {
        padded(s, vec![wave()], 15.0);
        closer(s, DVec3::new(70.0, 10.0, 15.0), 8.0);
    });
}

#[test]
fn a_product_of_150_parts() {
    pictures("product", |s| {
        padded(s, vec![circle(0.0, 0.0, 6.0), circle(0.0, 0.0, 12.0)], 8.0);
        in_rows(s);
    });
}

/// In the Sketcher: an arc of half a millimetre and a spline.
#[test]
fn a_small_arc_and_a_spline_zoomed_in_far() {
    let arc = SketchEntity::Arc {
        center: DVec2::new(1.0, 0.0),
        start: DVec2::new(1.5, 0.0),
        end: DVec2::new(1.0, 0.5),
    };
    pictures("sketch_arc", |s| {
        sketched(s, vec![arc.clone(), wave()]);
        s.run("fit_all");
        closer(s, DVec3::new(1.2, 0.2, 0.0), 80.0);
    });
    pictures("sketch_spline", |s| {
        sketched(s, vec![arc.clone(), wave()]);
        s.run("fit_all");
        closer(s, DVec3::new(70.0, 10.0, 0.0), 60.0);
    });
}
