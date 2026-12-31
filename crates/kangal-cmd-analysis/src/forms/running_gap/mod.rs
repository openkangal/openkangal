// SPDX-License-Identifier: AGPL-3.0-or-later
//! Running Gap study (docs/design/running-gap.md): a rotor and its housing at
//! moments of a run, warmed and turning, and the gap between them. What it asks
//! for and gives is `kangal_model::analysis::RUNNING_GAP`.

mod help;
mod outcome;
mod run;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Item, Load as Kept, Settings, Study, RUNNING_GAP};
use crate::analysis_bodies::{face_among, taking, Taking};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_case::per_second;
use crate::analysis_structure::case_of;
use crate::build::Shape;
use crate::engines::turning_axis::line;
use crate::engines::warm_course::WarmCourse;
use crate::engines::{on_faces, Job, OnMesh, Outcome};
use crate::material::Material;
use kangal_analysis::gap::{GapWatch, TurningLine};
use kangal_analysis::structure::{self, BodyFace, Joint, JointKind, Load, Structure};
use kangal_analysis::{AnalysisError, Meshed, Watch};
use outcome::{AtMoment, Found};
use run::{moments, Moment};
use std::borrow::Cow;

struct GapEngine;

fn refuse(text: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(text.into())
}

const TWO_BODIES: &str = "a gap lies between two bodies: add the housing to the analysis as a \
                          body of its own beside the part that turns";

/// The rows of the schedule of the turning side `l`, one row without any.
fn schedule(l: &Item<Kept>, s: &Settings) -> Vec<Vec<f64>> {
    match s.is_on("over_time") {
        true => l.rows.clone(),
        false => vec![vec![0.0, s.get("speed"), 1.0]],
    }
}

fn turning_side(study: &Study) -> Result<(&Item<Kept>, Settings), AnalysisError> {
    let id = RUNNING_GAP.loads[0].id;
    let all: Vec<_> = study.loads.iter().filter(|l| l.what.is_form(id)).collect();
    match all.as_slice() {
        [one] => match one.what {
            Kept::Form(f) => Ok((one, f.settings)),
            _ => Err(AnalysisError::BadInput("the turning side")),
        },
        _ => Err(refuse(format!(
            "{} needs one Turning Side, not {}: pick all its faces in one",
            study.name,
            all.len()
        ))),
    }
}

/// Which faces lie at the gap, and what turns.
struct Sides {
    turning: Vec<BodyFace>,
    standing: Vec<BodyFace>,
    /// The bodies that turn.
    bodies: Vec<usize>,
    line: TurningLine,
    rows: Vec<Vec<f64>>,
}

impl Sides {
    fn of(job: &Job, on: &[Taking]) -> Result<Sides, AnalysisError> {
        let (own, settings) = turning_side(job.study)?;
        let faces = |of: &dyn Fn(&Item<Kept>) -> bool| -> Vec<BodyFace> {
            let loads = job.study.loads.iter().filter(|l| of(l));
            let supports = loads.flat_map(|l| job.a.with_groups(&l.supports, &l.groups));
            let mut out: Vec<(usize, usize)> =
                supports.filter_map(|s| face_among(on, &s)).collect();
            out.sort_unstable();
            out.dedup();
            let of = |(body, face)| BodyFace { body, face };
            out.into_iter().map(of).collect()
        };
        let form = |i: usize| move |l: &Item<Kept>| l.what.is_form(RUNNING_GAP.loads[i].id);
        let [turning, standing, along] = [0, 1, 2].map(|i| faces(&form(i)));
        if standing.is_empty() {
            return Err(refuse(
                "say with Standing Side which faces of the housing lie at the gap",
            ));
        }
        let mut bodies: Vec<usize> = turning.iter().chain(&along).map(|f| f.body).collect();
        bodies.sort_unstable();
        bodies.dedup();
        if let Some(both) = standing.iter().find(|f| bodies.contains(&f.body)) {
            return Err(refuse(format!(
                "{} cannot both turn and stand still",
                on[both.body].entry.name
            )));
        }
        let shapes: Vec<&Shape> = on.iter().map(|t| t.solid).collect();
        let (point, along) = line(&own.name, &settings, &shapes, &turning)?;
        Ok(Sides {
            line: TurningLine { point, along },
            rows: schedule(own, &settings),
            turning,
            standing,
            bodies,
        })
    }

    /// Does it hold the two sides of the gap together?
    fn is_crossed_by(&self, joint: &Joint) -> bool {
        let JointKind::Faces { first, second, .. } = &joint.kind else {
            return false;
        };
        let touches = |own: &[BodyFace], side: &[BodyFace]| own.iter().any(|f| side.contains(f));
        let from = |a: &[BodyFace], b: &[BodyFace]| {
            touches(a, &self.turning) && touches(b, &self.standing)
        };
        from(first, second) || from(second, first)
    }

