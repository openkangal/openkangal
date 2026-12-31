// SPDX-License-Identifier: AGPL-3.0-or-later
//! The magnetic field of currents that alternate at one frequency, and the
//! currents it drives in metal: what goes in, and the way to the result.

use super::alternating_result::{alternating_result, bodies_of, heat, losses, AlternatingResult};
use super::chopped::{chopped, wave};
use super::circuits::{results, swinging};
use super::conductors::refused;
use super::electric::electro_error;
use super::faces::{by_skin, coats, MetalCoat, SkinRule};
use super::magnetic::{MagneticCase, MagneticGives, MagneticSource};
use super::magnets::materials;
use super::over_frequency::{worst_skin, AtFrequency};
use super::space::{on_spaces, Body, Space};
use super::windings::{coils, conductivity, through, Coil, Currents, Through, CONDUCTS};
use super::wires::{filled_by, Wire};
use super::Way;
use crate::field_finer::{of_forces, of_matrix, OnMesh};
use crate::finer::{Ending, Followed};
use crate::structure::BodyFace;
use crate::{AnalysisError, FieldRounds, Refine, Stage, Watch};
use kangal_electro::magnetic::{
    alternating_mistakes, field_of_ring, solid_drives, solve, solve_alternating_on,
    AlternatingModel, CoreLoss, Drive, DriveWay, Law, MagneticModel, Sheets, Slope, SolidDrive,
};
use kangal_electro::{Order, SolveOptions};
use kangal_linsolve::c64;

/// The currents of `field` are effective ones; magnets have no place in it.
#[derive(Clone, Debug)]
pub struct AlternatingCase<'a> {
    pub field: MagneticCase<'a>,
    /// Hz.
    pub frequency: f64,
    /// By how many degrees each source of `field` runs ahead.
    pub ahead: Vec<f64>,
    /// The wire of each source of `field` that is a wound coil; `None`: so
    /// thin that it loses as with steady current.
    pub wires: Vec<Option<Wire>>,
    /// A, the steady current beside that of each source of `field`. With one
    /// the currents above are small changes on top of the field it makes.
    pub steady: Vec<f64>,
    pub still: Vec<Still>,
    /// Hz, by rising size: where resistance, inductance and heat are asked
    /// for too.
    pub over: Vec<f64>,
    pub extra: AlternatingExtra,
}

/// What few alternating fields have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AlternatingExtra {
    pub by_skin: Vec<SkinRule>,
    pub coats: Vec<MetalCoat>,
    /// The currents and voltages are squares, whose heights are the values
    /// typed; the part of the period an edge takes.
    pub square: Option<f64>,
}

/// Bodies in which no currents go around.
#[derive(Clone, Debug, PartialEq)]
pub struct Still {
    pub name: String,
    pub on: Vec<BodyFace>,
    /// mm, of the sheets it is a stack of, along the flux; `None`: nothing in
    /// it makes heat, or its `core` does.
    pub sheets: Option<f64>,
    /// What the data sheet of ferrite or powder says.
    pub core: Option<CoreLoss>,
}

/// A drive as the result names it.
pub(super) struct Driven {
    pub name: String,
    /// The number of its source in the case.
    pub source: usize,
    pub turns: f64,
    /// Ω with steady current.
    pub steady: Option<f64>,
    /// Of a wound coil: its body, and Ω·mm over the part that is metal.
    pub wire: Option<(usize, Option<f64>)>,
    /// The wire of a wound coil, when it is told.
    pub round: Option<Wire>,
    /// Its current ends inside the room.
    pub open_ended: bool,
}

