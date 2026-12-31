// SPDX-License-Identifier: AGPL-3.0-or-later
//! Response cases (docs/design/response-cases.md): the natural motions of
//! the bodies and what the shaking does with them. How each kind of shaking
//! is worked out stands in `shaken.rs`, without natural motions in `full.rs`;
//! here is what goes in and comes out.

mod damped;
mod full;
mod given;
mod room;
mod shaken;
mod sweep;

pub(crate) use sweep::{sweep_on_bodies, sweep_on_solid, Sweeping};

use super::by_place::same_places;
use super::loaded::{loads_under, single, single_under};
use super::{on_faces, Computed, Job, OnMesh, Outcome, Parts};
use crate::analysis::{
    FieldValues, ItemId, Peak, ResponseValues, Shaking, Study, StudyKind, Sweep, Values, LOADED,
    RANDOM_MIDDLE, RANDOM_PACE, RANDOM_REGULAR, SWEPT_CYCLES,
};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::{case_of, solved_bodies};
use crate::build::Shape;
use given::Going;
use glam::DVec3;
use kangal_analysis::structure::{
    self, damper_work, modal_basis_on, Damper, DamperWork, Load, ModalBasis, Shake, Structure,
    StructureResult,
};
use kangal_analysis::{AnalysisError, Meshed, Watch};
use kangal_response::Damping;
use shaken::{Shaken, G};
use std::sync::Arc;

pub(super) struct ResponseEngine;

impl OnMesh for ResponseEngine {
    /// The natural motions, their stresses, and a static solution first when
    /// it stands under loads.
    fn stages(&self, study: &Study) -> usize {
        match study.input(LOADED) {
            Some(_) => 4,
            None => 2,
        }
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let (mut structure, loads) = single(job, job.study, solid)?;
        let stands = job.loaded().map(|s| single_under(job, s, solid, meshed));
        let stands = stands.transpose()?;
        if let Some((stands, _)) = &stands {
            same_places(stands, &mut structure);
        }
        let stands = stands.as_ref().map(|(s, l)| (s, l.as_slice()));
        let mut out = compute(job, (&structure, &[]), loads, stands, &[meshed], &[], watch)?;
        // As with other cases on a single solid.
        out.parts.bodies.clear();
        Ok(out)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let plan = meshes.plan(job.a, job.study)?;
        let mut own = case_of(job.a, job.study, job.source, plan)?;
        let stands = job.loaded().map(|s| case_of(job.a, s, job.source, plan));
        let mut stands = stands.transpose()?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let on: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        let warm = match &mut stands {
            Some(s) => {
                let warm = loads_under(job, &mut s.structure, &s.loads, &on, meshes, watch)?;
                same_places(&s.structure, &mut own.structure);
                warm
            }
            None => {
                job.place(&mut own.structure, &[], &job.materials(), &mut own.loads)?;
                Vec::new()
            }
        };
        let stands = stands.as_ref().map(|s| (&s.structure, warm.as_slice()));
        let shaken = (&own.structure, own.dampers.as_slice());
        compute(job, shaken, own.loads, stands, &on, &own.bodies, watch)
    }
}

/// The modes of a structure, and how far they are damped.
struct Basis {
    modes: ModalBasis,
    damping: Damping,
    /// Of the modes and of the dampers.
    notes: Vec<String>,
}

/// What a study shakes, and how.
struct Swung<'a> {
    study: &'a Study,
    structure: &'a Structure<'a>,
    dampers: &'a [Damper],
    on: &'a [&'a Meshed],
    shaking: Shaking,
    shakes: Vec<Shake>,
    /// How these go together.
    going: Going,
    /// The loads and the static result it stands under all the time.
    state: Option<(&'a [Load], StructureResult)>,
    /// Is it worked out by the full equations?
    full: bool,
}

