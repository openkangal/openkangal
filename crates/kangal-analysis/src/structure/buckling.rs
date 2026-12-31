// SPDX-License-Identifier: AGPL-3.0-or-later
//! Linear buckling of one or several bodies: by how much the loads can grow
//! (docs/design/loaded-states.md, "Buckling").

use super::by_place::laws;
use super::check::{check, check_loads, refuse};
use super::leaning::{leaning, open_rim, Leaning};
use super::linear::{
    can_open, loaded_error, moves, options, settled, without_motion, Linear, Shape,
};
use super::modes::prestress;
use super::{
    compute_structure_on, Floating, JointKind, Load, StartGap, Structure, StructureResult,
};
use crate::compute::{start, vectors};
use crate::frequency::TONNE_PER_MM3;
use crate::{Action, AnalysisError, Meshed, Stage, Watch, MAX_MODES};
use glam::DVec3;
use kangal_fe::loaded::{lower_buckling, BucklingRequest};

/// What buckles a structure.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BucklingCase {
    /// The loads that grow with the factor.
    pub growing: Vec<Load>,
    /// Loads that stay as they are, such as the weight. The preload of bolts,
    /// the tension of struts and press fits always stay.
    pub standing: Vec<Load>,
    /// Displacements that restraints force on their faces stay too; usually
    /// they grow.
    pub motions_stand: bool,
    /// How many factors above zero, from the smallest on.
    pub positive: usize,
    /// How many below zero: for the loads turned round. Usually none.
    pub negative: usize,
}

/// A way to give way.
#[derive(Clone, Debug)]
pub struct BucklingShape {
    /// The growing loads times this make the structure buckle.
    pub factor: f64,
    /// Per node, the longest 1. How far it goes is not known.
    pub shape: Vec<DVec3>,
    /// What is left of the equations over their parts.
    pub remainder: f64,
}

/// What a buckling case gives.
#[derive(Clone, Debug)]
pub struct BucklingResult {
    pub shape: Shape,
    /// Above zero by rising factor, then below zero.
    pub factors: Vec<BucklingShape>,
    /// Factors beyond this would strain the material by 100 % and are not
    /// listed.
    pub beyond: f64,
    /// `false`: fewer than asked for were found though there may be more.
    pub complete: bool,
    /// The largest von Mises stress of the growing loads at factor 1, MPa.
    /// Where a factor times it is above the yield strength, the material gives
    /// way before the structure buckles.
    pub stress: f64,
    pub notes: Vec<String>,
}

impl BucklingResult {
    /// The smallest factor above zero; `None`: these loads do not make it
    /// buckle.
    pub fn first(&self) -> Option<f64> {
        self.factors.iter().map(|f| f.factor).find(|f| *f > 0.0)
    }
}

