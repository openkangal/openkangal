// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solves a case: rounds of momentum, pressure and the further equations,
//! until nothing changes or for each step in time.

mod arriving;
mod edges;
pub(crate) mod friction;
mod gentle;
mod judge;
mod leads;
mod marching;
mod medium;
mod mirrors;
mod momentum;
mod outcome;
mod pacer;
mod passing;
mod pressure;
mod push;
mod reach;
mod rounds;
mod rubbing;
mod settle;
mod state;
mod still;
mod stirred;
mod watched;
mod zones;

pub(crate) use edges::{Edges, Meets};
pub(crate) use leads::{leads, pressed_leads, Lead, Near};
pub(crate) use medium::Medium;
pub(crate) use mirrors::Mirrors;
pub(crate) use passing::Passing;
pub(crate) use push::Push;
pub(crate) use reach::{hold, parts as reaching, pressed, Reach};
pub(crate) use rounds::{weights, Before, Past, Solver, STRAIGHT, STRAIGHT_TURBULENT};
pub(crate) use state::{mean_flow, mean_slope, Slopes, State};
pub(crate) use zones::{share_of, ZoneShares};

use crate::bodies::Bodies;
use crate::fluid::Kind;
use crate::{
    Case, Condition, Corrections, Flow, FlowError, March, Marched, Mesh, Options, Rule, Start,
    Turbulence, Watch,
};

/// Computes the flow of `case` on `mesh`.
pub fn solve(
    mesh: &Mesh,
    case: &Case,
    options: &Options,
    watch: &mut Watch,
) -> Result<Flow, FlowError> {
    check(mesh, case, options)?;
    let mut options = options.clone();
    if let Some(start) = before(mesh, case, &options, watch)? {
        options.start = Some(start);
    }
    let time = options.time;
    let mut solver = Solver::new(mesh, case, options)?;
    if let Some(time) = time {
        let plain = March::default();
        let ran = solver.in_time(time, &plain, watch, &mut |_, _| {})?;
        return Ok(ran.flow);
    }
    solver.steady(watch)?;
    Ok(solver.outcome())
}

/// The same for a flow over time (`options.time`), whose steps, means and moments `march` says;
/// `moment` gets the time, s, and the flow at each of these.
pub fn solve_march(
    mesh: &Mesh,
    case: &Case,
    options: &Options,
    watch: &mut Watch,
    march: &March,
    moment: &mut dyn FnMut(f64, Flow),
) -> Result<Marched, FlowError> {
    check(mesh, case, options)?;
    let time = options.time.ok_or(FlowError::BadInput("the time"))?;
    march.check()?;
    if matches!(case.turbulence, Turbulence::Followed(_)) && march.by_error.is_some() {
        return Err(FlowError::BadInput(
            "steps found from their error where eddies are followed: these want steps that are alike",
        ));
    }
    let mut solver = Solver::new(mesh, case, options.clone())?;
    solver.in_time(time, march, watch, moment)
}

/// Refuses values that make no sense, each with its name.
pub(crate) fn check(mesh: &Mesh, case: &Case, options: &Options) -> Result<(), FlowError> {
    if mesh.fluid == 0 {
        return Err(FlowError::Empty);
    }
    if mesh.sector.is_some() && mesh.cells() > mesh.fluid {
        return Err(FlowError::BadInput(
            "a sector of a wheel, whose solid is not computed with it",
        ));
    }
    let positive = |v: f64, name| {
        if v > 0.0 && v.is_finite() {
            Ok(())
        } else {
            Err(FlowError::BadInput(name))
        }
    };
    positive(case.fluid.density, "density")?;
    positive(case.fluid.viscosity, "viscosity")?;
    if case.heat != crate::Heat::None {
        positive(case.fluid.conductivity, "conductivity")?;
        positive(case.fluid.heat_capacity, "heat capacity")?;
        if mesh.cells() > mesh.fluid {
            Bodies::of(case).check(mesh, options.time.is_some())?;
        }
    }
    stirring(mesh, case)?;
    if matches!(case.turbulence, Turbulence::Followed(_)) && options.time.is_none() {
        return Err(FlowError::BadInput(
            "eddies that are followed, which a steady flow has not",
        ));
    }
    if options.time.is_some() && case.corrections.onset == crate::Onset::ByStream {
        return Err(FlowError::BadInput(
            "where layers turn turbulent by what the stream brings, over time",
        ));
    }
    let others = case.others.iter();
    let all = others.map(|o| (o.fluid, o.changes.clone()));
    for (fluid, changes) in all.chain([(case.fluid, case.changes.clone())]) {
        positive(fluid.density, "density")?;
        positive(fluid.viscosity, "viscosity")?;
        Kind::new(fluid, changes).check(case)?;
    }
    let shears = |c: &crate::Changes| c.shear.is_some();
    if options.time.is_some()
        && (shears(&case.changes) || case.others.iter().any(|o| shears(&o.changes)))
    {
        return Err(FlowError::BadInput(
            "a viscosity that follows the shear in a flow over time",
        ));
    }
    if case.rubs_warm && case.heat == crate::Heat::None {
        return Err(FlowError::BadInput(
            "friction that warms a flow without heat",
        ));
    }
    if let Some(s) = &case.shine {
        if case.heat == crate::Heat::None || case.burning.is_some() {
            return Err(FlowError::BadInput(
                "walls that shine in a flow without heat, or beside a flame",
            ));
        }
        s.check(mesh)?;
    }
    if let Some(b) = &case.burning {
        b.check(case, options.time.is_some())?;
    }
    if let Some(spreads) = case.substance {
        positive(spreads, "spreading of the substance")?;
    }
    if let Some(f) = &case.fed {
        let mixed = case.burning.is_some() || case.gases.is_some() || case.age;
        if options.time.is_some() || mixed || !f.fits(mesh.fluid) {
            return Err(FlowError::BadInput("what flies through the flow"));
        }
    }
    if let Some(g) = &case.gases {
        g.check(case)?;
    }
    if case.age && case.burning.is_some() {
        return Err(FlowError::BadInput("the age of a gas that burns"));
    }
    if !case.drive.is_finite() {
        return Err(FlowError::BadInput("the driving force"));
    }
    for (_, c) in &case.conditions {
        if let Condition::Grille { loss, .. } = c {
            if !(*loss >= 0.0 && loss.is_finite()) {
                return Err(FlowError::BadInput("the loss of a grille"));
            }
        }
    }
    case.rotors.iter().try_for_each(|r| r.check())?;
    for z in &case.zones {
        if let Rule::FanCurve(f) = z.rule {
            positive(f.thickness, "thickness of the fan")?;
            positive(f.direction.length(), "direction of the fan")?;
            positive(f.most, "what the fan moves at most")?;
        }
        if let Rule::Fan {
            thickness,
            direction,
            ..
        } = z.rule
        {
            positive(thickness, "thickness of the fan")?;
            positive(direction.length(), "direction of the fan")?;
        }
    }
    if !(options.relax > 0.0 && options.relax <= 1.0) {
        return Err(FlowError::BadInput("the part of the new velocity taken"));
    }
    if let Some(t) = options.time {
        positive(t.step, "the step in time")?;
    }
    if (options.upstream).is_some_and(|part| options.time.is_none() || !(0.0..=1.0).contains(&part))
    {
        return Err(FlowError::BadInput(
            "the part from upstream, which is 0 to 1 and of a flow over time",
        ));
    }
    Ok(())
}

