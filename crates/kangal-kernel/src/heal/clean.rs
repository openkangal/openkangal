// SPDX-License-Identifier: AGPL-3.0-or-later
//! Healing without what stands in its way: faces that lie on another one, and
//! slivers no wider than the merging distance, whose long sides then meet
//! (docs/design/join.md, "Faults of a skin").

use super::faults::{doubled, slivers};
use super::{heal_with, HealSpec, Healed};
use crate::body::extract_faces;
use crate::brep::{EdgeId, FaceId, Solid};
use crate::sew::JoinError;
use std::collections::HashSet;

/// The faces a cleaning leaves out of `parts`, with the element of each.
pub fn needless(parts: &[&Solid], distance: f64) -> Vec<(usize, FaceId)> {
    let mut out: Vec<(usize, FaceId)> = doubled(parts, distance).into_iter().map(|x| x.0).collect();
    out.extend(slivers(parts, distance).into_iter().map(|x| x.0));
    out.sort_unstable();
    out.dedup();
    out
}

/// [`heal_with`] on `parts` without their [`needless`] faces. Faces and edges
/// are traced to `parts` as they were given.
pub fn heal_clean(parts: &[&Solid], spec: &HealSpec) -> Result<Healed, JoinError> {
    let out: HashSet<(usize, FaceId)> = needless(parts, spec.distance).into_iter().collect();
    let count: usize = parts.iter().map(|p| p.faces.len()).sum();
    if out.is_empty() || out.len() == count {
        return heal_with(parts, spec);
    }
    // What is left of every element: which one it was, its faces and edges.
    let mut left: Vec<(usize, Solid, Vec<FaceId>, Vec<EdgeId>)> = Vec::new();
    for (k, part) in parts.iter().enumerate() {
        let keep: Vec<FaceId> = (0..part.faces.len())
            .filter(|f| !out.contains(&(k, *f)))
            .collect();
        if keep.is_empty() {
            continue;
        }
        if keep.len() == part.faces.len() {
            left.push((k, (*part).clone(), keep, (0..part.edges.len()).collect()));
            continue;
        }
        let Ok(own) = extract_faces(part, &keep) else {
            return heal_with(parts, spec);
        };
        left.push((k, own.sheet, own.faces, own.edges));
    }
    let part_now = |old: usize| left.iter().position(|l| l.0 == old);
    let own = HealSpec {
        sharp: (spec.sharp.iter())
            .filter_map(|&(p, e)| {
                let k = part_now(p)?;
                Some((k, left[k].3.iter().position(|&x| x == e)?))
            })
            .collect(),
        frozen: spec.frozen.iter().filter_map(|&p| part_now(p)).collect(),
        ..spec.clone()
    };
    let mut made = heal_with(&left.iter().map(|l| &l.1).collect::<Vec<_>>(), &own)?;
    for (p, f) in &mut made.joined.faces {
        let l = &left[*p];
        (*p, *f) = (l.0, l.2[*f]);
    }
    for (p, e) in &mut made.joined.edges {
        let l = &left[*p];
        (*p, *e) = (l.0, l.3[*e]);
    }
    Ok(made)
}