impl AlternatingCase<'_> {
    fn check(&self) -> Result<(), AnalysisError> {
        self.field.check()?;
        let refuse = |text: &str| Err(AnalysisError::Condition(text.into()));
        if !(self.frequency > 0.0 && self.frequency.is_finite()) {
            return refuse("the frequency is not above 0");
        }
        if self.ahead.len() != self.field.sources.len() {
            return Err(AnalysisError::BadInput("the phases of the currents"));
        }
        if self.wires.len() != self.field.sources.len() {
            return Err(AnalysisError::BadInput("the wires of the coils"));
        }
        if self.steady.len() != self.field.sources.len()
            || !self.steady.iter().all(|i| i.is_finite())
        {
            return Err(AnalysisError::BadInput("the steady currents"));
        }
        if !self.over.iter().all(|f| *f > 0.0 && f.is_finite()) {
            return refuse("a frequency of the curve is not above 0");
        }
        if let Some(edge) = self.extra.square {
            if !(edge > 0.0 && edge <= 0.5) {
                return refuse("an edge of a chopped current takes from 0 to half of the period");
            }
            if !self.over.is_empty() {
                return refuse("curves over the frequency are those of sines, not of squares");
            }
            self.are_squares_in_step()?;
        }
        for s in &self.field.sources {
            if matches!(s.gives, MagneticGives::Magnet { .. }) {
                return refuse("a magnet does not alternate: it belongs into a steady field");
            }
        }
        for s in &self.still {
            if s.on.is_empty() {
                return refuse(&format!("{}: it stands on no face", s.name));
            }
            if s.sheets.is_some_and(|d| !(d > 0.0 && d.is_finite())) {
                return refuse(&format!("{}: the thickness is not above 0", s.name));
            }
        }
        Ok(())
    }

    /// Every wave turns by its own number of degrees: only squares that rise
    /// together, or one as the other falls, keep their shares of the heat.
    fn are_squares_in_step(&self) -> Result<(), AnalysisError> {
        let coils = self.field.sources.iter().zip(&self.ahead);
        let coils = coils.filter(|(s, _)| {
            let own = &s.gives;
            matches!(own, MagneticGives::Coil { .. } | MagneticGives::In(_))
        });
        let circuits = &self.field.extra.circuits;
        let all = coils
            .map(|(_, a)| *a)
            .chain(circuits.iter().map(|c| c.ahead));
        let all: Vec<f64> = all.collect();
        let together = |a: &f64| {
            let off = (a - all[0]).rem_euclid(180.0);
            off < 1e-6 || off > 180.0 - 1e-6
        };
        match all.iter().all(together) {
            true => Ok(()),
            false => Err(AnalysisError::Condition(
                "chopped currents that run ahead of each other by other than 0 or 180 degrees are \
                 not computed"
                    .into(),
            )),
        }
    }

    /// How each element answers a small change of the steady field, when
    /// there is one.
    fn slopes(
        &self,
        space: &Space,
        options: &SolveOptions,
    ) -> Result<Option<Vec<Slope>>, AnalysisError> {
        if self.steady.iter().all(|i| *i == 0.0) {
            return Ok(None);
        }
        let mut field = self.field.clone();
        // The steady currents are typed, not those of the circuits.
        field.extra.circuits.clear();
        for (s, steady) in field.sources.iter_mut().zip(&self.steady) {
            match &mut s.gives {
                MagneticGives::Coil { current, .. } | MagneticGives::In(current) => {
                    *current = *steady;
                }
                MagneticGives::Out | MagneticGives::Magnet { .. } => {}
            }
        }
        let model = MagneticModel {
            mesh: &space.mesh,
            materials: materials(&field, &field.bodies)?,
            windings: Currents::of(&field, space, options)?.windings,
            outside: space.outside,
        };
        let state = solve(&model, options).map_err(electro_error)?;
        Ok(Some(state.slopes))
    }

    /// Of each body, what stands still in it.
    fn still(&self) -> Vec<Option<&Still>> {
        let of = |b: usize| self.still.iter().find(|s| s.on.iter().any(|f| f.body == b));
        (0..self.field.bodies.len()).map(of).collect()
    }

    fn sheets(&self, still: &[Option<&Still>]) -> Result<Vec<Option<Sheets>>, AnalysisError> {
        let mut out = vec![None];
        for (body, still) in self.field.bodies.iter().zip(still) {
            let Some(thickness) = still.and_then(|s| s.sheets) else {
                out.push(None);
                continue;
            };
            let Some(resistivity) = body.resistivity else {
                let text = format!(
                    "{}: its sheets have no resistivity, so their heat is not known",
                    body.name
                );
                return Err(AnalysisError::Condition(text));
            };
            out.push(Some(Sheets {
                thickness,
                conductivity: 1.0 / resistivity,
            }));
        }
        Ok(out)
    }

    fn cores(&self, still: &[Option<&Still>]) -> Vec<Option<CoreLoss>> {
        let own = still.iter().map(|s| s.and_then(|s| s.core));
        std::iter::once(None).chain(own).collect()
    }

    /// The effective current of source `s` in its two parts.
    fn current(&self, s: usize, amperes: f64) -> c64 {
        let angle = self.ahead[s].to_radians();
        c64::new(amperes * angle.cos(), amperes * angle.sin())
    }

    fn of_coil(
        &self,
        mut c: Coil,
        space: &Space,
        conductivity: &[f64],
    ) -> Result<(Drive, Driven), AnalysisError> {
        let source = &self.field.sources[c.source];
        let resistivity = self.field.bodies[c.body].resistivity;
        let round = self.wires[c.source].filter(|_| c.way == Way::Wound);
        if let Some(wire) = round {
            if c.metal.is_none() {
                let why = "its material has no resistivity, so the heat of its wire is not known";
                return refused(&source.name, why);
            }
            c.metal = Some(filled_by(
                &source.name,
                wire,
                c.turns,
                &c.flow,
                &space.mesh,
            )?);
        }
        let own = Driven {
            name: source.name.clone(),
            source: c.source,
            turns: c.turns,
            steady: c.resistance(),
            wire: (c.way == Way::Wound).then(|| {
                (
                    c.body,
                    c.metal.zip(resistivity).map(|(filled, r)| r / filled),
                )
            }),
            round,
            open_ended: false,
        };
        let way = match c.way {
            Way::Wound => DriveWay::Wound {
                turns: c.turns,
                density: c.flow.density,
                wire: round.map(|w| w.of(conductivity[c.body + 1])),
            },
            Way::Solid => DriveWay::Solid(SolidDrive {
                field: field_of_ring(&c.flow, conductivity[c.body + 1]),
                ..SolidDrive::default()
            }),
        };
        let drive = Drive {
            name: source.name.clone(),
            current: self.current(c.source, c.current),
            way,
        };
        Ok((drive, own))
    }
}

