// SPDX-License-Identifier: AGPL-3.0-or-later
//! The result computed anew (docs/design/adjoint.md, "Checked by real steps"
//! and "Loads and material"): for dimensions a little larger and smaller, to
//! see whether what the adjoint says is so; and for the numbers of the study
//! and its material, which move no surface.

use super::trials::Effect;
use super::two::Goal;
use super::OnSkin;
use crate::analysis::{Analysis, ItemId, Study};
use crate::analysis_bodies::{is_structure, material_of_body};
use crate::analysis_source::Source;
use crate::design_bench::one_size::{hold, proposed};
use crate::doc::FeatureId;
use crate::engines::Job;
use crate::i18n::Lang;
use crate::material::Material;
use crate::params::{ParamKind, ParamRef};
use crate::progress;
use crate::workspace::design_trial::{DesignChange, DesignTrial};
use kangal_analysis::AnalysisError;

/// A real step moves the surface by this part of the size of the bodies: far
/// more than what another mesh does to the result.
const STEP: f64 = 0.01;
/// And is no more than this part of a length.
const OF_LENGTH: f64 = 0.1;
/// The steps for loads and material, as a part of each.
const PERCENT: f64 = 0.01;
/// The straight line is off by this part of the change at the end of the range
/// that is told.
const OFF: f64 = 0.1;
/// Good, and usable for the direction.
const GOOD: f64 = 0.1;
const FAIR: f64 = 0.35;
/// So many numbers of the study are tried at most.
const MOST: usize = 24;

/// A dimension computed on both sides.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Checked {
    pub(super) name: String,
    pub(super) kind: ParamKind,
    /// The step to each side.
    pub(super) step: f64,
    /// The change for 1 more: by the adjoint, and by the two computations.
    pub(super) told: f64,
    pub(super) seen: f64,
    /// So far the straight line holds.
    pub(super) holds: f64,
}

impl Checked {
    /// `values`: smaller, as it is, larger.
    fn of(e: &Effect, step: f64, values: [f64; 3]) -> Checked {
        let [less, now, more] = values;
        let seen = (more - less) / (2.0 * step);
        let bend = (more + less - 2.0 * now) / (step * step);
        Checked {
            name: e.name.clone(),
            kind: e.kind,
            step,
            told: e.of_one,
            seen,
            holds: 2.0 * OFF * seen.abs() / bend.abs().max(f64::MIN_POSITIVE),
        }
    }

    pub(super) fn verdict(&self) -> &'static str {
        let larger = self.told.abs().max(self.seen.abs());
        let off = (self.told - self.seen).abs();
        if off <= GOOD * larger {
            "agrees"
        } else if off <= FAIR * larger {
            "the direction is right, the amount is rough"
        } else if self.told * self.seen > 0.0 {
            "the direction is right, the amount is not"
        } else {
            "do not trust it: it goes the other way"
        }
    }
}

/// A load, a number of a support or a value of the material.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Other {
    pub(super) name: String,
    pub(super) kind: ParamKind,
    pub(super) now: f64,
    /// With 1 % more of it.
    pub(super) of_percent: f64,
}

/// What came of computing again.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Again {
    pub(super) checked: Vec<Checked>,
    pub(super) others: Vec<Other>,
    pub(super) failed: Vec<(String, String)>,
}

struct Bench<'j, 'a> {
    job: &'j Job<'a>,
    skin: &'j OnSkin<'j>,
    goal: Goal,
    /// With the element sizes of the design as it is.
    a: Analysis,
}

impl Bench<'_, '_> {
    fn value(&self, a: &Analysis, source: &Source) -> Result<f64, String> {
        let job = self.job.again(a, source).ok_or("the study is gone")?;
        let words = |e: AnalysisError| e.to_string();
        let bodies = job.bodies().map_err(words)?;
        let value = self.goal.value(&job, &bodies, self.skin).map_err(words)?;
        value
            .is_finite()
            .then_some(value)
            .ok_or("it gives no number".into())
    }

    fn checked(&self, trial: &mut DesignTrial, e: &Effect) -> Result<Checked, String> {
        let mut step = STEP * self.skin.size() / e.way;
        if e.kind == ParamKind::Length && e.now != 0.0 {
            step = step.min(OF_LENGTH * e.now.abs());
        }
        let mut at = |by: f64| -> Result<f64, String> {
            let change = DesignChange {
                document: e.document.clone(),
                parameter: e.target.clone(),
                value: e.now + by,
            };
            let source = progress::apart(|| trial.with(&[change], Lang::default()))?;
            self.value(&self.a, &source)
        };
        let values = [at(-step)?, at(0.0)?, at(step)?];
        Ok(Checked::of(e, step, values))
    }

    /// `with`: the analysis with so many times of a value.
    fn percent(&self, with: impl Fn(f64) -> Option<Analysis>) -> Result<Option<f64>, String> {
        let [Some(more), Some(less)] = [1.0, -1.0].map(|s| with(1.0 + s * PERCENT)) else {
            return Ok(None);
        };
        let more = self.value(&more, self.job.source)?;
        let less = self.value(&less, self.job.source)?;
        Ok(Some(0.5 * (more - less)))
    }
}

/// The study and what goes into it.
fn about<'a>(a: &'a Analysis, study: &'a Study) -> Vec<&'a Study> {
    let from = study.inputs.iter().filter_map(|i| a.study(i.from));
    std::iter::once(study).chain(from).collect()
}

