// SPDX-License-Identifier: AGPL-3.0-or-later
//! A study in which nothing at all acts is refused, and one that only partly does says
//! so (docs/design/nothing-acts.md).

use crate::analysis::{
    Driven, Filled, FlowHeat, HeatPass, Item, Load, LoadForm, Medium, Study, StudyKind,
    ALTERNATING, CRACK_CASE, CRACK_GROWTH, MOVING_FIELD, RANDOM_STRESS, SCATTERED, SECOND,
    SOLUTION, SWUNG_STRESS, WELD_ROOT,
};
use crate::analysis_bodies::{joining, taking};
use crate::engines::{Fed, Job};
use crate::material::Material;
use kangal_analysis::AnalysisError;
use kangal_field::larger;
use kangal_matdata::{Family, Property};

/// MPa and mm: rounding leaves more than this.
const NOTHING: f64 = 1e-12;

/// Why `job` is not worth computing: nothing acts in it, or in what it judges.
pub(crate) fn refusal(job: &Job) -> Option<AnalysisError> {
    let refuse = |text: String| Some(AnalysisError::Condition(text));
    if job.brought.is_empty() {
        if let Some(text) = job.study.nothing_drives() {
            return refuse(text.to_owned());
        }
    }
    let judges = matches!(job.study.kind.driven(), Some(Driven::Fed));
    if !judges || acts_itself(job.study) {
        return None;
    }
    let drives = |f: &&Fed| {
        let what = f.input.what.as_str();
        [SOLUTION, SECOND, RANDOM_STRESS, SWUNG_STRESS].contains(&what) || SCATTERED.contains(&what)
    };
    let mut names = Vec::new();
    for fed in job.fed.iter().filter(drives) {
        // One without the fields that are looked for has its own words.
        if size(fed, job.study.kind == StudyKind::Combined)? * fed.input.factor.abs() > NOTHING {
            return None;
        }
        let from = job.a.study(fed.input.from)?;
        names.push(match fed.input.factor == 0.0 {
            true => format!("{} is taken 0 times", from.name),
            false => format!("{} has no stress anywhere", from.name),
        });
    }
    match names.is_empty() {
        true => None,
        false => refuse(format!(
            "there is nothing to judge: {}. Load that study, or take another one",
            names.join(", ")
        )),
    }
}

/// The largest stress of `fed`, and with `moved` or its largest displacement; none: it
/// has neither.
fn size(fed: &Fed, moved: bool) -> Option<f64> {
    let mut most: Option<f64> = None;
    let mut take = |v: f64| most = Some(larger(most.unwrap_or(0.0), v.abs()));
    for step in &fed.fields.steps {
        step.stress.iter().flatten().for_each(|v| take(*v));
        step.von_mises.iter().for_each(|v| take(*v));
        if moved {
            step.displacement.iter().for_each(|u| take(u.length()));
        }
    }
    most
}

/// Has `study` something of its own beside the stresses that go into it: a pressure in
/// the crack, typed stresses, typed forces of a weld?
fn acts_itself(study: &Study) -> bool {
    let typed_root = |l: &Load| match l {
        Load::Form(f) => f.of.id == WELD_ROOT.id && f.settings.chosen("carries") == "typed",
        _ => false,
    };
    let cracks = [CRACK_GROWTH.id, CRACK_CASE.id];
    let crack = (study.kind.form()).is_some_and(|f| {
        let mut asked = f.settings.asked();
        cracks.contains(&f.of.id)
            && asked.any(|(s, _)| match s.id {
                "stress" => f.settings.chosen(s.id) == "typed",
                "enters" => f.settings.chosen(s.id) != "no",
                _ => false,
            })
    });
    crack || study.loads.iter().any(|l| typed_root(&l.what))
}

