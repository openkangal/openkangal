// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the layers on bodies in a stream turn turbulent: how it is asked for, how stirred the
//! stream has to enter so that it arrives as typed, and what is read off the walls
//! (docs/design/flow-onset.md).

use super::case::{FlatCells, FlowCase, FluidPlace, Stirred, Stream};
use super::compute::{down, FlowRoom};
use super::section::Section;
use super::PER_MM;
use crate::AnalysisError;
use glam::DVec3;
use kangal_flow::{Condition, Flow, Mesh, Onset, Place, WallValue};
use std::collections::BTreeMap;

/// Where layers turn turbulent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LayersTurn {
    /// At the front edge.
    #[default]
    AtOnce,
    /// So far behind the foremost place of the bodies, mm.
    Behind(f64),
    /// Found from how stirred the stream arrives.
    Found(StreamStir),
    /// The same by a quicker equation, which also goes beside parts that turn.
    FoundInPlace(StreamStir),
}

/// The stream as it arrives at the bodies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreamStir {
    /// How much its speed goes up and down, over the speed.
    pub part: f64,
    /// Added viscosity over that of the fluid.
    pub ratio: f64,
}

impl LayersTurn {
    fn stir(&self) -> Option<StreamStir> {
        match self {
            LayersTurn::Found(s) | LayersTurn::FoundInPlace(s) => Some(*s),
            _ => None,
        }
    }
}

/// How fast `omega` dies away in a free stream, and `k` over that: `0.09 / 0.0828`.
const DIES: f64 = 0.0828;
const ENERGY: f64 = 0.09 / DIES;
/// Beyond this nobody has measured what the formulas are made of.
const STIRRED: f64 = 0.06;
/// The first cells have to lie within the film, in wall units.
const IN_FILM: f64 = 2.0;

fn refused(why: &str) -> AnalysisError {
    AnalysisError::Condition(why.to_owned())
}

/// Refuses what layers that turn do not go with.
pub(super) fn check(case: &FlowCase) -> Result<(), AnalysisError> {
    let own = case.runs.eddies.turn;
    if own == LayersTurn::AtOnce {
        return Ok(());
    }
    if !matches!(case.place, FluidPlace::Around(_)) {
        return Err(refused(
            "where layers turn turbulent is told for bodies in a stream only",
        ));
    }
    if matches!(case.cells.section, Some(Section::Round { .. })) {
        return Err(refused(
            "a round section has no thin cells at its walls, and only they see where a layer turns \
             turbulent: compute the flow in space",
        ));
    }
    if case.time.is_some() && matches!(own, LayersTurn::Found(_)) {
        return Err(refused(
            "over time where layers turn is found by the quicker equation only: choose Where it is \
             found, quicker",
        ));
    }
    let good = match own {
        LayersTurn::Behind(at) => at.is_finite() && at >= 0.0,
        _ => (own.stir()).is_none_or(|s| s.part > 0.0 && s.part < 1.0 && s.ratio > 0.0),
    };
    if !good {
        return Err(AnalysisError::BadInput("where the layers turn turbulent"));
    }
    if matches!(case.turbulence, Stirred::Never | Stirred::Frictionless) {
        return Err(refused(
            "a laminar flow and one without friction have no layers that turn turbulent: let the \
             flow be turbulent, its calm parts are found",
        ));
    }
    let in_film = match case.cells.flat {
        Some(FlatCells::Found(units)) => units <= IN_FILM,
        Some(FlatCells::On { .. }) => true,
        None => false,
    };
    if !in_film {
        return Err(refused(
            "where a layer turns turbulent is seen only by thin cells within its film: choose \
             Thin layers on the walls, On all, into the film",
        ));
    }
    Ok(())
}

/// How far the bodies reach along the stream, m: from the foremost place to the last one.
fn along(case: &FlowRoom, s: &Stream) -> (DVec3, [f64; 2]) {
    let way = s.velocity.normalize_or_zero();
    let all = case.skins.nodes.iter().map(|p| (*p * PER_MM).dot(way));
    let ends = all.fold([f64::INFINITY, f64::NEG_INFINITY], |[l, h], v| {
        [l.min(v), h.max(v)]
    });
    (way, ends)
}

/// What the solver is told of it.
pub(super) fn onset(room: &FlowRoom) -> Onset {
    let FluidPlace::Around(s) = room.case.place else {
        return Onset::Everywhere;
    };
    match room.case.runs.eddies.turn {
        LayersTurn::AtOnce => Onset::Everywhere,
        LayersTurn::Behind(at) => {
            let (way, [front, _]) = along(room, &s);
            Onset::At {
                from: way * front,
                toward: way,
                calm: at * PER_MM,
            }
        }
        LayersTurn::Found(_) => Onset::ByStream,
        LayersTurn::FoundInPlace(_) => Onset::InPlace,
    }
}

/// `k` and `omega` where the stream enters, `way` m before the place at which they are these.
fn before([k, omega]: [f64; 2], way: f64, speed: f64) -> Option<[f64; 2]> {
    let left = 1.0 - DIES * omega * way / speed;
    (left > 0.0).then(|| [k * left.powf(-ENERGY), omega / left])
}