/// Makes the currents and voltages of `model` the first waves of squares with
/// their heights. `on_steady`: iron answers with a slope that is known.
fn first_wave(
    model: &mut AlternatingModel,
    edge: f64,
    on_steady: bool,
) -> Result<(), AnalysisError> {
    let refuse = |text: &str| Err(AnalysisError::Condition(text.into()));
    if !on_steady
        && model
            .materials
            .iter()
            .any(|m| !matches!(m.law, Law::Straight(_)))
    {
        return refuse(
            "iron with a B-H curve mixes the waves of a chopped current: give its material a \
             permeability, or the coil a steady current",
        );
    }
    if model.cores.iter().any(Option::is_some) {
        return refuse(
            "the loss of ferrite or powder is known for a sine only, not wave by wave of a \
             chopped current: choose that its heat is not computed",
        );
    }
    let size = wave(1, edge);
    model.drives.iter_mut().for_each(|d| d.current *= size);
    model.circuits.iter_mut().for_each(|c| c.voltage *= size);
    Ok(())
}

/// The field of `case`.
pub fn compute_alternating(
    case: &AlternatingCase,
    watch: &mut Watch,
) -> Result<AlternatingResult, AnalysisError> {
    case.check()?;
    let mut run = |space: &Space, _: bool, watch: &mut Watch| {
        let (result, _) = on_space(case, space, Wanted::All, watch)?;
        Ok(OnMesh {
            result,
            mistakes: None,
            followed: Vec::new(),
        })
    };
    let found = on_spaces(
        (&bodies_to_mesh(case), &case.field.room),
        case.field.second_order,
        None,
        watch,
        &mut run,
    )?;
    Ok(found.result)
}

fn bodies_to_mesh<'a>(case: &'a AlternatingCase) -> Vec<Body<'a>> {
    (case.field.bodies.iter())
        .map(|b| (b.name.as_str(), b.solid, &b.mesh))
        .collect()
}

/// The part of all mistakes that has to lie in metal until it is told.
const MOSTLY: f64 = 0.6;

