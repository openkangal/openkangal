// SPDX-License-Identifier: AGPL-3.0-or-later
//! Voxel Grid (docs/design/voxel-grid.md), driven like a user: a plate is
//! sampled, shelled from its grid, kept in the part, saved and read again;
//! and a fill whose wall follows a kept field.

use crate::command::FieldValue;
use crate::common::plates::{id_of, plate};
use crate::doc::{FeatureId, FeatureKind};
use crate::implicit::{voxel, Generator, ImplicitBody, StoredGrid, Tpms};
use crate::session::Session;
use glam::DVec3;

fn implicit(s: &Session, id: FeatureId) -> &ImplicitBody {
    match s.cx.doc.feature(id).map(|f| &f.kind) {
        Some(FeatureKind::Implicit(x)) => x,
        _ => panic!("not an implicit body"),
    }
}

fn volume(s: &Session, id: FeatureId) -> f64 {
    crate::implicit::made_of(&s.cx.build, id).unwrap().volume()
}

fn length(s: &mut Session, key: &str, value: f64) {
    s.set_field(key, FieldValue::Length(value));
}

fn done(s: &mut Session) {
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
}

/// Voxel Grid of `body` through its dialog, with voxels of half a mm.
fn sample(s: &mut Session, body: FeatureId, keep: bool) {
    s.click_empty();
    assert!(s.run("gt_voxel_grid"));
    s.click(body, false);
    length(s, "f_gt_voxel", 0.5);
    s.set_field("f_gt_keep_grid", FieldValue::Bool(keep));
    done(s);
}

/// Shell Field of `body` with a wall of `thickness`, up to its OK.
fn shell(s: &mut Session, body: FeatureId, thickness: f64) {
    s.click_empty();
    assert!(s.run("gt_shell_field"));
    s.click(body, false);
    length(s, "f_gt_thickness", thickness);
}

#[test]
fn a_plate_is_sampled_shelled_and_kept() {
    let mut s = plate();
    let body = id_of(&s, "PartBody");
    let solid = 40.0 * 20.0 * 10.0;
    sample(&mut s, body, false);
    let live = id_of(&s, "Voxel Grid.1");
    assert_eq!(implicit(&s, live).generator, Generator::VoxelGrid);
    let v = volume(&s, live);
    assert!((v / solid - 1.0).abs() < 0.02, "{v} for {solid}");

    // Kept: the numbers are in the part, the plate is no input any more.
    sample(&mut s, body, true);
    let kept = id_of(&s, "Voxel Grid.2");
    assert_eq!(implicit(&s, kept).grids.len(), 1);
    assert!(implicit(&s, kept).inputs.is_empty());
    let same = volume(&s, kept);
    assert!((same / v - 1.0).abs() < 1e-3, "{same} for {v}");
    let mut t = Session::new();
    assert!(t.opened(&s.cx.doc.to_json(), None));
    assert_eq!(implicit(&t, kept), implicit(&s, kept));
    assert!((volume(&t, kept) / same - 1.0).abs() < 1e-9);

    // The usual band is four voxels, 2 mm: a wall of 1.5 mm fits, one of
    // 3 mm is refused by name.
    shell(&mut s, kept, 1.5);
    done(&mut s);
    let wall = solid - 37.0 * 17.0 * 7.0;
    let v = volume(&s, id_of(&s, "Shell Field.1"));
    assert!((v / wall - 1.0).abs() < 0.04, "{v} for {wall}");
    shell(&mut s, kept, 3.0);
    s.ok();
    let said = format!("{:?}", s.error);
    assert!(said.contains("err_gt_band"), "{said}");
}

#[test]
fn a_wall_follows_a_kept_field() {
    let mut s = plate();
    let body = id_of(&s, "PartBody");
    let half = DVec3::splat(50.0);
    let frame = voxel::Frame::around(-half, half, 2.0, 0).unwrap();
    let volume_with = |s: &mut Session, size: f32, most: f64| {
        let sizes = voxel::Dense::filled(frame, size).unwrap();
        let mut fill = ImplicitBody::tpms_fill(Tpms::Gyroid, Some(body), 8.0, 1.0, 0.0);
        fill.size_by_field(StoredGrid::field(&sizes).unwrap(), most, None);
        fill.cell = 0.5;
        let id = s.cx.doc.add("TPMS Fill", FeatureKind::Implicit(fill));
        s.rebuild();
        volume(s, id)
    };
    let thin = volume_with(&mut s, 0.2, 3.0); // held at the wall of 1 mm
    let own = volume_with(&mut s, 1.0, 3.0);
    let thick = volume_with(&mut s, 2.0, 3.0);
    let held = volume_with(&mut s, 9.0, 2.0);
    assert!((thin / own - 1.0).abs() < 1e-3, "{thin} {own}");
    assert!(thick > 1.7 * own && thick < 2.1 * own, "{thick} {own}");
    assert!((held / thick - 1.0).abs() < 1e-3, "{held} {thick}");
}
