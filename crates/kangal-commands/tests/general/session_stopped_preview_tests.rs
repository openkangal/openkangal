// SPDX-License-Identifier: AGPL-3.0-or-later
//! A preview stopped by the user's next action (docs/design/long-operations.md,
//! "Previews"): the dialog keeps the preview it showed, takes values, and
//! nothing of the stopped computation stays.

use crate::command::FieldValue;
use crate::common::plates::v;
use crate::common::products::{pad, rectangle};
use crate::naming::SubRef;
use crate::session::Session;
use kangal_core::progress::{install, Progress};
use std::sync::Arc;

/// Edge Fillet open on an upright edge of a plate, its preview shown.
fn fillet() -> Session {
    let mut s = Session::new();
    pad(&mut s, false, rectangle(v(0.0, 0.0), v(60.0, 40.0)), 8.0);
    let shape = &s.cx.build.shapes[0];
    let upright = (0..shape.solid.edges.len())
        .find(|&e| {
            let e = &shape.solid.edges[e];
            let along = (e.eval(e.t1) - e.eval(e.t0)).normalize_or_zero();
            along.z.abs() > 0.99
        })
        .expect("an upright edge");
    let body = shape.feature;
    assert!(s.run("edge_fillet"));
    s.click_sub(body, SubRef::Edge(upright), false);
    s
}

fn preview(s: &Session) -> String {
    format!("{:?}", s.preview.as_ref().expect("a preview").tris)
}

fn radius(s: &mut Session, r: f64) {
    s.set_field("f_fillet_radius", FieldValue::Length(r));
}

fn stopped(s: &mut Session) {
    let progress = Arc::new(Progress::new());
    progress.cancel();
    let _guard = install(progress);
    s.finish_preview_unless_cancelled();
}

#[test]
fn a_stopped_preview_leaves_nothing_and_is_made_again() {
    let mut direct = fillet();
    radius(&mut direct, 5.0);
    let mut s = fillet();
    let shown = preview(&s);

    s.previews_later = true;
    radius(&mut s, 5.0);
    assert!(s.preview_due());
    stopped(&mut s);
    assert!(s.preview_due(), "still to come");
    assert_eq!(preview(&s), shown, "the one shown stays");

    // The same values again: not taken for computed already.
    s.finish_preview_unless_cancelled();
    assert!(!s.preview_due());
    assert_eq!(preview(&s), preview(&direct));
}

#[test]
fn values_go_in_while_a_preview_is_due_and_ok_uses_the_last_ones() {
    let mut s = fillet();
    let shown = preview(&s);
    s.previews_later = true;
    for r in [5.0, 6.0, 7.0] {
        radius(&mut s, r);
        stopped(&mut s);
        assert!(s.preview_due());
        assert_eq!(preview(&s), shown);
    }
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    let cylinder = s.cx.build.shapes[0].solid.faces.iter().any(|f| {
        matches!(&f.surface, kangal_kernel::surface::Surface::Cylinder(c)
            if (c.radius - 7.0).abs() < 1e-9)
    });
    assert!(cylinder, "a fillet of 7 mm");
}
