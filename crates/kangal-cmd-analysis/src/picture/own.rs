// SPDX-License-Identifier: AGPL-3.0-or-later
//! The value of one's own of a picture (docs/design/looking-inside.md): which
//! fields of a result a formula may read, under which names, and its values at
//! the nodes of the bodies or in the room of a flow.

use super::Solved;
use crate::analysis::OwnValue;
use crate::analysis_fields::Step;
use crate::params::expr::Dim;
use crate::params::own::{FieldName, Kind, Own, OwnError};
use glam::DVec3;
use kangal_analysis::flow::{RoomGrid, RoomPoint};
use kangal_post::Swirl;

/// What a name stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    Stress,
    Moved,
    Temperature,
    Flux,
    Voltage,
    Current,
    Plastic,
    Creep,
    Contact,
    /// X, Y or Z of the place as designed.
    Place(usize),
    Yield,
    Young,
    Poisson,
    // In the room of a flow.
    Velocity,
    Pressure,
    Share,
    Unburnt,
    /// A gas mixed into the air, 0 to 2, and its age.
    Gas(usize),
    Age,
    Mach,
    Vorticity,
    /// The two measures of a vortex and how fast the lines go round.
    Q,
    Lambda2,
    Turning,
}

const fn named(of: Of, name: &'static str, kind: Kind, dim: Dim, factor: f64) -> (Of, FieldName) {
    (
        of,
        FieldName {
            name,
            kind,
            dim,
            factor,
        },
    )
}

/// 1/s².
const TURNS: Dim = Dim {
    time: -2,
    ..Dim::REAL
};
/// mm, kg and s in what the fields are held in.
const MPA: f64 = 1e3;
const PA: f64 = 1e-3;
const M_PER_S: f64 = 1e3;
const VOLT: f64 = 1e6;

const N: Kind = Kind::Number;
const X: (Of, FieldName) = named(Of::Place(0), "x", N, Dim::LENGTH, 1.0);
const Y: (Of, FieldName) = named(Of::Place(1), "y", N, Dim::LENGTH, 1.0);
const Z: (Of, FieldName) = named(Of::Place(2), "z", N, Dim::LENGTH, 1.0);

const IN_BODIES: [(Of, FieldName); 15] = [
    named(Of::Stress, "S", Kind::Tensor, Dim::PRESSURE, MPA),
    named(Of::Moved, "U", Kind::Vector, Dim::LENGTH, 1.0),
    named(Of::Temperature, "T", N, Dim::TEMPERATURE, 1.0),
    named(Of::Flux, "q", Kind::Vector, Dim::HEAT_FLUX, 1.0),
    named(Of::Voltage, "V", N, Dim::VOLTAGE, VOLT),
    named(Of::Current, "J", Kind::Vector, Dim::CURRENT_DENSITY, 1.0),
    named(Of::Plastic, "ep", N, Dim::REAL, 1.0),
    named(Of::Creep, "ec", N, Dim::REAL, 1.0),
    named(Of::Contact, "pc", N, Dim::PRESSURE, MPA),
    named(Of::Yield, "Yield", N, Dim::PRESSURE, MPA),
    named(Of::Young, "Young", N, Dim::PRESSURE, MPA),
    named(Of::Poisson, "Poisson", N, Dim::REAL, 1.0),
    X,
    Y,
    Z,
];

