// SPDX-License-Identifier: AGPL-3.0-or-later
//! Filled Part study (docs/design/sound.md, "Together with what it holds"): the
//! modes of the bodies with the air or liquid in them, and those of the empty
//! bodies beside.

mod window;

pub(in crate::forms) use window::WINDOW;

use super::room::{faces_of, placed, Enclosed};
use super::words::say_fineness;
use super::{asked, medium};
use crate::analysis::{
    FieldValues, FormCell, FormValues, ItemId, Settings, Study, Values, Weight, FILLED_PART,
    LOADED, ROOM_OPENING, SOUND_SHAPE,
};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::{case_of, solved_bodies};
use crate::build::Shape;
use crate::engines::loaded::single;
use crate::engines::{on_faces, Computed, Job, OnMesh, Outcome, Parts};
use glam::DVec3;
use kangal_analysis::structure::{
    compute_filled_modes_on, compute_loaded_modes_on, compute_structure_modes_on,
    compute_structure_on, skin_of, Filled, FilledMode, Load, Structure,
};
use kangal_analysis::{AnalysisError, MeshSpec, Meshed, Watch};
use std::sync::Arc;

struct FilledPartEngine;

/// mm/s².
const GRAVITY: f64 = 9806.65;
/// More than this part left of the equations is reported.
const GOOD: f64 = 1e-4;
/// Less than this part of the walls of the space on the bodies is reported.
const TOUCHES: f64 = 0.99;
/// Who swings: so much of the energy, or so little, is in the bodies.
const MOSTLY: f64 = 0.7;

fn who(m: &FilledMode) -> &'static str {
    if m.in_part >= MOSTLY {
        "the part"
    } else if m.in_part <= 1.0 - MOSTLY {
        "the filling"
    } else {
        "both"
    }
}

/// What the bodies hold, and which of its faces are open to the air.
fn filling(job: &Job, s: &Settings) -> Result<(Enclosed, Vec<usize>), AnalysisError> {
    let bodies = job.bodies()?;
    let openings = placed(job, &bodies, &ROOM_OPENING);
    let open = openings
        .iter()
        .filter(|o| o.settings.chosen("end") != "lid");
    let open = faces_of(open);
    let mut held = Enclosed::of(&bodies, true, &faces_of(&openings))?;
    if s.chosen("fill") == "level" {
        held = held.filled_to(DVec3::AXES[s.count("up")], s.get("level"))?;
    }
    let mut free = held.on(&open);
    // A wall of the same face that carries the rim is no opening.
    let walls = held.walls();
    free.retain(|f| !walls.contains(f));
    free.extend(held.surface());
    Ok((held, free))
}

