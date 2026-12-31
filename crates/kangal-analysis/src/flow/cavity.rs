// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cavitation in a passage (docs/design/flow-two-fluids.md): the case of a flow through a part
//! as `kangal_flow::two::solve_cavity` takes it, and what is read from its result.

use super::case::{FlowCase, Passes};
use super::compute::{told, FlowRoom};
use super::course::Moment;
use super::outcome;
use super::skins::Skins;
use super::{RoomError, PER_MM};
use crate::{AnalysisError, Stage, Watch};
use glam::DVec3;
use kangal_field::WallState;
use kangal_flow::two::{self, solve_cavity, Bubbles, Cavity, CavityFlow, Passage, Rounds};
use kangal_flow::{Flow, Place, WallValue};

/// The largest eddies over the bore of a pipe (Nikuradse 1932).
const EDDIES: f64 = 0.07;

/// The vapour of the liquid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vapour {
    /// kg/m³ and Pa s.
    pub density: f64,
    pub viscosity: f64,
    /// Its pressure, Pa over that the ends count from.
    pub boils: f64,
    pub bubbles: Bubbles,
    /// The bore of the narrowest place, mm; `None`: that of the narrowest opening.
    pub bore: Option<f64>,
    /// Compute the flow again as if no vapour could come, to tell what it costs.
    pub compared: bool,
}

#[derive(Clone, Debug)]
pub struct CavityOutcome {
    pub skins: Skins,
    pub seen: CavitySeen,
    pub walls: WallState,
    /// Into the room through each end of the case, kg/s.
    pub ends: Vec<f64>,
    /// What would enter without vapour, kg/s.
    pub without: Option<f64>,
    /// mm³ of vapour, and the largest share of a cell.
    pub vapour: f64,
    pub largest: f64,
    /// Pa, and where, mm.
    pub lowest: f64,
    pub lowest_at: DVec3,
    /// m/s
    pub fastest: f64,
    /// What passes over what `√(2 Δp / density)` would through the bore told; `None` without a
    /// bore or two pressures.
    pub discharge: Option<f64>,
    /// Pa between the highest and the lowest pressure of the ends.
    pub drop: Option<[f64; 2]>,
    /// s, kg/s and mm³.
    pub history: Vec<[f64; 3]>,
    pub stands: bool,
    pub swings: f64,
    pub stirred: bool,
    pub reynolds: f64,
    pub cells: usize,
    pub steps: usize,
    pub notes: Vec<String>,
}

/// The mean flow for pictures: the share in the room is that of the vapour.
#[derive(Clone, Debug)]
pub struct CavitySeen {
    pub flow: Moment,
    /// The vapour beside the walls, at the nodes of the skins.
    pub vapour: Vec<f64>,
}

/// Computes the flow of `case` with the vapour of its liquid. `went`: told the part done, false
/// to stop.
pub fn compute_cavity(
    case: &FlowCase,
    vapour: &Vapour,
    watch: &mut Watch,
    went: &mut dyn FnMut(f64) -> bool,
) -> Result<CavityOutcome, AnalysisError> {
    let refused = |why: &str| Err(AnalysisError::Condition(why.into()));
    if case
        .ends
        .iter()
        .any(|e| matches!(e.passes, Passes::Speed(_)))
    {
        return refused("an inlet with a speed: say how much enters, or its pressure");
    }
    if vapour.bore.is_some_and(|b| !(b > 0.0 && b.is_finite())) {
        return Err(AnalysisError::BadInput("the bore of the narrowest place"));
    }
    let room = FlowRoom::new(case, watch)?;
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let across = (vapour.bore).map_or(room.closed.narrowest(), |b| b * PER_MM);
    let pressures: Vec<f64> = (case.ends.iter())
        .filter_map(|e| match e.passes {
            Passes::Open(p) => Some(p),
            _ => None,
        })
        .collect();
    if pressures.is_empty() {
        return refused("no opening has a pressure: the vapour needs one that gives way");
    }
    let high = pressures.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let low = pressures.iter().copied().fold(f64::INFINITY, f64::min);
    if vapour.boils >= high {
        return refused(
            "the liquid boils at the highest pressure of the openings already: raise it, or the \
             pressure around",
        );
    }
    let ends = (room.closed.openings.iter())
        .map(|o| {
            let part = o.area / room.closed.of_end(o.end).1;
            let does = match case.ends[o.end].passes {
                Passes::Open(p) => Passage::Pressure(p),
                Passes::Volume(q) | Passes::Speed(q) => Passage::Flow(q * part),
                Passes::Mass(m) => Passage::Flow(m / case.fluid.density * part),
            };
            (Place::Opening(o.plane.id), does)
        })
        .collect();
    let cavity = Cavity {
        liquid: two::Matter {
            density: case.fluid.density,
            viscosity: case.fluid.viscosity,
        },
        vapour: two::Matter {
            density: vapour.density,
            viscosity: vapour.viscosity,
        },
        boils: vapour.boils,
        bubbles: vapour.bubbles,
        ends,
        sticks: true,
        eddies: room.stirred.then_some(EDDIES * across),
    };
    let going = std::cell::Cell::new(true);
    let asked = watch.stopped;
    let parts = if vapour.compared { 2.0 } else { 1.0 };
    let mut run = |cavity: &Cavity, before: f64| {
        solve_cavity(
            &room.region.mesh,
            cavity,
            &Rounds::default(),
            &|| asked() || !going.get(),
            &mut |part| going.set(went((before + part.min(1.0)) / parts)),
        )
        .map_err(|e| told(RoomError::Flow(e)))
    };
    let flow = run(&cavity, 0.0)?;
    let without = match vapour.compared {
        true => {
            let dry = Cavity {
                boils: f64::NEG_INFINITY,
                ..cavity
            };
            Some(enters(&run(&dry, 1.0)?))
        }
        false => None,
    };
    Ok(outcome_of(&room, &flow, without, vapour.bore, [low, high]))
}

