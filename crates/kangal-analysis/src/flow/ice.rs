// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ice on bodies in a stream that carries a cloud of cold drops (docs/design/flow-ice.md): where
//! they strike, what of the water freezes, runs on or dries, how thick the ice gets in several
//! shots, and what heat keeps faces free of it.

mod caught;
mod shot;
mod told;

use super::case::{Does, FlowCase, FluidPlace, Stream, Warmth};
use super::compute::FlowRoom;
use super::PER_MM;
use crate::structure::BodyFace;
use crate::{AnalysisError, Watch};
use glam::DVec3;
use kangal_flow::{Flow, Iced, Place, WallLayer, Walls};
use kangal_ice::{COLDEST, WARMEST};
use shot::{shot, Shot};
use std::sync::Arc;

/// Shots at most: each computes the flow anew.
const SHOTS: usize = 20;
/// A fluid heavier than this is no gas, kg/m³.
const LIQUID: f64 = 50.0;

/// The cloud, and what else is asked.
#[derive(Clone, Debug)]
pub struct Icing {
    /// Micrometres: half of the water is in smaller drops.
    pub diameter: f64,
    /// They differ in size, after Rosin and Rammler: the larger, the more alike.
    pub evenness: Option<f64>,
    /// Liquid water in the air, kg/m³.
    pub water: f64,
    /// Vapour in the air, as a part of what it takes over water.
    pub moist: f64,
    /// How long it lasts, s, and in how many shots: the shape is renewed after each.
    pub time: f64,
    pub shots: usize,
    /// Of the air far away, Pa absolute.
    pub pressure: f64,
    /// The exchange of heat on what faces the stream is that at the front line of a round nose
    /// of this diameter, mm, and not that of the flow.
    pub nose: Option<f64>,
    /// The bodies are kept so cold, °C; `None`: they take no heat.
    pub body_at: Option<f64>,
    pub heaters: Vec<IceHeater>,
    /// What grew in the shots before: left empty, [`super::compute_flow`] fills it in.
    pub grown: Grown,
}

/// Faces warmed from inside.
#[derive(Clone, Debug, PartialEq)]
pub struct IceHeater {
    pub faces: Vec<BodyFace>,
    pub gives: Warms,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Warms {
    /// So many W/m².
    Flux(f64),
    /// What keeps them at so many °C.
    Keeps(f64),
}

/// Layers of ice, the first one on the body.
#[derive(Clone, Debug, Default)]
pub struct Grown(Vec<Arc<WallLayer>>);

/// What came of the ice.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IceFound {
    /// kg in the whole time: water that strikes, ice, what dries, what gathers at places no way
    /// leads on from, and what goes round in circles.
    pub lands: f64,
    pub ice: f64,
    pub dries: f64,
    pub gathers: f64,
    pub circles: f64,
    /// Of the clean bodies: what strikes them over what would fly through their front; and the
    /// largest share of any place.
    pub share: f64,
    pub largest_share: f64,
    /// mm, and where, mm.
    pub thickest: f64,
    pub at: DVec3,
    /// Of heated faces while they are clean: W in all, and the coldest place, °C.
    pub heat: Option<f64>,
    pub coldest_heated: Option<f64>,
    /// Of the air on the bodies with the ice of all shots but the last, N.
    pub force_on_ice: Option<DVec3>,
    /// On the points of the skin: the share caught, ice in mm, the part of the water there that
    /// freezes, water that runs, mm deep, and the wall under it, K. All but the ice of the first
    /// shot.
    pub share_on: Vec<f64>,
    pub ice_on: Vec<f64>,
    pub frozen_on: Vec<f64>,
    pub water_on: Vec<f64>,
    pub wall_on: Vec<f64>,
}

fn refused<T>(why: &str) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(why.to_owned()))
}

/// What ice is not computed with.
pub(super) fn check(case: &FlowCase) -> Result<(), AnalysisError> {
    let Some(own) = &case.ice else {
        return Ok(());
    };
    let FluidPlace::Around(stream) = case.place else {
        return refused(
            "ice is computed on bodies in a stream, not in a passage: choose Flow around a Part",
        );
    };
    if stream.velocity == DVec3::ZERO {
        return refused("a cloud that stands still brings no drops: give the stream a speed");
    }
    if case.time.is_some() || case.fire.is_some() || case.cells.section.is_some() {
        return refused(
            "ice is computed from a steady flow in space without a flame: switch the course over \
             time, the flame or the section off",
        );
    }
    if case.warmth == Warmth::None && case.gas.is_none() {
        return refused("ice needs the exchange of heat at the walls: let the flow carry heat");
    }
    if case.fluid.density > LIQUID || !case.matter.is_even() {
        return refused("ice is computed in air with even values: choose it, and no other fluid");
    }
    if !(COLDEST..=0.0).contains(&stream.temperature) {
        return refused(
            "the air of a cloud that brings ice is between -50 and 0 °C: change the temperature of \
             the stream",
        );
    }
    let good = |v: f64| v.is_finite() && v > 0.0;
    let sound = good(own.diameter)
        && own.evenness.is_none_or(good)
        && good(own.water)
        && (0.0..=1.0).contains(&own.moist)
        && good(own.time)
        && good(own.pressure)
        && (1..=SHOTS).contains(&own.shots)
        && own.nose.is_none_or(good)
        && own.body_at.is_none_or(|t| (COLDEST..0.0).contains(&t));
    let warms = own.heaters.iter().all(|h| match h.gives {
        Warms::Flux(q) => q.is_finite() && q >= 0.0,
        Warms::Keeps(t) => t > 0.0 && t <= WARMEST,
    });
    match sound && warms {
        true => Ok(()),
        false => Err(AnalysisError::BadInput("the cloud that brings the ice")),
    }
}

