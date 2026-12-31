// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a steady magnetic field can have beside bodies, currents and
//! magnets: a field from outside, bodies that are stacks of sheets, and what
//! the magnets went through before (docs/design/electro.md, "Iron and magnets
//! as they are").

use super::circuits::CircuitCase;
use super::conductors::refused;
use super::electric::electro_error;
use super::magnetic::{FaceAxis, MagneticBody, MagneticCase};
use super::magnets::materials;
use super::space::Space;
use super::stretch::Stretches;
use super::windings::Currents;
use crate::structure::BodyFace;
use crate::{AnalysisError, Stage};
use glam::DVec3;
use kangal_electro::magnetic::{
    solve_from, weakened, BhCurve, Given, Grain, Law, MagneticMaterial, MagneticModel,
    MagneticState, Stack,
};
use kangal_electro::SolveOptions;

#[derive(Clone, Debug)]
pub struct MagneticExtra<'a> {
    /// The flux density there would be without the bodies, V·s/mm².
    pub outer: DVec3,
    pub stacks: Vec<SheetStack>,
    /// How wide the knee of a magnet is, as a part of its coercivity.
    pub bend: f64,
    pub before: Option<Before<'a>>,
    /// Give the currents of the sources on their bodies.
    pub circuits: Vec<CircuitCase>,
    /// The sources a circuit goes through the other way round.
    pub turned: Vec<usize>,
    /// Bodies whose change of shape is wanted, and the faces that hold them.
    pub stretches: Vec<Stretches>,
    pub held: Vec<BodyFace>,
}

impl MagneticExtra<'_> {
    /// Of a square curve: a rule of ours.
    pub const BEND: f64 = 0.025;
}

impl Default for MagneticExtra<'_> {
    fn default() -> Self {
        MagneticExtra {
            outer: DVec3::ZERO,
            stacks: Vec::new(),
            bend: Self::BEND,
            before: None,
            circuits: Vec::new(),
            turned: Vec::new(),
            stretches: Vec::new(),
            held: Vec::new(),
        }
    }
}

/// Bodies that are sheets one on the other; each picked face lies along them.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetStack {
    pub name: String,
    pub on: Vec<BodyFace>,
    /// The part of the height that is steel.
    pub filled: f64,
    pub grain: Option<SheetGrain>,
}

/// The curve of the material is that along the grain.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetGrain {
    pub along: DVec3,
    /// Points `[A/mm, V·s/mm²]` across it, by body; `None`: not known.
    pub across: Vec<Option<Vec<[f64; 2]>>>,
}

/// What the magnets went through before they came to the state asked for.
#[derive(Clone, Debug)]
pub struct Before<'a> {
    /// The bodies with their values at the temperature they had.
    pub bodies: Vec<MagneticBody<'a>>,
    /// How many times larger the currents were.
    pub times: f64,
}

/// How much the magnets may still change in the second round, as a part of
/// their remanence.
const SETTLED: f64 = 1e-3;
const ROUNDS: usize = 2;

impl Before<'_> {
    /// The currents one after the other, as parts of those of the case.
    fn currents(&self) -> Vec<f64> {
        match self.times == 1.0 {
            true => vec![1.0],
            false => vec![self.times, 1.0],
        }
    }

    /// How many fields it takes to follow what was.
    pub fn solutions(times: f64) -> usize {
        if times == 1.0 {
            1
        } else {
            2 * ROUNDS
        }
    }
}

/// Makes stacks of the bodies the case says are some.
pub(super) fn stacked(
    case: &MagneticCase,
    materials: &mut [MagneticMaterial],
) -> Result<(), AnalysisError> {
    let mut done: Vec<usize> = Vec::new();
    for s in &case.extra.stacks {
        if s.on.is_empty() {
            return refused(&s.name, "it stands on no face");
        }
        for on in &s.on {
            let body = &case.bodies[on.body];
            if done.contains(&on.body) {
                return refused(&s.name, &format!("{} is a stack already", body.name));
            }
            done.push(on.body);
            let Some(FaceAxis::Flat(through)) = case.axis(*on) else {
                return refused(&s.name, "pick a flat face that lies along the sheets");
            };
            let own = &mut materials[on.body + 1];
            let mut steel = own.law.clone();
            if let Some(grain) = &s.grain {
                let Law::Curve(along) = steel else {
                    let why = "a grain needs the B-H curve of the material";
                    return refused(&body.name, why);
                };
                let Some(across) = grain.across.get(on.body).and_then(Option::as_ref) else {
                    let why = "its material has no B-H curve across the grain";
                    return refused(&body.name, why);
                };
                let way = grain.along.normalize_or_zero();
                if way == DVec3::ZERO || way.dot(through).abs() > 1e-6 {
                    return refused(&s.name, "the grain has to run along the sheets");
                }
                let across = BhCurve::new(across).map_err(electro_error)?;
                let both = Grain::new(way.into(), [along, across]);
                steel = Law::Grain(both.map_err(electro_error)?);
            }
            if matches!(steel, Law::Magnet(_)) {
                return refused(&body.name, "a magnet is no stack of sheets");
            }
            let stack = Stack::new(steel, through.into(), s.filled).map_err(electro_error)?;
            own.law = Law::Stack(stack);
        }
    }
    Ok(())
}

/// The field, what is left of each element of the magnets, and what there is
/// to say about the way there.
pub(super) struct Followed {
    pub state: MagneticState,
    pub shares: Vec<f64>,
    pub notes: Vec<String>,
}

/// Takes the magnets through what was before, then to the state asked for,
/// that of `model`.
pub(super) fn follow(
    case: &MagneticCase,
    space: &Space,
    currents: &Currents,
    model: &MagneticModel,
    options: &SolveOptions,
    stage: &mut dyn FnMut(Stage) -> bool,
) -> Result<Followed, AnalysisError> {
    let even = case.extra.outer.to_array();
    let mut shares = vec![1.0; space.mesh.tets.len()];
    let mut notes = Vec::new();
    let one = |model: &MagneticModel, shares: &mut Vec<f64>| {
        let given = Given {
            even,
            shares: shares.as_slice(),
        };
        let state = solve_from(model, &given, options).map_err(electro_error)?;
        // At the end of a solved state only.
        *shares = weakened(model, &state, shares);
        Ok::<_, AnalysisError>(state)
    };
    if let Some(before) = &case.extra.before {
        let mut hot = model.clone();
        hot.materials = materials(case, &before.bodies)?;
        let all = before.currents();
        let rounds = if all.len() > 1 { ROUNDS } else { 1 };
        for round in 0..rounds {
            let known = shares.clone();
            for times in &all {
                for (w, own) in hot.windings.iter_mut().zip(&currents.windings) {
                    w.current = times * own.current;
                }
                one(&hot, &mut shares)?;
                if !stage(Stage::Solve) {
                    return Err(AnalysisError::Stopped);
                }
            }
            let mut moved = known.iter().zip(&shares).map(|(a, b)| (a - b).abs());
            if round > 0 && moved.any(|d| d > SETTLED) {
                notes.push(
                    "the magnets still lost strength when their currents came a second time: more \
                     of the same may weaken them further"
                        .into(),
                );
            }
        }
    }
    let state = one(model, &mut shares)?;
    Ok(Followed {
        state,
        shares,
        notes,
    })
}
