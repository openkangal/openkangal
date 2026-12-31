// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks that need the body they are applied to (artisan-core.md §18):
//! pad, pocket and hole up to a face, the next or the last one, and the
//! stiffener. The operations are those of the commands, which work on a
//! part; here the part is an empty one and the body's faces are named by
//! their index.

use crate::artisan_nodes::{list, opt};
use crate::artisan_solids::face_ids;
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Hole, Limit, LimitType, Stiffener};
use crate::extrude::{self, Kind, Profile};
use crate::i18n::{tr, Lang};
use crate::naming::{FaceName, Role};
use crate::sketch::{ElementId, SketchEntity, Support};
use glam::DVec2;
use kangal_artisan::node::{Call, OptionSpec, PortSpec};
use kangal_artisan::{Value, ValueType as T};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Plane;
use kangal_kernel::profile::Region;

/// The feature that stands for the block, and the one for its body.
const BLOCK: FeatureId = FeatureId(u64::MAX);
const GIVEN: FeatureId = FeatureId(u64::MAX - 1);

pub(crate) fn up_to_port() -> PortSpec {
    list(
        "up_to",
        T::Integer,
        "The index of the face of the body where it ends, instead of the length.",
    )
    .optional()
}

pub(crate) fn end_option() -> OptionSpec {
    opt(
        "end",
        Value::Text("length".into()),
        "Without a face to end at: length, next (the first face it meets) or last.",
    )
}

/// The name of face `k` of the block's body.
fn face_name(k: usize) -> FaceName {
    FaceName {
        feature: GIVEN,
        role: Role::Side,
        element: ElementId(k as u32),
        piece: 0,
        instance: None,
        seen: None,
    }
}

fn named(solid: &Solid) -> Body {
    let names = (0..solid.faces.len()).map(face_name).collect();
    Body::new(solid.clone(), names)
}

fn words(f: Failure) -> String {
    tr(Lang::En, f.key).to_owned()
}

/// Where the block on call `c` ends if not at a length: at the face on
/// input `i`, or as its option `end` says.
pub(crate) fn limit_of(c: &Call, i: usize, body: Option<&Solid>) -> Result<Option<Limit>, String> {
    let limit = |kind, target| {
        Some(Limit {
            kind,
            target,
            ..Limit::dimension(0.0)
        })
    };
    if !c.list(i).is_empty() {
        let body = body.ok_or("the face to end at needs a body")?;
        let [face] = face_ids(c, i, body)?[..] else {
            return Err("one face to end at is needed".into());
        };
        let kind = match body.faces[face].plane() {
            Some(_) => LimitType::UpToPlane,
            None => LimitType::UpToSurface,
        };
        return Ok(limit(kind, Some(Support::Face(face_name(face)))));
    }
    crate::artisan_solids::choice(
        c,
        "end",
        &[
            ("length", None),
            ("next", limit(LimitType::UpToNext, None)),
            ("last", limit(LimitType::UpToLast, None)),
        ],
    )
}

/// The tool of a pad or pocket on `body` that ends at `limit`, and
/// `second` on the other side. `curves` is how many curves the regions
/// were found among.
pub fn extrude(
    body: &Solid,
    plane: Plane,
    regions: Vec<Region>,
    curves: usize,
    kind: Kind,
    limit: Limit,
    second: f64,
) -> Result<Solid, String> {
    let profile = Profile::closed(plane, regions, elements(curves));
    let data = crate::doc::Extrusion {
        first: limit,
        second: Limit::dimension(second),
        ..crate::doc::Extrusion::new(BLOCK, 0.0)
    };
    let (doc, built, body) = (Document::new(), Build::default(), named(body));
    extrude::tool_of(
        &doc,
        &built,
        &profile,
        &data,
        kind,
        BLOCK,
        Some(&body),
        None,
    )
    .map(|t| t.solid)
    .map_err(words)
}

fn elements(count: usize) -> Vec<ElementId> {
    (1..=count as u32).map(ElementId).collect()
}

/// The solid of `hole` on `plane`, ended by its limit in `body`.
pub fn hole(body: &Solid, hole: &Hole, plane: &Plane) -> Result<Solid, String> {
    let (doc, built, body) = (Document::new(), Build::default(), named(body));
    crate::hole::one_tool(
        &doc,
        &built,
        hole,
        plane,
        DVec2::ZERO,
        None,
        false,
        BLOCK,
        Some(&body),
    )
    .map(|t| t.solid)
    .map_err(words)
}

/// The material a stiffener of the profile `curves` on `plane` adds to
/// `body`.
pub(crate) fn stiffen(
    body: &Solid,
    plane: Plane,
    curves: &[SketchEntity],
    data: &Stiffener,
) -> Result<Solid, String> {
    let profile = crate::stiffener::OpenProfile {
        plane,
        ids: elements(curves.len()),
        curves: curves.to_vec(),
    };
    crate::stiffener::fill(&Document::new(), profile, data, BLOCK, &named(body))
        .map(|t| t.solid)
        .map_err(words)
}
