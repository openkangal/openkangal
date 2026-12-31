// SPDX-License-Identifier: AGPL-3.0-or-later
//! From a solid to the room of a fluid: its skin as walls, and the planes that
//! close its openings (docs/design/flow-core.md). The solid is in mm, the flow
//! in m; [`PER_MM`] stands between them. [`compute_flow`] goes the whole way from
//! a [`FlowCase`] on faces to its [`FlowOutcome`] (docs/design/flow-case.md).

mod air;
mod apart;
mod begins;
mod bodies;
mod cared;
mod case;
mod cavity;
mod closes;
mod compute;
mod conditions;
mod course;
mod dense;
mod far_noise;
mod fast;
mod fire;
mod follow;
mod free;
mod grains;
mod ice;
mod large_eddies;
mod layers;
mod losses;
pub(crate) mod moved;
mod onset;
mod opinions;
mod outcome;
mod passage;
mod positions;
mod region;
mod remarks;
mod ring;
mod sampled;
mod section;
mod sensitivity;
mod shadow;
mod sheared;
mod shine;
mod shuts;
mod skins;
mod spectrum;
mod sun;
pub(crate) mod told_over_time;
pub(crate) mod wet_skin;
mod zones;

pub use air::{vapour_in, Aged, AirOutcome, FeltAt, Mixture, People, RoomAir};
pub use case::{
    AtWall, Begins, Between, Blows, BodyMatter, Boils, Cells, Does, Eddies, End, EndMore,
    FlatCells, FlowCase, FluidPlace, Ground, Heating, InBodies, Matter, OtherFluid, Passes, Runs,
    Shines, Stirred, Stream, SunOn, Until, Warmth,
};
pub use cavity::{compute_cavity, CavityOutcome, CavitySeen, Vapour};
pub use closes::{Bending, Closes};
pub use compute::{compute_flow, FlowRoom};
pub use course::{Average, Averaged, Course, CoursePoint, FlowTime, Moment, Paced, Swing};
pub use far_noise::{Heard, Listener, Slice};
pub use fast::FastGas;
pub use fire::{Burnt, Fire, Fuel, Steps};
pub use follow::Follows;
pub use free::{
    compute_free, free_cost, Cushion, Fluent, FreeCase, FreeCost, FreeDoes, FreeEnd, FreeMoment,
    FreeOutcome, FreePoint, Moves, Tension, Wave,
};
pub use grains::{Acts, Done, Drops, Filmed, Grains, Jet, SizeGroup, Spread, Swarm, Worn};
pub use ice::{Grown, IceFound, IceHeater, Icing, Warms};
pub use kangal_field::{RoomGrid, RoomLine, RoomPoint, WallMap, WallPiece, WallState};
pub use kangal_flow::air::Draught;
pub use kangal_flow::spray::{Liquid, NozzleShape, Vapour as DropVapour, Wear};
pub use kangal_flow::two::Bubbles;
pub use kangal_flow::{
    by_rings, held_by_rings, BladedDisc, ByError, Changes, Corrections, DiscSeen, Finer, Fluid,
    Foil, Followed, Gas, Mixed, OverTemperature, Shear, Shifts, Solid as Conducts, Space, Station,
    Strike, Swells, Tuning, Turbulence, GASES,
};
pub use losses::{bed, plate};
pub use onset::{LayersTurn, StreamStir};
pub use outcome::{EndValue, FlowOutcome, FlowQuality, Grade, OnSkin};
pub use passage::passage;
pub use positions::{compute_positions, AtPosition, WheelSeen};
pub use ring::{
    balances, compute_ring, compute_rows, rows_in_turns, Balance, BalanceOf, Blown, Holes,
    HolesSeen, Leaves, Loading, Moments, OfWalls, Pressed, PressedPoint, RingBlow, RingCase,
    RingOutcome, RingPoint, RowSeen, RowsOutcome, RowsPoint, Share, Side as ShareSide,
};
pub use section::Section;
pub use sensitivity::{flow_sensitivity, FlowSought};
pub use shuts::Seal;
pub use skins::Skins;
pub use spectrum::{Spectrum, Tone};
pub use sun::{is_day, SunPlace, SunStands};
pub use zones::{InZone, ZoneDoes};

use glam::DVec3;
use kangal_flow::{ByPlace, Flow, FlowError, Opening, Place, Triangles, WallHeat};
use kangal_geom::brep::{CoEdge, EdgeId, FaceId, Solid};
use kangal_geom::tess::face_triangles;
use kangal_geom::uv::edge_samples;
use std::sync::Arc;

/// m
pub const PER_MM: f64 = 1e-3;

