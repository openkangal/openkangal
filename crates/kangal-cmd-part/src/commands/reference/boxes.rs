// SPDX-License-Identifier: AGPL-3.0-or-later
//! The selection boxes of each type of point, line, plane and axis system.

use super::Kind;
use crate::command::SelFilter;

/// One selection box of a type.
#[derive(Clone, Copy, Debug)]
pub(super) struct BoxDef {
    pub(super) key: &'static str,
    pub(super) filter: SelFilter,
    /// An empty optional box is not missing (Coordinates' reference point).
    pub(super) optional: bool,
    /// The box takes several objects (Mean through points): a pick adds to
    /// it, a pick of one it holds takes that one out.
    pub(super) several: bool,
    /// A sketch picked stays the whole sketch (Through planar curve), not
    /// its one curve.
    pub(super) whole_sketch: bool,
    pub(super) prompt: &'static str,
}

const fn required(key: &'static str, filter: SelFilter, prompt: &'static str) -> BoxDef {
    BoxDef {
        key,
        filter,
        optional: false,
        several: false,
        whole_sketch: false,
        prompt,
    }
}

const REF_POINT: BoxDef = BoxDef {
    key: "f_pt_ref_point",
    filter: SelFilter::RefPoint,
    optional: true,
    several: false,
    whole_sketch: false,
    prompt: "prompt_ref_point_optional",
};

const fn optional(key: &'static str, filter: SelFilter, prompt: &'static str) -> BoxDef {
    BoxDef {
        key,
        filter,
        optional: true,
        several: false,
        whole_sketch: false,
        prompt,
    }
}

/// The optional point of a type that has a default without one.
const OPT_POINT: &str = "prompt_ref_point_default";