impl<'a> Swung<'a> {
    /// `loads` shake it when its base does not; `stands`: the state it is in
    /// all the time.
    fn of(
        study: &'a Study,
        (structure, dampers): (&'a Structure<'a>, &'a [Damper]),
        loads: Vec<Load>,
        stands: Option<(&'a Structure<'a>, &'a [Load])>,
        on: &'a [&'a Meshed],
        watch: &mut Watch,
    ) -> Result<Swung<'a>, AnalysisError> {
        let shaking = (study.kind.shaking()).ok_or(AnalysisError::BadInput("the shaking"))?;
        let shakes = given::shakes(study, shaking, structure, loads)?;
        let going = Going::of(study.kind, shaking, structure, on)?;
        let full = matches!(study.kind, StudyKind::Harmonic(s) if s.full);
        if full && study.swings_apart() {
            return Err(AnalysisError::Condition(
                "the full equations take the loads all together: let them swing alike, or choose \
                 Worked out by: its natural motions"
                    .into(),
            ));
        }
        let state = match stands {
            Some((under, loads)) => {
                let r = structure::compute_structure_on(under, on, loads, watch)?;
                Some((loads, r))
            }
            None => None,
        };
        Ok(Swung {
            study,
            structure,
            dampers,
            on,
            shaking,
            shakes,
            going,
            state,
            full,
        })
    }

    fn state(&self) -> Option<(&'a [Load], &StructureResult)> {
        self.state.as_ref().map(|(l, r)| (*l, r))
    }
}

/// The modes of what swings, and their damping.
fn basis_of(job: &Job, own: &Swung, watch: &mut Watch) -> Result<Basis, AnalysisError> {
    let Swung {
        study,
        structure,
        dampers,
        on,
        shaking,
        ..
    } = *own;
    let (shakes, state) = (&own.shakes, own.state());
    let modes = shaking.modes as usize;
    let modes = modal_basis_on(structure, on, shakes, modes, state, watch)?;
    let mut notes = modes.notes.clone();
    let mut damping = match shaking.by_material {
        true => damped::by_material(job, study, &modes, shaking.damping, &mut notes)?,
        false => given::typed_damping(shaking)?,
    };
    if !dampers.is_empty() {
        let work = damper_work(structure, on, &modes, dampers)?;
        if !own.full {
            notes.push(about_dampers(
                study.kind,
                dampers,
                &work,
                &modes.frequencies,
            ));
        }
        let added = work.ratios;
        damping.per_mode = match damping.per_mode.is_empty() {
            true => added,
            false => damped::added(&damping.per_mode, &added),
        };
    }
    Ok(Basis {
        modes,
        damping,
        notes,
    })
}

/// `bodies`: the items the bodies of `structure` stand for; the rest as in
/// [`basis_of`].
fn compute(
    job: &Job,
    shaken: (&Structure, &[Damper]),
    loads: Vec<Load>,
    stands: Option<(&Structure, &[Load])>,
    on: &[&Meshed],
    bodies: &[ItemId],
    watch: &mut Watch,
) -> Outcome {
    let swung = Swung::of(job.study, shaken, loads, stands, on, watch)?;
    let own = basis_of(job, &swung, watch)?;
    let (basis, damping, mut notes) = (own.modes, own.damping, own.notes);
    let (found, damped) = match swung.full {
        true => full::sweep(job, &swung, &basis, &damping, &mut notes, watch)?,
        false => {
            let stress = basis.stress(watch)?;
            let found = shaken::by_kind(job.study, &basis, &stress, &damping, &swung.going, watch)?;
            (found, Vec::new())
        }
    };
    if basis.floats() {
        notes.push(
            "Nothing holds the bodies: the displacements have their motion as a whole in them, \
             which nothing damps"
                .into(),
        );
    }
    if basis.strains(0) {
        notes.push(match given::goes_apart(job.study.kind, swung.shaking) {
            true => "Each support shakes by itself: the displacements are those seen from outside",
            false => {
                "One support moves and the others stand still: the displacements are those seen \
                 from outside"
            }
        }
        .into());
    }
    if let StudyKind::Harmonic(sweep) = job.study.kind {
        notes.extend(too_fast(sweep, &basis, &damping)?);
    }
    let mut values = values(&basis, &found);
    if swung.full {
        // How many natural motions there are does not matter.
        (values.full, values.enough, values.damped) = (true, true, damped);
    } else {
        notes.extend(found.warning());
    }
    let drawn = basis.shape;
    let fields = Fields {
        skin: Arc::new(Skin {
            nodes: drawn.nodes,
            triangles: drawn.skin,
            parabolic: job.parabolic(),
            faces: Vec::new(),
        }),
        steps: vec![Step {
            at: found.worst.unwrap_or(0.0),
            displacement: found.displacement,
            von_mises: found.von_mises,
            forms: kept_for_life(found.pace, found.cycles),
            ..Step::default()
        }],
    };
    Ok(Computed {
        values: Values::Response(values),
        elements: drawn.elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(bodies, &drawn.bodies),
            joints: Vec::new(),
            notes,
        },
        fields: on_faces(fields, on),
    })
}