    /// Takes those joints out, and says so: a new analysis connects bodies that
    /// nearly touch, and so lays one across a narrow gap, which could not
    /// close then.
    fn free(&self, joints: &mut Vec<Joint>) -> Vec<String> {
        let (out, left): (Vec<Joint>, Vec<Joint>) =
            joints.drain(..).partition(|j| self.is_crossed_by(j));
        *joints = left;
        let note = |j: &Joint| {
            format!(
                "{} is left out here: it would hold both sides of the gap together",
                j.name
            )
        };
        out.iter().map(note).collect()
    }

    fn spin(&self, m: &Moment) -> Load {
        Load::Turning {
            bodies: self.bodies.clone(),
            point: self.line.point,
            direction: self.line.along,
            speed: per_second(m.speed),
        }
    }
}

/// The bodies as stiff as they are at the mean temperature `kelvin` of each; one
/// whose data do not reach so far stays as it is, and is named.
fn soften(
    structure: &mut Structure,
    materials: &[Cow<Material>],
    kelvin: &[f64],
    unknown: &mut Vec<String>,
) {
    for ((body, own), kelvin) in structure.bodies.iter_mut().zip(materials).zip(kelvin) {
        match own.full_data().isotropic_at(*kelvin) {
            Ok((young, poisson)) => body.material = kangal_analysis::Material { young, poisson },
            Err(_) => {
                let note = format!(
                    "{}: the stiffness of {} is not known at {kelvin:.0} K: that of the analysis \
                     is used",
                    body.name, own.name
                );
                if !unknown
                    .iter()
                    .any(|n| n.starts_with(&format!("{}:", body.name)))
                {
                    unknown.push(note);
                }
            }
        }
    }
}

impl OnMesh for GapEngine {
    /// Each moment is a static solution: the equations, then the stresses.
    fn stages(&self, study: &Study) -> usize {
        let count = study.kind.form().map_or(1, |f| f.settings.count("moments"));
        let rows = turning_side(study).map_or(0, |(l, _)| l.rows.len());
        2 * (count + rows)
    }

    fn refusal(&self, _job: &Job, _solid: &Shape) -> Option<AnalysisError> {
        Some(refuse(TWO_BODIES))
    }

    fn on_solid(&self, _: &Job, _: &Shape, _: &Meshed, _: &mut Watch) -> Outcome {
        Err(refuse(TWO_BODIES))
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        const GONE: AnalysisError = AnalysisError::BadInput("the settings of the gap");
        let asked = job.study.kind.form().ok_or(GONE)?.settings;
        let on = taking(job.a, job.source);
        let sides = Sides::of(job, &on)?;
        let case = case_of(job.a, job.study, job.source, meshes.plan(job.a, job.study)?)?;
        let mut structure = case.structure;
        let mut notes = sides.free(&mut structure.joints);
        // The sides of the gap load nothing themselves.
        let idle = |l: &Load| matches!(l, Load::Gravity { pull } if pull.length() == 0.0);
        let others: Vec<Load> = case.loads.into_iter().filter(|l| !idle(l)).collect();
        structure::check_structure(&structure, &others)?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let warm = WarmCourse::of(job, meshes, watch)?;
        let meshed: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        let faces = [&sides.turning[..], &sides.standing[..]];
        let gap = GapWatch::new(&structure, &meshed, faces[0], faces[1], sides.line)?;
        let until = warm.as_ref().map_or(0.0, WarmCourse::end);
        let materials = job.materials();
        let mut all = Vec::new();
        for moment in moments(&sides.rows, until, asked.count("moments")) {
            let mut loads: Vec<Load> = others.iter().map(|l| l.times(moment.share)).collect();
            loads.push(sides.spin(&moment));
            if let Some(warm) = &warm {
                let now = warm.at(moment.time, &meshed, asked.get("drawn_at"))?;
                soften(&mut structure, &materials, &now.mean, &mut notes);
                loads.push(now.load);
            }
            let r = structure::compute_structure_on(&structure, &meshed, &loads, watch)?;
            for n in &r.notes {
                if !notes.contains(n) {
                    notes.push(n.clone());
                }
            }
            all.push(AtMoment {
                gaps: gap.at(&r.field.displacement, asked.get("off")),
                moment,
                state: r,
            });
        }
        let found = Found {
            asked: &asked,
            watch: &gap,
            all,
            warmed: warm.is_some(),
            notes,
        };
        let mut out = found.computed(job, &case.bodies);
        out.fields = on_faces(out.fields, &meshed);
        Ok(out)
    }
}