/// The walls with the ice that grew on them.
pub(super) fn over(case: &FlowCase, walls: Box<dyn Walls>) -> Box<dyn Walls> {
    let layers = case.ice.iter().flat_map(|i| &i.grown.0);
    layers.fold(walls, |walls, layer| {
        Box::new(Iced {
            walls,
            layer: layer.clone(),
        })
    })
}

/// Lets the ice of a case grow, from the flow around the clean bodies on, and says what a reader
/// must know of it.
pub(super) fn grow(
    of: &FlowRoom,
    flow: &Flow,
    own: &Icing,
    watch: &mut Watch,
) -> Result<(IceFound, Vec<String>), AnalysisError> {
    let FluidPlace::Around(stream) = of.case.place else {
        return Err(AnalysisError::BadInput("the stream around the bodies"));
    };
    let time = own.time / own.shots as f64;
    let first = shot(of, flow, own, &stream, time, watch)?;
    let mut out = begun(of, own, &stream, &first);
    let mut grown = own.grown.clone();
    let mut told = told::Told::of(&first);
    add(of, of, &first, time, &mut out);
    grown.0.push(Arc::new(first.layer(of)));
    let heated = of.case.warmth.heating().and_then(|h| h.walls.as_ref());
    for _ in 1..own.shots {
        let ice = Icing {
            grown: grown.clone(),
            ..own.clone()
        };
        let case = FlowCase {
            ice: Some(ice.clone()),
            grains: None,
            ..of.case.clone()
        };
        let room = FlowRoom::new(&case, watch)?;
        let flow = room.solve(heated, None, watch)?;
        let next = shot(&room, &flow, &ice, &stream, time, watch)?;
        add(of, &room, &next, time, &mut out);
        told.also(&next);
        let count = room.rows.count();
        let on_bodies = |p: Place| matches!(p, Place::Wall(w) if w < count);
        out.force_on_ice = Some(flow.force(on_bodies, DVec3::ZERO).total());
        grown.0.push(Arc::new(next.layer(&room)));
    }
    let thickest = out.ice_on.iter().zip(of.skins.triangles.iter().flatten());
    if let Some((thick, node)) = thickest.max_by(|a, b| a.0.total_cmp(b.0)) {
        out.thickest = *thick;
        out.at = of.skins.nodes[*node as usize];
    }
    let mut walls = of.case.walls.iter();
    let rough = walls.any(|w| matches!(w.does, Does::Rough(_)));
    let y_plus = kangal_field::largest(flow.walls.iter().map(|w| w.y_plus));
    let notes = told.notes(own, &out, rough, of.stirred.then_some(y_plus));
    Ok((out, notes))
}

/// What is told of the clean bodies.
fn begun(of: &FlowRoom, own: &Icing, stream: &Stream, first: &Shot) -> IceFound {
    let seen = of.skins.seen_along(stream.velocity, stream.mirror).area;
    let brings = own.water * stream.velocity.length();
    let on = |value: &dyn Fn(usize) -> f64| first.on_skin(of, of, value);
    let heated = |k: &usize| first.heated[*k];
    let all = || (0..first.ran.found.len()).filter(heated);
    let warm = all().next().is_some();
    let coldest = all().map(|k| first.ran.found[k].at);
    let far = stream.temperature + super::KELVIN;
    IceFound {
        share: match seen > 0.0 {
            true => first.ran.lands / (brings * seen),
            false => 0.0,
        },
        largest_share: kangal_field::largest(first.shares.iter().copied()),
        heat: warm.then(|| all().map(|k| first.ran.heat[k] * first.spots[k].size).sum()),
        coldest_heated: warm.then(|| coldest.fold(f64::INFINITY, f64::min)),
        share_on: on(&|k| first.shares[k]),
        frozen_on: on(&|k| first.frozen(k)),
        water_on: on(&|k| first.depth(k) / PER_MM),
        // Where a face touches no cell nothing is known: as cold as the air.
        wall_on: (on(&|k| first.ran.found[k].at + super::KELVIN).into_iter())
            .map(|t| if t > 0.0 { t } else { far })
            .collect(),
        ..IceFound::default()
    }
}

/// Adds the ice of a shot, computed in `room`, to that on the skin of `of`.
fn add(of: &FlowRoom, room: &FlowRoom, shot: &Shot, time: f64, out: &mut IceFound) {
    out.lands += shot.ran.lands * time;
    out.ice += shot.ran.ice * time;
    out.dries += shot.ran.dries * time;
    out.gathers += shot.ran.gathers * time;
    out.circles += shot.ran.circles * time;
    let new = shot.on_skin(of, room, &|k| shot.thick[k] / PER_MM);
    if out.ice_on.is_empty() {
        out.ice_on = new;
    } else {
        for (all, more) in out.ice_on.iter_mut().zip(new) {
            *all += more;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0.5 g/m³ of drops of 20 µm for ten minutes.
    pub(super) fn cloud() -> Icing {
        Icing {
            diameter: 20.0,
            evenness: None,
            water: 0.5e-3,
            moist: 1.0,
            time: 600.0,
            shots: 1,
            pressure: 101_325.0,
            nose: None,
            body_at: None,
            heaters: Vec::new(),
            grown: Grown::default(),
        }
    }
}
