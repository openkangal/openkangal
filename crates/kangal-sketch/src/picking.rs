// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is picked: an item of the selection, and what a selection box holds.

use crate::naming::{FaceName, SubName, SubRef};
use crate::refs::{FeatureId, FrameRef};
use crate::sketch::{ConstraintId, ElementId, Ref};

/// Something that can be selected.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SelItem {
    Feature(FeatureId),
    /// A face, edge or vertex of a feature's result, by topological name.
    Sub {
        feature: FeatureId,
        name: SubName,
    },
    /// An element of a sketch (the whole curve).
    Element {
        sketch: FeatureId,
        id: ElementId,
    },
    /// A point of a sketch element: a line end or a circle centre.
    Point {
        sketch: FeatureId,
        at: Ref,
    },
    /// A constraint of a sketch (its symbol in the view).
    Constraint {
        sketch: FeatureId,
        id: ConstraintId,
    },
    /// A part of an axis system (its origin, an axis, a plane), or an arrow
    /// of the part origin (features.md §18).
    Frame(FrameRef),
}

/// What a selection box of a dialog holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    Feature(FeatureId),
    /// A face, edge or vertex of a feature's solid, by index into it.
    Sub(FeatureId, SubRef),
    /// A curve or point of the sketch being edited, or its origin or axes.
    Sketch(Ref),
    /// A face of a solid, by topological name (an up-to limit).
    Face(FaceName),
    /// The same of one body of an analysed product: copies of a part have
    /// faces of the same name.
    FaceOn(FeatureId, FaceName),
    /// An element of a sketch that is not being edited (an axis line).
    Element(FeatureId, ElementId),
    /// A box that takes several objects holds this many (more than one;
    /// one is shown as itself).
    Several(usize),
    /// A point in space, mm (a hole's position).
    Point(glam::DVec3),
    /// A part of an axis system, or an arrow of the part origin.
    Frame(FrameRef),
}
