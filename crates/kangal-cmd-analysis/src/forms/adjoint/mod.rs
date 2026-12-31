// SPDX-License-Identifier: AGPL-3.0-or-later
//! Adjoint (docs/design/adjoint.md): how a result of a computed study changes
//! wherever its surface moves. An engine gives the change for every piece of
//! the skin (`engines::adjoint`); here it is spread over the picture and
//! turned into the changes with the parameters of the part. What the study
//! asks for and gives is `kangal_model::analysis::ADJOINT`.

mod again;
mod asked;
mod followed;
mod mass;
mod outcome;
mod places;
mod skin;
mod tolerance;
mod trials;
mod two;
mod window;

pub(crate) use followed::follow;
pub(super) use window::WINDOW;

use crate::analysis::SOLVED;
use crate::engines::adjoint::{of as engine_of, Sought};
use crate::engines::{Job, Outcome};
use asked::Asked;
use kangal_analysis::{AnalysisError, Watch};
use kangal_field::Sensitivity;
use outcome::Found;
use places::Places;
use skin::OnSkin;
use two::Together;

fn refuse(why: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

/// How the result changes with every piece of the skin.
fn sensitivity(
    of: &Job,
    bodies: &[crate::engines::BodyOf],
    skin: &OnSkin,
    sought: Sought,
) -> Result<Sensitivity, AnalysisError> {
    if sought == Sought::Mass {
        return mass::sensitivity(of, bodies, skin);
    }
    let name = &of.study.name;
    let (engine, takes) = engine_of(of.study.kind, sought).ok_or_else(|| {
        refuse(format!(
            "{name} is of the kind {}: how its {} changes with the shape cannot be computed yet; \
             the mass can, for every study",
            of.study.kind.about().base,
            asked::name(sought),
        ))
    })?;
    let mut inputs = of.study.inputs.iter();
    // What comes back into it changes with the shape as well.
    let known = of.study.back.is_empty() && inputs.all(|i| takes.contains(&i.what.as_str()));
    if !known || !of.brought.is_empty() {
        return Err(refuse(format!(
            "{name} takes results of other studies, which change with the shape too: that is \
             not computed yet"
        )));
    }
    let mut watch = Watch {
        stage: &mut |_| of.telling.part(0.0, 1),
        stopped: crate::progress::cancelled,
    };
    engine(of, bodies, sought, &mut watch)
}

fn compute(job: &Job) -> Outcome {
    const GONE: AnalysisError = AnalysisError::BadInput("the study it is of");
    let asked = Asked::of(job.study)?;
    let fed = job.fed.iter().find(|f| f.input.what == SOLVED);
    let fed = fed.ok_or(GONE)?;
    let study = job.a.study(fed.input.from).ok_or(GONE)?;
    let of = job.about(study);
    let bodies = of.bodies()?;
    let skin = OnSkin::new(&fed.fields.skin, &fed.solution.bodies, &bodies)?;
    let Together {
        change,
        goal,
        what,
        said,
    } = two::together(&of, &bodies, &skin, &asked)?;
    let radius = asked.radius(&change, skin.size());
    let raised = skin.raised(&change, radius.taken);
    if raised.iter().any(|v| !v.is_finite()) {
        return Err(AnalysisError::Solve(
            "the change with the shape is not a number at each place".into(),
        ));
    }
    let places = Places::new(&change, &skin);
    let trials = trials::look(job, &bodies, &places, asked.parameters, skin.size())?;
    let (checked, others) = (asked.checked, asked.others);
    let again = again::again(&of, &skin, goal, &trials.effects, checked, others)?;
    let found = Found {
        asked: &asked,
        of: of.study.name.as_str(),
        change: &change,
        what,
        beside: said,
        radius,
        alike: skin.alike(&change, radius.taken, &raised),
        raised,
        skin: &skin,
        trials,
        again,
    };
    Ok(found.computed(fed, &bodies))
}
