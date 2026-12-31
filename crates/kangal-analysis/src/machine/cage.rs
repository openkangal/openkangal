// SPDX-License-Identifier: AGPL-3.0-or-later
//! From the solids of a cage motor to what it does from standing still to the
//! speed of the field.

use super::compute::{body_of, error, heat_by_place, heights, iron_length, strongest};
use super::compute::{Handed, Wires};
use super::picture::picture;
use super::{
    axis_of, Across, Asked, CopperOf, MachineBody, MachinePicture, Sheets, Stuff, Winding,
};
use crate::slice::cut::OFF;
use crate::{AnalysisError, Stage, Watch};
use glam::DVec3;
use kangal_field::PlacedHeat;
use kangal_geom::brep::Solid;
use kangal_machine::cage::{of_a_phase, pull_out, AtSlip, CageBench};
use kangal_machine::drawing::CageDrawn;
use kangal_machine::ends::ring_piece;
use kangal_machine::losses::IronLosses;
use kangal_machine::{Field, State};
use std::f64::consts::TAU;

#[derive(Clone, Debug)]
pub struct CageCase<'a> {
    pub bodies: Vec<MachineBody<'a>>,
    /// As in a [`super::MachineCase`].
    pub axis: Option<(DVec3, DVec3)>,
    /// How far the section lies from the middle of the iron, mm.
    pub off_middle: f64,
    pub asked: Asked,
    pub long: Option<f64>,
    pub copper: CopperOf,
    pub sheets: Option<Sheets>,
    /// Does the cage lie within the winding?
    pub is_inside: bool,
    /// Of one ring across the way of its current, mm², and through the middle
    /// of it, mm (`None`: as the bars).
    pub ring: f64,
    pub ring_radius: Option<f64>,
    /// Effective, from line to line, V; Hz; 1/min.
    pub voltage: f64,
    pub is_delta: bool,
    pub hertz: f64,
    pub speed: f64,
    pub pictures: usize,
}

#[derive(Clone, Debug, Default)]
pub struct CageResult {
    pub long: f64,
    pub gap: f64,
    pub slots: usize,
    pub bars: usize,
    pub sectors: usize,
    pub winding: Option<Winding>,
    /// Of the field, 1/min.
    pub synchronous: f64,
    /// At the speed asked for.
    pub at: AtSlip,
    /// By rising slip, from 0 to 1.
    pub curve: Vec<AtSlip>,
    /// The slip of the most torque, and that torque, N·m.
    pub pull_out: Option<(f64, f64)>,
    pub resistance: Option<f64>,
    pub around_end: f64,
    /// Of the ends of the coils, H of a phase.
    pub ends: Option<f64>,
    /// Effective, in the metal of the winding, A/mm².
    pub density: f64,
    /// W in the iron that stands.
    pub iron: f64,
    /// V·s/mm², in iron that stands and that turns.
    pub strongest: [f64; 2],
    pub picture: MachinePicture,
    pub placed: PlacedHeat,
    pub triangles: usize,
    pub notes: Vec<String>,
}

