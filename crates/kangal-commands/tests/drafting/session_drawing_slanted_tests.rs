// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dimensions in views that look at the part aslant (docs/design/drafting.md,
//! "Slanted views"): what would be wrong is refused with the reason, what is
//! true from any side is not, and what an older drawing has is named.

use super::drawn_parts::*;
use crate::command::SelItem;
use crate::drawing::{self, CachedPrim, View};
use crate::drawing_dim::{self as dd, DimKind, DimOrientation, Dimension, GeomRef};
use crate::drawing_source::KeptView;
use crate::drawing_true;
use crate::drawing_view as dv;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use std::sync::Arc;

const REFUSED: Option<&str> = Some(drawing_true::REFUSED);

/// The front view of the part and an isometric one made from it.
fn front_and_isometric(ws: &mut Workspace) -> (u64, u64) {
    let front = front(ws, 2, "1:1");
    run_on(ws, "drw_isometric_view", front);
    ok(ws);
    (front, last_view(ws).id)
}

fn edges_of(v: &View) -> Vec<GeomRef> {
    let of = |e| dd::reference_to(v, e);
    v.cache.edges.iter().filter_map(of).collect()
}

fn length(r: &GeomRef) -> f64 {
    r.line().map_or(0.0, |(a, b)| a.distance(b))
}

/// Runs `tool`, clicks the middles of the first `n` lines of `v` that `wanted`
/// takes, and says why it was refused.
fn clicked(
    ws: &mut Workspace,
    tool: &str,
    v: &View,
    n: usize,
    wanted: impl Fn(&GeomRef) -> bool,
) -> Option<&'static str> {
    ws.click_empty();
    assert!(ws.run(tool), "{tool}");
    for r in edges_of(v).iter().filter(|r| wanted(r)).take(n) {
        let (a, b) = r.line().unwrap();
        ws.drawing_point(v.to_sheet(a.lerp(b, 0.4)));
    }
    ws.error
}

fn block_100(s: &mut crate::session::Session) {
    block(s, 100.0, 100.0, 100.0);
}

#[test]
fn a_length_in_an_isometric_view_is_refused() {
    let mut ws = drawing_of(block_100);
    let (front, iso) = front_and_isometric(&mut ws);
    let v = view(&ws, iso);
    // What the tool would have written: 100 is 81.65 long on this paper.
    let edges = edges_of(&v);
    assert_eq!(edges.len(), 9, "{edges:?}");
    let drawn = 100.0 * (2f64 / 3.0).sqrt();
    for r in &edges {
        assert!((length(r) - drawn).abs() < 1e-6, "{}", length(r));
    }
    for tool in [
        "drw_dimension",
        "drw_dim_chained",
        "drw_dim_cumulated",
        "drw_dim_stacked",
        "drw_dim_angle",
        "drw_dim_chamfer",
        "drw_dim_slope",
    ] {
        assert_eq!(clicked(&mut ws, tool, &v, 1, |_| true), REFUSED, "{tool}");
        ws.cancel();
    }
    assert!(view(&ws, iso).dimensions.is_empty());

    // The tool goes on: the same edge is true in the front view.
    assert_eq!(clicked(&mut ws, "drw_dimension", &v, 1, |_| true), REFUSED);
    click(&mut ws, front, DVec3::new(40.0, 0.0, 0.0));
    ok(&mut ws);
    assert_eq!(view(&ws, front).dimensions[0].label(), "100");

    // Coordinates are measured the same way.
    let corner = v.to_sheet(edges[0].line().unwrap().0);
    for tool in ["drw_coord_dim", "drw_point_table"] {
        ws.click_empty();
        assert!(ws.run(tool));
        ws.drawing_point(corner);
        assert_eq!(ws.error, REFUSED, "{tool}");
        ws.cancel();
    }
    // A detail of the view is as slanted as the view.
    let d = ws.cx.doc.drawing().unwrap();
    let mut detail = v.clone();
    detail.kind = drawing::ViewKind::Detail {
        parent: iso,
        center: [0.0; 2],
        radius: 10.0,
        half: None,
        outline: Vec::new(),
        pin: None,
    };
    assert!(drawing_true::slanted(d, &detail, &ws.cx.drawing));
    detail.kind = drawing::ViewKind::Projection {
        parent: front,
        direction: drawing::Direction::Left,
    };
    assert!(!drawing_true::slanted(d, &detail, &ws.cx.drawing));
}

