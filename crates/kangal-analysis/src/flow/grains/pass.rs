// SPDX-License-Identifier: AGPL-3.0-or-later
//! All grains of a case sent through its flow once, and what that comes to: on the gas, on the
//! walls and in the film.

use super::acts::Acts;
use super::{by_wall, starts, Grains, MICRO};
use crate::flow::case::FluidPlace;
use crate::flow::compute::FlowRoom;
use crate::flow::skins::Skins;
use crate::flow::{KELVIN, PER_MM};
use crate::AnalysisError;
use glam::DVec3;
use kangal_field::{WallMap, WallPiece, WallState};
use kangal_flow::spray::{
    Crowd, Film, Gaseous, Manner, Nozzle, Parcel, Spray, Warmth, Way, Wetting,
};
use kangal_flow::{Eddies, EvenWalls, Flight, Flow, Particle, Place, Strike, TrackEnd, Tracks};

/// Dry air, kg/mol: of any gas the drops dry in.
const AIR: f64 = 28.96e-3;
/// s in 1000 hours.
const THOUSAND_HOURS: f64 = 3.6e6;
/// More grains than this part of the weight of the gas in a cell touch each other too.
const DENSE: f64 = 0.1;

/// What the grains did, all together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Done {
    /// How much flies in, kg/s.
    pub amount: f64,
    /// On the gas: N, W, kg/s of vapour.
    pub push: DVec3,
    pub heat: f64,
    pub vapour: f64,
    /// The drop or grain with the mean of volume over skin of those that leave, micrometres.
    pub mean_left: Option<f64>,
    /// Of all walls, mm³ in 1000 hours; and how deep where it is worst, mm, and where, mm.
    pub worn: Option<Worn>,
    pub film: Option<Filmed>,
    /// On the points of the skin: mm in 1000 hours, and mm; empty without.
    pub worn_on: Vec<f64>,
    pub film_on: Vec<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Worn {
    pub volume: f64,
    pub deepest: f64,
    pub at: DVec3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Filmed {
    /// kg/s that land on walls that are wetted, and that gather where no way leads on.
    pub lands: f64,
    pub gathers: f64,
    /// mm, m/s.
    pub thickest: f64,
    pub fastest: f64,
}

/// The nozzles of a case where they stand in its room.
pub(in crate::flow) fn nozzles(
    of: &FlowRoom,
    grains: &Grains,
) -> Result<Vec<Nozzle>, AnalysisError> {
    let mesh = &of.region.mesh;
    let one = |jet: &super::Jet| {
        let faces = jet.faces.iter();
        let walls: Vec<Place> = faces
            .filter_map(|f| of.rows.wall(f.body, f.face))
            .map(Place::Wall)
            .collect();
        let (mut middle, mut out, mut whole, mut deep) = (DVec3::ZERO, DVec3::ZERO, 0.0, 0.0f64);
        for b in mesh.bounds.iter().filter(|b| walls.contains(&b.place)) {
            let size = b.area.length();
            middle += mesh.bound_centre(b) * size;
            out += b.area;
            whole += size;
            deep = deep.max(b.offset.length());
        }
        if whole <= 0.0 || out.length() < 0.5 * whole {
            return Err(AnalysisError::Condition(
                "a Spray Nozzle stands on a face that touches no fluid or is not nearly flat: \
                 choose the small face the spray comes out of"
                    .into(),
            ));
        }
        let along = -out.normalize();
        Ok(Nozzle {
            at: middle / whole + along * (0.1 * deep),
            along,
            shape: jet.shape,
            opening: jet.opening,
            turned: jet.turned,
            hole: jet.hole * PER_MM,
            speed: jet.speed,
        })
    };
    grains.nozzles.iter().map(one).collect()
}

/// The lots that set out, and the area each stands for in a stream.
fn parcels(of: &FlowRoom, tracks: &Tracks, grains: &Grains, acts: &Acts) -> (Vec<Parcel>, f64) {
    let gravity = grains.gravity;
    let lot = |start, velocity, diameter: f64, temperature, rate| Parcel {
        start,
        velocity,
        particle: Particle {
            diameter: diameter * MICRO,
            density: grains.density,
            gravity,
        },
        temperature,
        rate,
        generation: 0,
    };
    // Whether they fit was asked before the flow was computed.
    let own = nozzles(of, grains).unwrap_or_default();
    if !own.is_empty() {
        let whole: f64 = grains.nozzles.iter().map(|j| j.rate).sum();
        let mut out = Vec::new();
        for (jet, nozzle) in grains.nozzles.iter().zip(&own) {
            let share = grains.count as f64 * jet.rate / whole.max(f64::MIN_POSITIVE);
            let count = (share.round() as usize).max(1);
            let sizes = grains.sizes(count);
            out.extend(sizes.into_iter().enumerate().map(|(k, d)| {
                let (at, velocity) = nozzle.start(k, count);
                let rate = jet.rate / count as f64;
                lot(at, Some(velocity), d, jet.temperature + KELVIN, rate)
            }));
        }
        return (out, 0.0);
    }
    let density = of.case.fluid.density;
    let (starts, each, enters) = match of.case.place {
        FluidPlace::Around(s) => {
            let (starts, each) = starts::before(of, s.velocity, grains.count);
            let passes = each * starts.len() as f64 * s.velocity.length();
            (starts, each, passes)
        }
        _ => {
            let sizes = grains.sizes(grains.count);
            let all = starts::entering(of, tracks, &sizes, grains.seed);
            (all.starts, 0.0, all.volume)
        }
    };
    let count = starts.len();
    // Where no amount is told each stands for one part of all.
    let rate = match acts.amount > 0.0 {
        true => acts.amount * density * enters / count.max(1) as f64,
        false => 1.0,
    };
    // As warm as what they come with.
    let begins = of.closed.temperature(of.case) + KELVIN;
    let all = starts.into_iter().zip(grains.sizes(count));
    let all = all.map(|(at, d)| lot(at, None, d, begins, rate));
    (all.collect(), each)
}

/// One pass; the area each lot stands for in a stream goes with it.
pub(super) fn pass(of: &FlowRoom, flow: &Flow, grains: &Grains, crowd: &Crowd) -> (Spray, f64) {
    let mesh = &of.region.mesh;
    let tracks = Tracks::new(mesh, flow);
    let acts = grains.does();
    let eddies = grains.eddies.then(|| Eddies::new(mesh, flow)).flatten();
    let strike = by_wall(of, grains);
    let flight = Flight {
        fluid: of.case.fluid,
        eddies: eddies.as_ref(),
        strike: &strike,
        seed: grains.seed,
    };
    let fluid = &of.case.fluid;
    let warm = !flow.temperature.is_empty() && grains.acts.is_some();
    let manner = Manner {
        warm: warm.then(|| Warmth {
            gas: Gaseous {
                density: fluid.density,
                viscosity: fluid.viscosity,
                conductivity: fluid.conductivity,
                heat_capacity: fluid.heat_capacity,
                molar_mass: AIR,
                pressure: grains.pressure,
            },
            temperature: &flow.temperature,
            zero: KELVIN,
            share: &flow.substance,
            capacity: acts.capacity,
        }),
        wear: acts.wear,
        liquid: acts.drops.map(|d| d.liquid),
        dries: acts.drops.is_some_and(|d| d.dries),
        breaks: acts.drops.is_some_and(|d| d.breaks),
        joins: acts.drops.and_then(|d| d.joins),
    };
    let (lots, each) = parcels(of, &tracks, grains, &acts);
    (tracks.spray(lots, &flight, &manner, crowd), each)
}

/// How near each other they fly, in words.
pub(super) fn crowded(of: &FlowRoom, spray: &Spray) -> Option<String> {
    let gas = of.case.fluid.density;
    let mesh = &of.region.mesh;
    let dense = |held: &f64| *held > DENSE * gas;
    let share: f64 = (spray.held.iter().zip(&mesh.volume))
        .filter(|(held, _)| dense(held))
        .map(|(_, v)| v)
        .sum();
    let whole: f64 = mesh.volume[..mesh.fluid].iter().sum();
    (share > 1e-3 * whole).then(|| {
        format!(
            "In {:.1} % of the room there are more than {} kg of grains for each kg of the fluid: \
             so many also strike each other, which is not computed",
            100.0 * share / whole,
            DENSE
        )
    })
}

/// What a pass comes to.
pub(super) fn done(of: &FlowRoom, flow: &Flow, grains: &Grains, spray: &Spray) -> Done {
    let acts = grains.does();
    let set_out = spray.ways.iter().filter(|w| !w.is_child);
    let mut out = Done {
        amount: set_out.map(|w| w.began).sum(),
        push: spray.push,
        heat: spray.heat,
        vapour: spray.vapour,
        mean_left: mean_left(&spray.ways),
        ..Done::default()
    };
    if acts.wear.is_some() {
        let eaten: f64 = spray.worn.iter().sum();
        // A grain that hits a sliver of a cut cell has not worn a pit there.
        let worn = EvenWalls::new(&of.region.mesh, |_| true).evened(&spray.worn);
        // mm³/s over mm².
        let on = on_skin(of, |i, size| worn[i] / (size * 1e6) * THOUSAND_HOURS);
        let (deepest, at) = largest(of, &on);
        out.worn = Some(Worn {
            volume: eaten * THOUSAND_HOURS,
            deepest,
            at,
        });
        out.worn_on = on;
    }
    let lands: f64 = spray.wet.iter().sum();
    let liquid = acts.drops.map(|d| d.liquid).filter(|_| lands > 0.0);
    if let Some(liquid) = liquid {
        let film = Film::of(&Wetting {
            mesh: &of.region.mesh,
            walls: &flow.walls,
            lands: &spray.wet,
            density: grains.density,
            viscosity: liquid.viscosity,
            gravity: grains.gravity,
        });
        out.film_on = on_skin(of, |i, _| film.thick[i] / PER_MM);
        let most = |v: &[f64]| v.iter().copied().fold(0.0, kangal_field::larger);
        out.film = Some(Filmed {
            lands,
            gathers: film.gathers,
            thickest: most(&film.thick) / PER_MM,
            fastest: most(&film.speed),
        });
    }
    out
}

/// Of those that leave with the fluid, micrometres.
fn mean_left(ways: &[Way]) -> Option<f64> {
    let leaves = |w: &&Way| {
        matches!(
            w.track.end,
            TrackEnd::At(Place::Opening(_) | Place::Side(_))
        ) && w.left > 0.0
    };
    let (mut whole, mut skin) = (0.0, 0.0);
    for w in ways.iter().filter(leaves) {
        whole += w.left;
        skin += w.left / w.diameter;
    }
    (whole > 0.0).then(|| whole / skin / MICRO)
}

/// Values of the pieces of the walls on the points of the skin; `value` gets the number of the
/// piece and its area, m².
fn on_skin(of: &FlowRoom, value: impl Fn(usize, f64) -> f64) -> Vec<f64> {
    on_skins(of, &of.skins, value)
}

/// The same on the points of `skins`, which may be those of another room around the same bodies.
pub(in crate::flow) fn on_skins(
    of: &FlowRoom,
    skins: &Skins,
    value: impl Fn(usize, f64) -> f64,
) -> Vec<f64> {
    let mesh = &of.region.mesh;
    let mut state = WallState::default();
    for (i, b) in mesh.bounds.iter().enumerate() {
        let Place::Wall(wall) = b.place else { continue };
        let (body, face) = of.rows.whose(wall);
        state.pieces.push(WallPiece {
            body,
            face,
            centre: (mesh.bound_centre(b) / PER_MM).to_array(),
            area: (-b.area / (PER_MM * PER_MM)).to_array(),
        });
        // The map hands on any number by the place of the pressure.
        state
            .pressure
            .push(value(i, b.area.length().max(f64::MIN_POSITIVE)));
    }
    let map = WallMap::new(&state);
    let corners = (skins.triangles.iter().enumerate())
        .flat_map(|(t, corners)| corners.map(|n| (skins.body[t], skins.faces[t], n)));
    corners
        .map(|(body, face, n)| {
            let p = skins.nodes[n as usize].to_array();
            map.at(body, face, p).map_or(0.0, |v| v.pressure)
        })
        .collect()
}

/// The largest value on the skin, and where, mm.
fn largest(of: &FlowRoom, on: &[f64]) -> (f64, DVec3) {
    let nodes = of.skins.triangles.iter().flatten();
    let all = on.iter().zip(nodes);
    let most = all.max_by(|a, b| a.0.total_cmp(b.0));
    most.map_or((0.0, DVec3::ZERO), |(v, n)| {
        (*v, of.skins.nodes[*n as usize])
    })
}

/// A wall of this kind catches what stays on it.
pub(super) fn keeps(s: &Strike) -> bool {
    matches!(s, Strike::Sticks | Strike::Wets { .. })
}
