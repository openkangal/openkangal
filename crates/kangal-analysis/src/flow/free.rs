// SPDX-License-Identifier: AGPL-3.0-or-later
//! A liquid with a free surface in the hollow of solids, followed over time
//! (docs/design/flow-two-fluids.md): from faces and bodies to what `kangal_flow::two` computes,
//! and back to pictures, curves and what the walls bear. Lengths are in mm, all else in SI.

use super::case::{Cells, End, FlowCase, FluidPlace, Matter, Passes, Stirred, Warmth};
use super::compute::{told, FlowRoom, SEGMENTS};
use super::course::Moment;
use super::outcome;
use super::skins::Skins;
use super::{fluid_body, RoomError, PER_MM};
use crate::structure::BodyFace;
use crate::{AnalysisError, Stage, Watch};
use glam::DVec3;
use kangal_field::WallState;
use kangal_flow::two::{self, solve_two, Filled, Moved, Pulls, Runs, TwoFlow, TwoFluids};
use kangal_flow::{ByPlace, Flow, Fluid, Place, Shape, WallValue, Walls};
use kangal_geom::brep::Solid;
use std::sync::Arc;

pub use kangal_flow::two::{Cushion, Matter as Fluent, Tension, Wave};

/// Values for a cell in the memory it takes: some twenty numbers of the solver and its matrices.
const BYTES_OF_CELL: f64 = 1500.0;

/// The room and its two fluids.
#[derive(Clone, Debug)]
pub struct FreeCase<'a> {
    pub bodies: Vec<&'a Solid>,
    /// The one body is the room itself.
    pub is_room: bool,
    pub liquid: Fluent,
    pub gas: Fluent,
    /// m/s²
    pub weight: DVec3,
    pub moves: Moves,
    pub tension: Option<Tension>,
    /// `None`: gas that is shut in keeps its volume.
    pub cushion: Option<Cushion>,
    /// The fluids stick to the walls.
    pub sticks: bool,
    /// At the start the lowest part of the room is filled, by its height, 0 to 1.
    pub level: f64,
    /// These bodies are liquid at the start; they are no walls.
    pub liquids: Vec<&'a Solid>,
    pub ends: Vec<FreeEnd>,
    pub cells: Cells,
    /// s
    pub time: f64,
    pub pictures: usize,
}

/// How the room moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moves {
    Stands,
    /// To and fro by `way` mm to each side, so often a second: its place is `way` times the sine
    /// of the time.
    Shaken {
        way: DVec3,
        frequency: f64,
    },
    /// Sped up by so many m/s² for so many seconds.
    Pushed {
        by: DVec3,
        lasts: f64,
    },
}

/// Where liquid or gas passes.
#[derive(Clone, Debug, PartialEq)]
pub struct FreeEnd {
    pub faces: Vec<BodyFace>,
    pub does: FreeDoes,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FreeDoes {
    /// Open to still gas of this pressure, Pa over that around.
    Open(f64),
    /// Liquid enters, m³/s, from one time to another; negative: is drawn out.
    Enters { volume: f64, from: f64, to: f64 },
    /// The liquid goes on behind it, with still gas of the pressure around above it.
    Level {
        /// Of its surface over the lowest place of the room, mm.
        height: f64,
        /// What comes from inside goes on without being thrown back.
        swallows: bool,
        /// Comes in; its height in m.
        wave: Option<Wave>,
    },
}

/// What came out.
#[derive(Clone, Debug)]
pub struct FreeOutcome {
    pub skins: Skins,
    pub moments: Vec<FreeMoment>,
    pub curves: Vec<FreePoint>,
    /// What the walls bear at the moment of the largest force, and when, s.
    pub strongest: (f64, WallState),
    /// The highest pressure of all times on the points of the skins, and the mean, Pa.
    pub hardest: Vec<f64>,
    pub mean: Vec<f64>,
    pub cells: usize,
    pub steps: usize,
    /// m³ of the room.
    pub room: f64,
    /// Parts of the liquid that went astray, and of a cell it got beyond full or empty.
    pub lost: f64,
    pub beyond: f64,
    /// mm, along X, Y, Z: the cells away from the walls.
    pub cell: f64,
    pub notes: Vec<String>,
}

/// A picture.
#[derive(Clone, Debug)]
pub struct FreeMoment {
    /// s
    pub at: f64,
    /// Walls and room; the share is that of the liquid.
    pub seen: Moment,
    /// The surface as triangles, mm, each with the speed there, m/s.
    pub surface: Vec<([DVec3; 3], f64)>,
}

/// A point of the curves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FreePoint {
    /// s
    pub at: f64,
    /// m³
    pub liquid: f64,
    /// mm
    pub middle: DVec3,
    /// mm, along the way against the weight over the lowest place of the room.
    pub highest: Option<f64>,
    /// m/s
    pub fastest: f64,
    /// On each body, N, and about the zero of the drawing, N m.
    pub pushes: Vec<[DVec3; 2]>,
    /// Liquid that leaves through each end, m³/s.
    pub leaves: Vec<f64>,
    /// Gas that is shut in, in how many places, and its volume, m³.
    pub pockets: usize,
    pub shut: f64,
    /// The highest pressure in one of them, Pa over that around.
    pub pressed: Option<f64>,
}