#[test]
fn a_typed_value_goes_in_an_isometric_view() {
    let mut ws = drawing_of(block_100);
    let (_, iso) = front_and_isometric(&mut ws);
    let v = view(&ws, iso);
    ws.click_empty();
    assert!(ws.run("drw_dimension"));
    ws.set_field_text("f_drw_dim_value", "100");
    let (a, b) = edges_of(&v)[0].line().unwrap();
    ws.drawing_point(v.to_sheet(a.lerp(b, 0.4)));
    ok(&mut ws);
    assert_eq!(view(&ws, iso).dimensions[0].label(), "100");
    let row = ws.drawing_tree().into_iter().find(|r| r.item.0 == iso);
    assert_eq!(row.unwrap().problem, None);
}

#[test]
fn a_cylinder_shows_its_true_diameter_from_any_side() {
    let mut ws = drawing_of(stepped_shaft);
    let (_, iso) = front_and_isometric(&mut ws);
    let v = view(&ws, iso);
    let outline = |r: &GeomRef| drawing_true::outline_of(r).is_some() && length(r) > 100.0;
    assert_eq!(clicked(&mut ws, "drw_dim_diameter", &v, 1, outline), None);
    ok(&mut ws);
    let made = view(&ws, iso).dimensions[0].clone();
    assert!((made.measured().unwrap() - 30.0).abs() < 1e-6, "{made:?}");
    // Both sides clicked one by one with the general tool.
    assert_eq!(clicked(&mut ws, "drw_dimension", &v, 1, outline), None);
    ws.ok();
    assert_eq!(ws.error, REFUSED, "one side alone is a length");
    ws.cancel();
    assert_eq!(view(&ws, iso).dimensions.len(), 1);
}

#[test]
fn numbers_of_an_older_drawing_are_named_not_changed() {
    let mut ws = drawing_of(block_100);
    let (front, iso) = front_and_isometric(&mut ws);
    let v = view(&ws, iso);
    let kind = DimKind::Linear {
        orientation: DimOrientation::Aligned,
    };
    let edge = edges_of(&v)[0].clone();
    let d = ws.cx.doc.drawing_mut().unwrap();
    let id = d.take_id();
    let old = Dimension::new(id, kind, vec![edge], DVec2::ZERO);
    d.view_mut(iso).unwrap().dimensions.push(old);
    let problem = |ws: &Workspace, id: u64| {
        let row = ws.drawing_tree().into_iter().find(|r| r.item.0 == id);
        row.unwrap().problem
    };
    // The part has not changed: Update is there for a view that is selected.
    ws.cx.selection = vec![SelItem::Feature(drawing::item(iso))];
    assert!(ws.run("update"));
    assert_eq!(view(&ws, iso).dimensions[0].label(), "81.65");
    let said = problem(&ws, iso).unwrap();
    assert!(
        said.starts_with("1 dimension") && said.contains("not true"),
        "{said}"
    );
    assert_eq!(problem(&ws, front), None);

    // Re-route finds no true edge in that view either.
    let (a, b) = edges_of(&v)[1].line().unwrap();
    ws.click_empty();
    assert!(ws.run("drw_dim_reroute"));
    ws.click(drawing::item(id), false);
    ws.drawing_point(v.to_sheet(a.lerp(b, 0.4)));
    assert_eq!(ws.error, REFUSED);
    ws.cancel();
    assert_eq!(view(&ws, iso).dimensions[0].label(), "81.65");
}

/// A front view on a plane that was picked is meant so; one made like a view
/// kept from the 3D window may look from anywhere.
#[test]
fn a_front_view_like_a_kept_one_may_be_slanted() {
    let mut ws = drawing_of(block_100);
    let id = front(&mut ws, 2, "1:1");
    let mut v = view(&ws, id);
    let mut sources = ws.cx.drawing.clone();
    let source = v.source.clone().unwrap();
    let mut look_as = |v: &mut View, x: DVec3, y: DVec3, kept: bool| {
        v.frame = drawing::Frame::of(&kangal_kernel::hlr::ViewFrame {
            origin: DVec3::ZERO,
            x,
            y,
        });
        let axes = kept.then_some([x, y]);
        let name = "Kept".to_string();
        sources.resolved.get_mut(&source).unwrap().views = Arc::new(vec![KeptView { name, axes }]);
        drawing_true::slanted(ws.cx.doc.drawing().unwrap(), v, &sources)
    };
    let iso = dv::isometric_frame(&dv::model_front(DVec3::ZERO));
    assert!(look_as(&mut v, iso.x, iso.y, true));
    assert!(!look_as(&mut v, iso.x, iso.y, false));
    assert!(!look_as(&mut v, DVec3::X, DVec3::Z, true));
    // Turned on the paper it still looks square at the front.
    let turned = (DVec3::X + DVec3::Z).normalize();
    assert!(!look_as(
        &mut v,
        turned,
        (DVec3::Z - DVec3::X).normalize(),
        true
    ));
    assert!(matches!(edges_of(&v)[0].last, CachedPrim::Line { .. }));
}
