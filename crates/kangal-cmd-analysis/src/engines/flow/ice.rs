// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the document says of the cloud a stream carries, as `kangal_analysis::flow` takes it, and
//! the ice it leaves as the document keeps it.

use super::input::faces;
use super::{BodyOf, Job};
use crate::analysis::{
    FieldForm, FlowIce, Flowing, IceValues, Load, ICE_FROZEN, ICE_HEATER, ICE_SHARE, ICE_THICK,
    ICE_WALL, ICE_WATER,
};
use crate::analysis_sensors::ZERO_CELSIUS;
use kangal_analysis::flow::{Grown, IceFound, IceHeater, Icing, Warms};

/// g/m³ to kg/m³; minutes to seconds.
const GRAMS: f64 = 1e-3;
const MINUTE: f64 = 60.0;

pub(super) fn icing(job: &Job, own: &Flowing, i: &FlowIce, bodies: &[BodyOf]) -> Icing {
    let heaters = job.study.loads.iter().filter_map(|l| match &l.what {
        Load::Form(f) if f.of.id == ICE_HEATER.id => {
            let all = job.a.with_groups(&l.supports, &l.groups);
            Some(IceHeater {
                faces: faces(bodies, &all),
                gives: match f.settings.chosen("gives") {
                    "flux" => Warms::Flux(f.settings.get("flux")),
                    _ => Warms::Keeps(f.settings.get("temperature") - ZERO_CELSIUS),
                },
            })
        }
        _ => None,
    });
    Icing {
        diameter: i.diameter,
        evenness: i.evenness,
        water: i.water * GRAMS,
        moist: i.moist,
        time: i.minutes * MINUTE,
        shots: i.shots as usize,
        pressure: own.pressure,
        nose: i.nose,
        body_at: i.body_at,
        heaters: heaters.collect(),
        grown: Grown::default(),
    }
}

pub(super) fn values(i: &IceFound) -> IceValues {
    IceValues {
        lands: i.lands,
        ice: i.ice,
        dries: i.dries,
        stays: i.gathers + i.circles,
        share: i.share,
        largest_share: i.largest_share,
        thickest: i.thickest,
        at: i.at.into(),
        heat: i.heat,
        coldest: i.coldest_heated,
        force: i.force_on_ice.map(Into::into),
    }
}

/// By place, on the points of the skin.
pub(super) fn fields(i: IceFound) -> [(&'static FieldForm, Vec<f64>); 5] {
    [
        (&ICE_THICK, i.ice_on),
        (&ICE_SHARE, i.share_on),
        (&ICE_FROZEN, i.frozen_on),
        (&ICE_WATER, i.water_on),
        (&ICE_WALL, i.wall_on),
    ]
}