/// About what a run will cost.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FreeCost {
    pub cells: usize,
    pub steps: f64,
    pub bytes: f64,
}

fn refused<T>(why: impl Into<String>) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(why.into()))
}

impl<'a> FreeCase<'a> {
    fn up(&self) -> DVec3 {
        (-self.weight).normalize_or(DVec3::Z)
    }

    /// The same room for the cells of a flow.
    fn as_flow(&self) -> FlowCase<'a> {
        FlowCase {
            bodies: self.bodies.clone(),
            fluid: Fluid {
                density: self.liquid.density,
                viscosity: self.liquid.viscosity,
                ..Fluid::WATER
            },
            matter: Matter::default(),
            gas: None,
            fire: None,
            place: match self.is_room {
                true => FluidPlace::Body,
                false => FluidPlace::Inside,
            },
            ends: (self.ends.iter())
                .map(|e| End {
                    faces: e.faces.clone(),
                    passes: match e.does {
                        FreeDoes::Open(p) => Passes::Open(p),
                        FreeDoes::Level { .. } => Passes::Open(0.0),
                        FreeDoes::Enters { volume, .. } => Passes::Volume(volume),
                    },
                    temperature: 20.0,
                    share: 0.0,
                    gases: Default::default(),
                    more: Default::default(),
                })
                .collect(),
            walls: Vec::new(),
            turbulence: Stirred::Never,
            warmth: Warmth::None,
            cells: self.cells.clone(),
            rounds: 1,
            runs: super::case::Runs::default(),
            zones: Vec::new(),
            time: None,
            carried: None,
            air: Default::default(),
            grains: None,
            ice: None,
        }
    }
}

/// A closed vessel has no opening that says how fine the cells should be: so many lie along the
/// shortest side of it.
const ALONG: f64 = 24.0;

/// Follows the liquid. `went`: told the part done, false to stop.
pub fn compute_free(
    case: &FreeCase,
    watch: &mut Watch,
    went: &mut dyn FnMut(f64) -> bool,
) -> Result<FreeOutcome, AnalysisError> {
    let mut flow_case = case.as_flow();
    if !(case.time > 0.0 && case.time.is_finite()) || case.pictures < 2 {
        return Err(AnalysisError::BadInput("how long the liquid is followed"));
    }
    if flow_case.cells.size.is_none() {
        let low_high = extent(&case.bodies)?;
        let side = (low_high.1 - low_high.0).min_element();
        flow_case.cells.size = Some(side / (ALONG * flow_case.cells.finer));
    }
    let room = FlowRoom::new(&flow_case, watch)?;
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let mesh = &room.region.mesh;
    let up = case.up();
    let heights = mesh.bounds.iter().map(|b| mesh.bound_centre(b).dot(up));
    let (low, high) = heights.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), z| {
        (l.min(z), h.max(z))
    });
    let mut start = Vec::new();
    if case.level > 0.0 {
        start.push(Filled::Below {
            through: up * (low + case.level * (high - low)),
            up,
        });
    }
    for body in &case.liquids {
        let (skin, _) = fluid_body(body, &[], SEGMENTS).map_err(told)?;
        let depth = move |p: DVec3| skin.nearest(p).distance;
        start.push(Filled::Inside(Shape::Body(ByPlace(Arc::new(depth)))));
    }
    let two = TwoFluids {
        liquid: case.liquid,
        gas: case.gas,
        pulls: Pulls {
            weight: case.weight,
            moved: moved(case.moves),
        },
        tension: case.tension,
        ends: ends(case, &room, low),
        sticks: case.sticks,
        start,
        cushion: case.cushion,
    };
    let runs = Runs {
        time: case.time,
        moments: case.pictures,
        // Enough points for a picture at each moment.
        samples: 400.max(case.pictures - 1),
        ..Runs::default()
    };
    let going = std::cell::Cell::new(true);
    let asked = watch.stopped;
    let flow = solve_two(mesh, &two, &runs, &|| asked() || !going.get(), &mut |p| {
        going.set(went(p.time / case.time))
    })
    .map_err(|e| told(RoomError::Flow(e)))?;
    Ok(outcome_of(case, &room, &flow, low / PER_MM))
}

