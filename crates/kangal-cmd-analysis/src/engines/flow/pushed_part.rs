// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts the flow itself moves (`Moved Part`, "As the flow pushes it"): what they weigh, and
//! what came of them (docs/design/flow-structure.md, "Bodies the flow moves").

use super::input::refused;
use super::moved::short;
use super::BodyOf;
use crate::analysis::{Load, Settings};
use glam::{DMat3, DVec3};
use kangal_analysis::flow_structure::{Mover, MoverPoint, Moves, Pushed, Stand};
use kangal_analysis::AnalysisError;
use kangal_kernel::measure::solid_mass_properties;

/// Steps of the progress while a part looks for its place.
pub(super) const STAND_STAGES: usize = 14;

const MM: f64 = 1e-3;

/// Mass, centre and inertia of the bodies together, and what pulls them in a fluid of
/// `density`, kg/m³.
pub(super) fn pushed(
    (name, s): (&str, &Settings),
    bodies: &[usize],
    walls: &[BodyOf],
    density: f64,
) -> Result<Pushed, AnalysisError> {
    let typed = s.chosen("weighed") == "typed";
    let mut parts = Vec::with_capacity(bodies.len());
    for b in bodies {
        let body = &walls[*b];
        let shape = solid_mass_properties(&body.solid.solid)
            .ok_or_else(|| refused(format!("{name}: the volume of {} is not known", body.name)))?;
        // One and the same for all while the mass is typed.
        let own = match typed {
            true => 1.0,
            false => (body.material.as_ref())
                .and_then(|m| m.usable_density())
                .ok_or_else(|| {
                    refused(format!(
                        "{name}: {} has no material with a density: choose one, or type the mass",
                        body.name
                    ))
                })?,
        };
        parts.push((own * MM.powi(3), shape));
    }
    let volume: f64 = parts.iter().map(|(_, p)| p.volume).sum::<f64>() * MM.powi(3);
    let of_shape: f64 = parts.iter().map(|(d, p)| d * p.volume).sum();
    let (mass, scale) = match typed {
        true => (s.get("mass"), s.get("mass") / of_shape),
        false => (of_shape, 1.0),
    };
    let sum: DVec3 = parts.iter().map(|(d, p)| p.centroid * (d * p.volume)).sum();
    let centre = sum / of_shape;
    let mut inertia = DMat3::ZERO;
    for (d, p) in &parts {
        let v = p.centroid - centre;
        let apart = DMat3::from_diagonal(DVec3::splat(v.length_squared()))
            - DMat3::from_cols(v * v.x, v * v.y, v * v.z);
        inertia += p.inertia(*d) + apart * (d * p.volume);
    }
    let k = ["x", "y", "z", "neg_x", "neg_y", "neg_z"];
    let mut down = DVec3::ZERO;
    if let Some(k) = k.iter().position(|id| *id == s.chosen("down")) {
        down[k % 3] = if k < 3 { 1.0 } else { -1.0 };
    }
    let one = s.chosen("how") != "free";
    let own = |shifts: &str, turns: &str| match s.chosen("how") {
        "turns" => s.get(turns),
        "free" => 0.0,
        _ => s.get(shifts),
    };
    Ok(Pushed {
        mass,
        inertia: inertia * (scale * MM * MM),
        centre,
        weight: down * (Load::GRAVITY * (mass - density * volume)),
        // Typed in N/mm.
        spring: own("spring", "spring_turn")
            * if s.chosen("how") == "shifts" {
                1e3
            } else {
                1.0
            },
        loose_at: own("loose", "loose_turn"),
        damping: own("damping", "damping_turn"),
        stops: match one && s.is_on("stops") {
            true => [Some(own("low", "low_turn")), Some(own("high", "high_turn"))],
            false => [None; 2],
        },
        bounce: s.get("bounce"),
    })
}

/// A way or an angle, with its unit; what holds a part, and how fast it is.
fn units(m: &Mover) -> (f64, [&'static str; 3]) {
    match m.moves {
        Moves::About(..) => (1f64.to_degrees(), ["°", "N·m", "rad/s"]),
        _ => (1.0, ["mm", "N", "m/s"]),
    }
}

/// How a part ended that the flow moved.
pub(super) fn last_of(name: &str, m: &Mover, all: &[MoverPoint]) -> String {
    let (unit, [way, force, speed]) = units(m);
    let most = |of: fn(&MoverPoint) -> f64| all.iter().map(of).fold(0.0, kangal_field::larger);
    let Some(last) = all.last() else {
        return format!("{name} did not move");
    };
    let mut out = format!(
        "{name}: at the end it is {} {way} from where it is drawn and moves with {} {speed}, at \
         its fastest with {} {speed}",
        short(unit * last.far),
        short(last.speed.abs()),
        short(most(|p| p.speed.abs()))
    );
    let held = most(|p| p.held);
    if held > 0.0 {
        let first = all.iter().find(|p| p.held > 0.0).map_or(0.0, |p| p.at);
        out += &format!(
            ". It first meets a stop at {} s. The largest push of a stop, {} {force}, is a blow \
             spread over one step: it is larger with shorter steps",
            short(first),
            short(held)
        );
    }
    out
}

/// Where a part stands in a steady flow.
pub(super) fn at_rest(name: &str, m: &Mover, s: &Stand) -> Vec<String> {
    let (unit, [way, force, _]) = units(m);
    let looked: Vec<String> = (s.looked.iter())
        .map(|[far, left]| format!("{} {way}: {} {force}", short(unit * far), short(*left)))
        .collect();
    let place = format!(
        "{name} stands {} {way} from where it is drawn",
        short(unit * s.far)
    );
    let mut out = vec![match s.held > 0.0 {
        true => format!(
            "{place}, on its stop, which holds {} {force}",
            short(s.held)
        ),
        false => format!("{place}: there flow, weight and spring are in balance"),
    }];
    out.push(format!(
        "{name}, what is left of all that pushes it: {}",
        looked.join("; ")
    ));
    if s.others > 0 {
        out.push(format!(
            "{name} could stand in {} other places too: which one it takes depends on where it \
             comes from. Follow the flow over time",
            s.others
        ));
    }
    out.push(format!(
        "Whether {name} stands still there or flutters, a steady flow does not tell"
    ));
    out
}
