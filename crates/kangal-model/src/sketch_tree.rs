// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows under a sketch in the specification tree, one model
//! for the app and MCP: a sketch shows its `AbsoluteAxis` with
//! `Origin`, `HDirection` and `VDirection`, then its geometry, its
//! constraints, and the elements that follow 3D geometry (Use-Edges,
//! from Project / Intersect 3D Elements). Empty groups are left out.

use crate::constrain::constraint_kind_name;
use crate::sketch::{ConstraintId, ElementId, ElementRole, Sketch, SketchEntity};

/// One row under a sketch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SketchNode {
    /// The sketch's own axis system.
    AbsoluteAxis,
    Origin,
    HDirection,
    VDirection,
    /// The group of the sketch's own elements.
    Geometry,
    Element(ElementId),
    /// The group of the constraints.
    Constraints,
    Constraint(ConstraintId),
    /// The group of the elements made from 3D geometry.
    UseEdges,
    UseEdge(ElementId),
}

impl SketchNode {
    /// Is the row a group (it has rows below it)?
    pub fn is_group(&self) -> bool {
        matches!(
            self,
            SketchNode::AbsoluteAxis
                | SketchNode::Geometry
                | SketchNode::Constraints
                | SketchNode::UseEdges
        )
    }
}

/// A row under a sketch: what it is, its depth below the sketch's row (1
/// for the groups) and its name.
#[derive(Clone, Debug, PartialEq)]
pub struct SketchRow {
    pub node: SketchNode,
    pub depth: usize,
    pub name: String,
}

/// The i18n key of an element's kind word (`Line`, `Circle`), as
/// selection boxes name sketch elements.
pub fn element_word(sketch: &Sketch, id: ElementId) -> &'static str {
    match sketch.element(id) {
        Some(e) if e.role == ElementRole::Axis => "name_axis",
        Some(e) => match e.curve {
            SketchEntity::Line { .. } => "name_line",
            SketchEntity::Circle { .. } => "name_circle",
            SketchEntity::Arc { .. } => "name_arc",
            SketchEntity::Point { .. } => "name_point",
            SketchEntity::Spline { .. } => "name_spline",
            SketchEntity::Ellipse { .. } => "name_ellipse",
        },
        None => "name_line",
    }
}

/// The rows under `sketch`, in tree order. Names are in `lang`; the
/// axis words are identifiers and not translated.
pub fn rows(sketch: &Sketch, lang: crate::i18n::Lang) -> Vec<SketchRow> {
    let tr = |k| crate::i18n::tr(lang, k);
    let row = |node, depth, name: String| SketchRow { node, depth, name };
    let mut out = vec![
        row(SketchNode::AbsoluteAxis, 1, "AbsoluteAxis".into()),
        row(SketchNode::Origin, 2, "Origin".into()),
        row(SketchNode::HDirection, 2, "HDirection".into()),
        row(SketchNode::VDirection, 2, "VDirection".into()),
    ];
    let element = |id: ElementId| format!("{}.{}", tr(element_word(sketch, id)), id.0);
    let own: Vec<ElementId> = sketch
        .elements
        .iter()
        .filter(|e| !sketch.is_linked(e.id))
        .map(|e| e.id)
        .collect();
    if !own.is_empty() {
        out.push(row(
            SketchNode::Geometry,
            1,
            tr("tree_sketch_geometry").into(),
        ));
        out.extend(
            own.iter()
                .map(|&id| row(SketchNode::Element(id), 2, element(id))),
        );
    }
    if !sketch.constraints.is_empty() {
        out.push(row(
            SketchNode::Constraints,
            1,
            tr("tree_sketch_constraints").into(),
        ));
        out.extend(sketch.constraints.iter().map(|c| {
            row(
                SketchNode::Constraint(c.id),
                2,
                format!("{}.{}", constraint_kind_name(&c.kind), c.name_number()),
            )
        }));
    }
    let linked: Vec<ElementId> = sketch.links.iter().map(|l| l.element).collect();
    if !linked.is_empty() {
        out.push(row(
            SketchNode::UseEdges,
            1,
            tr("tree_sketch_use_edges").into(),
        ));
        out.extend(
            linked
                .iter()
                .map(|&id| row(SketchNode::UseEdge(id), 2, element(id))),
        );
    }
    out
}
