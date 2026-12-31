// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the restraints carry, on one body or on several whose nodes are
//! counted one body after the other (docs/design/analysis-document.md,
//! "Results").

use crate::compute::{condition_error, solve_error};
use crate::loads::centre;
use crate::narrow::stops;
use crate::supports::{nodes, normals, sides};
use crate::{AnalysisError, Hold, Reaction, Restraint};
use glam::DVec3;
use kangal_fe::FeError;
use kangal_field::Mesh;
use kangal_geom::brep::{FaceId, Solid};

/// What a restraint is on one body.
pub(crate) struct Stand {
    body: usize,
    faces: Vec<FaceId>,
    /// Its nodes with the directions it holds there; `None`: a bed. A node on
    /// two of its faces is there twice.
    on: Vec<(u32, Option<Vec<DVec3>>)>,
}

/// A restraint, body by body.
pub(crate) type Held = Vec<Stand>;

impl Stand {
    pub(crate) fn new(
        body: usize,
        solid: &Solid,
        mesh: &Mesh,
        r: &Restraint,
    ) -> Result<Stand, FeError> {
        let is_bed = matches!(r.hold, Hold::Elastic { .. } | Hold::Resting { .. });
        let held = |n: u32| {
            let along = || stops(r.hold, DVec3::from(mesh.nodes[n as usize]));
            (n, (!is_bed).then(along))
        };
        let mut on = Vec::new();
        for &face in &r.faces {
            match r.hold {
                Hold::Slide => {
                    let own = normals(solid, face, mesh)?.into_iter();
                    on.extend(own.map(|(n, normal)| (n, Some(vec![normal]))));
                }
                _ => on.extend(nodes(mesh, face)?.iter().map(|n| held(*n))),
            }
        }
        on.extend(r.narrow_nodes(solid, mesh)?.into_iter().map(held));
        Ok(Stand {
            body,
            faces: r.faces.clone(),
            on,
        })
    }
}

/// The number of a place and the directions held there, `None` for a bed, which
/// gives way in all of them.
pub(crate) type Gripped<'a> = (usize, Option<&'a [DVec3]>);

/// Splits what holds each place between those that hold it there. Each has what
/// is along its own directions, the first one where several hold the same; a bed
/// has what is left.
pub(crate) fn split(grips: &[Gripped<'_>], acting: &[DVec3]) -> Vec<DVec3> {
    let mut left = acting.to_vec();
    let mut last: Vec<Option<usize>> = vec![None; acting.len()];
    let mut out = vec![DVec3::ZERO; grips.len()];
    for beds in [false, true] {
        for (i, (n, along)) in grips.iter().enumerate() {
            if along.is_none() != beds || along.is_some_and(<[DVec3]>::is_empty) {
                continue;
            }
            let before = left[*n];
            left[*n] = along.map_or(DVec3::ZERO, |all| {
                all.iter().fold(before, |rest, d| rest - *d * rest.dot(*d))
            });
            out[i] = before - left[*n];
            last[*n] = Some(i);
        }
    }
    // Directions that are not square to each other leave a rest.
    for (rest, last) in left.iter().zip(last) {
        if let Some(i) = last {
            out[i] += *rest;
        }
    }
    out
}

/// What each restraint carries, about the middle of its faces, or of its
/// nodes when it has none. `holding`: the force on each node.
pub(crate) fn reactions(
    restraints: &[Held],
    meshes: &[&Mesh],
    holding: &[DVec3],
) -> Result<Vec<Reaction>, AnalysisError> {
    let mut first = Vec::with_capacity(meshes.len());
    let mut count = 0;
    for mesh in meshes {
        first.push(count);
        count += mesh.nodes.len();
    }
    let grips: Vec<Gripped<'_>> = (restraints.iter().flatten())
        .flat_map(|s| {
            let from = first[s.body];
            let on = s.on.iter();
            on.map(move |(n, along)| (from + *n as usize, along.as_deref()))
        })
        .collect();
    let mut each = grips.iter().map(|g| g.0).zip(split(&grips, holding));
    let mut out = Vec::with_capacity(restraints.len());
    for held in restraints {
        let count = held.iter().map(|s| s.on.len()).sum();
        let own: Vec<(usize, DVec3)> = each.by_ref().take(count).collect();
        let (mut area, mut at) = (0.0, DVec3::ZERO);
        // The bodies follow one another in `first`.
        let place = |n: usize| {
            let b = first.partition_point(|f| *f <= n) - 1;
            DVec3::from(meshes[b].nodes[n - first[b]])
        };
        for stand in held {
            let mesh = meshes[stand.body];
            let mut all = Vec::new();
            for &face in &stand.faces {
                all.extend_from_slice(sides(mesh, face).map_err(solve_error)?);
            }
            if !all.is_empty() {
                let (part, middle) = centre(mesh, &all).map_err(condition_error)?;
                area += part;
                at += part * middle;
            }
        }
        if area > 0.0 {
            at /= area;
        } else {
            at = own.iter().map(|o| place(o.0)).sum::<DVec3>() / own.len().max(1) as f64;
        }
        let mut sum = Reaction {
            at,
            force: DVec3::ZERO,
            moment: DVec3::ZERO,
        };
        for (n, force) in own {
            sum.force += force;
            sum.moment += (place(n) - at).cross(force);
        }
        out.push(sum);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_restraint_has_what_is_along_its_own_directions() {
        let force = DVec3::new(3.0, -5.0, 7.0);
        // Two planes that meet at place 1, and a clamp there after them.
        let on = [
            (0, Some(&[DVec3::Y][..])),
            (1, Some(&[DVec3::Y][..])),
            (1, Some(&[DVec3::X][..])),
            (1, Some(&DVec3::AXES[..])),
        ];
        let want = [DVec3::Y, DVec3::Y * -5.0, DVec3::X * 3.0, DVec3::Z * 7.0];
        assert_eq!(split(&on, &[DVec3::Y, force]), want);
        // A bed has the rest, though it comes first; what holds nothing has nothing.
        let on = [(0, None), (0, Some(&[DVec3::X][..])), (0, Some(&[][..]))];
        let want = [DVec3::new(0.0, -5.0, 7.0), DVec3::X * 3.0, DVec3::ZERO];
        assert_eq!(split(&on, &[force]), want);
        // Nothing is lost between directions that are not square.
        let slant = DVec3::new(0.6, 0.8, 0.0);
        let on = [
            (0, Some(&[DVec3::X][..])),
            (0, Some(std::slice::from_ref(&slant))),
        ];
        let whole = DVec3::new(3.0, -5.0, 0.0);
        let sum: DVec3 = split(&on, &[whole]).into_iter().sum();
        assert!((sum - whole).length() < 1e-12);
    }
}
