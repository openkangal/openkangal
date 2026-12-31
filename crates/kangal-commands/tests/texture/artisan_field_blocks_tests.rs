// SPDX-License-Identifier: AGPL-3.0-or-later
//! The blocks of fields and meshes (docs/design/artisan-core.md §20): walls,
//! fills, sizes and grids by the volume of their mesh, meshes taken apart and
//! put together, and a graph that gives the part a texture.

use super::artisan_body_blocks_tests::Blocks;
use crate::artisan::{ArtisanEdit, TEXTURE};
use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use kangal_artisan::exec::NodeState;
use kangal_artisan::{NodeId, PortRef, Value};

const PLATE: f64 = 100.0 * 60.0 * 20.0;

fn within(a: f64, b: f64, share: f64) {
    assert!((a - b).abs() <= share * b.abs(), "{a} is not {b}");
}

/// Triangles over `from`, and the sizes of them.
fn sizes(g: &mut Blocks, from: (NodeId, &str), tolerance: f64) -> NodeId {
    let mesh = g.add("mesh.of_field@1");
    g.wire(from, (mesh, "field"));
    g.number(mesh, "tolerance", tolerance);
    let sizes = g.add("mesh.sizes@1");
    g.wire((mesh, "mesh"), (sizes, "mesh"));
    sizes
}

fn number(g: &Blocks, id: NodeId, port: &str) -> f64 {
    g.values(id, port)[0].as_number().unwrap()
}

#[test]
fn a_body_is_a_field_and_a_mesh_has_its_volume() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let read = sizes(&mut g, (plate, "body"), 1.0);
    within(number(&g, read, "volume"), PLATE, 1e-3);
    within(
        number(&g, read, "area"),
        2.0 * (6000.0 + 2000.0 + 1200.0),
        1e-3,
    );
    assert_eq!(g.values(read, "closed"), vec![Value::Bool(true)]);
}

#[test]
fn a_shell_of_a_field_keeps_a_wall() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let shell = g.add("field.shell@1");
    g.wire((plate, "body"), (shell, "field"));
    g.number(shell, "thickness", 4.0);
    let read = sizes(&mut g, (shell, "field"), 1.0);
    within(number(&g, read, "volume"), PLATE - 92.0 * 52.0 * 12.0, 0.01);
}

#[test]
fn a_lattice_is_lighter_and_thicker_where_its_sizes_say_so() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let fill = g.add("field.lattice@1");
    g.wire((plate, "body"), (fill, "field"));
    g.number(fill, "skin", 0.0);
    let even = sizes(&mut g, (fill, "field"), 0.4);
    let even = number(&g, even, "volume");
    assert!(even > 0.05 * PLATE && even < 0.6 * PLATE, "{even}");

    let along = g.add("field.sizes_along@1");
    g.set(along, "start", vec![Value::Point(glam::DVec3::X * -50.0)]);
    g.set(along, "end", vec![Value::Point(glam::DVec3::X * 50.0)]);
    g.number(along, "first", 1.0);
    g.number(along, "last", 2.0);
    g.wire((along, "field"), (fill, "sizes"));
    let graded = sizes(&mut g, (fill, "field"), 0.4);
    assert!(number(&g, graded, "volume") > 1.2 * even);
}

#[test]
fn an_infill_block_is_as_dense_as_asked_and_follows_sizes() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let fill = g.add("field.infill@1");
    g.wire((plate, "body"), (fill, "field"));
    for (port, v) in [("wall", 2.0), ("side", 0.0), ("top", 0.0), ("bottom", 0.0)] {
        g.number(fill, port, v);
    }
    g.option(fill, "type", Value::Text("grid".into()));
    let even = sizes(&mut g, (fill, "field"), 0.4);
    let even = number(&g, even, "volume");
    within(even, 0.2 * PLATE, 0.1);
    let cell = g.values(fill, "cell")[0].as_number().unwrap();
    within(cell, 18.94, 0.01);

    let near = g.add("field.sizes_near@1");
    g.wire((plate, "body"), (near, "field"));
    g.number(near, "near", 4.0);
    g.number(near, "far", 2.0);
    g.wire((near, "field"), (fill, "sizes"));
    let graded = sizes(&mut g, (fill, "field"), 0.4);
    assert!(number(&g, graded, "volume") > 1.2 * even);
}

