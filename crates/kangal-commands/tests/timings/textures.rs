// SPDX-License-Identifier: AGPL-3.0-or-later
//! Generative Texture speed: the lamp's gyroid shade and the knurled handle,
//! timed through the dialogs as a user makes them. The program: `main.rs`.

use crate::command::FieldValue;
use crate::common::handles::{face_where, grip_handle, turned};
use crate::common::plates::{id_of, v};
use crate::session::Session;
use std::time::Instant;

/// The lamp's shade: a coned shell 6 thick, 150 tall, filled with a gyroid of
/// cell 24 and wall 1.6 with no skin, then converted to a mesh at 0.4.
#[test]
#[ignore = "timing: run in an optimized build"]
fn gt_speed_lamp_shade() {
    let mut s = Session::new();
    let r = |z: f64| 86.0 - 36.0 * z / 170.0;
    turned(
        &mut s,
        &[
            v(0.0, 80.0),
            v(0.0, 86.0),
            v(150.0, r(150.0)),
            v(150.0, r(150.0) - 6.0),
        ],
    );
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("gt_tpms_fill"));
    let t = Instant::now();
    s.click(body, false);
    s.set_field("f_gt_cell", FieldValue::Length(24.0));
    s.set_field("f_gt_wall", FieldValue::Length(1.6));
    s.set_field("f_gt_skin", FieldValue::Length(0.0));
    let preview = t.elapsed();
    let t = Instant::now();
    s.ok();
    let ok = t.elapsed();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    let fill = id_of(&s, "TPMS Fill.1");
    let made = crate::implicit::made_of(&s.cx.build, fill).unwrap();
    let tris = made.mesh.triangles.len();
    if std::env::var_os("GT_PROFILE").is_some() {
        profile(&made);
    }
    s.click_empty();
    assert!(s.run("gt_convert_mesh"));
    let t = Instant::now();
    s.click(fill, false);
    s.set_field("f_gt_tolerance", FieldValue::Length(0.4));
    let mesh_preview = t.elapsed();
    let t = Instant::now();
    s.ok();
    let mesh_ok = t.elapsed();
    assert_eq!(s.error, None);
    let conv = id_of(&s, "Mesh Conversion.1");
    let m = crate::implicit::made_of(&s.cx.build, conv).unwrap();
    eprintln!(
        "GT speed, lamp shade: fill preview {preview:.2?}, fill OK {ok:.2?} ({tris} triangles, cell {:.3}); \
         mesh preview {mesh_preview:.2?}, mesh OK {mesh_ok:.2?} ({} triangles, deviation {:.3}, closed {})",
        made.cell,
        m.mesh.triangles.len(),
        m.deviation,
        m.topology.is_watertight()
    );
}

/// Where the fill's OK goes: the stages of meshing its expression at the
/// preview cell, and the cost of one B-rep distance.
fn profile(made: &crate::implicit::Made) {
    use kangal_implicit::{Grid, Limits, PointEval, Tape};
    let tape = Tape::new(&made.graph, made.root).unwrap();
    let (lo, hi) = made.bounds;
    let cell = made.cell;
    let pad = glam::DVec3::splat(2.0 * cell);
    let (lo, hi) = (lo - pad, hi + pad);
    let grid = Grid::around(lo, hi, cell).unwrap();
    let t = Instant::now();
    let clipped = tape.clipped(lo, hi);
    let (cells, stats) =
        kangal_implicit::search::surface_cells_par(&clipped, &grid, &Limits::default()).unwrap();
    let search = t.elapsed();
    let t = Instant::now();
    let spec = kangal_mesh::ContourSpec::preview(lo, hi, cell);
    let (mut mesh, _) = kangal_mesh::contour(&tape, &spec).unwrap();
    let contour = t.elapsed();
    let t = Instant::now();
    kangal_mesh::make_manifold(&mut mesh);
    let eps = kangal_mesh::separation(&mesh, cell);
    kangal_mesh::finish(&mut mesh, eps);
    let finish = t.elapsed();
    let t = Instant::now();
    kangal_mesh::refine(
        &mut mesh,
        &clipped,
        kangal_mesh::convert::REFINE_WITHIN * cell,
        eps,
        0,
    );
    let refine = t.elapsed();
    let t = Instant::now();
    let _ = mesh.written().topology();
    let topo = t.elapsed();
    // One point evaluation of the whole expression, on the cells' corners.
    let mut pe = PointEval::new();
    let t = Instant::now();
    let n = cells.len().min(20_000);
    let mut sum = 0.0;
    for (c, _) in cells.iter().take(n) {
        sum += pe.eval(&tape, grid.corner(*c));
    }
    let point = t.elapsed() / n.max(1) as u32;
    eprintln!(
        "GT profile: {} cells, {} nodes; search {search:.2?}, contour (with search) {contour:.2?}, \
         manifold+finish {finish:.2?}, refine {refine:.2?}, topology {topo:.2?}; \
         one full point eval {point:.2?} ({sum:.1})",
        cells.len(),
        stats.nodes,
    );
}

/// The Surface Texture dialog on the 40 x 40 x 96 grip handle: the pick,
/// five values typed, OK, each timed.
#[test]
#[ignore = "timing: run in an optimized build"]
fn gt_speed_surface_texture_dialog() {
    use crate::naming::SubRef;
    use kangal_kernel::surface::Surface;
    let mut s = grip_handle();
    let (f, grip) = face_where(
        &s,
        |x| matches!(x, Surface::Cylinder(c) if (c.radius - 12.0).abs() < 1e-9),
    );
    s.click_empty();
    assert!(s.run("gt_surface_texture"));
    let start = Instant::now();
    s.click_sub(f, SubRef::Face(grip), false);
    eprintln!("pick: {:.2?}", start.elapsed());
    for (key, value) in [
        ("f_gt_depth", 0.5),
        ("f_gt_cell", 3.0),
        ("f_gt_falloff", 1.5),
    ] {
        let t = Instant::now();
        s.set_field(key, FieldValue::Length(value));
        eprintln!("{key}: {:.2?}", t.elapsed());
    }
    for (key, value) in [("f_gt_size", 0.7), ("f_gt_seed", 3.0)] {
        let t = Instant::now();
        s.set_field(key, FieldValue::Number(value));
        eprintln!("{key}: {:.2?}", t.elapsed());
    }
    let t = Instant::now();
    s.ok();
    eprintln!("OK: {:.2?}, all {:.2?}", t.elapsed(), start.elapsed());
    assert_eq!(s.error, None);
    let tex = id_of(&s, "Surface Texture.1");
    let made = crate::implicit::made_of(&s.cx.build, tex).unwrap();
    eprintln!(
        "{} triangles, cell {:.3}, volume {:.6}",
        made.mesh.triangles.len(),
        made.cell,
        made.mesh.volume()
    );
    if std::env::var_os("GT_PROFILE").is_some() {
        profile(&made);
    }
}
