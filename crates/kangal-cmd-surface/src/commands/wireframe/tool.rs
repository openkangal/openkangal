// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tools that share the dialog, what each needs, and the options of their
//! lists.

use crate::wireframe::Propagation;

/// The most instances Repeat object after OK makes.
pub(super) const MAX_INSTANCES: u32 = 1000;

/// Which wireframe tool a dialog is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Circle,
    Polyline,
    Sphere,
    Cylinder,
    Helix,
    Spline,
    Parallel,
    Intersection,
    Projection,
    Boundary,
    Extract,
    Join,
    Invert,
    Disassemble,
    Translate,
    Rotate,
    Symmetry,
    Scaling,
}

impl Tool {
    pub(super) fn id(self) -> &'static str {
        match self {
            Tool::Circle => "gsd_circle",
            Tool::Polyline => "gsd_polyline",
            Tool::Sphere => "gsd_sphere",
            Tool::Cylinder => "gsd_cylinder",
            Tool::Helix => "gsd_helix",
            Tool::Spline => "gsd_spline",
            Tool::Parallel => "gsd_parallel",
            Tool::Intersection => "gsd_intersection",
            Tool::Projection => "gsd_projection",
            Tool::Boundary => "gsd_boundary",
            Tool::Extract => "gsd_extract",
            Tool::Join => "gsd_join",
            Tool::Invert => "gsd_invert",
            Tool::Disassemble => "gsd_disassemble",
            Tool::Translate => "gsd_translate",
            Tool::Rotate => "gsd_rotate",
            Tool::Symmetry => "gsd_symmetry",
            Tool::Scaling => "gsd_scaling",
        }
    }

    /// The base of the tree name.
    pub(super) fn base(self) -> &'static str {
        match self {
            Tool::Circle => "Circle",
            Tool::Polyline => "Polyline",
            Tool::Sphere => "Sphere",
            Tool::Cylinder => "Cylinder",
            Tool::Helix => "Helix",
            Tool::Spline => "Spline",
            Tool::Parallel => "Parallel",
            Tool::Intersection => "Intersect",
            Tool::Projection => "Project",
            Tool::Boundary => "Boundary",
            Tool::Extract => "Extract",
            Tool::Join => "Join",
            Tool::Invert => "Inverse",
            Tool::Disassemble => "Disassemble",
            // The tree name (Part Design's Translation is `Translate.n`).
            Tool::Translate => "Translat",
            Tool::Rotate => "Rotate",
            Tool::Symmetry => "Symmetry",
            Tool::Scaling => "Scaling",
        }
    }
}

/// What a selection box takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Need {
    /// One point (a vertex, a reference or sketch point, a point result).
    Point,
    /// Points, in the order picked.
    Points,
    /// A plane or a planar face.
    Plane,
    /// A plane or one face, planar or curved (a Parallel Curve's support).
    Support,
    /// A plane or one face, as it was clicked.
    Face,
    /// A curve.
    Curve,
    /// Anything with geometry.
    Element,
    /// A point or a curve (what a circle touches).
    Touched,
    /// Points or curves, several.
    Elements,
    /// Anything with geometry, several (a new Intersection's lists).
    Many,
    /// A direction (a line, an edge, a plane's normal, an axis).
    Direction,
    /// Faces, edges or vertices of one result, several.
    Subs,
    /// A whole surface or curve (a sheet or wire result).
    Shape,
    /// Surfaces or curves, several.
    Shapes,
    /// An axis (a line, a straight edge, a cylinder's axis).
    Axis,
    /// A plane, point or line to mirror in.
    SymmetryElement,
    /// A point or plane to scale from.
    ScalingReference,
    /// An axis system (an Axis System feature, or a part of one standing
    /// for it): the Sphere's.
    AxisSystem,
    /// A Knowledge Law (a Parallel Curve's).
    Law,
    /// A point a transformation measures from (a reference or sketch point,
    /// a vertex): Point to point's ends, Three points' points.
    RefPoint,
    /// A point, line or plane Rotate's Axis and two elements turns from
    /// and to.
    RotationElement,
}

/// A selection box of a dialog: its row key and what it takes.
#[derive(Clone, Copy, Debug)]
pub(super) struct BoxDef {
    pub(super) key: &'static str,
    pub(super) need: Need,
}

pub(super) const CIRCLE_TYPES: &[&str] = &[
    "opt_circle_center_radius",
    "opt_circle_center_point",
    "opt_circle_three_points",
    "opt_circle_two_elements",
    "opt_circle_three_elements",
    "opt_circle_center_element",
];
pub(super) const PROJECT_TYPES: &[&str] = &["opt_project_normal", "opt_project_along"];
/// How a Projection is smoothed (`WireCommand::smoothing`).
pub(super) const PROJECT_SMOOTHING: &[&str] = &[
    "opt_project_sharp",
    "opt_fill_tangent",
    "opt_fill_curvature",
];
/// What an Intersection of a body and a surface gives.
pub(super) const INTERSECT_RESULTS: &[&str] = &["opt_isect_outline", "opt_isect_area"];
/// Parallel Curve's Parallel mode (in list order).
pub(super) const SPLINE_INSERT: &[&str] = &[
    "opt_spline_at_end",
    "opt_spline_after",
    "opt_spline_replace",
];
pub(super) const PARALLEL_CORNERS: &[&str] = &["opt_parallel_round", "opt_parallel_sharp"];
pub(super) const PARALLEL_MODES: &[&str] = &["opt_parallel_euclidean", "opt_parallel_geodesic"];
pub(super) const BOUNDARY_PROPAGATION: &[&str] = &[
    "opt_prop_complete",
    "opt_prop_point",
    "opt_prop_tangent",
    "opt_prop_none",
];
/// In list order; Curvature continuity is not offered.
pub(super) const EXTRACT_PROPAGATION: &[&str] =
    &["opt_prop_point", "opt_prop_tangent", "opt_prop_none"];
pub(super) const DISASSEMBLE_MODES: &[&str] = &["opt_all_cells", "opt_domains_only"];

/// How a pick changes an element list (list editing): standard
/// (a new element is added, a listed one taken out), Add Mode (only
/// added) or Remove Mode (only taken out).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ListMode {
    Standard = 0,
    Add = 1,
    Remove = 2,
}

pub(super) const LIST_MODES: &[&str] = &["opt_list_standard", "opt_list_add", "opt_list_remove"];

pub(super) fn boundary_choice(p: Propagation) -> usize {
    match p {
        Propagation::Complete => 0,
        Propagation::Point => 1,
        Propagation::Tangent => 2,
        Propagation::None => 3,
    }
}

pub(super) fn extract_choice(p: Propagation) -> usize {
    match p {
        Propagation::Point => 0,
        Propagation::Tangent => 1,
        Propagation::None | Propagation::Complete => 2,
    }
}
