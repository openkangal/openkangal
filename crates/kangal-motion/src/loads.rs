// SPDX-License-Identifier: AGPL-3.0-or-later
//! All that acts on one body at a moment, turned back into the position the
//! model is told in: the loads of an analysis of its stresses. Together with
//! the inertia of the body itself they are in balance, so the body needs
//! nothing that holds it.

use crate::force::By;
use crate::run::Outcome;
use crate::{Model, Moment};
use glam::{DMat3, DVec3};

/// A force and a moment about its point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnBody {
    pub by: By,
    pub at: DVec3,
    pub force: DVec3,
    pub moment: DVec3,
}

/// The loads on a body, in the position of the model.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyLoads {
    pub time: f64,
    pub loads: Vec<OnBody>,
    /// The pull on each mass that does not come from the turning: the weight
    /// less the acceleration of the centre of mass.
    pub pull: DVec3,
    /// The centre of mass, about which it turns.
    pub centre: DVec3,
    /// The speed and the acceleration of the turning, rad/s and rad/s².
    pub turning: DVec3,
    pub turning_faster: DVec3,
    /// What is left of the forces, as a part of the largest one, and of the
    /// moments about the centre, as a part of the largest that a load or the
    /// turning would have there if it pointed across its arm.
    pub left: [f64; 2],
}

impl BodyLoads {
    /// The pull on a mass at `p`: `pull - a x r - w x (w x r)`.
    pub fn pull_at(&self, p: DVec3) -> DVec3 {
        let r = p - self.centre;
        let w = self.turning;
        self.pull - self.turning_faster.cross(r) - w.cross(w.cross(r))
    }
}

/// The loads on `body` of `model` at `m`; `None` for a body that stands still or
/// bends.
pub fn on_body(model: &Model, m: &Moment, body: usize) -> Option<BodyLoads> {
    // The inertia of a body that bends is not that of a stiff one.
    let own = model.bodies.get(body);
    let own = own.filter(|b| b.is_free() && b.bends.is_none())?;
    let place = m.places.get(body)?;
    let (speed, faster) = (m.speeds.get(body)?, m.accelerations.get(body)?);
    let loads: Vec<OnBody> = (m.applied.iter())
        .filter(|a| a.body == body)
        .filter(|a| a.force != DVec3::ZERO || a.moment != DVec3::ZERO)
        .map(|a| OnBody {
            by: a.by,
            at: own.centre + place.back(a.at - place.at),
            force: place.back(a.force),
            moment: place.back(a.moment),
        })
        .collect();
    let pull = place.back(model.gravity - faster.along);
    let (turning, turning_faster) = (place.back(speed.turning), place.back(faster.turning));
    let inertia: DMat3 = own.inertia;
    let forces = std::iter::once(own.mass * pull).chain(loads.iter().map(|l| l.force));
    let itself = -(inertia * turning_faster) - turning.cross(inertia * turning);
    let about = |l: &OnBody| {
        let arm = l.at - own.centre;
        let most = l.moment.length() + arm.length() * l.force.length();
        (l.moment + arm.cross(l.force), most)
    };
    let moments = std::iter::once((itself, itself.length())).chain(loads.iter().map(about));
    Some(BodyLoads {
        time: m.time,
        pull,
        centre: own.centre,
        turning,
        turning_faster,
        left: [rest(forces.map(|f| (f, f.length()))), rest(moments)],
        loads,
    })
}

/// The sum of `all`, each with its size, as a part of the largest size.
fn rest(all: impl Iterator<Item = (DVec3, f64)>) -> f64 {
    let (sum, most) = all.fold((DVec3::ZERO, 0.0f64), |(sum, most), (v, size)| {
        (sum + v, most.max(size))
    });
    if most > 0.0 {
        sum.length() / most
    } else {
        0.0
    }
}

impl Outcome {
    /// All that acts on `body` at the moment of this number; `None` for a
    /// body that stands still or bends.
    pub fn loads_on(&self, model: &Model, moment: usize, body: usize) -> Option<BodyLoads> {
        on_body(model, self.moments.get(moment)?, body)
    }

    /// The moments that matter for the stresses of `body`: those at which a
    /// component of a force, of a moment or of its own inertia is largest or
    /// smallest, in the order of time.
    pub fn telling_moments(&self, model: &Model, body: usize) -> Vec<&Moment> {
        // The rows: three of the pull, one of the turning, one of its change,
        // then six for each thing that acts.
        const OWN: usize = 5;
        let mut rows: Vec<Vec<(usize, f64)>> = vec![Vec::new(); OWN];
        let mut names: Vec<By> = Vec::new();
        // The largest moment a force would have about the centre of mass.
        let mut arms = 0.0f64;
        let every = self.every();
        for (i, m) in every.iter().enumerate() {
            let Some(b) = on_body(model, m, body) else {
                return Vec::new();
            };
            let turning = [b.turning.length_squared(), b.turning_faster.length()];
            let own = b.pull.to_array().into_iter().chain(turning);
            for (row, v) in rows.iter_mut().zip(own) {
                row.push((i, v));
            }
            for l in &b.loads {
                arms = arms.max((l.at - b.centre).length() * l.force.length());
                let known = names.iter().position(|n| *n == l.by);
                let k = known.unwrap_or_else(|| {
                    names.push(l.by);
                    rows.resize_with(rows.len() + 6, Vec::new);
                    names.len() - 1
                });
                let values = l.force.to_array().into_iter().chain(l.moment.to_array());
                for (row, v) in rows[OWN + 6 * k..].iter_mut().zip(values) {
                    row.push((i, v));
                }
            }
        }
        // Rows of one kind are compared with each other: what changes little
        // against them says nothing. The turning and its change pull alike on
        // the masses, and a moment counts beside those of the forces: without
        // that the rounding of what is 0 all the way would tell of moments.
        let kind = |row: usize| match row {
            0..=2 => 0,
            3 | 4 => 1,
            _ => 3 + (row - OWN) % 6 / 3,
        };
        let mut sizes = [0.0f64; 5];
        for (i, row) in rows.iter().enumerate() {
            let size = &mut sizes[kind(i)];
            *size = row.iter().map(|r| r.1.abs()).fold(*size, f64::max);
        }
        sizes[4] = sizes[4].max(arms);
        let mut out: Vec<usize> = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            let most = row.iter().max_by(|a, b| a.1.total_cmp(&b.1));
            let least = row.iter().min_by(|a, b| a.1.total_cmp(&b.1));
            if let (Some(most), Some(least)) = (most, least) {
                if most.1 - least.1 > 1e-6 * sizes[kind(i)] {
                    out.extend([most.0, least.0]);
                }
            }
        }
        if out.is_empty() && !every.is_empty() {
            out.push(0);
        }
        out.sort_unstable();
        out.dedup();
        out.into_iter().map(|i| every[i]).collect()
    }
}