/// The box around the bodies, mm.
fn extent(bodies: &[&Solid]) -> Result<(DVec3, DVec3), AnalysisError> {
    let skins = Skins::new(bodies, SEGMENTS, f64::INFINITY, usize::MAX).map_err(told)?;
    let first = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    let (low, high) = (skins.nodes.iter()).fold(first, |(l, h), p| (l.min(*p), h.max(*p)));
    match (high - low).min_element() > 0.0 {
        true => Ok((low, high)),
        false => refused("the bodies have no room in them"),
    }
}

fn moved(moves: Moves) -> Option<Moved> {
    use std::f64::consts::TAU;
    match moves {
        Moves::Stands => None,
        Moves::Shaken { way, frequency } => {
            let turns = TAU * frequency;
            let most = -way * PER_MM * turns * turns;
            Some(Moved(Arc::new(move |t| most * (turns * t).sin())))
        }
        Moves::Pushed { by, lasts } => {
            let at = move |t: f64| if t < lasts { by } else { DVec3::ZERO };
            Some(Moved(Arc::new(at)))
        }
    }
}

/// `low`: the lowest place of the room against the weight, m.
fn ends(case: &FreeCase, room: &FlowRoom, low: f64) -> Vec<(Place, two::End)> {
    (room.closed.openings.iter())
        .map(|o| {
            let does = match case.ends[o.end].does {
                FreeDoes::Open(p) => two::End::Open(p),
                FreeDoes::Level {
                    height,
                    swallows,
                    wave,
                } => two::End::Level(two::Level {
                    pressure: 0.0,
                    up: case.up(),
                    height: low + height * PER_MM,
                    swallows,
                    wave,
                }),
                FreeDoes::Enters { volume, from, to } => two::End::Passes {
                    volume: volume * o.area / room.closed.of_end(o.end).1,
                    liquid: 1.0,
                    from,
                    to,
                },
            };
            (Place::Opening(o.plane.id), does)
        })
        .collect()
}

/// A moment as a flow, for the pictures all flows have.
fn as_flow(room: &FlowRoom, m: &two::Moment) -> Flow {
    let numbers = |of: &[f32]| of.iter().map(|v| f64::from(*v)).collect::<Vec<f64>>();
    let ways = |v: &[f32; 3]| DVec3::from(v.map(f64::from));
    Flow {
        velocity: m.velocity.iter().map(ways).collect(),
        pressure: numbers(&m.inside),
        substance: numbers(&m.share),
        walls: walls(room, &numbers(&m.pressure), &|k| ways(&m.shear[k])),
        converged: true,
        ..Flow::default()
    }
}

fn walls(room: &FlowRoom, pressure: &[f64], shear: &dyn Fn(usize) -> DVec3) -> Vec<WallValue> {
    let mesh = &room.region.mesh;
    (mesh.bounds.iter().enumerate())
        .filter(|(_, b)| matches!(b.place, Place::Wall(_)))
        .map(|(k, b)| WallValue {
            place: b.place,
            cell: b.cell,
            centre: mesh.bound_centre(b),
            area: b.area,
            pressure: pressure[k],
            shear: shear(k),
            temperature: f64::NAN,
            fluid_temperature: f64::NAN,
            film: 0.0,
            heat: 0.0,
            shine: 0.0,
            y_plus: 0.0,
        })
        .collect()
}