const IN_ROOM: [(Of, FieldName); 17] = [
    named(Of::Velocity, "u", Kind::Vector, Dim::VELOCITY, M_PER_S),
    named(Of::Pressure, "p", N, Dim::PRESSURE, PA),
    named(Of::Temperature, "T", N, Dim::TEMPERATURE, 1.0),
    named(Of::Share, "share", N, Dim::REAL, 1.0),
    named(Of::Unburnt, "fuel", N, Dim::REAL, 1.0),
    named(Of::Gas(0), "gas1", N, Dim::REAL, 1.0),
    named(Of::Gas(1), "gas2", N, Dim::REAL, 1.0),
    named(Of::Gas(2), "gas3", N, Dim::REAL, 1.0),
    named(Of::Age, "age", N, Dim::TIME, 1.0),
    named(Of::Mach, "Mach", N, Dim::REAL, 1.0),
    named(
        Of::Vorticity,
        "vorticity",
        Kind::Vector,
        Dim::FREQUENCY,
        1.0,
    ),
    named(Of::Q, "Q", N, TURNS, 1.0),
    named(Of::Lambda2, "lambda2", N, TURNS, 1.0),
    named(Of::Turning, "turning", N, Dim::FREQUENCY, 1.0),
    X,
    Y,
    Z,
];

/// Those `step` has.
fn known(solved: &Solved, step: &Step) -> Vec<(Of, FieldName)> {
    if let Some(room) = &step.room {
        let has = |of: Of| match of {
            Of::Temperature => !room.temperature.is_empty(),
            Of::Share => !room.share.is_empty(),
            Of::Unburnt => !room.unburnt.is_empty(),
            Of::Gas(k) => !room.gases[k].is_empty(),
            Of::Age => !room.age.is_empty(),
            Of::Mach => !room.mach.is_empty(),
            _ => true,
        };
        return IN_ROOM.into_iter().filter(|f| has(f.0)).collect();
    }
    let has = |of: Of| match of {
        Of::Stress => !step.stress.is_empty(),
        Of::Moved => !step.displacement.is_empty(),
        Of::Temperature => !step.temperature.is_empty(),
        Of::Flux => !step.flux.is_empty(),
        Of::Voltage => !step.voltage.is_empty(),
        Of::Current => !step.current.is_empty(),
        Of::Plastic => !step.plastic_strain.is_empty(),
        Of::Creep => !step.creep_strain.is_empty(),
        Of::Contact => !step.contact_pressure.is_empty(),
        Of::Yield => solved.yields() > 0.0,
        Of::Young | Of::Poisson => solved.parts.iter().all(|p| p.inside.is_some()),
        _ => true,
    };
    IN_BODIES.into_iter().filter(|f| has(f.0)).collect()
}

/// The names a formula over `step` may use, for a person to read.
pub(crate) fn names(solved: &Solved, step: &Step) -> String {
    let of = |f: &(Of, FieldName)| match f.1.kind {
        Kind::Number => f.1.name.to_owned(),
        Kind::Vector => format!("{0}, {0}.x", f.1.name),
        Kind::Tensor => format!("{0}, {0}.xx", f.1.name),
    };
    let all: Vec<String> = known(solved, step).iter().map(of).collect();
    all.join("; ")
}

/// A formula that fits a step.
struct Fitted {
    own: Own,
    of: Vec<Of>,
}

fn fitted(solved: &Solved, step: &Step, value: &OwnValue) -> Result<Fitted, OwnError> {
    let (of, fields): (Vec<Of>, Vec<FieldName>) = known(solved, step).into_iter().unzip();
    let own = Own::new(&value.text, &value.unit, &fields)?;
    Ok(Fitted { own, of })
}

/// Why the formula has no values in `step`, if it has none.
pub(crate) fn fault(solved: &Solved, step: &Step, value: &OwnValue) -> Option<OwnError> {
    fitted(solved, step, value).err()
}