/// The boxes of type `ty` of element `kind`, in their order.
pub(super) fn boxes(kind: Kind, ty: usize) -> &'static [BoxDef] {
    const P: &str = "prompt_ref_point";
    const L: &str = "prompt_ref_line";
    const S: &str = "prompt_ref_plane";
    match (kind, ty) {
        (Kind::Point, 0) => const { &[REF_POINT] },
        (Kind::Point, 1) => {
            const {
                &[required(
                    "f_pt_curve",
                    SelFilter::RefCurve,
                    "prompt_ref_curve",
                )]
            }
        }
        (Kind::Point, 2) => const { &[required("f_pt_plane", SelFilter::Plane, S), REF_POINT] },
        (Kind::Point, 3) => {
            const {
                &[required(
                    "f_pt_center_of",
                    SelFilter::RefCenter,
                    "prompt_ref_center",
                )]
            }
        }
        (Kind::Point, 4) => {
            const {
                &[
                    required("f_pt_first", SelFilter::RefPoint, P),
                    required("f_pt_second", SelFilter::RefPoint, P),
                ]
            }
        }
        (Kind::Point, 5) => {
            const {
                &[
                    required("f_pt_curve", SelFilter::RefCurve, "prompt_ref_curve"),
                    required(
                        "f_pt_direction",
                        SelFilter::Direction,
                        "prompt_ref_direction",
                    ),
                ]
            }
        }
        (Kind::Point, 7 | 8) => {
            const { &[required("f_pt_face", SelFilter::Face, "prompt_pt_face")] }
        }
        (Kind::Point, 9) => {
            const {
                &[
                    required("f_pt_on", SelFilter::Measurable, "prompt_pt_on"),
                    required("f_pt_near", SelFilter::Measurable, "prompt_pt_near"),
                ]
            }
        }
        (Kind::Point, _) => {
            const {
                &[
                    required("f_pt_surface", SelFilter::AnySurface, "prompt_ref_surface"),
                    optional(
                        "f_pt_direction",
                        SelFilter::Direction,
                        "prompt_ref_direction_optional",
                    ),
                    optional("f_pt_ref_point", SelFilter::RefPoint, OPT_POINT),
                ]
            }
        }
        (Kind::Line, 0) => {
            const {
                &[
                    required("f_ln_first", SelFilter::RefPoint, P),
                    required("f_ln_second", SelFilter::RefPoint, P),
                ]
            }
        }
        (Kind::Line, 1) => {
            const {
                &[
                    required("f_ln_point", SelFilter::RefPoint, P),
                    required(
                        "f_ln_direction",
                        SelFilter::Direction,
                        "prompt_ref_direction",
                    ),
                ]
            }
        }
        (Kind::Line, 2) => {
            const {
                &[
                    required("f_ln_point", SelFilter::RefPoint, P),
                    required("f_ln_surface", SelFilter::AnySurface, "prompt_ref_surface"),
                ]
            }
        }
        (Kind::Line, 3) => {
            const {
                &[
                    required("f_ln_curve", SelFilter::RefCurve, "prompt_ref_curve"),
                    optional("f_ln_support", SelFilter::Plane, "prompt_ref_support"),
                    required("f_ln_point", SelFilter::RefPoint, P),
                ]
            }
        }
        (Kind::Line, 4) => {
            const {
                &[
                    required("f_ln_curve", SelFilter::RefCurve, "prompt_ref_curve"),
                    required("f_ln_point", SelFilter::RefPoint, P),
                ]
            }
        }
        (Kind::Line, 6) => {
            const {
                &[
                    required("f_ln_circle1", SelFilter::RefTouched, "prompt_ref_circle"),
                    required("f_ln_circle2", SelFilter::RefTouched, "prompt_ref_circle"),
                ]
            }
        }
        (Kind::Line, _) => {
            const {
                &[
                    required("f_ln_line1", SelFilter::RefLine, L),
                    required("f_ln_line2", SelFilter::RefLine, L),
                    optional("f_ln_point", SelFilter::RefPoint, OPT_POINT),
                ]
            }
        }
        (Kind::Plane, 0) => const { &[required("f_pl_reference", SelFilter::Plane, S)] },
        (Kind::Plane, 1) => {
            const {
                &[
                    required("f_pl_reference", SelFilter::Plane, S),
                    required("f_pl_point", SelFilter::RefPoint, P),
                ]
            }
        }
        (Kind::Plane, 2) => {
            const {
                &[
                    required("f_pl_axis", SelFilter::RefLine, L),
                    required("f_pl_reference", SelFilter::Plane, S),
                ]
            }
        }
        (Kind::Plane, 3) => {
            const {
                &[
                    required("f_pl_point1", SelFilter::RefPoint, P),
                    required("f_pl_point2", SelFilter::RefPoint, P),
                    required("f_pl_point3", SelFilter::RefPoint, P),
                ]
            }
        }
        (Kind::Plane, 4) => {
            const {
                &[
                    required("f_pl_line1", SelFilter::RefLine, L),
                    required("f_pl_line2", SelFilter::RefLine, L),
                ]
            }
        }
        (Kind::Plane, 5) => {
            const {
                &[
                    required("f_pl_point", SelFilter::RefPoint, P),
                    required("f_pl_line", SelFilter::RefLine, L),
                ]
            }
        }
        (Kind::Plane, 6) => {
            const {
                &[
                    required("f_pl_surface", SelFilter::AnySurface, "prompt_ref_surface"),
                    required("f_pl_point", SelFilter::RefPoint, P),
                ]
            }
        }
        (Kind::Plane, 7) => {
            const {
                &[
                    required("f_pl_curve", SelFilter::RefCurve, "prompt_ref_curve"),
                    optional("f_pl_point", SelFilter::RefPoint, OPT_POINT),
                ]
            }
        }
        (Kind::Plane, 8) => const { &[optional("f_pl_point", SelFilter::RefPoint, OPT_POINT)] },
        (Kind::Plane, 9) => {
            const {
                &[BoxDef {
                    key: "f_pl_points",
                    filter: SelFilter::RefPoint,
                    optional: false,
                    several: true,
                    whole_sketch: false,
                    prompt: "prompt_ref_points",
                }]
            }
        }
        (Kind::Plane, 11) => {
            const {
                &[
                    required("f_pl_plane1", SelFilter::Plane, S),
                    required("f_pl_plane2", SelFilter::Plane, S),
                ]
            }
        }
        (Kind::Plane, _) => {
            const {
                &[BoxDef {
                    key: "f_pl_planar_curve",
                    filter: SelFilter::RefCurve,
                    optional: false,
                    several: false,
                    whole_sketch: true,
                    prompt: "prompt_ref_planar_curve",
                }]
            }
        }
        (Kind::AxisSystem, 1) => {
            const {
                &[optional(
                    "f_as_origin",
                    SelFilter::RefPoint,
                    "prompt_as_origin",
                )]
            }
        }
        // Every box optional: without any, the part's origin and axes.
        (Kind::AxisSystem, _) => {
            const {
                &[
                    optional("f_as_origin", SelFilter::RefPoint, "prompt_as_origin"),
                    optional("f_as_x", SelFilter::Direction, "prompt_as_axis"),
                    optional("f_as_y", SelFilter::Direction, "prompt_as_axis"),
                    optional("f_as_z", SelFilter::Direction, "prompt_as_axis"),
                ]
            }
        }
    }
}