/// The same on finer meshes until resistances, inductances and losses stand
/// still at the highest frequency asked for, whose skins are the thinnest;
/// all else is then computed on the last mesh.
pub fn compute_alternating_finer(
    case: &AlternatingCase,
    refine: Refine,
    watch: &mut Watch,
) -> Result<AlternatingResult, AnalysisError> {
    case.check()?;
    let highest = AlternatingCase {
        frequency: case.over.iter().copied().fold(case.frequency, f64::max),
        ..case.clone()
    };
    let mut run = |space: &Space, _: bool, watch: &mut Watch| {
        let (result, found) = on_space(&highest, space, Wanted::ToJudge, watch)?;
        let mistakes = found.unwrap_or_default();
        let of_metal = in_metal(&highest, space, &mistakes);
        Ok(OnMesh {
            followed: followed(&result, 2.0 * space.outside.radius),
            result: (result, of_metal),
            mistakes: Some(mistakes),
        })
    };
    let found = on_spaces(
        (&bodies_to_mesh(case), &case.field.room),
        case.field.second_order,
        Some(refine),
        watch,
        &mut run,
    )?;
    let (result, of_metal) = found.result;
    let mut out = match case.over.is_empty() && case.extra.square.is_none() {
        true => result,
        false => on_space(case, &found.space, Wanted::All, watch)?.0,
    };
    let reached = |f: &FieldRounds| matches!(f.ending, Ending::Reached);
    if of_metal > MOSTLY && !found.finer.as_ref().is_some_and(reached) {
        out.notes.push(
            "most of what is still wrong lies in the skin of the metal: Metal by Its Skin takes \
             thick metal without any elements in it"
                .into(),
        );
    }
    out.finer = found.finer;
    Ok(out)
}

/// The part of the mistakes that lies in bodies that conduct.
fn in_metal(case: &AlternatingCase, space: &Space, mistakes: &[f64]) -> f64 {
    let metal = |b: usize| {
        case.field.bodies[b]
            .resistivity
            .is_some_and(|r| r <= CONDUCTS)
    };
    let (mut all, mut own) = (0.0, 0.0);
    for (e, r) in mistakes.iter().zip(&space.mesh.region) {
        all += e;
        if (*r as usize).checked_sub(1).is_some_and(metal) {
            own += e;
        }
    }
    if all > 0.0 {
        own / all
    } else {
        0.0
    }
}

/// What has to stand still from mesh to mesh. `span`: of the room, mm.
fn followed(r: &AlternatingResult, span: f64) -> Vec<Followed> {
    let forces = r.of_bodies.iter().map(|b| b.force);
    let mut out = vec![Followed::itself(r.energy)];
    let losses = r.of_bodies.iter().filter_map(|b| b.loss);
    let largest = losses.clone().fold(0.0, kangal_field::larger);
    out.extend(losses.map(|value| Followed {
        value,
        aside: 0.0,
        against: largest,
    }));
    out.extend(of_matrix(&r.impedance));
    out.extend(of_forces(forces, r.energy, span));
    out
}

/// How much is worked out on a mesh.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wanted {
    All,
    /// Without the curves over the frequency and the higher waves of squares,
    /// but with where the field is wrong.
    ToJudge,
}

