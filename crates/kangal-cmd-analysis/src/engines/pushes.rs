// SPDX-License-Identifier: AGPL-3.0-or-later
//! What grains, a liquid or a flow did to the walls, as loads of a static case
//! (docs/design/grains-and-free-surfaces.md, "Into a static case";
//! docs/design/flow-case.md, "Into a static case"): the push
//! on the skin of the other study, force by force, so that nothing of it is
//! lost whatever the two meshes are.

use super::heat_flow::about_the_same;
use super::{Fed, Job};
use crate::analysis::{
    FieldForm, FieldId, ItemId, BULK_HARDEST, BULK_PUSH, FLOW_PUSH, HARDEST_PUSH, MEAN_PUSH,
    SPLASH_HARDEST, SPLASH_PUSH,
};
use glam::DVec3;
use kangal_analysis::flow::WallState;
use kangal_analysis::structure::{Load, PointForce};
use kangal_analysis::AnalysisError;
use std::sync::Arc;

static MEAN: [&FieldForm; 2] = [&BULK_PUSH, &SPLASH_PUSH];
static HARDEST: [&FieldForm; 2] = [&BULK_HARDEST, &SPLASH_HARDEST];

/// The fields that can go in as `what`.
fn fields_of(what: &str) -> &'static [&'static FieldForm] {
    match what {
        MEAN_PUSH => &MEAN,
        HARDEST_PUSH => &HARDEST,
        _ => &[],
    }
}

/// The forces on the nodes `nodes` of the skin, N: the push by area times
/// the area around each.
fn forces(fed: &Fed, nodes: [usize; 2]) -> Option<Vec<PointForce>> {
    let step = fed.fields.steps.last()?;
    let mut known = fields_of(&fed.input.what).iter();
    let push = known.find_map(|f| step.form(FieldId(f)))?;
    let skin = &fed.fields.skin;
    let mut area = vec![0.0; skin.nodes.len()];
    for t in &skin.triangles {
        let [a, b, c] = t.map(|n| skin.nodes[n as usize]);
        let third = (b - a).cross(c - a).length() / 6.0;
        t.iter().for_each(|n| area[*n as usize] += third);
    }
    let all = (nodes[0]..nodes[1]).filter_map(|n| {
        // Particles have no push of their own.
        let force = push.along.get(n).filter(|p| p.is_finite())? * area[n];
        (force != DVec3::ZERO).then_some(PointForce {
            at: skin.nodes[n],
            force,
        })
    });
    Some(all.collect())
}

/// What a flow does to the body it knows by the number `body`, N: on each piece of
/// the skin it touched the pressure into the solid and the friction along it.
fn of_flow(walls: &WallState, body: u32) -> Vec<PointForce> {
    let own = walls.pieces.iter().enumerate();
    own.filter(|(_, p)| p.body == body)
        .filter_map(|(i, p)| {
            let area = DVec3::from(p.area);
            let pressure = walls.pressure.get(i).copied().unwrap_or(0.0);
            let shear = walls.shear.get(i).map_or(DVec3::ZERO, |s| DVec3::from(*s));
            let force = shear * area.length() - area * pressure;
            (force.is_finite() && force != DVec3::ZERO).then_some(PointForce {
                at: p.centre.into(),
                force,
            })
        })
        .collect()
}

impl<'a> Job<'a> {
    /// Does a push of particles or of a flow go in?
    pub(super) fn is_pushed(&self) -> bool {
        self.pushed().next().is_some() || self.in_flow().is_some()
    }

    fn pushed<'s>(&'s self) -> impl Iterator<Item = &'s Fed<'a>> {
        let all = self.fed.iter();
        all.filter(|f| !fields_of(&f.input.what).is_empty())
    }

    /// The flow that pushes.
    fn in_flow(&self) -> Option<&Fed<'a>> {
        self.fed.iter().find(|f| f.input.what == FLOW_PUSH)
    }

    /// The load a flow is on each of `bodies`.
    fn flow_loads(&self, bodies: &[Option<ItemId>]) -> Result<Vec<Load>, AnalysisError> {
        let Some(fed) = self.in_flow() else {
            return Ok(Vec::new());
        };
        let from = about_the_same(self, fed)?;
        let walls = fed.fields.steps.last().and_then(|s| s.walls.as_deref());
        let walls = walls.filter(|w| w.pressure.len() == w.pieces.len() && !w.pieces.is_empty());
        let walls = walls.ok_or_else(|| {
            AnalysisError::Condition(format!(
                "{} has kept nothing of its walls: compute it again",
                from.name
            ))
        })?;
        // A flow counts the bodies as they take part.
        let there: Vec<Option<ItemId>> = self.bodies()?.iter().map(|b| b.id).collect();
        let mut out = Vec::new();
        for (body, id) in bodies.iter().enumerate() {
            let Some(own) = there.iter().position(|b| b == id) else {
                continue;
            };
            let forces = of_flow(walls, own as u32);
            if !forces.is_empty() {
                out.push(Load::Points {
                    body,
                    forces: Arc::new(forces),
                });
            }
        }
        Ok(out)
    }

    /// The pushes on the bodies of a structure, `None` standing for a single
    /// solid.
    pub(super) fn push_loads(&self, bodies: &[Option<ItemId>]) -> Result<Vec<Load>, AnalysisError> {
        const BOTH: &str = "the mean and the hardest push are two views of one load: take one";
        const NONE: AnalysisError = AnalysisError::BadInput("the push of the other case");
        if self.pushed().count() > 1 {
            return Err(AnalysisError::Condition(BOTH.into()));
        }
        let mut out = self.flow_loads(bodies)?;
        for fed in self.pushed() {
            for (body, id) in bodies.iter().enumerate() {
                let nodes = match id {
                    None => Some([0, fed.fields.skin.nodes.len()]),
                    // A body that took no part there is not pushed.
                    Some(id) => {
                        let own = fed.solution.bodies.iter().find(|b| b.body == *id);
                        own.map(|b| b.nodes)
                    }
                };
                let Some(nodes) = nodes else { continue };
                out.push(Load::Points {
                    body,
                    forces: Arc::new(forces(fed, nodes).ok_or(NONE)?),
                });
            }
        }
        Ok(out)
    }
}
