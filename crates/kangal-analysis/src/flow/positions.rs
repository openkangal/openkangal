// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wheel in a zone that turns, computed in several positions of it
//! (docs/design/flow-case.md, "Positions of a wheel"): near a scroll or a cutwater what it does
//! depends on where its blades stand.

use super::compute::{told, FlowRoom, SEGMENTS};
use super::skins::Skins;
use super::zones::Zones;
use super::{compute_flow, FlowCase, FlowOutcome, ZoneDoes};
use crate::{AnalysisError, Watch};
use glam::DVec3;
use kangal_flow::{Flow, Place, Rule};
use kangal_geom::brep::Solid;
use kangal_geom::transform::Transform;
use std::collections::BTreeSet;
use std::f64::consts::TAU;

/// What the fluid does to the walls that turn in a zone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelSeen {
    /// N
    pub force: DVec3,
    /// About the axis, by the way the wheel turns, N m; below 0 the shaft has to drive it.
    pub moment: f64,
    /// Along the axis, the way the wheel turns by the right hand, N.
    pub along: f64,
    /// Square to the axis, N.
    pub side: f64,
    /// What the shaft gives, W.
    pub power: f64,
}

/// The flow with the wheel turned by so much.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AtPosition {
    /// rad
    pub turned: f64,
    /// By which the total pressure is higher where the fluid leaves than where it enters, Pa.
    pub rise: Option<f64>,
    pub wheel: WheelSeen,
}

pub(super) fn wheels(of: &FlowRoom, flow: &Flow) -> Vec<WheelSeen> {
    let axes = of.zones.all.iter().filter_map(|z| match z.rule {
        Rule::Turning(axis) => Some(axis),
        _ => None,
    });
    let one = |axis: kangal_flow::Axis| {
        let mut own = BTreeSet::new();
        for (body, solid) in of.case.bodies.iter().enumerate() {
            let turns = |f: &usize| of.zones.turning(&of.skins, body, *f) == Some(axis);
            let faces = (0..solid.faces.len()).filter(turns);
            own.extend(faces.filter_map(|f| of.rows.wall(body, f)));
        }
        let is_own = |p: Place| matches!(p, Place::Wall(w) if own.contains(&w));
        let push = flow.force(is_own, axis.through);
        let (force, way) = (push.total(), axis.rate.normalize_or_zero());
        let along = force.dot(way);
        WheelSeen {
            force,
            moment: push.moment.dot(way),
            along,
            side: (force - way * along).length(),
            power: -push.moment.dot(axis.rate),
        }
    };
    axes.map(one).collect()
}

/// The bodies that turn in zone `zone` of the case. One that lies in it only in part cannot be
/// turned.
fn turning(case: &FlowCase, zone: usize) -> Result<Vec<bool>, AnalysisError> {
    let own = Zones::of(&case.zones[zone..=zone], &case.fluid).map_err(told)?;
    let skins = Skins::new(&case.bodies, SEGMENTS, f64::INFINITY, usize::MAX).map_err(told)?;
    let mut out = Vec::with_capacity(case.bodies.len());
    for (body, solid) in case.bodies.iter().enumerate() {
        let inside = |f: &usize| own.turning(&skins, body, *f).is_some();
        let count = (0..solid.faces.len()).filter(inside).count();
        if count > 0 && count < solid.faces.len() {
            return Err(AnalysisError::Condition(format!(
                "to compute several positions the wheel is turned as a whole, but only {count} of \
                 the {} faces of body {} lie in the zone: draw the wheel as a body of its own, or \
                 the zone larger",
                solid.faces.len(),
                body + 1
            )));
        }
        out.push(count > 0);
    }
    match out.contains(&true) {
        true => Ok(out),
        false => Err(AnalysisError::Condition(
            "no body lies in the zone of the wheel".into(),
        )),
    }
}

fn rise(out: &FlowOutcome) -> Option<f64> {
    let enters = out.ends.iter().find(|e| e.volume > 0.0)?;
    let leaves = out.ends.iter().find(|e| e.volume < 0.0)?;
    Some(leaves.total_pressure - enters.total_pressure)
}

/// The flow with the wheel of zone `zone` in `count` positions, spread over the way from one of
/// its `blades` to the next. The first is as drawn, and its flow comes back whole.
pub fn compute_positions(
    case: &FlowCase,
    zone: usize,
    (count, blades): (u32, u32),
    watch: &mut Watch,
) -> Result<(FlowOutcome, Vec<AtPosition>), AnalysisError> {
    let refused = |why: &str| Err(AnalysisError::Condition(why.into()));
    let Some(ZoneDoes::Turns(through, rate)) = case.zones.get(zone).map(|z| &z.does) else {
        return refused("positions are those of a wheel in a zone that turns");
    };
    if case.time.is_some() {
        return refused(
            "several positions of a wheel are steady flows: compute them without Follow it over \
             time",
        );
    }
    if count == 0 || blades == 0 {
        return refused("a wheel needs one position or more, and its number of blades");
    }
    let turns = turning(case, zone)?;
    // The wheels among the zones, before this one.
    let is_wheel = |z: &&super::InZone| matches!(z.does, ZoneDoes::Turns(..));
    let own = case.zones[..zone].iter().filter(is_wheel).count();
    let mut first = None;
    let mut all = Vec::with_capacity(count as usize);
    for k in 0..count {
        let turned = TAU * f64::from(k) / f64::from(blades * count);
        let by = Transform::rotation(*through, *rate, turned)
            .ok_or(AnalysisError::BadInput("the axis of a wheel"))?;
        let moved: Vec<Option<Solid>> = (case.bodies.iter().zip(&turns))
            .map(|(b, turns)| (*turns && k > 0).then(|| b.transformed(&by)))
            .collect();
        let bodies = (case.bodies.iter().zip(&moved))
            .map(|(b, m)| m.as_ref().unwrap_or(b))
            .collect();
        let now = FlowCase {
            bodies,
            ..case.clone()
        };
        let out = compute_flow(&now, watch)?;
        all.push(AtPosition {
            turned,
            rise: rise(&out),
            wheel: out.wheels.get(own).copied().unwrap_or_default(),
        });
        first.get_or_insert(out);
    }
    let first = first.ok_or(AnalysisError::BadInput("the positions of a wheel"))?;
    Ok((first, all))
}
