// SPDX-License-Identifier: AGPL-3.0-or-later
//! Teeth, belts and cams of a study as the engine takes them
//! (docs/design/motion.md, "Teeth", "Belts", "Cams").

use super::setting::refuse;
use super::why;
use crate::analysis::{Item, Load, Settings};
use crate::analysis_mechanism::MechanismNow;
use crate::engines::BodyOf;
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_motion::{
    cam_shape, lift, Along, Belt, BeltWheel, Cam, Coupling, Flanks, Grip, How, MeshStiffness,
    Model, OnCam, Teeth, ToothPair, ToothedWheel,
};
use std::f64::consts::PI;

/// N/mm for each mm of width of steel teeth whose shape is not known.
const BY_WIDTH: f64 = 13_000.0;
/// Places of a pitch at which the shape of the teeth is looked at.
const PLACES: usize = 40;
/// t/mm in kg/m.
const A_METRE: f64 = 1e-6;
/// The ratio of a gear of the product may differ by this part.
const ALIKE: f64 = 1e-6;

/// One part a load stands on, in the order it was picked.
pub(super) struct Picked {
    pub body: usize,
    /// The middle of its faces.
    pub middle: DVec3,
    /// The radius of the first that is a cylinder; 0: none is.
    pub radius: f64,
}

/// The joint part `body` turns in: that on a part that stands still, else
/// the first.
fn turning(model: &Model, body: usize) -> Option<usize> {
    let all = model.joints.iter().enumerate();
    let own =
        |(_, j): &(usize, &kangal_motion::Joint)| j.has(Along::Turn) && j.bodies.contains(&body);
    let own: Vec<_> = all.filter(own).collect();
    let still =
        |(_, j): &&(usize, &kangal_motion::Joint)| j.bodies.iter().any(|b| model.bodies[*b].fixed);
    own.iter().find(still).or(own.first()).map(|(i, _)| *i)
}

fn turning_of(load: &Item<Load>, model: &Model, body: usize) -> Result<usize, AnalysisError> {
    turning(model, body).ok_or_else(|| {
        let name = &model.bodies[body].name;
        refuse(format!("{}: {name} turns in no joint", load.name))
    })
}

/// The joints of two wheels on one part that holds both.
fn side_by_side(model: &Model, wheels: [usize; 2]) -> Option<[usize; 2]> {
    let all = |body: usize| {
        let own = model.joints.iter().enumerate();
        own.filter(move |(_, j)| j.has(Along::Turn) && j.bodies.contains(&body))
            .map(move |(i, j)| (i, j.bodies[usize::from(j.bodies[0] == body)]))
    };
    all(wheels[0]).find_map(|(i, holds)| {
        let other = all(wheels[1]).find(|(j, by)| *j != i && *by == holds);
        other.map(|(j, _)| [i, j])
    })
}

/// How stiff the teeth are, by what the study says of them.
fn stiffness(
    load: &Item<Load>,
    s: &Settings,
    (radii, wheels): ([f64; 2], [usize; 2]),
    now: &MechanismNow,
    solids: &[BodyOf],
) -> Result<MeshStiffness, AnalysisError> {
    let width = s.get("width");
    match s.chosen("stiff_by") {
        "typed" => return Ok(MeshStiffness::Even(s.get("stiffness"))),
        "width" => return Ok(MeshStiffness::Even(BY_WIDTH * width)),
        _ => {}
    }
    if s.is_on("inner") || s.get("helix") != 0.0 {
        return Err(refuse(format!(
            "{}: the stiffness follows from the shape only for straight outer teeth: type it",
            load.name
        )));
    }
    let made_of = |group: usize| {
        let own = solids.iter().filter(|b| {
            let part = now.members.get(&b.solid.feature);
            part == Some(&group)
        });
        own.filter_map(|b| b.material.as_ref())
            .map(|m| [m.young_modulus, m.poisson_ratio])
            .next()
    };
    let wheel = |k: usize, teeth: &str, bore: &str| {
        let made = made_of(wheels[k]);
        let [young, poisson] =
            made.ok_or_else(|| refuse(format!("{}: a wheel has no material", load.name)))?;
        Ok::<_, AnalysisError>(ToothedWheel {
            teeth: s.count(teeth) as u32,
            bore: s.get(bore),
            young,
            poisson,
        })
    };
    let pair = ToothPair {
        wheels: [
            wheel(0, "teeth_first", "bore_first")?,
            wheel(1, "teeth_second", "bore_second")?,
        ],
        module: 2.0 * radii[0] / s.get("teeth_first"),
        pressure: s.get("pressure"),
        width,
    };
    let all = pair.stiffness(PLACES).map_err(why)?;
    Ok(MeshStiffness::OverPitch(all.into()))
}

