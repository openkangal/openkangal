// SPDX-License-Identifier: AGPL-3.0-or-later
//! Links for the usual joints: the end of a beam on a face, a shell that goes
//! on as a solid, a shell that stands on another one or on a solid.

use crate::model::{Link, Model, Place, ShellError};
use glam::DVec3;

/// What is done with places that an edge or a point is to carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joint {
    /// The places move as one stiff piece with the point.
    Stiff,
    /// The point moves with the mean of the places and does not stiffen them.
    Mean,
}

/// Joins a point, such as the end of a beam, to places of a face or of the rim
/// of a hole.
pub fn point_to_places(point: u32, places: &[Place], joint: Joint) -> Vec<Link> {
    let own = Place::Point(point);
    let places = places.iter().copied().filter(|p| *p != own);
    match joint {
        Joint::Stiff => places
            .map(|place| Link::Follow {
                place,
                of: vec![(point, 1.0)],
            })
            .collect(),
        Joint::Mean => vec![Link::Mean {
            point,
            of: places.map(|p| (p, 1.0)).collect(),
        }],
    }
}

/// Lets every one of `places` within `reach` of the line through the points
/// `edge` follow the line. For a shell that goes on as a solid: the nodes of
/// the solid's face over the thickness, with half the thickness as reach; for
/// a wall that stands on a shell whose points do not meet: the points of its
/// foot. The section over the thickness stays flat and as thick as it was, so
/// the stress right at the joint is an estimate.
pub fn places_to_edge(
    model: &Model,
    edge: &[u32],
    places: &[Place],
    reach: f64,
) -> Result<Vec<Link>, ShellError> {
    let line: Vec<DVec3> = edge
        .iter()
        .map(|p| model.at(Place::Point(*p)))
        .collect::<Result<_, _>>()?;
    let mut out = Vec::new();
    for place in places {
        if matches!(place, Place::Point(p) if edge.contains(p)) {
            continue;
        }
        let x = model.at(*place)?;
        let mut best: Option<(f64, usize, f64)> = None;
        for (n, ends) in line.windows(2).enumerate() {
            let across = ends[1] - ends[0];
            let t = (x - ends[0]).dot(across) / across.length_squared();
            let t = t.clamp(0.0, 1.0);
            let away = x.distance(ends[0] + across * t);
            if best.is_none_or(|b| away < b.0) {
                best = Some((away, n, t));
            }
        }
        if let Some((away, n, t)) = best {
            if away <= reach * (1.0 + 1e-6) {
                let of = [(edge[n], 1.0 - t), (edge[n + 1], t)];
                out.push(Link::Follow {
                    place: *place,
                    of: of.into_iter().filter(|o| o.1 != 0.0).collect(),
                });
            }
        }
    }
    if out.is_empty() {
        return Err(ShellError::NothingNear);
    }
    Ok(out)
}

/// Lets each point of `edge` move with the mean of the places within `reach` of
/// it, the nearer ones more: for a shell that stands on a solid whose mesh does
/// not know its thickness. Softer than the real joint.
pub fn edge_to_places(
    model: &Model,
    edge: &[u32],
    places: &[Place],
    reach: f64,
) -> Result<Vec<Link>, ShellError> {
    let mut out = Vec::new();
    for point in edge {
        let x = model.at(Place::Point(*point))?;
        let mut of = Vec::new();
        for place in places {
            let share = 1.0 - model.at(*place)?.distance(x) / reach;
            if share > 0.0 && *place != Place::Point(*point) {
                of.push((*place, share));
            }
        }
        if of.is_empty() {
            return Err(ShellError::NothingNear);
        }
        out.push(Link::Mean { point: *point, of });
    }
    Ok(out)
}
