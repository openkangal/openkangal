// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is read from a computed flow: what passes the openings, forces, values
//! on the skin and in the room for pictures, and how far it can be trusted.

use super::air::{self, AirOutcome};
use super::begins::short;
use super::case::{FluidPlace, Until};
use super::compute::FlowRoom;
use super::course::{Average, Averaged, Course, CoursePoint, Moment};
use super::fast::FastGas;
use super::fire::{self, Burnt};
use super::grains::{self, Swarm};
use super::ice::IceFound;
use super::positions::WheelSeen;
use super::sampled::{Sampling, Turned};
use super::skins::Skins;
use super::{KELVIN, PER_MM};
use glam::DVec3;
use kangal_field::{RoomGrid, WallMap, WallPiece, WallState};
use kangal_flow::{
    ending, told, DiscSeen, Ending, Finding, Flow, Means, OpeningValue, Place, Turbulence, Verdict,
    Watched, GASES,
};

/// Points of the room in a picture, at most: of a steady flow, and of each moment.
const POINTS: f64 = 300_000.0;
const POINTS_OF_MOMENT: f64 = 80_000.0;
/// A number that goes up and down by less than this part of it is told as one that stands.
const SWINGS: f64 = 1e-3;

/// What passes one end of a case, all its openings together.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EndValue {
    /// m².
    pub area: f64,
    /// Into the region, m³/s, and kg/s.
    pub volume: f64,
    pub mass: f64,
    /// Mean over the area, Pa.
    pub pressure: f64,
    /// With that of the motion, mean over what passes, Pa.
    pub total_pressure: f64,
    /// Mean over what passes, °C; `None` without heat.
    pub temperature: Option<f64>,
    /// Of the carried substance the mean over what passes, and how far it is off
    /// that on the average.
    pub share: Option<[f64; 2]>,
    /// Of each gas mixed in, as parts of the mass, the mean over what passes.
    pub gases: Option<[f64; GASES]>,
}