/// Adds the teeth of two wheels.
pub(super) fn teeth(
    load: &Item<Load>,
    s: &Settings,
    picked: &[Picked],
    (now, solids): (&MechanismNow, &[BodyOf]),
    model: &mut Model,
) -> Result<(), AnalysisError> {
    let name = &load.name;
    let [first, second] = picked else {
        return Err(refuse(format!(
            "{name} needs a face of each of two wheels, it has those of {} parts",
            picked.len()
        )));
    };
    let wheels = [first.body, second.body];
    let joints = side_by_side(model, wheels).ok_or_else(|| {
        refuse(format!(
            "{name}: its two wheels do not turn in one part that holds both"
        ))
    })?;
    let [a, b] = joints.map(|j| &model.joints[j]);
    let axis = a.axis.normalize_or_zero();
    let off = b.at - a.at;
    let distance = (off - axis * off.dot(axis)).length();
    let (z1, z2) = (s.get("teeth_first"), s.get("teeth_second"));
    let radii = match s.is_on("inner") {
        true if z2 <= z1 => {
            return Err(refuse(format!(
                "{name}: the wheel with inner teeth has more of them than the other"
            )));
        }
        true => [distance * z1 / (z2 - z1), -distance * z2 / (z2 - z1)],
        false => [distance * z1 / (z1 + z2), distance * z2 / (z1 + z2)],
    };
    let (pressure, helix) = (s.get("pressure"), s.get("helix"));
    let mut own = Teeth {
        name: name.clone(),
        joints,
        radii,
        pressure,
        helix,
        flanks: Flanks::Exact { coupling: 0 },
    };
    let ratio = own.ratio(model).map_err(why)?;
    let ends = |c: &Coupling| {
        let both = [c.first, c.second];
        joints.iter().all(|j| both.contains(&(*j, Along::Turn)))
    };
    let tied = model.couplings.iter().position(ends);
    if let Some(i) = tied {
        // The gear of the product and the numbers of teeth say the same.
        let c = &model.couplings[i];
        let told = match c.first.0 == joints[0] {
            true => c.ratio,
            false => 1.0 / c.ratio,
        };
        if (told - ratio).abs() > ALIKE * ratio.abs() {
            return Err(refuse(format!(
                "{name}: the gear {} of the product has the ratio {:.6}, the numbers of teeth \
                 {:.6}",
                c.name, -told, -ratio
            )));
        }
    }
    if s.chosen("ratio") == "exact" {
        let coupling = tied.unwrap_or_else(|| {
            model.couplings.push(Coupling {
                name: name.clone(),
                first: (joints[0], Along::Turn),
                second: (joints[1], Along::Turn),
                ratio,
            });
            model.couplings.len() - 1
        });
        own.flanks = Flanks::Exact { coupling };
        model.teeth.push(own);
        return Ok(());
    }
    let follows = |j: usize| {
        let mut drives = model.drives.iter();
        drives.any(|d| {
            let turned = d.joint == j && d.along == Along::Turn;
            turned && matches!(d.how, How::Follows(_))
        })
    };
    if joints.into_iter().all(follows) {
        return Err(refuse(format!(
            "{name}: both wheels are driven, so nothing decides which flanks touch: let one go \
             free"
        )));
    }
    if let Some(i) = tied {
        model.couplings.remove(i);
        for t in &mut model.teeth {
            if let Flanks::Exact { coupling } = &mut t.flanks {
                *coupling -= usize::from(*coupling > i);
            }
        }
    }
    // The play is told on the pitch circle.
    let across = pressure.cos() * helix.cos();
    own.flanks = Flanks::Give {
        stiffness: stiffness(load, s, (radii, wheels), now, solids)?,
        play: s.get("play") * across,
        bounce: s.get("bounce"),
        teeth: s.count("teeth_first") as u32,
        error: [s.get("error"), s.get("error_times")],
    };
    model.teeth.push(own);
    Ok(())
}