fn outcome_of(case: &FreeCase, room: &FlowRoom, flow: &TwoFlow, low: f64) -> FreeOutcome {
    let mesh = &room.region.mesh;
    let moments = (flow.moments.iter())
        .map(|m| FreeMoment {
            at: m.time,
            seen: outcome::moment(room, m.time, &as_flow(room, m)),
            surface: triangles(m),
        })
        .collect();
    let on_skin = |pressure: &[f64]| {
        let own = Flow {
            walls: walls(room, pressure, &|_| DVec3::ZERO),
            ..Flow::default()
        };
        outcome::pressures(room, &room.at_walls(&own))
    };
    let bodies = case.bodies.len();
    let point = |s: &two::Sample| {
        let mut out = FreePoint {
            at: s.time,
            liquid: s.liquid,
            middle: s.middle / PER_MM,
            highest: s.highest.map(|h| h / PER_MM - low),
            fastest: s.fastest,
            pushes: vec![[DVec3::ZERO; 2]; bodies],
            leaves: vec![0.0; case.ends.len()],
            pockets: s.pockets.len(),
            shut: s.pockets.iter().map(|p| p[0]).sum(),
            pressed: s.pockets.iter().map(|p| p[1]).reduce(f64::max),
        };
        for p in &s.pushes {
            match p.place {
                Place::Wall(w) => {
                    let own = &mut out.pushes[room.rows.whose(w).0 as usize];
                    own[0] += p.force;
                    own[1] += p.moment;
                }
                Place::Opening(id) => {
                    let own = room.closed.openings.iter().find(|o| o.plane.id == id);
                    if let Some(o) = own {
                        out.leaves[o.end] += p.liquid;
                    }
                }
                Place::Side(_) => {}
            }
        }
        out
    };
    let mut notes = room.notes.clone();
    if room.region.pockets > 0 && !case.ends.is_empty() {
        notes.push(format!(
            "{} closed hollows are left out: no inlet or opening leads to them",
            room.region.pockets
        ));
    }
    // Measured with 16 cells from plate to plate at 45 degrees.
    if case
        .tension
        .is_some_and(|t| t.angle < std::f64::consts::FRAC_PI_2)
    {
        notes.push(
            "The pull of a wetted wall on the surface comes out some 5 % too strong with 16 cells \
             across a gap, more with fewer"
                .to_owned(),
        );
    }
    FreeOutcome {
        skins: room.skins.clone(),
        moments,
        curves: flow.samples.iter().map(point).collect(),
        strongest: (
            flow.strongest.time,
            room.at_walls(&as_flow(room, &flow.strongest)),
        ),
        hardest: on_skin(&flow.hardest),
        mean: on_skin(&flow.mean),
        cells: mesh.fluid,
        steps: flow.steps,
        room: mesh.volume[..mesh.fluid].iter().sum(),
        lost: flow.lost,
        beyond: flow.beyond,
        cell: room.fine.near / PER_MM,
        notes,
    }
}

/// The pieces of the surface as triangles that look out of the liquid.
fn triangles(m: &two::Moment) -> Vec<([DVec3; 3], f64)> {
    let mut out = Vec::new();
    for f in &m.surface {
        let speed = DVec3::from(m.velocity[f.cell as usize].map(f64::from)).length();
        for k in 1..f.corners.len() - 1 {
            let mut t = [f.corners[0], f.corners[k], f.corners[k + 1]].map(|p| p / PER_MM);
            if (t[1] - t[0]).cross(t[2] - t[0]).dot(f.normal) < 0.0 {
                t.swap(1, 2);
            }
            out.push((t, speed));
        }
    }
    out
}

/// What a run will cost, by a rough guess from the size of the room and of its cells.
pub fn free_cost(case: &FreeCase) -> Result<FreeCost, AnalysisError> {
    let (low, high) = extent(&case.bodies)?;
    let size = high - low;
    let cell = (case.cells.size).unwrap_or(size.min_element() / (ALONG * case.cells.finer));
    let cells = (size.element_product() / cell.powi(3)).min(case.cells.most as f64);
    let deep = size.dot(case.up().abs()) * PER_MM;
    let push = match case.moves {
        Moves::Stands => 0.0,
        Moves::Shaken { way, frequency } => {
            way.length() * PER_MM * (std::f64::consts::TAU * frequency).powi(2)
        }
        Moves::Pushed { by, .. } => by.length(),
    };
    // What falls half of the height, or is pushed as far.
    let speed = ((case.weight.length() + push) * deep).sqrt();
    let fine = cell * PER_MM / f64::from(1u32 << case.cells.at_walls.min(8));
    Ok(FreeCost {
        cells: cells as usize,
        steps: case.time * speed / (Runs::default().courant * fine),
        bytes: cells * (BYTES_OF_CELL + 40.0 * case.pictures as f64),
    })
}