/// Lets the stream enter so stirred that it arrives at the bodies as it was typed.
pub(super) fn stir_up(
    room: &FlowRoom,
    conditions: &mut [(Place, Condition)],
) -> Result<(), AnalysisError> {
    let (FluidPlace::Around(s), Some(own)) = (room.case.place, room.case.runs.eddies.turn.stir())
    else {
        return Ok(());
    };
    let speed = s.velocity.length();
    if speed <= 0.0 {
        return Err(refused(
            "still fluid has no stream whose layers could turn turbulent",
        ));
    }
    let (way, [front, _]) = along(room, &s);
    let begins = begins(&room.region.mesh, way);
    let fluid = room.case.fluid_of(0).fluid;
    let nu = fluid.viscosity / fluid.density;
    let k = 1.5 * (own.part * speed).powi(2);
    let there = [k, k / (own.ratio * nu)];
    let Some([k, omega]) = before(there, (front - begins).max(0.0), speed) else {
        return Err(AnalysisError::Condition(format!(
            "a stream stirred by {:.2} % with {} times the viscosity of the fluid cannot arrive at \
             the bodies: on its way it would have lost more than any stream has. Its eddies are \
             too small; type a larger viscosity ratio",
            100.0 * own.part,
            own.ratio
        )));
    };
    for (_, c) in conditions.iter_mut() {
        if let Condition::Velocity(_, enters) = c {
            enters.turbulence = (k / 1.5).sqrt() / speed;
            enters.viscosity_ratio = k / (omega * nu);
        }
    }
    Ok(())
}

/// Where the cells begin along `way`, m.
fn begins(mesh: &Mesh, way: DVec3) -> f64 {
    let all = mesh.bounds.iter().map(|b| mesh.bound_centre(b).dot(way));
    all.fold(f64::INFINITY, f64::min)
}

/// The friction of a face along the stream: how far a strip is behind the front edge, m, its
/// friction, Pa, its area, m², and a place in it, m.
struct Strip {
    at: f64,
    shear: f64,
    area: f64,
    place: DVec3,
}

/// A face is cut into so many strips at most.
const STRIPS: usize = 60;
/// Friction that rises by less than this is no turning layer.
const RISES: f64 = 1.3;
/// So many places are told one by one.
const TOLD: usize = 6;

fn strips(walls: &[&WallValue], way: DVec3, front: f64) -> Vec<Strip> {
    let station = |w: &WallValue| w.centre.dot(way) - front;
    let ends = walls.iter().map(|w| station(w));
    let (low, high) = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| {
        (l.min(v), h.max(v))
    });
    let long = (high - low).max(f64::MIN_POSITIVE);
    let mut sums = vec![(0.0, 0.0, 0.0, DVec3::ZERO); STRIPS];
    for w in walls {
        let i = ((station(w) - low) / long * STRIPS as f64) as usize;
        let own = &mut sums[i.min(STRIPS - 1)];
        let area = w.area.length();
        own.0 += station(w) * area;
        own.1 += w.shear.length() * area;
        own.2 += area;
        own.3 = w.centre;
    }
    (sums.into_iter().filter(|s| s.2 > 0.0))
        .map(|(at, shear, area, place)| Strip {
            at: at / area,
            shear: shear / area,
            area,
            place,
        })
        .collect()
}

/// The strips between which friction rises most: where it is least and where it is highest
/// then.
fn rise(all: &[Strip]) -> Option<(usize, usize)> {
    let (mut least, mut best, mut found) = (0, RISES, None);
    for (i, s) in all.iter().enumerate() {
        if s.shear < all[least].shear {
            least = i;
        }
        let ratio = s.shear / all[least].shear.max(f64::MIN_POSITIVE);
        if ratio > best {
            (best, found) = (ratio, Some((least, i)));
        }
    }
    found
}

/// The friction number half way, by ratio, between a calm and a turbulent layer on a plate.
fn between(re: f64) -> f64 {
    let re = re.max(1.0);
    (0.664 / re.sqrt() * 0.0594 * re.powf(-0.2)).sqrt()
}

