// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mirrored Layup (docs/design/composites.md, "A mirrored layup").

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::layup::{resolve, Laid};
use crate::session::Session;
use crate::steps::*;
use glam::DVec3;

/// A sheet from x = 10 to 210, 100 high in z, with `[45/0/-30]` on it; 0
/// degrees along x.
fn first(s: &mut Session) -> FeatureId {
    let line = run_of_lines(&[v(10.0, 0.0), v(210.0, 0.0)]);
    let wide = wall(s, "xy plane", &line, 100.0);
    assert!(s.run("cmp_layup"));
    s.click(wide, false);
    let along = id_of(s, "yz plane");
    s.click(along, false);
    s.set_field_text("f_layup_laminate", "[45/0/-30]");
    ok(s)
}

fn laid(s: &Session, id: FeatureId) -> Laid {
    let FeatureKind::Layup(def) = &s.cx.doc.feature(id).unwrap().kind else {
        panic!("no layup");
    };
    let body_of = |f: FeatureId| s.cx.build.body(s.cx.build.home(f));
    resolve(&s.cx.doc, &s.cx.build, def, id, &body_of).unwrap()
}

fn volume(s: &Session, id: FeatureId) -> f64 {
    let solid = &s.cx.build.shape(id).expect("a result").solid;
    kangal_kernel::tess::tessellate(solid).volume()
}

fn angles(s: &Session, id: FeatureId) -> Vec<f64> {
    laid(s, id).plies.iter().map(|p| p.layer.angle).collect()
}

/// The mass in the ply book, as it is written there.
fn cloth(s: &mut Session, id: FeatureId) -> Vec<String> {
    s.click_empty();
    s.click(id, false);
    assert!(s.run("cmp_ply_book"));
    let rows = s.list_rows("f_cmp_book");
    let cell = |k: usize, r: &crate::command::ListRow| {
        let text = r.text.clone().unwrap_or_default();
        text.split('\t').nth(k).unwrap_or_default().to_owned()
    };
    let out = rows.iter().map(|r| cell(3, r) + " " + &cell(4, r));
    let out = out.collect();
    s.cancel();
    s.click_empty();
    out
}

#[test]
fn the_other_half_follows_the_first() {
    let mut s = Session::new();
    let own = first(&mut s);
    assert!(s.run("insert_body"));
    assert!(s.run("cmp_layup_mirror"));
    // The only layup is taken; the plane is still wanted.
    refused(&mut s, "err_layup_mirror_plane");
    let plane = id_of(&s, "yz plane");
    s.click(plane, false);
    let other = ok(&mut s);
    assert_eq!(angles(&s, other), [-45.0, 0.0, 30.0]);
    assert!((volume(&s, other) - volume(&s, own)).abs() < 1e-3);

    // Every fibre is the picture of the first one's, on the picture of its
    // place, and the plies are laid the picture of the way.
    let picture = |p: DVec3| DVec3::new(-p.x, p.y, p.z);
    let (a, b) = (laid(&s, own), laid(&s, other));
    let here = a.skin.at(DVec3::new(60.0, 0.0, 30.0), None);
    let there = b.skin.at(DVec3::new(-60.0, 0.0, 30.0), None);
    assert!(there.normal.distance(picture(here.normal)) < 1e-9);
    for (p, q) in a.plies.iter().zip(&b.plies) {
        let one = a.rosette.direction(&here, p.layer.angle).unwrap();
        let two = b.rosette.direction(&there, q.layer.angle).unwrap();
        assert!(two.distance(picture(one)) < 1e-9);
        assert!(q.area.contains(there.point, there.normal));
    }
    let (one, two) = (cloth(&mut s, own), cloth(&mut s, other));
    assert_eq!(one.len(), 3);
    assert_eq!(one, two);

    // A picture is not mirrored again.
    s.click(other, false);
    assert!(s.run("cmp_layup_mirror"));
    refused(&mut s, "err_layup_mirror_none");
    s.cancel();
    s.click_empty();

    let again = round_trip(&mut s, other);
    assert_eq!(angles(&again, other), [-45.0, 0.0, 30.0]);

    // A change of the first one goes over.
    s.activate(own);
    s.set_field_text("f_layup_laminate", "[20_2/90]");
    ok(&mut s);
    assert_eq!(angles(&s, other), [-20.0, -20.0, -90.0]);

    // Its own dialog opens again; without a solid the body is empty.
    s.activate(other);
    s.set_field("f_layup_solid", FieldValue::Bool(false));
    ok(&mut s);
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(angles(&s, other).len(), 3);
}