/// Refuses equations of the turbulence, and corrections, that do not go with the rest.
fn stirring(mesh: &Mesh, case: &Case) -> Result<(), FlowError> {
    let own = case.corrections;
    if let Turbulence::Tunable(t) = &case.turbulence {
        if let Some(name) = t.wrong() {
            return Err(FlowError::BadInput(name));
        }
    }
    let single = case.turbulence == Turbulence::Stresses;
    let turns = case
        .zones
        .iter()
        .any(|z| matches!(z.rule, Rule::Turning(_)));
    let followed = matches!(case.turbulence, Turbulence::Followed(_));
    if let Turbulence::Followed(f) = case.turbulence {
        if !(f.small > 0.0 && f.small < 1.0) || f.enters.is_some_and(|l| !(l > 0.0)) {
            return Err(FlowError::BadInput("how eddies are followed"));
        }
    }
    let simple = case.heat == crate::Heat::None
        && case.burning.is_none()
        && case.substance.is_none()
        && case.gases.is_none()
        && !case.age
        && own == Corrections::default()
        && !case.fluid_changes()
        && mesh.sector.is_none();
    let wrong = [
        (
            followed && !simple,
            "eddies that are followed in a flow with heat, a flame, a carried substance, gases, the \
             age of the fluid, a fluid that changes or corrections of the turbulence, or in a part that repeats around an axis",
        ),
        (
            followed && turns,
            "eddies that are followed in a zone that turns",
        ),
        (
            single && (mesh.sector.is_some() || turns),
            "one equation for each stress in a part that turns or repeats around an axis",
        ),
        (
            single && own != Corrections::default(),
            "a correction for swirl, corners or warm layers beside the single stresses",
        ),
        (
            case.turbulence == Turbulence::Quick && own.warm_layers,
            "a correction for warm layers with the one quick equation",
        ),
    ];
    let rough =
        (case.conditions.iter()).any(|(_, c)| matches!(c, Condition::Wall(w) if w.roughness > 0.0));
    if followed && rough {
        return Err(FlowError::BadInput(
            "eddies that are followed beside rough walls",
        ));
    }
    let onset = match case.turbulence {
        Turbulence::Laminar => None,
        by => own.onset.refused(by, turns, rough),
    };
    match (wrong.into_iter().find(|w| w.0).map(|w| w.1)).or(onset) {
        Some(name) => Err(FlowError::BadInput(name)),
        None => Ok(()),
    }
}

/// The flow with the usual equations that one with an equation for each stress begins from:
/// from rest it settles badly. `None`: it needs none.
fn before(
    mesh: &Mesh,
    case: &Case,
    options: &Options,
    watch: &mut Watch,
) -> Result<Option<Start>, FlowError> {
    let known = (options.start.as_ref()).is_some_and(|s| s.k.len() == mesh.fluid);
    if case.turbulence != Turbulence::Stresses || options.time.is_some() || known {
        return Ok(None);
    }
    let usual = Case {
        turbulence: Turbulence::Sst,
        ..case.clone()
    };
    let mut solver = Solver::new(mesh, &usual, options.clone())?;
    solver.steady(watch)?;
    Ok(Some(solver.outcome().as_start()))
}

#[cfg(test)]
#[path = "../solve_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../followed_tests.rs"]
mod followed_tests;

#[cfg(test)]
#[path = "../gentle_tests.rs"]
mod gentle_tests;

#[cfg(test)]
#[path = "../march_tests.rs"]
mod march_tests;

#[cfg(test)]
#[path = "../slice_tests.rs"]
mod slice_tests;

#[cfg(test)]
#[path = "../solve_sector_tests.rs"]
mod sector_tests;

#[cfg(test)]
#[path = "../rough_tests.rs"]
mod rough_tests;
