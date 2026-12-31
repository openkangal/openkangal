// SPDX-License-Identifier: AGPL-3.0-or-later
//! What must pass through a cut by the balance of one side of it: the sum of
//! the restraints there, when no load stands on that side
//! (docs/design/analysis-cut-forces.md, "Balance").

use super::MM;
use crate::analysis::{Analysis, Load, Study, Support, Values, TEMPERATURE};
use crate::analysis_state::face_of;
use crate::picture::Solved;
use glam::DVec3;
use std::collections::BTreeSet;

/// A plane this part of the size of the part beside a node goes through it.
const TOUCHES: f64 = 1e-6;

/// Where the restraints, the loads and the connections of a static case
/// stand, and what each restraint carries.
pub(crate) struct Held {
    /// The nodes, the force on the part (N) and its moment about the origin
    /// (N·mm).
    restraints: Vec<(Vec<DVec3>, [DVec3; 2])>,
    loads: Vec<Vec<DVec3>>,
    joints: Vec<Vec<DVec3>>,
    /// The corners of the part.
    corners: Vec<DVec3>,
    size: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Behind,
    Front,
    Both,
}

/// The nodes of the faces `on` stands on; `None` when one is not known.
fn nodes(solved: &Solved, on: &[Support]) -> Option<Vec<DVec3>> {
    let skin = &solved.fields.skin;
    let mut found = BTreeSet::new();
    for support in on {
        let part = solved.part_of(support)?;
        let face = face_of(part.solid.as_ref()?, support)? as u32;
        let own = part.skin[0]..part.skin[1];
        let faces = skin.faces.get(own.clone())?;
        let triangles = skin.triangles.get(own)?.iter().zip(faces);
        found.extend(triangles.filter(|t| *t.1 == face).flat_map(|t| *t.0));
    }
    (!found.is_empty()).then(|| found.iter().map(|n| skin.nodes[*n as usize]).collect())
}

impl Held {
    /// `None` when something pulls at the part whose place is not known: its
    /// weight, the solution of another study, a spring to the ground.
    pub(crate) fn of(a: &Analysis, study: &Study, solved: &Solved) -> Option<Held> {
        let Values::Static(v) = &study.solution.as_ref()?.values else {
            return None;
        };
        let known = v.reactions.len() == study.restraints.len();
        if !known || study.inputs.iter().any(|i| i.what != TEMPERATURE) {
            return None;
        }
        let mut restraints = Vec::new();
        for r in &study.restraints {
            let carried = v.reactions.iter().find(|x| x.item == r.id)?;
            let force = DVec3::from(carried.force);
            let moment = MM * DVec3::from(carried.moment) + DVec3::from(carried.at).cross(force);
            let on = nodes(solved, &a.with_groups(&r.supports, &r.groups))?;
            restraints.push((on, [force, moment]));
        }
        // Warmth alone pulls at nothing.
        let pulls = |l: &Load| !matches!(l, Load::Temperature(_));
        let loads = study.loads.iter().filter(|l| pulls(&l.what));
        let loads: Option<Vec<_>> = loads
            .map(|l| nodes(solved, &a.with_groups(&l.supports, &l.groups)))
            .collect();
        let several = solved.parts.len() > 1;
        let joints = a.connections.iter().filter(|c| c.on && several);
        let joints: Option<Vec<_>> = joints
            .map(|c| {
                let mut on = nodes(solved, &a.faces_of_side(&c.first))?;
                on.extend(nodes(solved, &a.faces_of_side(&c.second))?);
                Some(on)
            })
            .collect();
        let (lo, hi) = solved.fields.skin.bounds();
        let corner = |i: usize| {
            let of = |k: usize| if i >> k & 1 == 0 { lo[k] } else { hi[k] };
            DVec3::new(of(0), of(1), of(2))
        };
        Some(Held {
            restraints,
            loads: loads?,
            joints: joints?,
            corners: (0..8).map(corner).collect(),
            size: lo.distance(hi),
        })
    }

    /// Force (N) and moment about the origin (N·mm) through the plane, as
    /// what is in front of it does to what is behind.
    pub(super) fn at(&self, point: DVec3, normal: DVec3) -> Option<[DVec3; 2]> {
        let edge = TOUCHES * self.size;
        let height = |p: &DVec3| normal.dot(*p - point);
        let range = |all: &[DVec3]| {
            let mut range = [f64::INFINITY, f64::NEG_INFINITY];
            for h in all.iter().map(height) {
                range = [range[0].min(h), range[1].max(h)];
            }
            range
        };
        // What lies in the plane itself is beside the part when the plane
        // runs along its outside.
        let whole = range(&self.corners);
        let in_plane = if whole[0] >= -edge {
            Side::Behind
        } else if whole[1] <= edge {
            Side::Front
        } else {
            Side::Both
        };
        let side = |all: &[DVec3]| {
            let [least, most] = range(all);
            match (most <= edge, least >= -edge) {
                (true, true) => in_plane,
                (true, false) => Side::Behind,
                (false, true) => Side::Front,
                (false, false) => Side::Both,
            }
        };
        if self.joints.iter().any(|j| side(j) == Side::Both) {
            return None;
        }
        let loads: Vec<Side> = self.loads.iter().map(|l| side(l)).collect();
        let held: Vec<Side> = self.restraints.iter().map(|r| side(&r.0)).collect();
        if loads.contains(&Side::Both) || held.contains(&Side::Both) {
            return None;
        }
        let of = |wanted: Side| -> [DVec3; 2] {
            let own = self.restraints.iter().zip(&held);
            let own = own.filter(|(_, s)| **s == wanted).map(|(r, _)| r.1);
            own.fold([DVec3::ZERO; 2], |s, r| [s[0] + r[0], s[1] + r[1]])
        };
        if !loads.contains(&Side::Behind) {
            Some(of(Side::Behind).map(|v| -v))
        } else if !loads.contains(&Side::Front) {
            Some(of(Side::Front))
        } else {
            None
        }
    }
}