#[test]
fn a_field_without_an_end_is_not_meshed() {
    let mut g = Blocks::default();
    let along = g.add("field.sizes_along@1");
    let mesh = g.add("mesh.of_field@1");
    g.wire((along, "field"), (mesh, "field"));
    match g.run().state(mesh) {
        Some(NodeState::Error(e)) => assert!(e.contains("no end"), "{e}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_field_is_read_at_points() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let read = g.add("field.values@1");
    g.wire((plate, "body"), (read, "field"));
    let at = |z: f64| Value::Point(glam::DVec3::Z * z);
    g.set(read, "points", vec![at(0.0), at(13.0)]);
    let found = g.values(read, "values");
    within(found[0].as_number().unwrap(), -10.0, 1e-9);
    within(found[1].as_number().unwrap(), 3.0, 1e-9);
    assert_eq!(g.values(read, "slopes")[1], Value::Vector(glam::DVec3::Z));
}

#[test]
fn a_voxel_grid_keeps_the_shape() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let grid = g.add("field.grid@1");
    g.wire((plate, "body"), (grid, "field"));
    g.number(grid, "voxel", 2.0);
    let read = sizes(&mut g, (grid, "field"), 1.0);
    within(number(&g, read, "volume"), PLATE, 0.03);
}

#[test]
fn a_mesh_goes_apart_and_together_and_back_to_a_body() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let mesh = g.add("mesh.of_field@1");
    g.wire((plate, "body"), (mesh, "field"));
    g.number(mesh, "tolerance", 2.0);
    let parts = g.add("mesh.parts@1");
    g.wire((mesh, "mesh"), (parts, "mesh"));
    let again = g.add("mesh.of_points@1");
    g.wire((parts, "points"), (again, "points"));
    g.wire((parts, "corners"), (again, "corners"));
    assert_eq!(g.values(again, "mesh"), g.values(mesh, "mesh"));
    let solid = g.add("mesh.to_solid@1");
    g.wire((again, "mesh"), (solid, "geometry"));
    within(g.volume(solid), PLATE, 0.01);
}

#[test]
fn meshes_are_cut_from_each_other() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let small = g.add("solid.box@1");
    for (port, v) in [("x", 20.0), ("y", 20.0), ("z", 40.0)] {
        g.number(small, port, v);
    }
    let meshes = [plate, small].map(|body| {
        let mesh = g.add("mesh.of_field@1");
        g.wire((body, "body"), (mesh, "field"));
        g.number(mesh, "tolerance", 1.0);
        mesh
    });
    let cut = g.add("mesh.boolean@1");
    g.option(cut, "operation", Value::Text("difference".into()));
    g.wire((meshes[0], "mesh"), (cut, "mesh"));
    g.wire((meshes[1], "mesh"), (cut, "tools"));
    let read = g.add("mesh.sizes@1");
    g.wire((cut, "mesh"), (read, "mesh"));
    within(number(&g, read, "volume"), PLATE - 8000.0, 0.01);
}

// ---- In the part ----

fn edit(s: &mut Session, g: FeatureId, e: ArtisanEdit) -> Option<u32> {
    let done = s.artisan_edit(g, &e);
    done.unwrap_or_else(|err| panic!("{e:?}: {err}"))
}

fn add(s: &mut Session, g: FeatureId, ty: &str) -> NodeId {
    let e = ArtisanEdit::AddNode {
        ty: ty.into(),
        at: None,
    };
    NodeId(edit(s, g, e).expect("a node id"))
}

fn wire(s: &mut Session, g: FeatureId, from: (NodeId, &str), to: (NodeId, &str)) {
    let e = ArtisanEdit::Connect {
        from: PortRef::new(from.0, from.1),
        to: PortRef::new(to.0, to.1),
    };
    edit(s, g, e);
}

#[test]
fn a_graph_gives_the_part_a_texture_that_becomes_a_solid() {
    let mut s = Session::new();
    assert!(s.run("artisan_create"));
    let g = s.cx.doc.state.features.iter().map(|f| f.id).max().unwrap();
    let block = add(&mut s, g, "solid.box@1");
    let shell = add(&mut s, g, "field.shell@1");
    let out = add(&mut s, g, TEXTURE);
    wire(&mut s, g, (block, "body"), (shell, "field"));
    wire(&mut s, g, (shell, "field"), (out, "texture"));
    assert_eq!(s.cx.build.errors, vec![]);
    assert!(s.cx.doc.is_texture(g));
    let made = crate::implicit::made_of(&s.cx.build, g).expect("a texture");
    assert!(!made.mesh_only && made.volume() > 0.0);
    assert!(s.cx.build.shapes.iter().any(|shape| shape.feature == g));

    // Its walls are faces of the box again.
    s.click_empty();
    assert!(s.run("gt_convert_solid"));
    s.click(g, false);
    s.set_field("f_gt_convert_solid_tolerance", FieldValue::Length(0.2));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);

    // Saved and read, it is a texture before it is updated.
    let mut back = Session::new();
    assert!(back.opened(&s.cx.doc.to_json(), None));
    assert!(back.cx.doc.is_texture(g));
    assert_eq!(back.cx.build.errors, vec![]);
}

#[test]
fn exact_geometry_and_a_texture_are_not_given_together() {
    let mut s = Session::new();
    assert!(s.run("artisan_create"));
    let g = s.cx.doc.state.features.iter().map(|f| f.id).max().unwrap();
    let block = add(&mut s, g, "solid.box@1");
    let (texture, exact) = (add(&mut s, g, TEXTURE), add(&mut s, g, "part.output@1"));
    wire(&mut s, g, (block, "body"), (texture, "texture"));
    wire(&mut s, g, (block, "body"), (exact, "geometry"));
    assert_eq!(s.cx.build.errors.len(), 1);
}
