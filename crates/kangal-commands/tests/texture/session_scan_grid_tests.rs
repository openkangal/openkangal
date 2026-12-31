// SPDX-License-Identifier: AGPL-3.0-or-later
//! Voxel Grid of a mesh (docs/design/voxel-grid.md, *From a mesh*), driven
//! like a user: a flange with a bolt circle is scanned (noise, no underside, a
//! hole, a loose speck), sampled, evened out and meshed again.

use crate::command::FieldValue;
use crate::common::plates::id_of;
use crate::session::Session;
use glam::DVec3;
use std::f64::consts::{PI, TAU};

pub(super) const HIGH: f64 = 8.0;
pub(super) const BORE: f64 = 10.0;
pub(super) const RIM: f64 = 30.0;

fn volume_of_flange() -> f64 {
    PI * (RIM * RIM - BORE * BORE) * HIGH
}

/// The scan of a flange: its top and walls in triangles of about 1 mm.
fn scan() -> Vec<u8> {
    scan_at(|p| p)
}

/// The same with every point put elsewhere.
pub(super) fn scan_at(place: impl Fn(DVec3) -> DVec3) -> Vec<u8> {
    const N: usize = 180;
    // The way of the scanner over the part: up the outside, in, down the bore.
    let mut way = Vec::new();
    way.extend((0..8).map(|k| (RIM, f64::from(k))));
    way.extend((0..20).map(|k| (RIM - f64::from(k), HIGH)));
    way.extend((0..=8).map(|k| (BORE, HIGH - f64::from(k))));
    let mut seed = 5u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        0.2 * (f64::from(seed >> 16) / 65536.0 - 0.5)
    };
    let mut points = Vec::new();
    for (r, z) in &way {
        for k in 0..N {
            let a = k as f64 / N as f64 * TAU;
            let r = r + noise();
            points.push(DVec3::new(r * a.cos(), r * a.sin(), z + noise()));
        }
    }
    let mut triangles = Vec::new();
    for ring in 0..way.len() - 1 {
        for k in 0..N {
            // A place on the top the scanner did not see.
            if (14..18).contains(&ring) && k < 8 {
                continue;
            }
            let l = (k + 1) % N;
            let (a, b) = (ring * N, (ring + 1) * N);
            triangles.push([a + k, a + l, b + l]);
            triangles.push([a + k, b + l, b + k]);
        }
    }
    let far = points.len();
    let at = DVec3::new(45.0, 0.0, 4.0);
    points.extend([at, at + DVec3::X, at + DVec3::Y, at + DVec3::Z]);
    for t in [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]] {
        triangles.push(t.map(|i| far + i));
    }
    let mut out = vec![0u8; 80];
    out.extend((triangles.len() as u32).to_le_bytes());
    for t in triangles {
        out.extend([0u8; 12]);
        for i in t {
            for v in place(points[i]).to_array() {
                out.extend((v as f32).to_le_bytes());
            }
        }
        out.extend([0u8; 2]);
    }
    out
}

fn length(s: &mut Session, key: &str, value: f64) {
    s.set_field(key, FieldValue::Length(value));
}

fn row(s: &Session, key: &str) -> Option<FieldValue> {
    s.dialog_row(key).map(|f| f.value)
}

fn imported() -> Session {
    let mut s = Session::new();
    assert!(s.import_file("scan.stl", &scan()));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    s
}

fn done(s: &mut Session) {
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
}

#[test]
fn an_open_noisy_scan_becomes_a_clean_closed_mesh() {
    let mut s = imported();
    let mesh = id_of(&s, "Mesh.1");
    assert!(s.run("gt_voxel_grid"));
    s.click(mesh, false);
    // A voxel about as large as the triangles is proposed.
    match row(&s, "f_gt_voxel") {
        Some(FieldValue::Length(v)) => assert!((0.5..1.5).contains(&v), "{v}"),
        other => panic!("{other:?}"),
    }
    // The underside, the bore in it and the hole on the top.
    assert_eq!(row(&s, "f_gt_holes_closed"), Some(FieldValue::Count(3)));
    assert_eq!(row(&s, "f_gt_pieces_gone"), Some(FieldValue::Count(1)));
    match row(&s, "f_gt_largest_hole") {
        Some(FieldValue::Reading { value, .. }) => {
            assert!((value - 2.0 * RIM).abs() < 0.3, "{value}")
        }
        other => panic!("{other:?}"),
    }
    // Only small holes: the underside is said and refused.
    length(&mut s, "f_gt_holes", 10.0);
    s.ok();
    assert!(format!("{:?}", s.error).contains("err_gt_holes"));
    length(&mut s, "f_gt_holes", 0.0);
    length(&mut s, "f_gt_voxel", 0.8);
    length(&mut s, "f_gt_smooth", 0.8);
    done(&mut s);
    let grid = id_of(&s, "Voxel Grid.1");

    // Much finer than the voxels: the cells of the surface alone count.
    s.click_empty();
    assert!(s.run("gt_convert_mesh"));
    s.click(grid, false);
    length(&mut s, "f_gt_tolerance", 0.1);
    done(&mut s);
    let clean = id_of(&s, "Mesh Conversion.1");
    let made = crate::implicit::made_of(&s.cx.build, clean).unwrap();
    assert!(made.topology.is_manifold());
    let v = made.volume();
    assert!((v / volume_of_flange() - 1.0).abs() < 0.01, "{v}");
    // The noise of 0.1 mm to each side is gone from the top.
    let top: Vec<f64> = made
        .mesh
        .positions
        .iter()
        .filter(|p| {
            let r = p.truncate().length();
            p.z > 6.0 && r > BORE + 3.0 && r < RIM - 3.0 && p.x < 0.0
        })
        .map(|p| p.z - HIGH)
        .collect();
    let off = (top.iter().map(|d| d * d).sum::<f64>() / top.len() as f64).sqrt();
    assert!(off < 0.03, "{off}");

    // Undo, redo, saved and read again: the grid follows the mesh.
    assert!(s.run("undo"));
    assert!(s.run("undo"));
    assert!(s.run("redo"));
    assert!(s.run("redo"));
    assert_eq!(s.cx.build.errors, vec![]);
    let mut t = Session::new();
    assert!(t.opened(&s.cx.doc.to_json(), None));
    let again = crate::implicit::made_of(&t.cx.build, clean)
        .unwrap()
        .volume();
    assert!((again / v - 1.0).abs() < 1e-6, "{again} {v}");
    // Edited: the values are there.
    s.activate(grid);
    assert_eq!(row(&s, "f_gt_smooth"), Some(FieldValue::Length(0.8)));
    assert_eq!(row(&s, "f_gt_holes_closed"), Some(FieldValue::Count(3)));
}

#[test]
fn a_smoothing_too_wide_and_a_fill_of_a_mesh_say_why() {
    let mut s = imported();
    let mesh = id_of(&s, "Mesh.1");
    assert!(s.run("gt_voxel_grid"));
    s.click(mesh, false);
    length(&mut s, "f_gt_voxel", 1.0);
    length(&mut s, "f_gt_smooth", 4.0);
    s.ok();
    assert!(format!("{:?}", s.error).contains("err_gt_smooth"));
    s.cancel();
    s.click_empty();
    assert!(s.run("gt_shell_field"));
    s.click(mesh, false);
    s.ok();
    assert!(s.error.is_some());
}
