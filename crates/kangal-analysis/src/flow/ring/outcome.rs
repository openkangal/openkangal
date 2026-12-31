// SPDX-License-Identifier: AGPL-3.0-or-later
//! Head, power and efficiency of a wheel, from the flow in one passage.

use super::super::outcome::{quality_of, FlowQuality, OnSkin};
use super::super::skins::Skins;
use super::builder::{Loading, Medium, Share};
use super::holes::HolesSeen;
use super::moments::Moments;
use super::pressed::PressedPoint;
use super::{area, Leaves, Passage, BACK, FRONT, OUTER};
use glam::DVec3;
use kangal_field::{RoomGrid, WallState};
use kangal_flow::{Ending, Flow, Place};

/// The wheel at one flow. All of the wheel, not of one passage.
#[derive(Clone, Debug)]
pub struct RingPoint {
    /// m³/s.
    pub flow: f64,
    /// What the total pressure rises from the front to where the fluid leaves, and from
    /// the total pressure in front to the plain pressure behind, Pa.
    pub rise: f64,
    pub rise_static: f64,
    /// Total pressures in front and behind, Pa, as the pressures of the case count.
    pub total: [f64; 2],
    /// Of the fluid on the wheel about its axis, by the right hand, N m; the part of it
    /// the friction makes.
    pub torque: f64,
    pub by_friction: f64,
    /// What the wheel gives the fluid, W; below 0 it takes it from the fluid.
    pub power: f64,
    /// Of a wheel that gives power what of it is in the fluid behind, of one that takes
    /// power what it gets of that the fluid loses; `None` where neither is so.
    pub efficiency: Option<f64>,
    /// How much of what the walls do to the fluid is found again behind the wheel, as
    /// swirl, in a gas as warmth; 1: all. What is missing tells how coarse the cells are.
    pub found_again: Option<f64>,
    /// About the axis, of all that carries or makes one.
    pub moments: Moments,
    /// Of what leaves: how far it turns with the wheel, rad from the axis or from the
    /// way outwards.
    pub leaves_at: f64,
    /// Along the axis, N.
    pub thrust: f64,
    /// Of a gas that is pressed together.
    pub pressed: Option<PressedPoint>,
    /// By equal shares of the flow from the inside to the outside.
    pub shares: Vec<Share>,
    /// Round the blades, at some heights; none of a wheel the fluid leaves outwards.
    pub loading: Vec<Loading>,
    pub holes: Vec<HolesSeen>,
    pub quality: FlowQuality,
    pub on_skin: OnSkin,
    pub room: RoomGrid,
    /// All walls for the heat of the part, where they have a temperature.
    pub walls: Option<WallState>,
}

#[derive(Clone, Debug)]
pub struct RingOutcome {
    pub points: Vec<RingPoint>,
    /// The radius of the wheel, mm, and the speed of its tip, m/s.
    pub radius: f64,
    pub tip_speed: f64,
    /// Where the fluid comes in and leaves, m², of all passages.
    pub areas: [f64; 2],
    pub stirred: bool,
    pub cells: usize,
    pub skins: Skins,
    pub notes: Vec<String>,
}

/// Means over what leaves: how far it moves on, and with the wheel, m/s; and the
/// torque it carries, N m a passage.
struct Behind {
    on: f64,
    round: f64,
    torque: f64,
}

