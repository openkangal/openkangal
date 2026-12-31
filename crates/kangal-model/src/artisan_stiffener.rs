// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stiffener block (artisan-core.md §18): the wall between an open
//! profile and the body around it.

use crate::artisan_features::{body_if_any, combine, length};
use crate::artisan_geometry::{pieces, profile_on, Profile};
use crate::artisan_limits as limits;
use crate::artisan_nodes::{common_profile, kplane, list, list_shapes, node, opt, port, shape};
use crate::artisan_solids::choice;
use crate::doc::{FeatureId, Stiffener, StiffenerMode};
use kangal_artisan::node::{Call, Group, NodeDef};
use kangal_artisan::{Value, ValueType as T};
use kangal_kernel::wireframe::Piece;

/// The curves on input `i` on the plane on input `at`, or without one on
/// the plane they span: a single line spans none.
fn profile_in(c: &Call, i: usize, at: usize) -> Result<Profile, String> {
    let shapes = list_shapes(c, i)?;
    let plane = match c.list(at).first() {
        Some(Value::Plane(p)) => kplane(p)?,
        _ => {
            return common_profile(&shapes)
                .map_err(|e| format!("{e}; a single line also needs its plane"))
        }
    };
    let pieces: Vec<Piece> = shapes
        .iter()
        .flat_map(|g| pieces(&shape(g).solid))
        .collect();
    profile_on(plane, &pieces)
        .ok_or_else(|| "the profile must be lines and arcs on the plane given".into())
}

fn stiffener(c: &mut Call) -> Result<(), String> {
    if c.list(1).is_empty() {
        c.warn("no profile");
        return Ok(());
    }
    let p = profile_in(c, 1, 3)?;
    let body = body_if_any(c, 0)?.ok_or("one body is needed")?;
    let data = Stiffener {
        mode: choice(
            c,
            "mode",
            &[
                ("side", StiffenerMode::FromSide),
                ("top", StiffenerMode::FromTop),
            ],
        )?,
        thickness1: c.num(2)?,
        reverse_depth: c.option_bool("reverse"),
        ..Stiffener::new(FeatureId(0))
    };
    let tool = limits::stiffen(&body, p.plane, &p.curves, &data)?;
    combine(c, tool, true)
}

/// The block, for the part's registry.
pub(crate) fn stiffener_node() -> NodeDef {
    node(
        "solid.stiffener@1",
        "Stiffener",
        Group::Solids,
        "Fills the corner between a profile of lines and arcs and the body, as thick as said.",
        vec![
            list("body", T::Body, "The body."),
            list("profile", T::Curve, "Open curves in one plane."),
            length("thickness", 5.0, "The thickness, half on each side."),
            list("plane", T::Plane, "The plane of the profile (a single line needs it).")
                .optional(),
        ],
        vec![port("body", T::Body, "The new body.")],
        vec![
            opt(
                "mode",
                Value::Text("side".into()),
                "side: the plane of the profile is the middle of the wall; top: the wall goes down from the profile.",
            ),
            opt("reverse", Value::Bool(false), "Fill to the other side."),
        ],
        stiffener,
    )
}