/// What the walls say of where their layers turn, and how stirred the stream arrived.
pub(super) fn remarks(room: &FlowRoom, flow: &Flow) -> Vec<String> {
    let mut out = Vec::new();
    let own = room.case.runs.eddies.turn;
    let FluidPlace::Around(s) = room.case.place else {
        return out;
    };
    if own == LayersTurn::AtOnce {
        return out;
    }
    let speed = s.velocity.length();
    let (way, [front, _]) = along(room, &s);
    if let Some(asked) = own.stir() {
        out.extend(arrives(room, flow, &s, asked));
        if asked.part > STIRRED {
            out.push(
                "The formulas for where a layer turns were made for streams stirred by 6 % at \
                 most: beyond that type the place instead"
                    .into(),
            );
        }
    }
    if matches!(own, LayersTurn::FoundInPlace(_)) {
        // `plate-turns-in-place` of the problems worked out apart: 1.63e5 for 1.315e5.
        out.push(
            "Found by one equation the layers turn too late: on a plate worked out apart by a \
             quarter of the way. Take the place found by the stream where it matters"
                .into(),
        );
    }
    let fluid = room.case.fluid_of(0).fluid;
    let motion = 0.5 * fluid.density * speed * speed;
    let mut faces: BTreeMap<Place, Vec<&WallValue>> = BTreeMap::new();
    for w in flow.walls.iter().filter(|w| w.shear.is_finite()) {
        faces.entry(w.place).or_default().push(w);
    }
    let (mut calm, mut whole, mut places) = (0.0, 0.0, Vec::new());
    for walls in faces.values() {
        let all = strips(walls, way, front);
        whole += all.iter().map(|s| s.area).sum::<f64>();
        if let Some((from, to)) = rise(&all) {
            let middle = 0.5 * (all[from].at + all[to].at);
            let still = all.iter().filter(|s| s.at < middle);
            calm += still.map(|s| s.area).sum::<f64>();
            let at = all[from].place / PER_MM;
            places.push(format!(
                "near ({:.1}, {:.1}, {:.1}) mm it begins {} mm behind the front edge and is done \
                 at {} mm",
                at.x,
                at.y,
                at.z,
                down(all[from].at / PER_MM),
                down(all[to].at / PER_MM)
            ));
        } else {
            let re = |s: &Strip| speed * s.at * fluid.density / fluid.viscosity;
            let still = |s: &&Strip| s.shear / motion < between(re(s));
            calm += all.iter().filter(still).map(|s| s.area).sum::<f64>();
        }
    }
    let share = 100.0 * calm / whole.max(f64::MIN_POSITIVE);
    out.push(match places.len() {
        0 => format!(
            "On no face do the layers turn from calm to turbulent; {share:.0} % of the wall is calm"
        ),
        n => format!(
            "The layers turn turbulent on {n} faces: {}{}. {share:.0} % of the wall is calm. \
             Read by where its friction is least and highest then",
            places[..n.min(TOLD)].join("; "),
            if n > TOLD { "; and on others" } else { "" }
        ),
    });
    out.push(
        "Not in it: roughness, waves from the sides, and the flow across a swept wing, all of \
         which turn a layer sooner"
            .into(),
    );
    out
}

/// How stirred the stream is a little before the bodies, for what was typed is worth no more
/// than what arrives.
fn arrives(room: &FlowRoom, flow: &Flow, s: &Stream, asked: StreamStir) -> Option<String> {
    let t = flow.turbulence.as_ref()?;
    let (way, [front, back]) = along(room, s);
    let (low, high) = room.walls.bounds();
    let middle = 0.5 * (low + high);
    let place = middle + way * (front - 0.1 * (back - front) - middle.dot(way));
    let mesh = &room.region.mesh;
    let near = mesh.centre[..mesh.fluid].iter().enumerate();
    let (cell, _) = near.min_by(|a, b| a.1.distance(place).total_cmp(&b.1.distance(place)))?;
    let part = 100.0 * (2.0 / 3.0 * t.k[cell]).sqrt() / s.velocity.length();
    Some(format!(
        "The stream arrives stirred by {part:.2} % of its speed; asked for were {:.2} %. The place \
         at which a layer turns hangs on this number: compute with twice and half of it when it is \
         only guessed",
        100.0 * asked.part
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 5.855 % with 11.9 times the viscosity, 5e4 before the edge, arrive as 3.353 % with
    /// 10.885 times (speed and viscosity 1).
    #[test]
    fn a_stream_is_stirred_so_that_it_arrives_as_typed() {
        let of = |part: f64, ratio: f64| {
            let k = 1.5 * part * part;
            [k, k / ratio]
        };
        let [k, omega] = before(of(0.033_530, 10.885), 5e4, 1.0).unwrap();
        let part = (2.0 / 3.0 * k).sqrt();
        assert!((part / 0.058_55 - 1.0).abs() < 1e-3, "{part}");
        assert!((k / omega / 11.9 - 1.0).abs() < 1e-3, "{}", k / omega);
        // Such small eddies do not come so far.
        assert!(before(of(0.0335, 0.5), 5e4, 1.0).is_none());
    }

    #[test]
    fn friction_that_rises_is_a_layer_that_turns() {
        let strip = |(i, shear): (usize, &f64)| Strip {
            at: i as f64,
            shear: *shear,
            area: 1.0,
            place: DVec3::ZERO,
        };
        let of = |v: &[f64]| v.iter().enumerate().map(strip).collect::<Vec<_>>();
        let turning = of(&[9.0, 5.0, 3.0, 2.8, 4.0, 5.5, 5.2, 5.0]);
        assert_eq!(rise(&turning), Some((3, 5)));
        assert_eq!(rise(&of(&[9.0, 5.0, 4.0, 4.4, 4.2])), None);
    }
}
