// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of the sketcher: profiles, constraints, changes of a sketch and its analysis.
//! See `docs/DEVELOPING.md` for how the crates of commands fit together.

pub mod animate;
mod arc_chord;
pub mod auto_constrain;
mod biarc;
pub mod cam;
pub mod centered_parallelogram;
mod circle_sides;
pub mod conic;
pub mod connect;
pub mod constraint;
pub mod constraint_dialog;
mod constraint_group;
pub mod corner;
pub mod edit_dimensions;
pub mod element_edit;
pub mod ellipse_ways;
pub mod fix_together;
pub mod formula_curve;
pub mod infinite_line;
pub mod insert_file;
pub mod line_kinds;
mod loose_ends;
pub mod modify;
pub mod other_solutions;
pub mod point_coordinates;
mod points_at;
pub mod points_on_curve;
pub mod profile;
pub mod project_3d;
mod reconnect;
pub mod relimit;
pub mod sketch_analysis;
pub mod sketch_grid;
pub mod sketch_output;
pub mod sketch_pattern;
mod sketch_repair;
pub mod sketch_shapes;
pub mod sketch_status;
pub mod sketch_tools;
mod smooth_join;
pub mod spline;
pub mod spline_edit;
mod surplus;
pub mod text_lines;
pub mod tidy_sizes;
mod tolerance_rows;
pub mod transform;
pub mod tri_tangent;
pub mod trim;
mod trim_many;

pub use constraint::DimensionEdit;
#[allow(unused_imports)] // The shared commands, reached as `crate::commands::...`.
pub use kangal_cmd_base::commands::*;
pub use point_coordinates::PointEdit;
pub use sketch_status::{open_ends, summarize, Summary};

use crate::command::{Command, Cx};

/// A drawing tool of `sketch_shapes` (the factories of `modules/sketch_create.rs`).
pub(crate) fn shape(kind: sketch_shapes::Kind) -> Box<dyn Command> {
    Box::new(sketch_shapes::Clicks::new(kind))
}

/// A tool of `sketch_shapes` whose corners may be round, with the radius
/// used last.
pub(crate) fn rectangle(cx: &Cx, kind: sketch_shapes::Kind) -> Box<dyn Command> {
    Box::new(sketch_shapes::Clicks::rectangle(kind, &cx.memory))
}

/// The definition of the element, or the point of one, that was
/// double-clicked in sketch `id`.
pub fn definition(
    cx: &Cx,
    id: crate::doc::FeatureId,
    at: crate::sketch::Ref,
) -> Option<Box<dyn Command>> {
    if let Some(c) = PointEdit::new(cx, id, at) {
        return Some(Box::new(c));
    }
    if let Some(c) = spline_edit::SplineEdit::new(cx, id, at) {
        return Some(Box::new(c));
    }
    // An end shared by several elements means none of them.
    if at.part != crate::sketch::Part::Curve && at.part != crate::sketch::Part::Center {
        return None;
    }
    Some(Box::new(element_edit::ElementEdit::new(cx, id, at)?))
}

/// The definition of constraint `id` of a sketch: its value and the elements
/// it stands on, or a kept pattern.
pub fn constraint_definition(
    sketch: crate::doc::FeatureId,
    s: &crate::sketch::Sketch,
    id: crate::sketch::ConstraintId,
) -> Option<Box<dyn Command>> {
    let c = s.constraint(id)?;
    if let Some(p) = sketch_pattern::SketchPattern::of(sketch, s, c) {
        return Some(Box::new(p));
    }
    Some(Box::new(DimensionEdit::of(sketch, s, c)?))
}