/// Why the skin of a solid cannot bound a flow.
#[derive(Clone, Debug, PartialEq)]
pub enum RoomError {
    /// A face has no triangles.
    Face(FaceId),
    /// The edges do not make one closed ring.
    NotARing,
    /// The ring does not lie in a plane; how far it leaves it, mm.
    NotFlat(f64),
    /// The face is not flat, or has no hole in it.
    NoOpening(FaceId),
    /// The passage of this wall has more than one end.
    TwoEnds(FaceId),
    Flow(FlowError),
}

impl std::fmt::Display for RoomError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RoomError::Face(i) => write!(f, "face {i} of the part cannot be drawn"),
            RoomError::NotARing => write!(f, "the edges do not make one closed ring"),
            RoomError::NotFlat(d) => {
                write!(
                    f,
                    "the edges leave their plane by {d:.3} mm; an opening is flat"
                )
            }
            RoomError::NoOpening(i) => write!(f, "face {i} is not flat or has no hole"),
            RoomError::TwoEnds(i) => {
                write!(f, "face {i} belongs to a passage with several ends: take the flat face an end lies in")
            }
            RoomError::Flow(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for RoomError {}

impl From<FlowError> for RoomError {
    fn from(e: FlowError) -> Self {
        RoomError::Flow(e)
    }
}

/// The skin of a part around which or in which the fluid is. `segments`: how
/// many straight pieces a full circle gets; its walls are named by the numbers
/// of the faces.
pub fn walls(solid: &Solid, segments: usize) -> Result<Triangles, RoomError> {
    skin(solid, segments, 0, |_| true, false)
}

/// The skin of a solid that *is* the fluid. The faces in `openings`, all flat,
/// are left open and closed by the planes given back, named like the faces.
pub fn fluid_body(
    solid: &Solid,
    openings: &[FaceId],
    segments: usize,
) -> Result<(Triangles, Vec<Opening>), RoomError> {
    let samples = edge_samples(solid, segments);
    let closed = (openings.iter())
        .map(|&face| {
            let f = solid.faces.get(face).ok_or(RoomError::NoOpening(face))?;
            let plane = f.plane().ok_or(RoomError::NoOpening(face))?;
            Ok(Opening {
                id: face as u32,
                through: plane.origin * PER_MM,
                outward: plane.x.cross(plane.y).normalize(),
                rim: f.loops.iter().map(|l| ring(l, &samples)).collect(),
            })
        })
        .collect::<Result<_, RoomError>>()?;
    let walls = skin(solid, segments, 0, |f| !openings.contains(&f), true)?;
    Ok((walls, closed))
}

/// The holes in a flat face, each by its edges: where a passage ends in the
/// face of a housing or a flange.
pub fn holes(solid: &Solid, face: FaceId) -> Result<Vec<Vec<EdgeId>>, RoomError> {
    let f = solid.faces.get(face).ok_or(RoomError::NoOpening(face))?;
    if f.plane().is_none() || f.loops.len() < 2 {
        return Err(RoomError::NoOpening(face));
    }
    let edges = |l: &Vec<CoEdge>| l.iter().map(|c| c.edge).collect();
    Ok(f.loops[1..].iter().map(edges).collect())
}

/// The plane that closes a passage of a part at these edges, a flat ring in any
/// order. Outward is where the flat face beside them looks, or else away from
/// the middle of the part.
pub fn opening(
    solid: &Solid,
    edges: &[EdgeId],
    id: u32,
    segments: usize,
) -> Result<Opening, RoomError> {
    let order = in_order(solid, edges).ok_or(RoomError::NotARing)?;
    let samples = edge_samples(solid, segments);
    let rim = ring(&order, &samples);
    let through = rim.iter().sum::<DVec3>() / rim.len() as f64;
    let normal = (0..rim.len())
        .map(|i| (rim[i] - through).cross(rim[(i + 1) % rim.len()] - through))
        .sum::<DVec3>()
        .try_normalize()
        .ok_or(RoomError::NotARing)?;
    let size = rim
        .iter()
        .map(|p| (*p - through).length())
        .fold(0.0, f64::max);
    let off = (rim.iter().map(|p| (*p - through).dot(normal).abs())).fold(0.0, f64::max);
    if off > 1e-3 * size {
        return Err(RoomError::NotFlat(off / PER_MM));
    }
    let beside = (edges.iter().flat_map(|e| solid.edge_faces(*e)))
        .filter_map(|f| solid.faces[f].plane())
        .map(|p| p.x.cross(p.y).normalize())
        .find(|n| n.dot(normal).abs() > 0.999);
    let look = beside.unwrap_or_else(|| {
        let all = solid.vertices.iter().sum::<DVec3>() / solid.vertices.len() as f64;
        through - all * PER_MM
    });
    Ok(Opening {
        id,
        through,
        outward: if normal.dot(look) < 0.0 {
            -normal
        } else {
            normal
        },
        rim: vec![rim],
    })
}

/// °C to K.
pub const KELVIN: f64 = 273.15;

/// The skin of a body in a flow, for the statics and the heat of the part.
/// `zero`: what is added to the temperatures of the flow to make them absolute,
/// [`KELVIN`] for a case in °C. Pressures count from the zero of the case.
pub fn wall_state(flow: &Flow, body: u32, zero: f64) -> WallState {
    wall_state_by(flow, |face| (body, face), zero)
}

/// The same; `whose` tells the body and its face from the number of a wall.
fn wall_state_by(flow: &Flow, whose: impl Fn(u32) -> (u32, u32), zero: f64) -> WallState {
    let warm = !flow.temperature.is_empty();
    let mut out = WallState::default();
    for w in &flow.walls {
        let Place::Wall(wall) = w.place else {
            continue;
        };
        let (body, face) = whose(wall);
        out.pieces.push(WallPiece {
            body,
            face,
            centre: (w.centre / PER_MM).to_array(),
            // The flow ends where the solid begins.
            area: (-w.area / (PER_MM * PER_MM)).to_array(),
        });
        // Pa to MPa, W/m² to mW/mm².
        out.pressure.push(w.pressure * 1e-6);
        out.shear.push((w.shear * 1e-6).to_array());
        if warm {
            out.temperature.push(w.temperature + zero);
            out.around.push(w.fluid_temperature + zero);
            out.flux.push(-w.heat * 1e-3);
            out.film.push(w.film * 1e-3);
        }
    }
    out
}

/// The temperature another study of the part found on a face, as a condition of
/// the flow. `None`: the state knows no temperature there.
pub fn wall_temperature(state: &WallState, body: u32, face: u32, zero: f64) -> Option<WallHeat> {
    let of_face = |i: &usize| {
        let p = &state.pieces[*i];
        p.body == body && p.face == face
    };
    let own: Vec<usize> = (0..state.temperature.len()).filter(of_face).collect();
    if own.is_empty() {
        return None;
    }
    let part = WallState {
        pieces: own.iter().map(|i| state.pieces[*i]).collect(),
        temperature: own.iter().map(|i| state.temperature[*i]).collect(),
        ..WallState::default()
    };
    let map = WallMap::new(&part);
    Some(WallHeat::TemperatureBy(ByPlace(Arc::new(move |p| {
        let found = map.at(body, face, (p / PER_MM).to_array());
        found.map_or(f64::NAN, |v| v.temperature - zero)
    }))))
}

/// The skin of `solid`, its faces numbered from `first_face` on.
fn skin(
    solid: &Solid,
    segments: usize,
    first_face: u32,
    wanted: impl Fn(FaceId) -> bool,
    flip: bool,
) -> Result<Triangles, RoomError> {
    let samples = edge_samples(solid, segments);
    let (mut points, mut triangles, mut faces) = (Vec::new(), Vec::new(), Vec::new());
    for (face, made) in face_triangles(solid, &samples, segments).iter().enumerate() {
        if !wanted(face) {
            continue;
        }
        let made = made.as_ref().map_err(|_| RoomError::Face(face))?;
        for t in made.iter() {
            let first = points.len() as u32;
            points.extend(t.map(|p| p * PER_MM));
            triangles.push([first, first + 1, first + 2]);
            faces.push(first_face + face as u32);
        }
    }
    Ok(Triangles::new(&points, &triangles, &faces, flip)?)
}

/// The points along a loop, in m.
fn ring(l: &[CoEdge], samples: &[Vec<DVec3>]) -> Vec<DVec3> {
    let mut out = Vec::new();
    for c in l {
        let along = &samples[c.edge];
        let n = along.len() - 1;
        // The last point is the first of the next edge.
        out.extend((0..n).map(|i| if c.reversed { along[n - i] } else { along[i] } * PER_MM));
    }
    out
}

/// The edges one after the other, each in the direction it is run through.
fn in_order(solid: &Solid, edges: &[EdgeId]) -> Option<Vec<CoEdge>> {
    let mut left: Vec<EdgeId> = edges.to_vec();
    let first = left.pop()?;
    let mut out = vec![CoEdge::fwd(first)];
    let begin = solid.edges.get(first)?.start;
    let mut at = solid.edges[first].end;
    while !left.is_empty() {
        let i = left
            .iter()
            .position(|e| (solid.edges.get(*e)).is_some_and(|e| e.start == at || e.end == at))?;
        let edge = left.swap_remove(i);
        let e = &solid.edges[edge];
        let next = if e.start == at {
            CoEdge::fwd(edge)
        } else {
            CoEdge::rev(edge)
        };
        at = solid.coedge_end(next);
        out.push(next);
    }
    (at == begin).then_some(out)
}