/// Adds a belt, rope or chain.
pub(super) fn belt(
    load: &Item<Load>,
    s: &Settings,
    picked: &[Picked],
    model: &mut Model,
) -> Result<(), AnalysisError> {
    let name = &load.name;
    let bad = |why: &str| Err(refuse(format!("{name}: {why}")));
    let count = picked.len();
    if count < 2 {
        return bad("a belt needs a round face of each of its wheels, two at least");
    }
    let outside = s.count("outside");
    if outside >= count {
        return bad("at least one wheel stands inside the loop");
    }
    if s.is_on("crossed") && (count != 2 || outside > 0) {
        return bad("a crossed belt has two wheels, both inside");
    }
    if s.get("stiffness") <= 0.0 {
        return bad("type its stiffness: the force that would make it twice as long");
    }
    let grip = match s.chosen("grip") {
        "teeth" => Grip::Teeth,
        "links" => Grip::Links(s.get("pitch")),
        _ if s.get("friction") <= 0.0 => return bad("type its friction on the wheels"),
        _ => Grip::Friction(s.get("friction") / (0.5 * s.get("groove").min(PI)).sin()),
    };
    let mut wheels = Vec::new();
    for (i, p) in picked.iter().enumerate() {
        if p.radius <= 0.0 {
            return bad("pick the cylinders it runs on, their radii count");
        }
        let crossed = s.is_on("crossed") && i == 1;
        wheels.push(BeltWheel {
            body: p.body,
            joint: turning_of(load, model, p.body)?,
            radius: p.radius,
            inside: !crossed && i + outside < count,
        });
    }
    model.belts.push(Belt {
        name: name.clone(),
        wheels,
        stiffness: s.get("stiffness"),
        damping: s.get("damping"),
        pull: s.get("pull"),
        mass: A_METRE * s.get("mass"),
        grip,
    });
    Ok(())
}

/// Adds a cam and its roller.
pub(super) fn cam(
    load: &Item<Load>,
    s: &Settings,
    picked: &[Picked],
    model: &mut Model,
) -> Result<(), AnalysisError> {
    let name = &load.name;
    let bad = |why: &str| Err(refuse(format!("{name}: {why}")));
    let [first, second] = picked else {
        return bad("pick a face of the cam first, then the round face of its roller");
    };
    if !load.what.rows_form().is_some_and(|f| f.takes(&load.rows)) {
        return bad("it has no table of lifts: type one");
    }
    let times = s.get("times");
    let rows = load.rows.iter();
    let rows: Vec<[f64; 2]> = rows.map(|r| [r[0].to_radians(), times * r[1]]).collect();
    let line = lift(&rows).map_err(why)?;
    let joint = &model.joints[turning_of(load, model, first.body)?];
    let counted = if joint.bodies[1] == first.body {
        1.0
    } else {
        -1.0
    };
    let back = if s.is_on("back") { -1.0 } else { 1.0 };
    let own = Cam {
        name: name.clone(),
        bodies: [first.body, second.body],
        at: joint.at,
        axis: counted * back * joint.axis,
        angle: s.get("stands"),
        roller: second.middle,
        lift: line,
        held: match s.chosen("held") {
            "pushed" => OnCam::Pushed {
                stiffness: s.get("stiffness"),
                bounce: s.get("bounce"),
            },
            _ => OnCam::Both,
        },
    };
    if !(own.base() > 0.0) {
        return bad("the table lifts the roller further than it stands from the axis");
    }
    let shape = cam_shape(&own.lift, own.base(), second.radius);
    if !(shape.sharpest > 0.0) {
        return bad(
            "the roller is too large for these lifts: the cam would have to be sharper than an \
             edge",
        );
    }
    model.cams.push(own);
    Ok(())
}

/// The turns a minute of the first wheel at which its teeth meet as often as
/// the pair swings by itself.
pub(super) fn loud_at(teeth: &Teeth, model: &Model) -> Option<f64> {
    let Flanks::Give { teeth: count, .. } = teeth.flanks else {
        return None;
    };
    Some(60.0 * teeth.own_swing(model)? / f64::from(count))
}

/// The largest lean of the push of a cam against the line to its axis, and
/// the smallest radius of the cam where it bulges.
pub(super) fn shape_of(cam: &Cam, roller: f64) -> [f64; 2] {
    let shape = cam_shape(&cam.lift, cam.base(), roller);
    [shape.leans.abs(), shape.sharpest]
}