pub fn compute_cage(case: &CageCase, watch: &mut Watch) -> Result<CageResult, AnalysisError> {
    let stopped = watch.stopped;
    let stage = |watch: &mut Watch, s: Stage| {
        ((watch.stage)(s) && !stopped())
            .then_some(())
            .ok_or(AnalysisError::Stopped)
    };
    let refuse = |why: &str| AnalysisError::Condition(why.to_owned());
    stage(watch, Stage::Mesh)?;
    let solids: Vec<&Solid> = case.bodies.iter().map(|b| b.solid).collect();
    let (point, along) = match case.axis {
        Some(axis) => axis,
        None => axis_of(&solids)
            .ok_or_else(|| refuse("no body has a round face: choose the axis of the motor"))?,
    };
    let across = Across::new(point, along)?;
    let is_iron = |b: &MachineBody| matches!(b.stuff, Stuff::Iron(_));
    let iron = heights(&case.bodies, &across, is_iron)
        .ok_or_else(|| refuse("no body is iron: give the sheets a material with a B-H curve"))?;
    let height = 0.5 * (iron[0] + iron[1]) + case.off_middle;
    let bodies = case
        .bodies
        .iter()
        .map(|b| body_of(b, &across, height))
        .collect::<Result<Vec<_>, _>>()?;
    let radii = bodies
        .iter()
        .flat_map(|b| &b.outlines)
        .map(|o| o.radii()[1]);
    let far = kangal_field::largest(radii);
    let asked = Asked {
        off: (OFF * far).max(5e-4),
        ..case.asked
    };
    let drawn = CageDrawn::new(&bodies, &asked, case.is_inside);
    let CageDrawn {
        machine,
        regions,
        count,
    } = drawn.map_err(|e| error(e, &|_| String::new()))?;
    let name = |region: usize| {
        let body = machine.bodies.get(region).map(|b| bodies[*b].name.clone());
        body.unwrap_or_default()
    };
    let failed = |e| error(e, &name);
    let long = case.long.unwrap_or_else(|| {
        let own = iron_length(&case.bodies, &across, &machine);
        own.unwrap_or(iron[1] - iron[0])
    });
    let field = Field::new(machine.plan.clone()).map_err(failed)?;

    let resistivity = regions.iter().map(|r| {
        let b = &case.bodies[machine.body(*r)];
        b.resistivity.filter(|r| *r > 0.0).ok_or_else(|| {
            AnalysisError::Condition(format!(
                "{}: the metal of a bar needs a resistivity",
                b.name
            ))
        })
    });
    let resistivity: Vec<f64> = resistivity.collect::<Result<_, _>>()?;
    let first = resistivity[0];
    if resistivity.iter().any(|r| (r / first - 1.0).abs() > 1e-6) {
        return Err(refuse("all bars of the cage have to be of one metal"));
    }
    let middle = regions.iter().map(|r| {
        let [x, y] = field.region(*r).outline.area().1;
        x.hypot(y)
    });
    let middle = middle.sum::<f64>() / regions.len() as f64;
    let radius = case.ring_radius.unwrap_or(middle);
    let wires = Wires::of(
        &case.bodies,
        &case.copper,
        case.asked.in_slot,
        &machine,
        long,
    );
    let bench = CageBench {
        field: &field,
        pairs: machine.pairs,
        regions: &regions,
        count,
        conductivity: 1.0 / first,
        long,
        paths: case.copper.paths,
        resistance: wires.resistance.unwrap_or(0.0),
        ends: wires.ends.unwrap_or(0.0),
        ring: [
            first * TAU * radius / (count as f64 * case.ring),
            ring_piece(radius, case.ring, machine.pairs, count),
        ],
        voltage: of_a_phase(case.voltage, case.is_delta),
        hertz: case.hertz,
    };
    let synchronous = bench.synchronous();
    let slip = 1.0 - case.speed / synchronous;
    if !(0.0..=1.0).contains(&slip) {
        return Err(AnalysisError::Condition(format!(
            "the field turns with {synchronous:.1} rpm: type a speed from 0 up to that"
        )));
    }

    stage(watch, Stage::Solve)?;
    let quit: &(dyn Fn() -> bool + Sync) = &stopped;
    let curve = bench.curve(slip, quit).map_err(failed)?;
    let near = |p: &&AtSlip| (p.slip - slip).abs();
    let at = curve.iter().min_by(|a, b| near(a).total_cmp(&near(b)));
    let at = at.cloned().ok_or_else(|| refuse("no slip was computed"))?;

    stage(watch, Stage::Stress)?;
    let states = bench.states(&at, case.pictures.max(1)).map_err(failed)?;
    let shown: Vec<&State> = states.iter().collect();
    let mut losses = match &case.sheets {
        Some(sheets) => bench.in_iron(&at, sheets).map_err(failed)?,
        None => IronLosses {
            by_triangle: vec![[0.0; 2]; field.triangles()],
            ..IronLosses::default()
        },
    };
    let [by_hertz, by_square] = losses.standing;
    let iron = long * (by_hertz * case.hertz + by_square * case.hertz * case.hertz);
    for (t, heat) in bench.in_cage(&at) {
        losses.by_triangle[t] = [heat / case.hertz, 0.0];
    }
    let handed = Handed {
        long,
        height,
        hertz: case.hertz,
        copper: at.winding,
    };
    let placed = heat_by_place(
        &case.bodies,
        &machine,
        &field,
        &across,
        &losses.by_triangle,
        &handed,
    );
    let mut notes = machine.notes.clone();
    if machine.plan.is_coarse_along_gap() {
        notes.push(
            "the gap is very thin for its length: the triangles along it are longer than it is \
             thick"
                .into(),
        );
    }
    Ok(CageResult {
        long,
        gap: machine.plan.gap[1] - machine.plan.gap[0],
        slots: machine.slots,
        bars: count,
        sectors: machine.plan.sectors,
        winding: machine.winding.clone(),
        synchronous,
        pull_out: pull_out(&curve),
        resistance: wires.resistance,
        around_end: wires.around_end,
        ends: wires.ends,
        density: wires.density * at.current,
        iron,
        strongest: [
            strongest(&field, &states, false),
            strongest(&field, &states, true),
        ],
        picture: picture(&machine, &field, &shown, &across, height),
        placed,
        triangles: field.triangles(),
        notes,
        curve,
        at,
    })
}
