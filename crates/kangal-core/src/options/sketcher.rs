// SPDX-License-Identifier: AGPL-3.0-or-later
//! Settings of the Sketcher beside the grid and the constraints: the colours
//! of the diagnosis, the shaded plane, what a drag takes along, and what is
//! said on leaving a sketch that can still move (docs/design/options.md).

use super::row::{Row, RowKind, RowValue};
use super::table::SKETCHER;
use super::Options;
use crate::constrain::ElementStatus;
use crate::sketch::{ElementId, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;

/// The elements are coloured by how far they are defined.
pub static DIAGNOSIS: Row = Row::new(
    "o_sk_diagnosis",
    "sketch_diagnosis",
    &SKETCHER,
    "og_sk_colours",
    RowKind::Flag(true),
);

const fn colour(key: &'static str, stored: &'static str, rgb: [u8; 3]) -> Row {
    Row::new(
        key,
        stored,
        &SKETCHER,
        "og_sk_colours",
        RowKind::Colour(rgb),
    )
}

/// Fully defined elements, and the constraints themselves.
pub static DEFINED: Row = colour("o_sk_defined", "sketch_defined_color", [90, 200, 120]);
pub static OVER: Row = colour("o_sk_over", "sketch_over_color", [190, 110, 230]);
pub static CONFLICT: Row = colour("o_sk_conflict", "sketch_conflict_color", [240, 80, 80]);
/// What a solve that failed could not change.
pub static UNCHANGED: Row = colour("o_sk_unchanged", "sketch_unchanged_color", [170, 110, 60]);

/// A point being placed lines up with the points and runs of the sketch.
pub static LINE_UP: Row = Row::new(
    "o_sk_line_up",
    "sketch_line_up",
    &SKETCHER,
    "og_grid",
    RowKind::Flag(false),
);

/// The plane of the sketch is shaded round its geometry.
pub static SHADED_PLANE: Row = Row::new(
    "o_sk_shaded",
    "sketch_shaded_plane",
    &SKETCHER,
    "og_opening",
    RowKind::Flag(false),
);

/// What moves when geometry is dragged.
pub static DRAGGING: Row = Row::new(
    "o_sk_drag",
    "sketch_dragging",
    &SKETCHER,
    "og_editing",
    RowKind::Choice {
        names: &["least", "together", "off"],
        labels: &["opt_drag_least", "opt_drag_together", "opt_drag_off"],
        default: 0,
    },
);

/// What is said on leaving a sketch that can still move.
pub static LEAVING_FREE: Row = Row::new(
    "o_sk_free",
    "sketch_leaving_free",
    &SKETCHER,
    "og_constraints",
    RowKind::Choice {
        names: &["nothing", "note", "message"],
        labels: &["opt_free_nothing", "opt_free_note", "opt_free_message"],
        default: 0,
    },
);

/// The colour of a colour row.
pub fn rgb(o: &Options, row: &Row) -> [u8; 3] {
    match o.value(row) {
        RowValue::Colour(rgb) => rgb,
        _ => [255; 3],
    }
}

/// The colour an element of this state is drawn in; `None`: that of free
/// geometry.
pub fn status_colour(o: &Options, status: Option<ElementStatus>) -> Option<[u8; 3]> {
    let row = match status? {
        ElementStatus::Under => return None,
        ElementStatus::Iso => &DEFINED,
        ElementStatus::Over => &OVER,
        ElementStatus::NotChanged => &UNCHANGED,
        ElementStatus::Inconsistent => &CONFLICT,
    };
    o.flag(&DIAGNOSIS).then(|| rgb(o, row))
}

/// The points that place an element.
fn points(id: ElementId, curve: &SketchEntity) -> Vec<(Ref, DVec2)> {
    match curve {
        SketchEntity::Spline { points, closed, .. } => {
            crate::spline::point_refs(id, points, *closed)
        }
        SketchEntity::Point { p } => vec![(Ref::start(id), *p)],
        SketchEntity::Circle { center, .. } | SketchEntity::Ellipse { center, .. } => {
            let mut out = vec![(Ref::center(id), *center)];
            out.extend(ends(id, curve));
            out
        }
        SketchEntity::Arc { center, .. } => {
            let mut out = vec![(Ref::center(id), *center)];
            out.extend(ends(id, curve));
            out
        }
        SketchEntity::Line { .. } => ends(id, curve),
    }
}

fn ends(id: ElementId, curve: &SketchEntity) -> Vec<(Ref, DVec2)> {
    crate::geom2::ends(curve).map_or_else(Vec::new, |(a, b)| {
        vec![(Ref::start(id), a), (Ref::end(id), b)]
    })
}

/// Everything that hangs together with `id` end to end, as points and their
/// offsets from `grab`. Elements that follow the solid stay out.
pub fn together(sketch: &Sketch, id: ElementId, grab: DVec2) -> Vec<(Ref, DVec2)> {
    let near = 1.0e-6;
    let own = |e: &crate::sketch::Element| {
        let of = points(e.id, &e.curve);
        let ends = of.iter().filter(|(r, _)| r.part != Part::Center);
        let ends: Vec<DVec2> = ends.map(|(_, p)| *p).collect();
        (e.id, of, ends)
    };
    let mut left: Vec<_> = sketch
        .elements
        .iter()
        .filter(|e| !sketch.is_linked(e.id))
        .map(own)
        .collect();
    let mut out = Vec::new();
    let mut open: Vec<DVec2> = Vec::new();
    while let Some(i) = left.iter().position(|(e, _, ends)| {
        let touches = |p: &DVec2| open.iter().any(|q| p.distance(*q) < near);
        *e == id || ends.iter().any(touches)
    }) {
        let (_, of, ends) = left.swap_remove(i);
        out.extend(of.into_iter().map(|(r, p)| (r, p - grab)));
        open.extend(ends);
    }
    out
}

/// The settings of this file.
pub static ROWS: &[Row] = &[
    LINE_UP,
    SHADED_PLANE,
    DIAGNOSIS,
    DEFINED,
    OVER,
    CONFLICT,
    UNCHANGED,
    DRAGGING,
    LEAVING_FREE,
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sketch::Support;

    #[test]
    fn a_chain_is_taken_along_and_the_rest_left() {
        let mut s = Sketch::new(Support::Plane(crate::doc::FeatureId(1)));
        let v = DVec2::new;
        let mut line = |a, b| s.add(SketchEntity::Line { a, b });
        let first = line(v(0.0, 0.0), v(10.0, 0.0));
        line(v(20.0, 5.0), v(30.0, 5.0));
        line(v(10.0, 0.0), v(10.0, 8.0));
        s.add(SketchEntity::Circle {
            center: v(10.0, 8.0),
            radius: 2.0,
        });
        let moved = together(&s, first, v(5.0, 0.0));
        assert_eq!(moved.len(), 4, "{moved:?}");
        assert!(moved.iter().all(|(r, _)| r.element().is_some()));
    }

    /// Unasked, a drag moves what it did, leaving says nothing and the
    /// plane is not shaded.
    #[test]
    fn the_defaults_change_nothing() {
        let o = Options::default();
        assert_eq!((o.choice(&DRAGGING), o.choice(&LEAVING_FREE)), (0, 0));
        assert!(!o.flag(&SHADED_PLANE) && o.flag(&DIAGNOSIS));
        let colours = [&DEFINED, &OVER, &CONFLICT, &UNCHANGED].map(|r| rgb(&o, r));
        let before = [
            [90, 200, 120],
            [190, 110, 230],
            [240, 80, 80],
            [170, 110, 60],
        ];
        assert_eq!(colours, before);
    }

    #[test]
    fn a_state_has_its_colour_unless_the_diagnosis_is_off() {
        let mut o = Options::default();
        let iso = Some(ElementStatus::Iso);
        assert_eq!(status_colour(&o, iso), Some([90, 200, 120]));
        assert_eq!(status_colour(&o, Some(ElementStatus::Under)), None);
        o.set(&DEFINED, &RowValue::Colour([1, 2, 3])).unwrap();
        assert_eq!(status_colour(&o, iso), Some([1, 2, 3]));
        o.set(&DIAGNOSIS, &RowValue::Flag(false)).unwrap();
        assert_eq!(status_colour(&o, iso), None);
    }
}