/// All that comes in, kg/s.
fn enters(flow: &CavityFlow) -> f64 {
    flow.through.iter().map(|t| t.mass.max(0.0)).sum()
}

fn outcome_of(
    room: &FlowRoom,
    flow: &CavityFlow,
    without: Option<f64>,
    bore: Option<f64>,
    [low, high]: [f64; 2],
) -> CavityOutcome {
    let mesh = &room.region.mesh;
    let walls = (mesh.bounds.iter().enumerate())
        .filter(|(_, b)| matches!(b.place, Place::Wall(_)))
        .map(|(k, b)| WallValue {
            place: b.place,
            cell: b.cell,
            centre: mesh.bound_centre(b),
            area: b.area,
            pressure: flow.at_walls[k],
            shear: flow.shear[k],
            temperature: f64::NAN,
            fluid_temperature: f64::NAN,
            film: 0.0,
            heat: 0.0,
            shine: 0.0,
            y_plus: 0.0,
        })
        .collect();
    let seen = Flow {
        velocity: flow.velocity.clone(),
        pressure: flow.pressure.clone(),
        substance: flow.vapour.clone(),
        walls,
        ..Flow::default()
    };
    let mut ends = vec![0.0; room.case.ends.len()];
    for t in &flow.through {
        let Place::Opening(id) = t.place else {
            continue;
        };
        if let Some(o) = room.closed.openings.iter().find(|o| o.plane.id == id) {
            ends[o.end] += t.mass;
        }
    }
    let lowest = flow.pressure.iter().enumerate();
    let lowest = lowest.fold(
        (0, f64::INFINITY),
        |m, p| if *p.1 < m.1 { (p.0, *p.1) } else { m },
    );
    let speeds = flow.velocity.iter().map(|v| v.length());
    let density = room.case.fluid.density;
    let speed = (2.0 * density * (high - low)).sqrt();
    let area = |b: f64| std::f64::consts::PI / 4.0 * (b * PER_MM).powi(2);
    let whole = bore.map_or(0.0, |b| area(b) * speed);
    let mm3 = PER_MM.powi(3);
    let at_walls = room.at_walls(&seen);
    // In the unit of the pressures of a state, a millionth of what they come back as.
    let beside = seen
        .walls
        .iter()
        .map(|w| 1e-6 * flow.vapour[w.cell as usize]);
    let vapour = WallState {
        pressure: beside.collect(),
        ..at_walls.clone()
    };
    CavityOutcome {
        skins: room.skins.clone(),
        walls: at_walls,
        seen: CavitySeen {
            flow: outcome::moment(room, 0.0, &seen),
            vapour: outcome::pressures(room, &vapour),
        },
        ends,
        without,
        vapour: flow.volume / mm3,
        largest: flow.vapour.iter().copied().fold(0.0, kangal_field::larger),
        lowest: lowest.1,
        lowest_at: mesh.centre[lowest.0] / PER_MM,
        fastest: speeds.fold(0.0, kangal_field::larger),
        discharge: (whole > 0.0).then(|| enters(flow) / whole),
        drop: (high > low).then_some([low, high]),
        history: (flow.history.iter())
            .map(|p| [p.time, p.mass, p.vapour / mm3])
            .collect(),
        stands: flow.stands,
        swings: flow.swings,
        stirred: room.stirred,
        reynolds: room.reynolds,
        cells: mesh.fluid,
        steps: flow.steps,
        notes: room.notes.clone(),
    }
}