fn compute(
    job: &Job,
    structure: &Structure,
    stands: Option<(&Structure, &[Load])>,
    meshed: &[&Meshed],
    bodies: &[ItemId],
    watch: &mut Watch,
) -> Outcome {
    let s = asked(job.study, &FILLED_PART)?;
    let medium = medium(&s);
    let (held, free) = filling(job, &s)?;
    let size = match s.get("elements") {
        own if own > 0.0 => own,
        _ => held.affordable(MeshSpec::of(&held.solid).size)?,
    };
    let fluid = held.mesh(size, watch)?;
    let count = s.count("modes");
    let sloshes = s.chosen("surface") == "sloshes";
    let filled = Filled {
        meshed: &fluid,
        medium,
        wet: &held.walls(),
        free: &free,
        gravity: sloshes.then_some(GRAVITY),
        reach: 0.5 * size,
    };
    let under = match stands {
        Some((state, loads)) => Some((loads, compute_structure_on(state, meshed, loads, watch)?)),
        None => None,
    };
    let under = under.as_ref().map(|(loads, r)| (*loads, r));
    let found = compute_filled_modes_on(structure, meshed, &filled, under, count, watch)?;
    let empty = match under {
        Some((loads, r)) => compute_loaded_modes_on(structure, meshed, loads, r, 1, watch)?,
        None => compute_structure_modes_on(structure, meshed, 1, watch)?,
    };

    let frequencies: Vec<f64> = found.modes.iter().map(|m| m.frequency).collect();
    let row = |(i, m): (usize, &FilledMode)| {
        vec![
            FormCell::from((i + 1) as f64),
            FormCell::from(m.frequency),
            FormCell::from(100.0 * m.in_part),
            FormCell::from(who(m).to_owned()),
        ]
    };
    let highest = frequencies.last().copied().unwrap_or(0.0);
    let lowest = |all: &mut dyn Iterator<Item = f64>| all.next().unwrap_or(f64::NAN);
    let mut out = FormValues::of(&FILLED_PART)
        .number("lowest", lowest(&mut frequencies.iter().copied()))
        .number(
            "lowest_empty",
            lowest(&mut empty.field.modes.iter().map(|m| m.frequency)),
        )
        .number("held_mass", found.mass)
        .numbers("frequencies", frequencies)
        .table("modes", found.modes.iter().enumerate().map(row).collect());
    out = say_fineness(out, &found.fineness, medium.speed, highest);
    if found.touching < TOUCHES {
        let text = format!(
            "Only {:.0} % of the walls of the space lie on the bodies; the rest is taken as rigid. \
             Look at bodies that are left out.",
            100.0 * found.touching
        );
        out = out.say(Weight::Warning, text);
    }
    let left = found
        .modes
        .iter()
        .map(|m| m.remainder)
        .fold(0.0, kangal_field::larger);
    if !(left <= GOOD) {
        let text = format!("The equations are met only to {left:.1e}: do not trust the numbers.");
        out = out.say(Weight::Warning, text);
    }
    if sloshes && free.is_empty() {
        let text = "The filling has no free surface, so nothing sloshes: name a hole with Room \
                    Opening or give the level of the liquid.";
        out = out.say(Weight::Note, text);
    }
    let drawn = skin_of(meshed);
    let step = |m: FilledMode| Step {
        at: m.frequency,
        displacement: m.shape,
        forms: vec![FieldValues::plain(&SOUND_SHAPE, m.pressure)],
        ..Step::default()
    };
    let fields = Fields {
        skin: Arc::new(Skin {
            nodes: drawn.nodes,
            triangles: drawn.triangles,
            parabolic: job.parabolic(),
            faces: Vec::new(),
        }),
        steps: found.modes.into_iter().map(step).collect(),
    };
    let mut notes = found.notes;
    notes.push("the pressure of the filling is shown on the walls it touches".into());
    Ok(Computed {
        values: Values::Form(out),
        elements: meshed.iter().map(|m| m.elements()).sum(),
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(bodies, &drawn.bodies),
            joints: Vec::new(),
            notes,
        },
        fields: on_faces(fields, meshed),
    })
}

impl OnMesh for FilledPartEngine {
    /// The mesh of the filling, the modes with it and without it, and a
    /// static solution when it stands under loads.
    fn stages(&self, study: &Study) -> usize {
        3 + 2 * usize::from(study.input(LOADED).is_some())
    }

    fn refusal(&self, job: &Job, _solid: &Shape) -> Option<AnalysisError> {
        let s = asked(job.study, &FILLED_PART).ok()?;
        filling(job, &s).err()
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let (structure, _) = single(job, job.study, solid)?;
        let stands = job.loaded().map(|s| single(job, s, solid)).transpose()?;
        let stands = stands.as_ref().map(|(s, l)| (s, l.as_slice()));
        let mut out = compute(job, &structure, stands, &[meshed], &[], watch)?;
        out.parts.bodies.clear();
        Ok(out)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let plan = meshes.plan(job.a, job.study)?;
        let case = case_of(job.a, job.study, job.source, plan)?;
        let stands = job.loaded().map(|s| case_of(job.a, s, job.source, plan));
        let stands = stands.transpose()?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let on: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        let stands = stands.as_ref().map(|s| (&s.structure, s.loads.as_slice()));
        compute(job, &case.structure, stands, &on, &case.bodies, watch)
    }
}