impl Passage<'_> {
    pub(super) fn exit(&self) -> Place {
        match self.case.leaves {
            Leaves::Along => BACK,
            Leaves::Outwards => OUTER,
        }
    }

    /// Radius times speed around the axis carried through `place`, N m, and means.
    fn carried(&self, flow: &Flow, place: Place) -> Behind {
        let mesh = &self.region.mesh;
        let axis = self.case.axis.normalize_or_zero();
        let mut sums = [0.0; 4];
        for b in mesh.bounds.iter().filter(|b| b.place == place) {
            let u = flow.velocity[b.cell as usize];
            let v = mesh.bound_centre(b) - self.way.through;
            let out = v - axis * v.dot(axis);
            let round = u.dot(axis.cross(out).normalize_or_zero());
            let passes = u.dot(b.area);
            sums[0] += passes;
            sums[1] += passes * passes / b.area.length().max(f64::MIN_POSITIVE);
            sums[2] += passes * round;
            sums[3] += passes * round * out.length();
        }
        let all = if sums[0] == 0.0 { 1.0 } else { sums[0] };
        Behind {
            on: sums[1] / all,
            round: sums[2] / all,
            torque: self.case.fluid.density * sums[3],
        }
    }

    pub(super) fn point(&self, q: f64, flow: &Flow) -> RingPoint {
        let blades = f64::from(self.case.blades);
        let axis = self.case.axis.normalize_or_zero();
        let force = flow.force(|p| self.turns(p), self.way.through);
        let still = flow.force(|p| !self.turns(p), self.way.through);
        let friction: DVec3 = (flow.walls.iter())
            .filter(|w| self.turns(w.place))
            .map(|w| (w.centre - self.way.through).cross(w.shear * w.area.length()))
            .sum();
        let torque = blades * force.moment.dot(axis);
        let power = -torque * self.speed;
        let read = |p: Place| {
            let o = flow.opening(p);
            o.map_or([0.0; 2], |o| [o.pressure, o.total_pressure])
        };
        let ([_, before], [plain, behind]) = (read(FRONT), read(self.exit()));
        let rise = behind - before;
        let (into, out) = (self.carried(flow, FRONT), self.carried(flow, self.exit()));
        // What the wheel and the still walls do to the fluid is what leaves less what came.
        let gained = blades * (out.torque + into.torque);
        let should = -torque - blades * still.moment.dot(axis);
        let with = if self.speed < 0.0 { -1.0 } else { 1.0 };
        RingPoint {
            flow: q,
            rise,
            rise_static: plain - before,
            total: [before, behind],
            torque,
            by_friction: blades * friction.dot(axis),
            power,
            efficiency: efficiency(power, q * rise),
            found_again: (should.abs() > 0.0).then_some(gained / should),
            moments: self.moments(
                &Medium::Liquid(flow, self.case.fluid.density),
                should / blades,
            ),
            leaves_at: (with * out.round).atan2(out.on),
            thrust: blades * force.total().dot(axis),
            pressed: None,
            shares: Vec::new(),
            loading: Vec::new(),
            holes: Vec::new(),
            quality: quality_of(
                flow,
                &self.region.mesh.volume,
                self.stirred,
                Ending::Unknown,
            ),
            on_skin: self.on_skin(flow),
            room: self.room_grid(flow),
            walls: self.warm_walls(flow),
        }
    }

    /// The same of a fluid whose density does not change, with what a builder reads.
    pub(super) fn liquid_point(&self, q: f64, flow: &Flow) -> RingPoint {
        let medium = Medium::Liquid(flow, self.case.fluid.density);
        let shares = self.shares(&medium);
        RingPoint {
            loading: self.loading(&medium, &shares),
            shares,
            ..self.point(q, flow)
        }
    }

    pub(super) fn outcome(self, points: Vec<RingPoint>) -> RingOutcome {
        let blades = f64::from(self.case.blades);
        let mesh = &self.region.mesh;
        RingOutcome {
            areas: [FRONT, self.exit()].map(|p| blades * area(mesh, p)),
            cells: mesh.fluid,
            points,
            radius: self.outline.tip / super::PER_MM,
            tip_speed: self.outline.tip * self.speed.abs(),
            stirred: self.stirred,
            skins: self.skins,
            notes: self.notes,
        }
    }
}

/// `power`: what the wheel gives; `gained`: what the fluid has of it, both W.
pub(super) fn efficiency(power: f64, gained: f64) -> Option<f64> {
    let own = if power > 0.0 {
        gained / power
    } else {
        power / gained
    };
    (power * gained > 0.0 && own <= 1.0).then_some(own)
}

#[cfg(test)]
mod tests {
    use super::efficiency;

    #[test]
    fn a_wheel_gives_or_takes_power() {
        assert_eq!(efficiency(100.0, 80.0), Some(0.8));
        assert_eq!(efficiency(-80.0, -100.0), Some(0.8));
        // It stirs the fluid and gains nothing.
        assert_eq!(efficiency(100.0, -5.0), None);
        assert_eq!(efficiency(0.0, 0.0), None);
    }
}