/// Computes the load factors of `case` on the meshes of
/// [`super::mesh_structure`]. [`Stage::Solve`] comes with each solution.
pub fn compute_buckling_on(
    structure: &Structure,
    meshed: &[&Meshed],
    case: &BucklingCase,
    watch: &mut Watch,
) -> Result<BucklingResult, AnalysisError> {
    check(structure)?;
    if structure.floating != Floating::Refused {
        return Err(refuse(
            "buckling needs a part that is held: the static case it is about has a free part"
                .into(),
        ));
    }
    check_loads(structure, &case.growing)?;
    check_loads(structure, &case.standing)?;
    if follows(&case.growing) || follows(&case.standing) {
        return Err(refuse(
            "a force that turns along with its faces can make a part swing up long before it \
             buckles, and a load factor would hide that: follow it as a nonlinear motion over time"
                .into(),
        ));
    }
    if !(1..=MAX_MODES).contains(&(case.positive + case.negative)) {
        return Err(AnalysisError::BadInput("the number of load factors"));
    }
    let mut notes = Vec::new();
    let held = if can_open(structure) {
        // What touches is that of all loads together at factor 1.
        let all = [case.growing.as_slice(), &case.standing].concat();
        let state = compute_structure_on(structure, meshed, &all, watch)?;
        settled(structure, Some(&state), &mut notes)
    } else {
        structure.clone()
    };
    let growing = growing_state(&held, meshed, case, watch)?;
    let standing = standing_state(&held, meshed, case, watch)?;
    let warm = laws(&held, meshed)?;
    if standing.is_some() && warm.iter().flatten().any(|l| l.is_strained()) {
        return Err(refuse(
            "the warmth of a body grows with the loads here, so nothing can stay beside them: \
             take off what stays, a preload or a press fit too"
                .into(),
        ));
    }
    start(watch, Stage::Solve)?;
    let states = |loads: &[Load], r: &StructureResult| prestress(&held, (loads, r));
    let own = states(&case.growing, &growing)?;
    let other = (standing.as_ref())
        .map(|r| states(&case.standing, r))
        .transpose()?;
    let linear = Linear::new(&held, meshed)?;
    // A pressure turns with its face, whatever way the wall leans.
    let pressed = [&case.growing, &case.standing].map(|l| leaning(meshed, l));
    let [grows, stands] = pressed;
    let (grows, stands) = (grows?, stands?);
    let of = |b: &super::Body| b.density.unwrap_or(0.0) * TONNE_PER_MM3;
    let request = BucklingRequest {
        growing: &own,
        standing: other.as_deref(),
        growing_pressures: &Leaning::following(&grows),
        standing_pressures: &Leaning::following(&stands),
        // Only what turns needs one, and that was asked for with its load.
        densities: &held.bodies.iter().map(of).collect::<Vec<_>>(),
        positive: case.positive,
        negative: case.negative,
    };
    let found = lower_buckling(linear.subject(), &request, &options(&watch.stopped));
    let found = found.map_err(|e| {
        loaded_error(
            e,
            "it buckles already under the loads that stay, before the others act",
        )
    })?;
    // No strain at all leaves no end to the factors.
    if found.modes.is_empty() && found.beyond.is_infinite() {
        return Err(AnalysisError::Condition(crate::NO_STRAIN.into()));
    }
    if found.keeps {
        notes.push(open_rim(!found.modes.is_empty()).into());
    }
    if held
        .joints
        .iter()
        .any(|j| matches!(j.kind, JointKind::Bolt(_)))
    {
        notes.push("the tension of a bolt does not stiffen the bolt itself".into());
    }
    if found
        .modes
        .first()
        .is_some_and(|m| (0.0..1.0).contains(&m.factor))
    {
        notes.push("it buckles before the loads are reached".into());
    }
    if found.modes.is_empty() {
        notes.push("these loads do not make it buckle, however large they are".into());
    } else if !found.complete {
        notes.push("not all of the factors asked for were found".into());
    }
    Ok(BucklingResult {
        shape: Shape::of(meshed),
        factors: (found.modes.iter())
            .map(|m| BucklingShape {
                factor: m.factor,
                shape: vectors(&m.shape),
                remainder: m.remainder,
            })
            .collect(),
        beyond: found.beyond,
        complete: found.complete,
        stress: growing.field.max_von_mises.value,
        notes,
    })
}

/// Does one of them turn along with its faces?
fn follows(loads: &[Load]) -> bool {
    let of = |l: &Load| match l {
        Load::Faces { action, .. } => matches!(action, Action::Remote { follows: true, .. }),
        _ => false,
    };
    loads.iter().any(of)
}

/// Only what grows: no preload, no press fit.
fn growing_state(
    held: &Structure,
    meshed: &[&Meshed],
    case: &BucklingCase,
    watch: &mut Watch,
) -> Result<StructureResult, AnalysisError> {
    let mut alone = if case.motions_stand {
        without_motion(held)
    } else {
        held.clone()
    };
    for joint in &mut alone.joints {
        match &mut joint.kind {
            JointKind::Bolt(bolt) => bolt.preload = None,
            JointKind::Faces { start, .. } => *start = StartGap::Closed,
            JointKind::Strut(strut) => strut.tension = 0.0,
            JointKind::Spring(_) | JointKind::Weld(_) | JointKind::Connector(_) => {}
        }
    }
    compute_structure_on(&alone, meshed, &case.growing, watch)
}

/// What stays; `None` when nothing does.
fn standing_state(
    held: &Structure,
    meshed: &[&Meshed],
    case: &BucklingCase,
    watch: &mut Watch,
) -> Result<Option<StructureResult>, AnalysisError> {
    let tight = held.joints.iter().any(|j| match &j.kind {
        JointKind::Bolt(bolt) => bolt.preload.is_some_and(|p| p != 0.0),
        JointKind::Faces { start, .. } => *start != StartGap::Closed,
        JointKind::Strut(strut) => strut.tension != 0.0,
        // What a connector is driven by counts as a motion.
        JointKind::Spring(_) | JointKind::Weld(_) | JointKind::Connector(_) => false,
    });
    let moved = case.motions_stand && moves(held);
    if case.standing.is_empty() && !tight && !moved {
        return Ok(None);
    }
    let still = if moved {
        held.clone()
    } else {
        without_motion(held)
    };
    compute_structure_on(&still, meshed, &case.standing, watch).map(Some)
}