/// Its values at every node. In a flow they are known in the room alone, so
/// none of the nodes has one.
pub(super) fn on_nodes(
    solved: &Solved,
    step: &Step,
    value: &OwnValue,
) -> Result<Vec<f64>, OwnError> {
    let f = fitted(solved, step, value)?;
    let nodes = &solved.fields.skin.nodes;
    if step.room.is_some() {
        return Ok(vec![f64::NAN; nodes.len()]);
    }
    // The body of each node, for the constants of its material.
    let part = |i: usize| (solved.parts.iter()).find(|p| (p.nodes[0]..p.nodes[1]).contains(&i));
    let read = |field: usize, i: usize, out: &mut [f64]| {
        let one = |of: &[f64]| of.get(i).copied();
        let three = |of: &[DVec3]| of.get(i).copied();
        let number = |v: Option<f64>, out: &mut [f64]| {
            if let (Some(v), Some(o)) = (v, out.first_mut()) {
                *o = v;
            }
        };
        let vector = |v: Option<DVec3>, out: &mut [f64]| {
            if let (Some(v), 3) = (v, out.len()) {
                out.copy_from_slice(&v.to_array());
            }
        };
        match f.of[field] {
            Of::Stress => {
                if let (Some(s), 6) = (step.stress.get(i), out.len()) {
                    out.copy_from_slice(s);
                }
            }
            Of::Moved => vector(three(&step.displacement), out),
            Of::Flux => vector(three(&step.flux), out),
            Of::Current => vector(three(&step.current), out),
            Of::Temperature => number(one(&step.temperature), out),
            Of::Voltage => number(one(&step.voltage), out),
            Of::Plastic => number(one(&step.plastic_strain), out),
            Of::Creep => number(one(&step.creep_strain), out),
            Of::Contact => number(one(&step.contact_pressure), out),
            Of::Place(k) => number(nodes.get(i).map(|p| p[k]), out),
            Of::Yield => number(part(i).map(|p| p.yields).filter(|v| *v > 0.0), out),
            Of::Young | Of::Poisson => {
                let inside = part(i).and_then(|p| p.inside.as_ref());
                let [young, poisson] = inside.map_or([f64::NAN; 2], |s| s.stiffness());
                let own = match f.of[field] {
                    Of::Young => young,
                    _ => poisson,
                };
                number(Some(own), out);
            }
            // Known in the room of a flow alone, and not offered here.
            Of::Velocity
            | Of::Pressure
            | Of::Share
            | Of::Unburnt
            | Of::Gas(_)
            | Of::Age
            | Of::Mach
            | Of::Vorticity
            | Of::Q
            | Of::Lambda2
            | Of::Turning => {}
        }
    };
    Ok(f.own.values(nodes.len(), &read))
}

/// Its values at `places` in the room of a flow, each with what is known
/// there; `None` when the formula does not fit.
pub(super) fn in_room(
    solved: &Solved,
    step: &Step,
    value: &OwnValue,
    places: &[([f64; 3], RoomPoint)],
) -> Option<Vec<f64>> {
    let room: &RoomGrid = step.room.as_deref()?;
    let f = fitted(solved, step, value).ok()?;
    let read = |field: usize, i: usize, out: &mut [f64]| {
        let Some((at, here)) = places.get(i) else {
            return;
        };
        let swirl = || {
            let slopes = room.slopes(*at)?;
            Some(Swirl::of(slopes, !room.mach.is_empty()))
        };
        let own: [f64; 3] = match f.of[field] {
            Of::Velocity => here.velocity,
            Of::Pressure => [here.pressure; 3],
            Of::Temperature => [here.temperature; 3],
            Of::Share => [here.share; 3],
            Of::Unburnt => [here.unburnt; 3],
            Of::Gas(k) => [here.gases[k]; 3],
            Of::Age => [here.age; 3],
            Of::Mach => [here.mach; 3],
            Of::Place(k) => [at[k]; 3],
            Of::Vorticity => swirl().map_or([f64::NAN; 3], |s| s.vorticity.to_array()),
            Of::Q => [swirl().map_or(f64::NAN, |s| s.q); 3],
            Of::Lambda2 => [swirl().map_or(f64::NAN, |s| s.lambda2); 3],
            Of::Turning => [swirl().map_or(f64::NAN, |s| s.turning); 3],
            _ => [f64::NAN; 3],
        };
        for (o, v) in out.iter_mut().zip(own) {
            *o = v;
        }
    };
    Some(f.own.values(places.len(), &read))
}

#[cfg(test)]
#[path = "own_tests.rs"]
mod tests;
