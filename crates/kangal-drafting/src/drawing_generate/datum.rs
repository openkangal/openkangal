// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lengths with an end that no edge is drawn on.
//!
//! A sketch often measures from its own axis, and the axis of a shaft's
//! profile may lie off the part. The end of a length then has no edge in any
//! view. An end that lies on a face seen edge-on is that face's line. A zero
//! nothing stands for is given up: of the lengths of the part that start at
//! the same zero, the one with the nearest face drawn gives the new start,
//! and the others are measured from that face. The steps keep the positions
//! the model gives them.

use super::matching::{a_point, anchor_ref, distance, in_plane, plane_ref};
use super::{Anchor, DesignDim, DesignKind, Source, Why};
use crate::drawing::View;
use crate::drawing_dim::{Dimension, GeomRef};
use glam::DVec3;
use kangal_kernel::hlr::ViewFrame;

type Edges = [(GeomRef, bool)];

/// The edge that stands for `end` of a length along `dir`: its own, or one
/// of the plane through it square to the length.
fn standing(all: &Edges, f: &ViewFrame, end: &Anchor, dir: DVec3) -> Option<GeomRef> {
    anchor_ref(all, f, end).or_else(|| plane_ref(all, f, a_point(end), dir))
}

/// The part of a product a dimension belongs to.
fn part_of(dim: &DesignDim) -> &str {
    match dim.from {
        Source::Part => dim.name.rsplitn(3, '\\').nth(2).unwrap_or_default(),
        _ => "",
    }
}

/// The length `dim` in view `v`, on its edges in sight or `all` it may use,
/// and whether it is measured from another face than the model's zero.
/// `designs` are the dimensions it was made with.
pub(super) fn find(
    v: &View,
    [seen, all]: [&Edges; 2],
    dim: &DesignDim,
    designs: &[DesignDim],
) -> Result<(Dimension, bool), Why> {
    let DesignKind::Distance { a, b, dir } = dim.kind else {
        return Err(Why::NotShown);
    };
    let f = v.frame.view_frame();
    let along = in_plane(&f, dir).ok_or(Why::NotShown)?;
    let at = f.to_plane(a_point(&a));
    let ends = [&a, &b].map(|end| standing(all, &f, end, dir));
    let (zero, own, edge) = match ends {
        [Some(ra), Some(rb)] => {
            let made = distance([ra, rb], along, at, dim.value);
            return made.map(|d| (d, false)).ok_or(Why::NotShown);
        }
        [Some(r), None] => (b, a, r),
        [None, Some(r)] => (a, b, r),
        [None, None] => return Err(Why::NotShown),
    };
    let u = dir.normalize();
    let level = |end: &Anchor| (a_point(end) - a_point(&zero)).dot(u);
    let tol = 1e-6 * (1.0 + a_point(&zero).length());
    // Where the lengths from the same zero end.
    let others = designs.iter().filter_map(|o| {
        let DesignKind::Distance { a, b, dir } = o.kind else {
            return None;
        };
        let same = o.from == dim.from
            && part_of(o) == part_of(dim)
            && dir.normalize().cross(u).length() < 1e-9;
        match [a, b] {
            _ if !same => None,
            [Anchor::Plane(..), _] | [_, Anchor::Plane(..)] => None,
            [z, end] | [end, z] if level(&z).abs() <= tol => Some(end),
            _ => None,
        }
    });
    let mut others: Vec<Anchor> = others.collect();
    others.sort_by(|p, q| level(p).abs().total_cmp(&level(q).abs()));
    let start = [seen, all].into_iter().find_map(|edges| {
        let mut nearest = others.iter();
        nearest.find_map(|end| Some((*end, standing(edges, &f, end, dir)?)))
    });
    let (start, from) = start.ok_or(Why::NoEdge)?;
    let length = (level(&own) - level(&start)).abs();
    if length <= tol {
        let alone = others.iter().all(|o| (level(o) - level(&own)).abs() <= tol);
        return Err(if alone { Why::NoEdge } else { Why::Start });
    }
    distance([from, edge], along, at, length)
        .map(|d| (d, true))
        .ok_or(Why::NoEdge)
}
