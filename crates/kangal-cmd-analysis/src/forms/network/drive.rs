// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shafts, what drives and brakes them, the faces on them, and controllers.

use super::asked::{find, per_second, Asked, Component, Numbers, MPA, SQUARE_MM};
use super::links::side;
use kangal_analysis::AnalysisError;
use kangal_network::{Control, Curve, Face, Motor, Sense, Shaft, Stream, Torque};

/// kg mm² to kg m².
const INERTIA: f64 = 1e-6;
/// m in a mm.
const M: f64 = 1e-3;

fn shaft(c: &Component) -> Result<Shaft, AnalysisError> {
    let s = c.settings;
    let turning = per_second(s.get("speed"));
    let held = match s.chosen("turns") {
        "held" => Some(Curve::constant(turning)),
        "course" => Some(c.course(per_second(1.0))?),
        _ => None,
    };
    Ok(Shaft {
        name: c.name.to_owned(),
        inertia: s.get("inertia") * INERTIA,
        start: held.as_ref().map_or(turning, |h| h.at(0.0)),
        held,
        friction: [s.get("friction"), s.get("drag")],
        passed: s.get("passed"),
    })
}

fn motor(
    c: &Component,
    shafts: &Numbers,
    controls: &Numbers,
) -> Result<Option<Motor>, AnalysisError> {
    let s = c.settings;
    let Some(shaft) = find(shafts, s.count("shaft"), c, "shaft")? else {
        return Ok(None);
    };
    let (torque, speed) = (s.get("torque"), per_second(s.get("speed")));
    let torque = match s.chosen("torque_by") {
        "falling" => {
            let line = Curve::new(vec![[0.0, torque], [speed, 0.0]]);
            Torque::BySpeed(line.ok_or_else(|| c.refuse("its torque cannot be so"))?)
        }
        "power" => Torque::Power {
            power: s.get("power"),
            rated: speed,
        },
        "square" => Torque::Square { torque, speed },
        _ => Torque::BySpeed(Curve::constant(torque)),
    };
    let sign = match s.chosen("does") {
        "brakes" => -1.0,
        _ => 1.0,
    };
    let course = match s.is_on("over_time") {
        true => c.course(sign)?,
        false => Curve::constant(sign),
    };
    Ok(Some(Motor {
        name: c.name.to_owned(),
        shaft,
        torque,
        course,
        control: find(controls, s.count("controller"), c, "controller")?,
    }))
}

fn controller(out: &Asked, c: &Component, shafts: &Numbers) -> Result<Control, AnalysisError> {
    let s = c.settings;
    let point = || out.places.known(c, "point");
    let (senses, id, unit) = match s.chosen("senses") {
        "pressure" => (Sense::Pressure(point()?), "pressure", MPA),
        "flow" => {
            let from = point()?;
            let to = out.places.nodes.get(&s.count("to")).copied();
            // Of several side by side the first one made; a pipe of pieces is
            // sensed where it begins.
            let joins = |first: usize, last: usize| {
                let links = &out.net.links;
                links[first].from == from && Some(links[last].to) == to
            };
            let mut shown = out.shown.iter();
            let link = shown.find(|c| joins(c.first, c.last)).map(|c| c.first);
            let none = || c.refuse("no component runs from the first point to the second");
            (Sense::Flow(link.ok_or_else(none)?), "flow", 1.0)
        }
        "speed" => {
            let shaft = find(shafts, s.count("shaft"), c, "shaft")?;
            let shaft = shaft.ok_or_else(|| c.refuse("it needs a shaft"))?;
            (Sense::Speed(shaft), "speed", per_second(1.0))
        }
        "above_boiling" => (Sense::AboveBoiling(point()?), "above", 1.0),
        _ => (Sense::Temperature(point()?), "temperature", 1.0),
    };
    let sign = match s.chosen("acts") {
        "when_high" => -1.0,
        _ => 1.0,
    };
    let resets = s.is_on("resets");
    Ok(Control {
        name: c.name.to_owned(),
        senses,
        target: c.value(id, unit)?,
        band: sign * s.get("band") * unit,
        reset: resets.then(|| s.get("reset")),
        // Without a reset time half open stands for no error.
        start: if resets { s.get("start") } else { 0.5 },
    })
}

/// Adds `c` when it is one of these. The points are all there by now.
pub(super) fn add(
    out: &mut Asked,
    c: &Component,
    shafts: &Numbers,
    controls: &Numbers,
) -> Result<(), AnalysisError> {
    match c.form {
        "net_shaft" => out.net.shafts.push(shaft(c)?),
        "net_motor" => out.net.motors.extend(motor(c, shafts, controls)?),
        "net_controller" => {
            let own = controller(out, c, shafts)?;
            out.net.controls.push(own);
        }
        "net_face" => {
            let s = c.settings;
            let shaft = find(shafts, s.count("shaft"), c, "shaft")?;
            let shaft = shaft.ok_or_else(|| c.refuse("it needs a shaft"))?;
            let nodes = out.ends(c, ["from", "to"]);
            out.net.faces.push(Face {
                name: c.name.to_owned(),
                shaft,
                nodes,
                inner: s.get("inner") * M,
                outer: s.get("outer") * M,
                side: side(c),
            });
        }
        "net_wheel_flow" => {
            let s = c.settings;
            let shaft = find(shafts, s.count("shaft"), c, "shaft")?;
            let shaft = shaft.ok_or_else(|| c.refuse("it needs a shaft"))?;
            let (first, last) = out.between(c)?;
            let enters = s.chosen("end") == "enters";
            // Before the component the flow enters the wheel, behind it the
            // flow leaves.
            let (link, node) = match enters {
                true => (first, out.net.links[first].from),
                false => (last, out.net.links[last].to),
            };
            out.net.streams.push(Stream {
                name: c.name.to_owned(),
                shaft,
                link,
                node,
                area: s.get("area") * SQUARE_MM,
                along: s.get("angle").cos(),
                enters,
            });
        }
        _ => {}
    }
    Ok(())
}