/// What of `job` does nothing though somebody may think it does.
pub(crate) fn notes(job: &Job) -> Vec<String> {
    let study = job.study;
    let mut out = Vec::new();
    let is_warm = matches!(
        study.kind,
        StudyKind::HeatSteady | StudyKind::HeatOverTime(_)
    );
    if is_warm {
        let electric = study.loads.iter().any(|l| l.what.is_electric());
        let unknown = unknown(job, |m| {
            let data = m.full_data();
            electric && data.family == Family::Metal && !data.has(Property::Resistivity)
        });
        if !unknown.is_empty() {
            out.push(format!(
                "no resistivity is given for {unknown}: no current is let through there"
            ));
        }
        if study.has_one_voltage() {
            out.push(
                "all voltages are the same, so no current flows and none warms the bodies".into(),
            );
        }
        for j in joining(job.a, &taking(job.a, job.source)) {
            if matches!(j.connection.heat, HeatPass::Conductance(h) if h <= 0.0) {
                let name = &j.connection.name;
                out.push(format!(
                    "{name} lets 0 W/(m\u{b2}\u{b7}K) pass: no heat at all"
                ));
            }
        }
    }
    if matches!(study.kind, StudyKind::Buckling { .. }) {
        let unknown = unknown(job, |m| m.yield_strength <= 0.0);
        if !unknown.is_empty() {
            out.push(format!(
                "whether the material yields before it buckles is not judged for {unknown}: no \
                 yield strength"
            ));
        }
    }
    if let Some(flow) = study.kind.flowing() {
        let still = matches!(flow.medium, Medium::Own(f) if f.expansion == 0.0);
        if still && flow.heat == FlowHeat::Rising {
            out.push(
                "warm fluid is to rise, but the expansion of this fluid is 0: nothing rises. Type \
                 its expansion"
                    .into(),
            );
        }
    }
    let shaken = matches!(
        study.kind,
        StudyKind::Harmonic(_) | StudyKind::MotionOverTime(_)
    );
    if let Some(by) = study.kind.shaking().filter(|_| shaken) {
        if study.curve.is_empty() && study.recording.is_none() {
            out.push(match by.by.axis() {
                Some(_) => "no table is given: the base is shaken with 1 g all the time".into(),
                None => "no table is given: the loads act once their size all the time".into(),
            });
        }
    }
    out.extend(study.loads.iter().filter_map(|l| {
        let why = empty(&l.what)?;
        Some(format!("{}: {why}", l.name))
    }));
    if study.swings_apart() {
        let still = |l: &&Item<Load>| study.swing_of(l.id).times == 0.0;
        for l in study.acting_loads().filter(still) {
            out.push(format!(
                "{} swings 0 times its size: it does nothing",
                l.name
            ));
        }
    }
    if without_current(study) {
        out.push("no current and no voltage drives the field: all of them are 0".into());
    }
    out
}

/// What `load` leaves out as it is set, though it stands there for something else.
fn empty(load: &Load) -> Option<&'static str> {
    let Load::Form(f) = load else { return None };
    let s = &f.settings;
    let is = |id: &str, choice: &str| s.chosen(id) == choice;
    match f.of.id {
        "no_eddy_currents" if is("made_of", "core") && s.get("core_loss") == 0.0 => {
            Some("its core loss is 0, so no heat of the core is counted")
        }
        "float_body" if is("is", "tank") && s.get("filled") > 0.0 && s.get("density") == 0.0 => {
            Some("the liquid in the tank has a density of 0 and weighs nothing")
        }
        "ground" if is("soil", "even") && s.get("bed") == 0.0 && s.get("grip") == 0.0 => {
            Some("bed and grip are 0, so the ground holds nothing")
        }
        _ => None,
    }
}

/// The bodies whose material `lacks` something, in words.
fn unknown(job: &Job, lacks: impl Fn(&Material) -> bool) -> String {
    let bodies = job.bodies().unwrap_or_default();
    let own = bodies
        .iter()
        .filter(|b| b.material.as_deref().is_some_and(&lacks));
    own.map(|b| b.name).collect::<Vec<_>>().join(", ")
}

/// Is it a field of coils of which none carries anything?
fn without_current(study: &Study) -> bool {
    let of_coils = [ALTERNATING.id, MOVING_FIELD.id];
    let is_field = (study.kind.form()).is_some_and(|f| of_coils.contains(&f.of.id));
    let drives = |f: &Filled<LoadForm>| {
        let mut asked = f.settings.asked();
        f.of.id == "magnet"
            || asked.any(|(s, v)| ["current", "voltage", "steady"].contains(&s.id) && v != 0.0)
    };
    let acts = |l: &Load| matches!(l, Load::Form(f) if drives(f));
    is_field && !study.loads.iter().any(|l| acts(&l.what))
}