/// The field on one mesh, with how wrong each element is if that is `wanted`.
fn on_space(
    case: &AlternatingCase,
    space: &Space,
    wanted: Wanted,
    watch: &mut Watch,
) -> Result<(AlternatingResult, Option<Vec<f64>>), AnalysisError> {
    let field = &case.field;
    let mut said = Vec::new();
    let comes_in = |s: &MagneticSource| matches!(s.gives, MagneticGives::In(_));
    if field.sources.iter().any(comes_in) {
        said.extend(field.room.said_of_currents());
    }
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let options = SolveOptions {
        order: match field.second_order {
            true => Order::Second,
            false => Order::First,
        },
        stopped: &watch.stopped,
        ..SolveOptions::default()
    };
    let still = case.still();
    let coils = coils(field, space, &options)?;
    let wound = |b: usize| coils.iter().any(|c| c.body == b && c.way == Way::Wound);
    if let Some(c) = coils.iter().find(|c| c.way == Way::Solid && c.turns != 1.0) {
        let name = &field.sources[c.source].name;
        let text = format!("{name}: a solid ring is one turn");
        return Err(AnalysisError::Condition(text));
    }
    if let Some(c) = coils
        .iter()
        .find(|c| c.way == Way::Solid && (still[c.body].is_some() || c.metal.is_none()))
    {
        let text = format!(
            "{}: a solid ring needs a material with a resistivity, in which currents may go around",
            field.sources[c.source].name
        );
        return Err(AnalysisError::Condition(text));
    }
    let conducts =
        |b: usize| field.bodies[b].resistivity.is_some_and(|r| r <= CONDUCTS) && still[b].is_none();
    let steady = conductivity(field);
    let mut own: Vec<f64> = (0..field.bodies.len())
        .map(|b| match conducts(b) && !wound(b) {
            true => steady[b + 1],
            false => 0.0,
        })
        .collect();
    own.insert(0, 0.0);
    let in_solid = |b: usize| conducts(b) && !coils.iter().any(|c| c.body == b);
    let through = through(field, space, &coils, &in_solid)?;
    let flows = through.steady(field, space, &in_solid, &options)?;
    let Through {
        sources,
        terminals,
        out,
    } = through;
    let ends = solid_drives(
        &space.mesh,
        &space.outside,
        &own,
        &terminals,
        &out,
        &options,
    );
    let ends = ends.map_err(electro_error)?;
    let extra = &case.extra;
    let by_skin = by_skin(&extra.by_skin, field, &|b| conducts(b) && !wound(b))?;
    let (coats, of_coats) = coats(&extra.coats, space, case.frequency)?;
    said.extend(of_coats);

    let (mut drives, mut named): (Vec<Drive>, Vec<Driven>) =
        (coils.into_iter().map(|c| case.of_coil(c, space, &steady)))
            .collect::<Result<Vec<_>, AnalysisError>>()?
            .into_iter()
            .unzip();
    for (i, drive) in ends.drives.into_iter().enumerate() {
        // Those behind the terminals lead through the room with no current.
        let of = sources.get(i);
        let name = of.map_or_else(String::new, |(s, _)| field.sources[*s].name.clone());
        drives.push(Drive {
            name: name.clone(),
            current: of.map_or(c64::default(), |(s, amperes)| case.current(*s, *amperes)),
            way: DriveWay::Solid(drive),
        });
        if let Some((source, _)) = of {
            named.push(Driven {
                name,
                source: *source,
                turns: 1.0,
                steady: flows.get(i).map(|f| f.resistance),
                wire: None,
                round: None,
                open_ended: ends.inside[i],
            });
        }
    }
    let mut model = AlternatingModel {
        mesh: &space.mesh,
        materials: materials(field, &field.bodies)?,
        conductivity: own,
        sheets: case.sheets(&still)?,
        cores: case.cores(&still),
        drives,
        ends: ends.faces,
        outside: space.outside,
        frequency: case.frequency,
        by_skin,
        coats,
        circuits: swinging(case, &named)?,
    };
    let slopes = case.slopes(space, &options)?;
    let slopes = slopes.as_deref();
    if let Some(edge) = extra.square {
        first_wave(&mut model, edge, slopes.is_some())?;
    }
    let state = solve_alternating_on(&model, slopes, &options).map_err(electro_error)?;
    let mistakes =
        (wanted == Wanted::ToJudge).then(|| alternating_mistakes(&model, &state, slopes));
    let mut waves = Vec::new();
    let whole = match extra.square.filter(|_| wanted == Wanted::All) {
        None => heat(space, &named, &state),
        Some(edge) => {
            let volume: Vec<f64> = (0..space.mesh.tets.len())
                .map(|t| space.mesh.volume(t))
                .collect();
            let mut at = |times: usize| {
                if !(watch.stage)(Stage::Solve) {
                    return Err(AnalysisError::Stopped);
                }
                let mut model = model.clone();
                model.frequency = times as f64 * case.frequency;
                let solved;
                let state = match times {
                    1 => &state,
                    _ => {
                        solved = solve_alternating_on(&model, slopes, &options)
                            .map_err(electro_error)?;
                        &solved
                    }
                };
                let heat = heat(space, &named, state);
                let losses = losses(space, &heat);
                let bodies = bodies_of(case, space, &model, &named, state, &losses);
                Ok((heat, worst_skin(&bodies).map(|(_, ratio)| ratio)))
            };
            let (whole, of) = chopped(edge, case.frequency, &volume, &mut at)?;
            waves = of;
            whole
        }
    };
    let mut out = alternating_result(case, space, &model, &named, &state, &whole);
    out.notes.extend(said);
    out.waves = waves;
    out.circuits = results(&model.circuits, &state, case.frequency);
    if wanted == Wanted::ToJudge {
        return Ok((out, mistakes));
    }
    // The same mesh and the same drives, at one frequency after the other.
    for frequency in &case.over {
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let at = AlternatingCase {
            frequency: *frequency,
            ..case.clone()
        };
        model.frequency = *frequency;
        let state = solve_alternating_on(&model, slopes, &options).map_err(electro_error)?;
        out.over
            .push(AtFrequency::of(&at, space, &model, &named, &state));
    }
    Ok((out, mistakes))
}