/// A value of a material: its name, and it.
type Value = (&'static str, fn(&mut Material) -> &mut f64);

const VALUES: [Value; 4] = [
    ("Young's modulus (MPa)", |m| &mut m.young_modulus),
    ("Poisson's ratio", |m| &mut m.poisson_ratio),
    ("density (kg/m³)", |m| &mut m.density),
    ("thermal expansion (1/K)", |m| &mut m.thermal_expansion),
];

/// The materials of `studies` by their places, with their names.
fn materials(job: &Job, studies: &[&Study]) -> Vec<(ParamRef, String, Material)> {
    let of = |(at, name): (ParamRef, String)| {
        let ParamRef::Feature { feature, .. } = &at else {
            return None;
        };
        let own = match job.a.body(feature.0) {
            Some(b) if is_structure(job.a) => {
                material_of_body(job.a, job.study, job.source, b)?.into_owned()
            }
            Some(_) => return None,
            None => {
                let study = studies.iter().find(|s| s.id == feature.0)?;
                job.about(study).material().ok()?.into_owned()
            }
        };
        Some((at, name, own))
    };
    job.a.material_places().into_iter().filter_map(of).collect()
}

impl Again {
    fn others(&mut self, bench: &Bench) -> Result<(), AnalysisError> {
        let (job, a) = (bench.job, &bench.a);
        let studies = about(job.a, job.study);
        let mut own: Vec<ItemId> = Vec::new();
        for s in &studies {
            own.push(s.id);
            own.extend(s.loads.iter().map(|l| l.id));
            own.extend(s.restraints.iter().map(|r| r.id));
        }
        let is_own = |at: &ParamRef| matches!(at, ParamRef::Feature { feature: FeatureId(id), .. } if own.contains(id));
        let numbers = a.own_numbers().into_iter().map(|n| n.row);
        let numbers =
            numbers.filter(|r| is_own(&r.target) && r.kind != ParamKind::Integer && r.value != 0.0);
        for r in numbers.take(MOST) {
            let with = |part: f64| {
                let mut a = a.clone();
                a.set_own_number(&r.target, part * r.value).then_some(a)
            };
            self.take(&r.name, r.kind, r.value, bench.percent(with))?;
        }
        for (at, name, material) in materials(job, &studies) {
            for (what, value) in VALUES {
                let now = *value(&mut material.clone());
                if now == 0.0 {
                    continue;
                }
                let with = |part: f64| {
                    let (mut a, mut m) = (a.clone(), material.clone());
                    *value(&mut m) *= part;
                    a.set_material_at(&at, m).then_some(a)
                };
                let done = bench.percent(with);
                self.take(&format!("{name}: {what}"), ParamKind::Real, now, done)?;
            }
        }
        self.others
            .sort_by(|a, b| b.of_percent.abs().total_cmp(&a.of_percent.abs()));
        Ok(())
    }

    /// What does nothing is left out.
    fn take(
        &mut self,
        name: &str,
        kind: ParamKind,
        now: f64,
        done: Result<Option<f64>, String>,
    ) -> Result<(), AnalysisError> {
        if progress::cancelled() {
            return Err(AnalysisError::Stopped);
        }
        match done {
            Ok(Some(of_percent)) if of_percent != 0.0 => self.others.push(Other {
                name: name.to_owned(),
                kind,
                now,
                of_percent,
            }),
            Ok(_) => {}
            Err(why) => self.failed.push((name.to_owned(), why)),
        }
        Ok(())
    }
}

/// Computes the first `checked` of `effects` with real steps, and with `others`
/// the numbers of the study.
pub(super) fn again(
    job: &Job,
    skin: &OnSkin,
    goal: Goal,
    effects: &[Effect],
    checked: usize,
    others: bool,
) -> Result<Again, AnalysisError> {
    let mut out = Again::default();
    // The mass follows from the shape: there is nothing to solve.
    if goal.is_of_shape() || (checked == 0 && !others) {
        return Ok(out);
    }
    let mut a = job.a.clone();
    hold(&mut a, &proposed(job.a, job.source));
    let bench = Bench { job, skin, goal, a };
    if checked > 0 {
        if let Some(mut trial) = progress::apart(|| DesignTrial::of(job.source)) {
            for e in effects.iter().take(checked) {
                let done = bench.checked(&mut trial, e);
                if progress::cancelled() {
                    return Err(AnalysisError::Stopped);
                }
                match done {
                    Ok(c) => out.checked.push(c),
                    Err(why) => out.failed.push((e.name.clone(), why)),
                }
            }
        }
    }
    if others {
        out.others(&bench)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(told: f64, values: [f64; 3]) -> Checked {
        let mut e = super::super::trials::effect_for_tests(ParamKind::Length, told);
        e.now = 10.0;
        Checked::of(&e, 0.5, values)
    }

    #[test]
    fn a_verdict_says_how_near_it_is() {
        // x² at 10: 20 for 1 more, straight within a tenth up to 2.
        let c = checked(20.0, [90.25, 100.0, 110.25]);
        assert!((c.seen - 20.0).abs() < 1e-9 && (c.holds - 2.0).abs() < 1e-9);
        assert_eq!(c.verdict(), "agrees");
        assert!(checked(15.0, [90.25, 100.0, 110.25])
            .verdict()
            .contains("rough"));
        assert!(checked(5.0, [90.25, 100.0, 110.25])
            .verdict()
            .contains("is not"));
        assert!(checked(-20.0, [90.25, 100.0, 110.25])
            .verdict()
            .contains("other way"));
    }
}
