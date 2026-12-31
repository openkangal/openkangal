// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moving Field study (docs/design/moving-fields.md): what it asks for and
//! gives is `kangal_model::analysis::MOVING_FIELD`. The field runs over time
//! in `kangal-analysis`; by tables a block does.

mod by_tables;
mod outcome;
mod window;

pub(super) use window::WINDOW;

use super::magnetic::{body, gives, stack, turned};
use super::room::{meshes, on_bodies, space_room};
use crate::analysis::{Item, Load as Kept, Settings, Study, MOVING_FIELD};
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use glam::DVec3;
use kangal_analysis::electro::{
    compute_timed, FieldCourse, MagneticCase, MagneticExtra, MagneticGives, MagneticSource, Moved,
    TimedCase, Way,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::{AnalysisError, Watch};

struct MovingEngine;

fn course(s: &Settings, study: &Study) -> FieldCourse {
    match s.chosen("course") {
        "sine" => FieldCourse::Sine {
            frequency: s.get("frequency"),
            ahead: s.get("ahead"),
        },
        "table" => FieldCourse::Table(study.curve.clone()),
        _ => FieldCourse::Constant,
    }
}

/// What a coil gives, and the ohm outside of it when it is on a voltage.
fn coil(s: &Settings) -> (MagneticGives, Option<f64>) {
    let on_voltage = s.chosen("fed") == "voltage";
    let value = s.get(if on_voltage { "voltage" } else { "current" });
    let gives = MagneticGives::Coil {
        current: turned(s) * value,
        turns: s.get("turns"),
        way: Way::Wound,
        filled: s.get("filled"),
    };
    (gives, on_voltage.then(|| s.get("outside")))
}

fn moved(name: &str, on: Vec<BodyFace>, s: &Settings, bodies: &[BodyOf]) -> Moved {
    let density = |b: &BodyOf| {
        let own = b.material.as_ref()?.usable_density()?;
        Some(1e-9 * own)
    };
    let typed = s.get("mass");
    Moved {
        name: name.to_owned(),
        on,
        direction: match s.chosen("along") {
            "x" => DVec3::X,
            "y" => DVec3::Y,
            _ => DVec3::Z,
        },
        mass: (typed > 0.0).then_some(typed),
        density: bodies.iter().map(density).collect(),
        is_heavy: s.is_on("weight"),
        speed: (s.chosen("how") == "speed").then(|| s.get("speed")),
        load: s.get("load"),
        stiffness: s.get("stiffness"),
        damping: s.get("damping"),
        ends: [s.get("low"), s.get("high")],
        back: s.get("back"),
    }
}

impl OnBodies for MovingEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let own = (job.study.kind.form()).filter(|f| f.of.id == MOVING_FIELD.id);
        let own = own.ok_or(AnalysisError::BadInput("the settings of the field"))?;
        let s = &own.settings;
        let kelvin = job.kelvin();
        let on =
            |l: &Item<Kept>| on_bodies(job, bodies, &job.a.with_groups(&l.supports, &l.groups));
        let [timed, moves, still] = [0, 1, 4].map(|i| MOVING_FIELD.loads[i].id);
        let mut extra = MagneticExtra::default();
        let (mut sources, mut on_voltage) = (Vec::new(), Vec::new());
        let mut body_moves: Option<Moved> = None;
        let mut without = Vec::new();
        for l in &job.study.loads {
            let Kept::Form(f) = &l.what else { continue };
            let given = match f.of.id {
                id if id == timed => Some(coil(&f.settings)),
                id if id == moves => {
                    if body_moves.is_some() {
                        let why = "only one Moving Body can be in a study: pick all faces in it";
                        return Err(AnalysisError::Condition(format!("{}: {why}", l.name)));
                    }
                    body_moves = Some(moved(&l.name, on(l), &f.settings, bodies));
                    None
                }
                id if id == still => {
                    without.extend(on(l));
                    None
                }
                _ => {
                    extra.stacks.extend(stack(l, on(l), bodies, kelvin)?);
                    gives(&l.what).map(|g| (g, None))
                }
            };
            if let Some((gives, outside)) = given {
                on_voltage.push(outside);
                sources.push(MagneticSource {
                    name: l.name.clone(),
                    on: on(l),
                    gives,
                });
            }
        }
        // Sheets hold back the currents too.
        without.extend(extra.stacks.iter().flat_map(|s| s.on.iter().copied()));
        let case = TimedCase {
            field: MagneticCase {
                sources,
                bodies: (bodies.iter().zip(meshes(job, bodies)))
                    .map(|(b, mesh)| body(b, mesh, kelvin))
                    .collect::<Result<_, AnalysisError>>()?,
                room: space_room(s),
                around: s.get("permeability"),
                second_order: job.parabolic(),
                extra,
            },
            on_voltage,
            still: without,
            course: course(s, job.study),
            moved: body_moves,
            end: s.get("end"),
            within: s.get("within"),
        };
        if s.chosen("way") == "tables" {
            let counts = [s.count("ways"), s.count("currents")];
            return by_tables::compute(&case, counts, watch);
        }
        let found = compute_timed(&case, watch)?;
        let ids: Vec<_> = bodies.iter().filter_map(|b| b.id).collect();
        Ok(outcome::computed(found, &ids))
    }
}
