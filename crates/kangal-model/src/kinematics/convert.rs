// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joints from the assembly constraints of a product (docs/design/
//! kinematics.md "Joints from constraints"): for each two components with
//! constraints between them, the motion those leave says which joint they
//! are. The constraints are not changed.

use super::axis::kind_of;
use super::{Drive, JointKind, MechanismId, Motion};
use crate::asm_constraint::{model_of, options, ConstraintId, ConstraintKind};
use crate::asm_flexible::AsBuilt;
use crate::product::{ComponentId, Product};

/// Two components and the constraints between them.
type Pair = ([ComponentId; 2], Vec<ConstraintId>);

/// What a conversion did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Converted {
    pub made: usize,
    /// The pairs whose constraints leave a motion no joint has.
    pub skipped: usize,
}

/// The joint the constraints `ids` between the pair make where the parts
/// are now; `Err` while they do not hold.
fn joint_of(
    p: &Product,
    built: &AsBuilt,
    owner: Option<ComponentId>,
    pair: [ComponentId; 2],
    ids: &[ConstraintId],
) -> Result<Option<JointKind>, &'static str> {
    let mut m = model_of(p, built, owner, &|k| ids.contains(&k.id));
    let at = |c: ComponentId| m.bodies.iter().position(|&b| b == c);
    let (Some(a), Some(b)) = (at(pair[0]), at(pair[1])) else {
        return Ok(None);
    };
    if ids.iter().any(|id| !m.tagged.contains(id)) {
        return Ok(None);
    }
    m.rigid.relations.retain(|(r, _)| {
        r.bodies()
            .is_some_and(|k| k.iter().all(|i| *i == a || *i == b))
    });
    m.rigid.bodies[b].fixed = false;
    if !m.rigid.analyse(&options()).converged {
        return Err("err_kin_update_first");
    }
    Ok(kind_of(&m.rigid.freedoms(b, &options())))
}

/// The pairs of components below `owner` with constraints between them,
/// those nearest the fixed part first and with the nearer one first.
fn pairs(p: &Product, owner: Option<ComponentId>, fixed: Option<ComponentId>) -> Vec<Pair> {
    let mut found: Vec<Pair> = Vec::new();
    let mut add = |a: ComponentId, b: ComponentId, id: ConstraintId| {
        if a == b {
            return;
        }
        match found
            .iter_mut()
            .find(|(k, _)| k.contains(&a) && k.contains(&b))
        {
            Some((_, ids)) => ids.push(id),
            None => found.push(([a, b], vec![id])),
        }
    };
    for k in p
        .constraints
        .iter()
        .filter(|k| k.active && k.owner == owner && !p.rests(k))
    {
        let seats: Vec<ComponentId> = match k.kind {
            ConstraintKind::Fix { .. } => continue,
            ConstraintKind::FixTogether => k.members.iter().map(|m| m.component).collect(),
            _ => k.elements.iter().map(|e| p.seat(e)).collect(),
        };
        let seats: Vec<ComponentId> = seats
            .into_iter()
            .filter_map(|c| p.child_in(owner, c))
            .collect();
        for &b in seats.iter().skip(1) {
            // The axis of a planar angle belongs to one of the two.
            if k.kind == ConstraintKind::FixTogether || seats[1] == b {
                add(seats[0], b, k.id);
            }
        }
    }
    for (_, ids) in &mut found {
        ids.dedup();
    }
    let mut out = Vec::with_capacity(found.len());
    let mut reached: Vec<ComponentId> = fixed.into_iter().collect();
    while !found.is_empty() {
        let next = found
            .iter()
            .position(|(k, _)| k.iter().any(|c| reached.contains(c)))
            .unwrap_or(0);
        let ([a, b], ids) = found.remove(next);
        let ends = if reached.contains(&a) || !reached.contains(&b) {
            [a, b]
        } else {
            [b, a]
        };
        reached.extend(ends);
        out.push((ends, ids));
    }
    out
}

impl Product {
    /// Gives mechanism `to` a joint for each two components with
    /// constraints between them that it does not join yet. Where a value
    /// (an Angle, else an Offset) holds the last motion of the two, the
    /// joint leaves that constraint out and gets a command in its place.
    pub fn joints_from_constraints(
        &mut self,
        built: &AsBuilt,
        to: MechanismId,
    ) -> Result<Converted, &'static str> {
        let Some(m) = self.mechanism(to) else {
            return Err("err_kin_no_mechanism");
        };
        let owner = m.owner;
        let mut done = Converted::default();
        for (ends, ids) in pairs(self, owner, m.fixed) {
            let joined = self.mechanism(to).is_some_and(|m| {
                m.joints
                    .iter()
                    .any(|j| ends.iter().all(|c| j.parts.contains(c)))
            });
            if joined {
                continue;
            }
            let mut held_by = None;
            let mut kind = joint_of(self, built, owner, ends, &ids)?;
            if kind == Some(JointKind::Rigid) {
                let valued = |angle: bool| {
                    let list: Vec<ConstraintId> = ids
                        .iter()
                        .copied()
                        .filter(|id| {
                            self.constraint(*id).is_some_and(|k| {
                                k.value().is_some()
                                    && matches!(k.kind, ConstraintKind::Angle { .. }) == angle
                            })
                        })
                        .collect();
                    (list.len() == 1).then(|| list[0])
                };
                for (id, motion, wanted) in [
                    (valued(true), Motion::Angle, JointKind::Revolute),
                    (valued(false), Motion::Length, JointKind::Prismatic),
                ] {
                    let Some(id) = id else { continue };
                    let rest: Vec<ConstraintId> =
                        ids.iter().copied().filter(|k| *k != id).collect();
                    if joint_of(self, built, owner, ends, &rest)? == Some(wanted) {
                        kind = Some(wanted);
                        held_by = Some((id, motion));
                        break;
                    }
                }
            }
            let Some(kind) = kind else {
                done.skipped += 1;
                continue;
            };
            let holding = ids
                .into_iter()
                .filter(|id| held_by.is_none_or(|(k, _)| k != *id))
                .collect();
            let made = self.add_joint(to, kind, holding, ends.to_vec());
            if let (Some(id), Some((_, motion))) = (made, held_by) {
                let joint = self
                    .mechanism_mut(to)
                    .and_then(|m| m.joints.iter_mut().find(|j| j.id == id));
                if let Some(j) = joint {
                    j.command = Some(Drive::new(motion));
                }
            }
            done.made += usize::from(made.is_some());
        }
        Ok(done)
    }
}
