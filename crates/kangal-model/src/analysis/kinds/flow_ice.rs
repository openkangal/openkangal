// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cloud of cold drops a stream carries and what is asked of the ice it leaves
//! (docs/design/flow-ice.md).

use crate::analysis::forms::FieldForm;
use crate::units::Quantity;
use serde::{Deserialize, Serialize};

fn is_one(v: &u32) -> bool {
    *v == 1
}

fn one() -> u32 {
    1
}

/// Ice on bodies in a stream.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowIce {
    /// Of the drops, micrometres: half of the water is in smaller ones.
    pub diameter: f64,
    /// They differ in size, after Rosin and Rammler: the larger, the more alike. Absent: all are
    /// alike.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evenness: Option<f64>,
    /// Liquid water in the air, g/m³.
    pub water: f64,
    /// Vapour in the air, as a part of what it takes over water, 0 to 1.
    pub moist: f64,
    /// How long it lasts, min.
    pub minutes: f64,
    /// The shape is renewed after each.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub shots: u32,
    /// The exchange of heat is that at the front line of a round nose of this diameter, mm.
    /// Absent: that of the flow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nose: Option<f64>,
    /// The bodies are kept so cold, °C. Absent: they take no heat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_at: Option<f64>,
}

impl FlowIce {
    pub const USUAL: FlowIce = FlowIce {
        diameter: 20.0,
        evenness: None,
        water: 0.5,
        moist: 1.0,
        minutes: 10.0,
        shots: 1,
        nose: None,
        body_at: None,
    };
    /// The air a cloud brings ice with, in the window, °C.
    pub const AIR: f64 = -10.0;
    pub const SHOTS: [u32; 2] = [1, 20];
    pub const EVENNESS: [f64; 2] = [0.3, 20.0];
    /// What they begin with in the window: mm, °C.
    pub const NOSE: f64 = 20.0;
    pub const COLD: f64 = -10.0;

    pub(super) fn is_usable(&self) -> bool {
        let above = |v: f64| v.is_finite() && v > 0.0;
        let [least, most] = FlowIce::SHOTS;
        let [low, high] = FlowIce::EVENNESS;
        above(self.diameter)
            && above(self.water)
            && above(self.minutes)
            && (0.0..=1.0).contains(&self.moist)
            && (least..=most).contains(&self.shots)
            && self.evenness.is_none_or(|e| (low..=high).contains(&e))
            && self.nose.is_none_or(above)
            && (self.body_at).is_none_or(|t| t > -273.15 && t < 0.0)
    }
}

const fn field(
    id: &'static str,
    name: &'static str,
    quantity: Quantity,
    is_size: bool,
) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity,
        is_size,
        is_directed: false,
        small_is_bad: false,
    }
}

/// How thick the ice is.
pub static ICE_THICK: FieldForm = field("flow_ice", "ana_ice_thick", Quantity::Length, true);
/// The water that strikes over what would strike a wall square to the stream far away.
pub static ICE_SHARE: FieldForm = field("flow_ice_share", "ana_ice_share", Quantity::Real, true);
/// The part of the water at a place that freezes there.
pub static ICE_FROZEN: FieldForm = field("flow_ice_frozen", "ana_ice_frozen", Quantity::Real, true);
/// How deep water runs on it.
pub static ICE_WATER: FieldForm = field("flow_ice_water", "ana_ice_water", Quantity::Length, true);
/// How warm the wall under it is.
pub static ICE_WALL: FieldForm = field(
    "flow_ice_wall",
    "ana_ice_wall",
    Quantity::Temperature,
    false,
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cloud_that_cannot_be_is_not_taken() {
        assert!(FlowIce::USUAL.is_usable());
        let with = |f: fn(&mut FlowIce)| {
            let mut own = FlowIce::USUAL;
            f(&mut own);
            own.is_usable()
        };
        assert!(with(
            |i| (i.nose, i.body_at, i.evenness) = (Some(20.0), Some(-5.0), Some(3.0))
        ));
        assert!(!with(|i| i.water = 0.0));
        assert!(!with(|i| i.moist = 1.1));
        assert!(!with(|i| i.shots = 0));
        assert!(!with(|i| i.body_at = Some(1.0)));
        assert!(!with(|i| i.nose = Some(f64::NAN)));
    }
}