/// Values on the points of [`Skins`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OnSkin {
    /// Pa.
    pub pressure: Vec<f64>,
    /// The pull of the fluid along the wall, Pa.
    pub shear: Vec<DVec3>,
    /// K; empty without heat, as the next two.
    pub temperature: Vec<f64>,
    /// Out of the wall into the fluid, W/m².
    pub flux: Vec<f64>,
    /// W/(m² K).
    pub film: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grade {
    Good,
    /// Fit for comparing designs, not for a last value.
    Usable,
    Doubtful,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FlowQuality {
    pub grade: Grade,
    /// Why it is no better, in words.
    pub doubts: Vec<String>,
    /// The rounds ended by themselves.
    pub settled: bool,
    /// What does not balance, over what passes.
    pub mass: f64,
    pub heat: f64,
    /// Forces that do not balance, over those at work, in the last round.
    pub momentum: f64,
    /// Mean distance of the first cells from the walls in wall units.
    pub y_plus: f64,
}

#[derive(Clone, Debug)]
pub struct FlowOutcome {
    /// In the order of the ends of the case.
    pub ends: Vec<EndValue>,
    /// Of the fluid on all walls, N, and the part of it that is friction.
    pub force: DVec3,
    pub friction: DVec3,
    /// About the zero of the part, N m.
    pub moment: DVec3,
    /// The area that stands in the way of a stream, m².
    pub seen: Option<f64>,
    /// From the walls into the fluid, W; `None` without heat.
    pub heat: Option<f64>,
    /// The largest speed over that of sound there; of a gas that is pressed together.
    pub mach: Option<f64>,
    /// Of a gas that burns.
    pub burnt: Option<Burnt>,
    /// Of the air of a room, where it was asked for.
    pub air: Option<AirOutcome>,
    /// m/s, and where, mm.
    pub fastest: f64,
    pub fastest_at: DVec3,
    /// Lowest and highest pressure on the walls, Pa.
    pub pressure: [f64; 2],
    pub reynolds: f64,
    pub stirred: bool,
    pub cells: usize,
    /// Of each round what does not balance: mass, forces, heat.
    pub rounds: Vec<[f64; 3]>,
    pub quality: FlowQuality,
    pub notes: Vec<String>,
    pub skins: Skins,
    pub on_skin: OnSkin,
    pub room: RoomGrid,
    pub walls: WallState,
    /// Over time: every step, and the moments that were kept. All else is that of
    /// the end.
    pub course: Option<Course>,
    pub grains: Option<Swarm>,
    /// Of a cloud that leaves ice.
    pub ice: Option<IceFound>,
    /// Wheels of blades that are not drawn, in the order of the zones.
    pub discs: Vec<DiscSeen>,
    /// What the fluid does to the walls in each zone that turns, in their order.
    pub wheels: Vec<WheelSeen>,
}

pub(super) fn outcome(of: &FlowRoom, flow: &Flow) -> FlowOutcome {
    // A wall that closes a gap is of no body.
    let count = of.rows.count();
    let is_wall = move |p: Place| matches!(p, Place::Wall(w) if w < count);
    let force = flow.force(is_wall, DVec3::ZERO);
    let cut = of.cut.as_ref();
    let up = |f: DVec3| cut.map_or(f, |c| c.force(f));
    let warm = of.is_warm();
    let walls = of.at_walls(flow);
    let speeds = flow.velocity.iter().map(|u| u.length());
    let fastest = (speeds.enumerate()).fold((0, 0.0), |m, s| if s.1 > m.1 { s } else { m });
    let ends = ends(of, flow, warm);
    let mut notes = of.notes.clone();
    notes.extend(remarks(of, &ends));
    notes.extend(super::remarks::remarks(of, flow));
    notes.extend(worth(of, flow));
    let burnt = fire::burnt(flow);
    if let Some((f, b)) = of.case.fire.zip(burnt) {
        notes.extend(f.remarks(&b));
    }
    let air = air::outcome(of, flow);
    if let Some(a) = &air {
        notes.extend(air::remarks(of, flow, a));
    }
    if let Some(at) = flow.choked {
        let at = at / PER_MM;
        notes.push(format!(
            "The flow is choked near ({:.1}, {:.1}, {:.1}) mm: all of it reaches the speed of \
             sound there. A lower pressure behind that place draws no more through; only a wider \
             passage or more pressure before it does",
            at.x, at.y, at.z
        ));
    }
    let mut swarm = (of.case.grains.as_ref()).map(|g| grains::swarm(of, flow, g));
    if let Some(s) = &mut swarm {
        notes.append(&mut s.notes);
    }
    let on_walls = || flow.walls.iter().map(|w| w.pressure);
    let mesh = &of.region.mesh;
    // Over time the last round of each step says nothing of the whole.
    let ended = match of.case.time {
        None => numbered(
            ending(&flow.rounds, &watched(of), flow.converged),
            &watched(of),
        ),
        Some(_) => Ending::Unknown,
    };
    FlowOutcome {
        on_skin: on_skin(of, flow, &walls, &ends),
        room: room(of, flow, POINTS),
        course: None,
        grains: swarm,
        ice: None,
        discs: flow.discs.clone(),
        wheels: super::positions::wheels(of, flow),
        force: up(force.total()),
        friction: up(force.friction),
        moment: cut.map_or(force.moment, |c| c.moment(force.total(), force.moment)),
        seen: match of.case.place {
            FluidPlace::Around(s) => {
                let area = of.skins.seen_along(s.velocity, s.mirror).area;
                Some(cut.map_or(area, |c| c.seen(area)))
            }
            _ => None,
        },
        heat: warm.then(|| {
            let own = flow.wall_heat(is_wall);
            cut.map_or(own, |c| c.amount(own))
        }),
        mach: of.case.gas.map(|g| largest_mach(flow, &g)),
        burnt,
        air,
        fastest: fastest.1,
        fastest_at: mesh.centre[fastest.0] / PER_MM,
        pressure: [
            on_walls().fold(f64::INFINITY, f64::min),
            on_walls().fold(f64::NEG_INFINITY, f64::max),
        ],
        reynolds: of.reynolds,
        stirred: of.stirred,
        cells: mesh.cells(),
        rounds: (flow.rounds.iter())
            .map(|r| [r.mass, r.momentum, r.energy])
            .collect(),
        quality: with_cells(
            quality_of(
                flow,
                &mesh.volume,
                // Followed eddies want walls as fine as a laminar flow does.
                of.stirred && super::large_eddies::followed(of).is_none(),
                ended,
            ),
            across(of),
        ),
        notes,
        skins: of.skins.clone(),
        walls,
        ends,
    }
}

fn largest_mach(flow: &Flow, fast: &FastGas) -> f64 {
    let state = flow.pressure.iter().zip(&flow.temperature);
    let all = flow.velocity.iter().zip(state);
    all.map(|(u, (p, t))| u.length() / fast.gas.sound_at(p + fast.around, t + KELVIN))
        .fold(0.0, kangal_field::larger)
}

/// Into the region through an opening, kg/s.
fn mass_of(flow: &Flow, v: &OpeningValue) -> f64 {
    let mut burnt = flow.burnt.iter().flat_map(|b| &b.openings);
    let own = burnt.find(|o| o.place == v.place).map(|o| o.mass_flow);
    own.unwrap_or(v.mass_flow)
}

fn ends(of: &FlowRoom, flow: &Flow, warm: bool) -> Vec<EndValue> {
    let one = |end: usize| {
        let mut out = EndValue::default();
        let (mut passes, mut heat, mut share) = (0.0, 0.0, [0.0; 2]);
        let mut gases = [0.0; GASES];
        for o in of.closed.of_end(end).0 {
            let Some(v) = flow.opening(Place::Opening(o.plane.id)) else {
                continue;
            };
            out.area += v.area;
            out.volume += v.volume_flow;
            out.mass += mass_of(flow, v);
            out.pressure += v.area * v.pressure;
            passes += v.volume_flow.abs();
            out.total_pressure += v.volume_flow.abs() * v.total_pressure;
            heat += v.volume_flow.abs() * v.temperature;
            // The mean, and the mean of the squares.
            let [mean, off] = v.substance;
            share[0] += v.volume_flow.abs() * mean;
            share[1] += v.volume_flow.abs() * (mean * mean + off * off);
            for (sum, own) in gases.iter_mut().zip(v.gases) {
                *sum += v.volume_flow.abs() * own;
            }
        }
        out.pressure /= out.area.max(f64::MIN_POSITIVE);
        if passes > 0.0 {
            out.total_pressure /= passes;
            out.temperature = warm.then(|| heat / passes);
            let [mean, square] = share.map(|s| s / passes);
            let off = (square - mean * mean).max(0.0).sqrt();
            let known = of.case.carries().is_some() || of.case.fire.is_some();
            out.share = known.then_some([mean, off]);
            let mixes = of.case.air.mixture.is_some();
            out.gases = mixes.then(|| gases.map(|g| g / passes));
        } else {
            out.total_pressure = out.pressure;
        }
        out
    };
    (0..of.case.ends.len()).map(one).collect()
}

/// What a reader of the numbers must know of the method.
fn remarks(of: &FlowRoom, ends: &[EndValue]) -> Vec<String> {
    let mut out = Vec::new();
    if of.stirred && of.closed.openings.len() > 2 {
        out.push(
            "Losses at the sharp edges of branches are too small in a turbulent flow: they still \
             grow by about a tenth each time the cells are halved. Take them for comparing, not \
             as values"
                .to_owned(),
        );
    }
    if let Some(g) = &of.case.grains {
        out.extend(g.remarks(of));
    }
    if matches!(of.case.place, FluidPlace::Around(s) if s.mirror.is_some()) {
        out.push(
            "Half of the bodies was computed: forces, moments and heat are those of the half, the \
             drag and lift numbers those of the whole. An eddy that swings from side to side \
             behind them cannot come out so"
                .to_owned(),
        );
    }
    let turns = |z: &super::zones::InZone| matches!(z.does, super::zones::ZoneDoes::Turns(..));
    if of.case.zones.iter().any(turns) {
        out.push(
            "What turns is computed in the position it is drawn in: more positions, which its \
             zone can ask for, give a mean over a turn"
                .to_owned(),
        );
    }
    let gas = of.case.fluid.density < 20.0 && of.case.gas.is_none() && of.case.fire.is_none();
    let speeds = ends
        .iter()
        .map(|e| e.volume.abs() / e.area.max(f64::MIN_POSITIVE));
    let stream = match of.case.place {
        FluidPlace::Around(s) => s.velocity.length(),
        _ => 0.0,
    };
    // About 0.3 times the speed of sound in air: its density changes by 5 %.
    if gas && speeds.fold(stream, f64::max) > 100.0 {
        out.push(
            "The density is taken as even, but a gas this fast (above 100 m/s) is pressed \
             together: the pressures are too small. Say in the study that it is pressed together"
                .to_owned(),
        );
    }
    out
}

/// How warm the bodies are where no fluid touches them: inside, where their heat was computed,
/// else as their walls are.
fn within(of: &FlowRoom, flow: &Flow, walls: &WallState) -> WallMap {
    let mesh = &of.region.mesh;
    let solid = of.case.warmth.heating().and_then(|h| h.solid.as_ref());
    let known = solid.filter(|_| flow.temperature.len() == mesh.cells());
    let whose = known.map(|_| super::bodies::whose_all(&of.case.bodies, mesh));
    let state = match whose {
        Some(Ok(whose)) => WallState {
            pieces: (mesh.centre[mesh.fluid..].iter().enumerate())
                .map(|(i, p)| WallPiece {
                    body: whose.get(i).copied().unwrap_or(0),
                    face: 0,
                    centre: (*p / PER_MM).to_array(),
                    area: [0.0; 3],
                })
                .collect(),
            temperature: (flow.temperature[mesh.fluid..].iter())
                .map(|t| t + KELVIN)
                .collect(),
            ..WallState::default()
        },
        _ => WallState {
            pieces: (walls.pieces.iter())
                .map(|p| WallPiece { face: 0, ..*p })
                .collect(),
            temperature: walls.temperature.clone(),
            ..WallState::default()
        },
    };
    WallMap::new(&state)
}

fn on_skin(of: &FlowRoom, flow: &Flow, walls: &WallState, ends: &[EndValue]) -> OnSkin {
    let map = WallMap::new(walls);
    let warm = !walls.temperature.is_empty();
    let mut inside = None;
    // A body no fluid touches and no heat is known of.
    let begins = of.closed.temperature(of.case) + KELVIN;
    let mut out = OnSkin::default();
    let skins = &of.skins;
    for (t, corners) in skins.triangles.iter().enumerate() {
        let (body, face) = (skins.body[t], skins.faces[t]);
        // A flat end of a body of fluid is no wall.
        let open = of.closed.openings.iter();
        let mut open = open.filter(|_| of.case.place == FluidPlace::Body);
        let end = open.find(|o| o.face == face as usize).map(|o| ends[o.end]);
        for n in corners {
            let p = skins.nodes[*n as usize].to_array();
            let met = map.at(body, face, p);
            let v = met.unwrap_or_default();
            let even = end.map(|e| e.pressure);
            out.pressure.push(even.unwrap_or(1e6 * v.pressure));
            out.shear.push(1e6 * DVec3::from_array(v.shear));
            if warm {
                let even = end.and_then(|e| e.temperature).map(|t| t + KELVIN);
                let own = || {
                    if met.is_some() {
                        return v.temperature;
                    }
                    let inside = inside.get_or_insert_with(|| within(of, flow, walls));
                    inside.at(body, 0, p).map_or(begins, |v| v.temperature)
                };
                out.temperature.push(even.unwrap_or_else(own));
                // mW/mm² to W/m², and out of the wall.
                out.flux.push(-1e3 * v.flux);
                out.film.push(1e3 * v.film);
            }
        }
    }
    out
}

/// The pressure alone on the points of the skin, Pa.
pub(super) fn pressures(of: &FlowRoom, walls: &WallState) -> Vec<f64> {
    let still = Flow::default();
    on_skin(of, &still, walls, &ends(of, &still, false)).pressure
}

/// What is followed over time: the force on all walls, and the loss from the first
/// end that lets fluid in to the first that lets it out.
pub(super) fn watched(of: &FlowRoom) -> Vec<Watched> {
    let bodies = of.case.bodies.iter().enumerate();
    let walls: Vec<Place> = bodies
        .flat_map(|(b, solid)| (0..solid.faces.len()).filter_map(move |f| of.rows.wall(b, f)))
        .map(Place::Wall)
        .collect();
    let force = |along| Watched::Force {
        walls: walls.clone(),
        along,
    };
    let mut out: Vec<Watched> = DVec3::AXES.map(force).into();
    let open = |o: &&super::conditions::Shut| {
        matches!(of.case.ends[o.end].passes, super::case::Passes::Open(_))
    };
    let all = &of.closed.openings;
    let place = |o: &super::conditions::Shut| Place::Opening(o.plane.id);
    let (enters, leaves) = (all.iter().find(|o| !open(o)), all.iter().find(open));
    if let Some((a, b)) = enters.zip(leaves) {
        out.push(Watched::PressureLoss(place(a), place(b)));
    } else if let (None, Until::Known(_), Some(o)) = (of.case.time, of.case.runs.until, all.first())
    {
        // Between two pressures it is the amount that is asked for.
        out.push(Watched::VolumeFlow(place(o)));
    }
    out
}

/// The name of the number `which` of [`watched`], and its unit.
pub(super) fn named(w: &Watched, which: usize) -> (&'static str, &'static str) {
    match (w, which) {
        (Watched::Force { .. }, 0) => ("force along X", "N"),
        (Watched::Force { .. }, 1) => ("force along Y", "N"),
        (Watched::Force { .. }, _) => ("force along Z", "N"),
        (Watched::PressureLoss(..), _) => ("pressure loss", "Pa"),
        (Watched::VolumeFlow(_), _) => ("amount that passes", "m\u{b3}/s"),
        (Watched::Pressure(_), _) => ("pressure at the place", "Pa"),
        (Watched::Speed(_), _) => ("speed at the place", "m/s"),
    }
}

/// The place of the amount that passes among the numbers [`rest`] names, behind the loss.
const AMOUNT: usize = 4;

/// The end told by these numbers: what passes stands in the place of a loss.
fn numbered(mut ended: Ending, wanted: &[Watched]) -> Ending {
    if let Ending::Moving { which, .. } | Ending::Swings { which, .. } = &mut ended {
        if matches!(wanted.get(*which), Some(Watched::VolumeFlow(_))) {
            *which = AMOUNT;
        }
    }
    ended
}

/// What the rounds alone say of the numbers that were followed: how surely they are known, and
/// the mean of one that swings.
fn worth(of: &FlowRoom, flow: &Flow) -> Vec<String> {
    let wanted = watched(of);
    let asked = matches!(of.case.runs.until, Until::Known(_)) && !flow.converged;
    if of.case.time.is_some() || flow.converged {
        return Vec::new();
    }
    let all = told(&flow.rounds, &wanted);
    let force = (all.iter().zip(&wanted))
        .filter(|(_, w)| matches!(w, Watched::Force { .. }))
        .map(|(t, _)| t.value.abs())
        .fold(0.0, f64::max);
    let mut out = Vec::new();
    for (k, (t, w)) in all.iter().zip(&wanted).enumerate() {
        let (name, unit) = named(w, k);
        let size = match w {
            Watched::Force { .. } => force,
            _ => t.value.abs(),
        };
        match t.swings {
            Some(h) if h > SWINGS * size => out.push(format!(
                "The {name} swings from round to round: its mean is {} {unit}, give or take {}, \
                 and it goes up and down by {} on both sides. The values shown are those of the \
                 last round",
                short(t.value),
                short(t.doubt),
                short(h)
            )),
            _ if asked && t.value.abs() > SWINGS * size => out.push(format!(
                "By the rounds alone the {name} is {} {unit}, give or take {}; the size of the \
                 cells adds its own",
                short(t.value),
                short(t.doubt)
            )),
            _ => {}
        }
    }
    out
}

/// The values of `watched` step by step.
/// `there`: pressure and speed at a place are the last two that were followed.
pub(super) fn points(flow: &Flow, there: bool) -> Vec<CoursePoint> {
    let own = if there { 2 } else { 0 };
    (flow.rounds.iter())
        .filter(|r| r.watched.len() > 2 + own)
        .map(|r| CoursePoint {
            at: r.time,
            force: DVec3::new(r.watched[0], r.watched[1], r.watched[2]),
            loss: match r.watched.len() - own > 3 {
                true => r.watched[3],
                false => 0.0,
            },
            there: match r.watched[r.watched.len() - own..] {
                [pressure, speed] => [pressure, speed],
                _ => [0.0; 2],
            },
        })
        .collect()
}

/// What pictures show of the whole course: the mean flow, how far its pressure swings, and
/// how far it does at one frequency.
pub(super) fn averages(of: &FlowRoom, means: &Means) -> Vec<Average> {
    let one = |shows, flow: &Flow| {
        let m = moment(of, 0.0, flow);
        Average {
            shows,
            on_skin: m.on_skin,
            room: m.room,
        }
    };
    let with = |cells: &[f64], walls: &[f64]| {
        let mut flow = means.flow.clone();
        flow.pressure = cells.to_vec();
        for (w, p) in flow.walls.iter_mut().zip(walls) {
            w.pressure = *p;
        }
        flow
    };
    let mut out = vec![
        one(Averaged::Mean, &means.flow),
        one(Averaged::Swing, &with(&means.swing, &means.swing_at)),
    ];
    out.extend(
        (means.tones.iter()).map(|t| one(Averaged::Tone(t.frequency), &with(&t.cells, &t.walls))),
    );
    out
}

/// What pictures show of a flow at `at` s.
pub(super) fn moment(of: &FlowRoom, at: f64, flow: &Flow) -> Moment {
    let ends = ends(of, flow, of.is_warm());
    Moment {
        at,
        on_skin: on_skin(of, flow, &of.at_walls(flow), &ends),
        room: room(of, flow, POINTS_OF_MOMENT),
    }
}

fn room(of: &FlowRoom, flow: &Flow, most: f64) -> RoomGrid {
    let (low, high) = of.walls.bounds();
    let (low, high) = match of.case.place {
        // What happens near the bodies and behind them.
        FluidPlace::Around(s) => {
            let size = (high - low).max_element();
            let way = s.velocity.normalize_or_zero() * 3.0 * size;
            let (low, high) = (low - size, high + size);
            (low.min(low + way), high.max(high + way))
        }
        _ => {
            let rims = of
                .closed
                .openings
                .iter()
                .flat_map(|o| o.plane.rim.iter().flatten());
            rims.fold((low, high), |(l, h), p| (l.min(*p), h.max(*p)))
        }
    };
    let first = of.cut.as_ref().map(|c| move |p: DVec3| c.first(p));
    let still = |_: DVec3| DVec3::ZERO;
    let sampling = Sampling {
        mesh: &of.region.mesh,
        flow,
        walls: &*of.walls,
        openings: &(of.closed.openings.iter())
            .map(|o| o.plane.clone())
            .collect::<Vec<_>>(),
        zero: KELVIN,
        gas: of.case.gas.map(|g| (g.gas, g.around)),
        felt: &air::votes(of, flow),
        turned: first.as_ref().map(|first| Turned {
            first,
            seen_from: &still,
        }),
    };
    sampling.grid(low, high, 0.6 * of.fine.near, most)
}

/// How far `flow` in cells of these volumes can be trusted, whose rounds ended
/// as `ended` says.
pub(super) fn quality_of(flow: &Flow, volume: &[f64], stirred: bool, ended: Ending) -> FlowQuality {
    let turbulence = if stirred {
        Turbulence::Sst
    } else {
        Turbulence::Laminar
    };
    let q = flow.quality(volume, turbulence);
    FlowQuality {
        grade: match q.verdict {
            Verdict::Good => Grade::Good,
            Verdict::Usable => Grade::Usable,
            Verdict::Doubtful => Grade::Doubtful,
        },
        doubts: q.findings.iter().map(|f| said(f, ended)).collect(),
        settled: flow.converged || matches!(ended, Ending::Still { .. }),
        mass: q.mass_error,
        heat: q.heat_error,
        momentum: q.momentum,
        y_plus: q.y_plus[1],
    }
}

/// Fewer cells than this across a passage or a body leave a flow fit for comparing only, and
/// fewer than the second are no mesh for it.
const ACROSS: [f64; 2] = [8.0, 4.0];

/// How many cells lie across the narrowest opening, or across what stands in a stream.
pub(super) fn across(of: &FlowRoom) -> f64 {
    let halved = |times: u32| of.fine.near / f64::from(1u32 << times.min(16));
    match of.case.place {
        FluidPlace::Around(s) => {
            of.skins.seen_along(s.velocity, s.mirror).width / halved(of.case.cells.at_walls)
        }
        _ => {
            let finer = of.fine.fineness.finer.iter().map(|f| f.2).max();
            of.closed.narrowest() / halved(finer.unwrap_or(0))
        }
    }
}

/// The grade as far as so few cells allow. That the rounds have ended says nothing of it: a
/// flow in coarse cells comes to rest just as well.
fn with_cells(mut q: FlowQuality, across: f64) -> FlowQuality {
    let [usable, doubtful] = ACROSS;
    if across.is_nan() || across >= usable {
        return q;
    }
    let own = match across < doubtful {
        true => Grade::Doubtful,
        false => Grade::Usable,
    };
    q.grade = q.grade.max(own);
    q.doubts.push(format!(
        "Only about {across:.0} cells lie across the narrowest opening or body: compute it with \
         smaller ones as well and compare"
    ));
    q
}

/// How the rounds ended, by the numbers of [`watched`].
fn rest(ended: Ending) -> Option<String> {
    let percent = |v: f64| format!("{:.2} %", 100.0 * v);
    let name = |which: usize| match which {
        0 => "force along X",
        1 => "force along Y",
        2 => "force along Z",
        AMOUNT => "amount that passes",
        _ => "pressure loss",
    };
    Some(match ended {
        Ending::Still { change, rounds } => format!(
            "forces and pressure loss stand still, though: they changed by {} at most over the \
             last {rounds} rounds",
            percent(change)
        ),
        Ending::Moving {
            which,
            change,
            rounds,
        } => format!(
            "The {} still changes, by {} over the last {rounds} rounds: compute more rounds",
            name(which),
            percent(change)
        ),
        Ending::Swings {
            which,
            change,
            every,
        } => format!(
            "The {} goes up and down by {} every {every:.0} rounds and does not calm: the flow \
             swings by nature or is on the edge of it. More rounds will not help; compute it over \
             time, and take the mean",
            name(which),
            percent(change)
        ),
        Ending::Settled | Ending::Unknown => return None,
    })
}

fn said(f: &Finding, ended: Ending) -> String {
    let percent = |v: f64| format!("{:.2} %", 100.0 * v);
    if let (Finding::NotFinished(off), Some(rest)) = (f, rest(ended)) {
        let off = percent(*off);
        return match ended {
            Ending::Still { .. } => format!("{off} still does not balance; {rest}"),
            _ => format!("The flow did not come to rest: {off} still does not balance. {rest}"),
        };
    }
    match *f {
        Finding::NotFinished(off) => format!(
            "The flow did not come to rest: {} still does not balance. It may swing by nature; more \
             rounds or smaller cells tell",
            percent(off)
        ),
        Finding::MassLost(v) => format!("{} of what enters does not leave", percent(v)),
        Finding::HeatLost(v) => format!("{} of the heat does not balance", percent(v)),
        Finding::CoarseWalls(v) => format!(
            "The cells at the walls are coarse: the flow there is {:.2} of the mean speed. Friction \
             and heat need smaller ones",
            v
        ),
        Finding::BetweenLaws(v) => format!(
            "At {} of the walls the first cell ends between the thin film and the logarithmic \
             layer: friction may be off by a tenth",
            percent(v)
        ),
        Finding::BeyondLayer(v) => format!(
            "The first cells reach {v:.0} wall units from the walls, beyond the layer there: take \
             smaller cells"
        ),
    }
}
