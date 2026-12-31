// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts of a view by name, and the places where a click picks them.

use super::*;
use crate::drawing_dim::pick_vertex;
use serde_json::json;

/// A sheet with one view at (100, 100), half size, holding `edges`.
fn sheet(edges: serde_json::Value) -> DrawingSheet {
    let mut sheet = DrawingSheet::new(1, "Sheet.1".into());
    let view = json!({
        "id": 2,
        "name": "Front view",
        "kind": "Front",
        "frame": {"origin": [0.0, 0.0, 0.0], "x": [1.0, 0.0, 0.0], "y": [0.0, 1.0, 0.0]},
        "scale": 0.5,
        "position": [100.0, 100.0],
        "cache": {
            "edges": edges,
            "marks": [{
                "kind": "Axis",
                "lines": [{"Line": {"a": [0.0, 20.0], "b": [80.0, 20.0]}}],
                "center": [40.0, 20.0],
                "radius": 5.0,
            }],
        },
    });
    sheet.views.push(serde_json::from_value(view).unwrap());
    sheet
}

fn line(a: [f64; 2], b: [f64; 2], edge: usize) -> serde_json::Value {
    json!({"prim": {"Line": {"a": a, "b": b}}, "source": [0, edge]})
}

fn place(sheet: &DrawingSheet, name: &str) -> Result<Place, NoPlace> {
    place_of(sheet, &sheet.views[0], PartName::parse(name).unwrap())
}

#[test]
fn names_are_read_as_they_are_written() {
    for text in [
        "Edge.1",
        "Thread.12",
        "Axis.3.center",
        "Edge.4.middle",
        "Edge.1.top",
    ] {
        assert_eq!(PartName::parse(text).unwrap().to_string(), text);
    }
    assert_eq!(
        PartName::parse("edge.2.START").unwrap().to_string(),
        "Edge.2.start"
    );
    for wrong in [
        "Edge",
        "Edge.0",
        "Edge.x",
        "Face.1",
        "Edge.1.corner",
        "Edge.1.end.2",
    ] {
        assert_eq!(PartName::parse(wrong), None, "{wrong}");
    }
}

#[test]
fn a_whole_line_is_clicked_at_its_middle_and_a_point_where_it_lies() {
    let s = sheet(json!([line([0.0, 0.0], [80.0, 0.0], 7)]));
    let whole = place(&s, "Edge.1").unwrap();
    assert_eq!(whole.at, DVec2::new(120.0, 100.0));
    assert!(!whole.near_vertex);
    assert_eq!(
        place(&s, "Edge.1.end").unwrap().at,
        DVec2::new(140.0, 100.0)
    );
    // Only what is round has a centre and sides.
    assert_eq!(place(&s, "Edge.1.center"), Err(NoPlace::NoSuchPoint));
    assert_eq!(place(&s, "Edge.1.top"), Err(NoPlace::NoSuchPoint));
    assert_eq!(place(&s, "Edge.2"), Err(NoPlace::Unknown));
}

/// A click keeps clear of the edges that cross and the points that lie on
/// the line: the tools would take those.
#[test]
fn the_place_avoids_what_else_a_click_would_pick() {
    let s = sheet(json!([
        line([40.0, -30.0], [40.0, 0.0], 1),
        line([0.0, 0.0], [80.0, 0.0], 2),
    ]));
    let p = place(&s, "Edge.2").unwrap();
    let v = &s.views[0];
    assert!(!p.near_vertex);
    let q = v.from_sheet(p.at);
    assert!(pick_vertex(v, q, VERTEX_TOLERANCE / v.scale).is_none());
    assert_eq!(pick_edge(v, q, 3.0).unwrap().0.edge, [0, 2]);
}

#[test]
fn what_no_click_picks_says_why() {
    let short = line([0.0, 0.0], [1.0, 0.0], 1);
    let over = line([10.0, 10.0], [70.0, 10.0], 2);
    let under = line([20.0, 10.0], [60.0, 10.0], 3);
    let loose = json!({"prim": {"Line": {"a": [0.0, 50.0], "b": [80.0, 50.0]}}});
    let s = sheet(json!([short, over, under, loose]));
    assert!(place(&s, "Edge.1").unwrap().near_vertex);
    assert_eq!(place(&s, "Edge.3"), Err(NoPlace::Covered));
    assert_eq!(place(&s, "Edge.4"), Err(NoPlace::NoModelEdge));
    assert_eq!(place(&s, "Axis.1"), Err(NoPlace::OnlyDrawn));
    assert_eq!(
        place(&s, "Axis.1.center").unwrap().at,
        DVec2::new(120.0, 110.0)
    );
}

/// What a dimension refers to has the name that a click on it had.
#[test]
fn a_reference_says_which_part_it_is() {
    let s = sheet(json!([
        line([0.0, 0.0], [30.0, 0.0], 4),
        line([50.0, 0.0], [80.0, 0.0], 4),
    ]));
    let v = &s.views[0];
    let mut r: GeomRef = serde_json::from_value(json!({
        "edge": [0, 4],
        "last": {"Line": {"a": [50.0, 0.0], "b": [80.0, 0.0]}},
    }))
    .unwrap();
    assert_eq!(v.part_of(&r).unwrap().to_string(), "Edge.2");
    r.last = v.cache.edges[0].prim.clone();
    r.point = Some(RefPoint::End);
    assert_eq!(v.part_of(&r).unwrap().to_string(), "Edge.1.end");
    r.edge = [0, 5];
    assert_eq!(v.part_of(&r), None);
}

#[test]
fn a_circle_has_a_centre_and_an_arc_its_ends() {
    let arc = CachedPrim::Arc {
        center: [0.0, 0.0],
        radius: 10.0,
        start: 0.0,
        end: std::f64::consts::PI,
    };
    let end = point_of(&arc, RefPoint::End).unwrap();
    assert!(end.distance(DVec2::new(-10.0, 0.0)) < 1e-12);
    let middle = point_of(&arc, RefPoint::Mid).unwrap();
    assert!(middle.distance(DVec2::new(0.0, 10.0)) < 1e-12);
    let circle = CachedPrim::Circle {
        center: [3.0, 4.0],
        radius: 5.0,
    };
    assert_eq!(point_of(&circle, RefPoint::Start), None);
    assert_eq!(
        point_of(&circle, RefPoint::Center),
        Some(DVec2::new(3.0, 4.0))
    );
}