/// What a study of the life under this shaking needs to know at each place.
fn kept_for_life(pace: Option<[Vec<f64>; 3]>, cycles: Option<[Vec<f64>; 5]>) -> Vec<FieldValues> {
    let mut out = Vec::new();
    if let Some([pace, regular, middle]) = pace {
        out.push(FieldValues::plain(&RANDOM_PACE, pace));
        out.push(FieldValues::plain(&RANDOM_REGULAR, regular));
        out.push(FieldValues::plain(&RANDOM_MIDDLE, middle));
    }
    let own = SWEPT_CYCLES.iter().zip(cycles.into_iter().flatten());
    out.extend(own.map(|(form, all)| FieldValues::plain(form, all)));
    out
}

/// A motion needs time to grow: a run faster than about `86.6 z² f` octaves a
/// minute through a natural frequency `f` does not reach its full size
/// (docs/design/response-cases.md).
fn too_fast(
    sweep: Sweep,
    basis: &ModalBasis,
    damping: &Damping,
) -> Result<Option<String>, AnalysisError> {
    const GROWN: f64 = 86.6;
    if sweep.rate == 0.0 {
        return Ok(None);
    }
    let modes = basis.modes(damping)?;
    let within = |k: &usize| (sweep.from..=sweep.to).contains(&modes.frequency(*k));
    let of = |k: usize| GROWN * modes.ratio(k).powi(2) * modes.frequency(k);
    let limit = (0..modes.len())
        .filter(within)
        .map(of)
        .fold(f64::INFINITY, f64::min);
    Ok((sweep.rate > limit).then(|| {
        format!(
            "It runs through the frequencies faster than {limit:.3} octaves a minute, so not \
             every natural motion grows to its full size: the values and the life are on the \
             safe side"
        )
    }))
}

/// What the dampers do, in words.
fn about_dampers(
    kind: StudyKind,
    dampers: &[Damper],
    work: &DamperWork,
    frequencies: &[f64],
) -> String {
    let names: Vec<&str> = dampers.iter().map(|d| d.name.as_str()).collect();
    let most = work.ratios.iter().copied().fold(0.0, kangal_field::larger);
    let mut out = format!(
        "{}: added to the damping of each natural motion, up to {:.2} % of the critical one",
        names.join(", "),
        100.0 * most
    );
    if let Some([a, b]) = work.tied {
        let of = |i: usize| frequencies.get(i).copied().unwrap_or(0.0);
        out += &match a == b {
            true => "; they also hold the motion as a whole, which is left out".to_owned(),
            false => format!(
                "; they tie the motions of {:.4} and {:.4} Hz to each other, which is left out",
                of(a),
                of(b)
            ),
        };
        out += match kind {
            StudyKind::Harmonic(_) => {
                ": the result is rough. Choose Worked out by: the full equations"
            }
            _ => ": the result is rough",
        };
    }
    if matches!(kind, StudyKind::Shock(_)) {
        out += ". The spectrum is taken as given: give the one for this damping";
    }
    out
}

/// The largest of `all`, one per node.
fn peak(nodes: &[DVec3], all: impl Iterator<Item = f64>) -> Peak {
    let largest = all.enumerate().max_by(|a, b| a.1.total_cmp(&b.1));
    largest.map_or_else(Peak::default, |(n, value)| Peak {
        value,
        at: nodes[n].into(),
    })
}

fn values(basis: &ModalBasis, found: &Shaken) -> ResponseValues {
    let nodes = &basis.shape.nodes;
    ResponseValues {
        frequencies: basis.frequencies.clone(),
        taken: found.coverage.taken.last().copied().unwrap_or(0.0),
        reach: found.coverage.reach,
        enough: found.is_enough(),
        mass: basis.mass,
        displacement: peak(nodes, found.displacement.iter().map(|d| d.length())),
        von_mises: peak(nodes, found.von_mises.iter().copied()),
        acceleration: peak(nodes, found.acceleration.iter().map(|a| a / G)),
        is_rms: found.is_rms,
        worst: found.worst,
        chart: found.chart.clone(),
        remainder: basis.remainder,
        full: false,
        damped: Vec::new(),
        brings: found.brings.clone(),
        room: found.ways.as_ref().and_then(|w| w.room(nodes)),
    }
}
