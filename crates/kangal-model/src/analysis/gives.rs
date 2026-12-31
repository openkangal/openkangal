// SPDX-License-Identifier: AGPL-3.0-or-later
//! What comes out of a study, by kind (docs/design/study-kinds.md, "What a
//! kind gives"): its numbers with their names and quantities, the fields it
//! can show and what its steps are at. Whoever reads results of any study,
//! such as a graph that goes on from them, asks here and not for the kind.

use super::{
    AirValues, FieldId, FlowValues, Shown, Study, Values, DROP_FILM, GRAIN_WORN, ICE_FROZEN,
    ICE_SHARE, ICE_THICK, ICE_WALL, ICE_WATER,
};
use crate::units::Quantity;

/// A number, or a list of them, that comes out of a study.
pub struct Given {
    /// Its name in files; it never changes.
    pub id: &'static str,
    /// The text key of its name.
    pub name: &'static str,
    /// The values are in the unit this quantity is held in.
    pub quantity: Quantity,
    /// Is there one for each step or part, and not a single one?
    pub several: bool,
    /// Empty when these values have none. Read it with [`Given::read`].
    pub(super) of: fn(&Values) -> Vec<f64>,
    /// The base name of a sensor that watches it: only of described kinds.
    pub base: &'static str,
}

impl Given {
    /// What `values` say of it; empty when they do not.
    pub fn read(&self, values: &Values) -> Vec<f64> {
        match values {
            Values::Form(v) => v.numbers.get(self.id).cloned().unwrap_or_default(),
            values => (self.of)(values),
        }
    }
}

/// What a kind of study gives.
pub struct Gives {
    pub numbers: &'static [Given],
    /// What a picture of it can show, the usual one first.
    pub fields: &'static [Shown],
    /// The text key of a step and what it is at; none: there is one step.
    pub step: Option<(&'static str, Quantity)>,
}

pub(super) const fn one(
    id: &'static str,
    name: &'static str,
    quantity: Quantity,
    of: fn(&Values) -> Vec<f64>,
) -> Given {
    Given {
        id,
        name,
        quantity,
        several: false,
        of,
        base: "",
    }
}

pub(super) const fn list(
    id: &'static str,
    name: &'static str,
    quantity: Quantity,
    of: fn(&Values) -> Vec<f64>,
) -> Given {
    Given {
        several: true,
        ..one(id, name, quantity, of)
    }
}

/// A number of a described kind (`forms/`).
pub(super) const fn told(
    id: &'static str,
    name: &'static str,
    base: &'static str,
    quantity: Quantity,
) -> Given {
    Given {
        base,
        ..one(id, name, quantity, |_| Vec::new())
    }
}

/// Until a form says what it gives.
pub(super) const OF_NOTHING: Gives = Gives {
    numbers: &[],
    fields: &[],
    step: None,
};

/// Of a static or combined case.
pub(super) const OF_STRESS: Gives = Gives {
    numbers: &[
        one(
            "max_displacement",
            "ana_max_displacement",
            Quantity::Length,
            |v| match v {
                Values::Static(v) => vec![v.max_displacement],
                _ => Vec::new(),
            },
        ),
        one(
            "max_von_mises",
            "ana_max_von_mises",
            Quantity::Pressure,
            |v| match v {
                Values::Static(v) => vec![v.max_von_mises],
                _ => Vec::new(),
            },
        ),
        one("energy", "ana_energy", Quantity::Energy, |v| match v {
            Values::Static(v) => v.energy.into_iter().collect(),
            _ => Vec::new(),
        }),
        list(
            "reaction",
            "ana_rep_reactions",
            Quantity::Force,
            |v| match v {
                Values::Static(v) => v.reaction.to_vec(),
                _ => Vec::new(),
            },
        ),
        // Percent.
        one("error", "ana_error", Quantity::Real, |v| match v {
            Values::Static(v) => v.error.into_iter().collect(),
            _ => Vec::new(),
        }),
    ],
    fields: &[Shown::VonMises, Shown::Displacement],
    step: None,
};

/// Of a frequency case.
pub(super) const OF_MODES: Gives = Gives {
    numbers: &[
        list(
            "frequencies",
            "ana_frequencies",
            Quantity::Frequency,
            |v| match v {
                Values::Frequency(v) => v.modes.iter().map(|m| m.frequency).collect(),
                _ => Vec::new(),
            },
        ),
        one("mass", "ana_mass", Quantity::Mass, |v| match v {
            Values::Frequency(v) => vec![v.mass],
            _ => Vec::new(),
        }),
    ],
    fields: &[Shown::Displacement],
    step: Some(("ana_mode", Quantity::Frequency)),
};

/// Of a buckling case.
pub(super) const OF_BUCKLING: Gives = Gives {
    numbers: &[
        one(
            "load_factor",
            "ana_load_factor",
            Quantity::Real,
            |v| match v {
                Values::Buckling(v) => v.first().into_iter().collect(),
                _ => Vec::new(),
            },
        ),
        list(
            "load_factors",
            "ana_rep_factors",
            Quantity::Real,
            |v| match v {
                Values::Buckling(v) => v.factors.iter().map(|f| f.factor).collect(),
                _ => Vec::new(),
            },
        ),
        one(
            "max_von_mises",
            "ana_max_von_mises",
            Quantity::Pressure,
            |v| match v {
                Values::Buckling(v) => vec![v.max_von_mises],
                _ => Vec::new(),
            },
        ),
    ],
    fields: &[Shown::Displacement],
    step: Some(("ana_shape", Quantity::Real)),
};

/// °C to K, the unit of absolute temperatures.
fn kelvin(celsius: f64) -> f64 {
    celsius + super::ZERO_CELSIUS
}

const HOTTEST: Given = one(
    "highest_temperature",
    "ana_highest",
    Quantity::Temperature,
    |v| match v {
        Values::Heat(v) => vec![kelvin(v.highest)],
        _ => Vec::new(),
    },
);
const COLDEST: Given = one(
    "lowest_temperature",
    "ana_lowest",
    Quantity::Temperature,
    |v| match v {
        Values::Heat(v) => vec![kelvin(v.lowest)],
        _ => Vec::new(),
    },
);

/// Of a heat case.
pub(super) const OF_HEAT: Gives = Gives {
    numbers: &[
        HOTTEST,
        COLDEST,
        one(
            "max_heat_flux",
            "f_ana_max_flux",
            Quantity::HeatFlux,
            |v| match v {
                Values::Heat(v) => v.max_flux.into_iter().collect(),
                _ => Vec::new(),
            },
        ),
        one("heat_in", "ana_heat_in", Quantity::Power, |v| match v {
            Values::Heat(v) => vec![v.quality.into],
            _ => Vec::new(),
        }),
        // In the order of its loads.
        list(
            "heat_flows",
            "f_ana_heat_flows",
            Quantity::Power,
            |v| match v {
                Values::Heat(v) => v.flows.iter().map(|f| f.heat).collect(),
                _ => Vec::new(),
            },
        ),
    ],
    fields: &[Shown::Temperature, Shown::HeatFlux],
    step: None,
};

/// Of a study of heat over time.
pub(super) const OF_HEATING: Gives = Gives {
    numbers: &[
        HOTTEST,
        COLDEST,
        one("heat_in", "ana_heat_in", Quantity::Energy, |v| match v {
            Values::Heat(v) => vec![v.quality.into],
            _ => Vec::new(),
        }),
        list(
            "highest_over_time",
            "ana_col_highest",
            Quantity::Temperature,
            |v| match v {
                Values::Heat(v) => v.moments.iter().map(|m| kelvin(m.highest)).collect(),
                _ => Vec::new(),
            },
        ),
        list(
            "lowest_over_time",
            "ana_col_lowest",
            Quantity::Temperature,
            |v| match v {
                Values::Heat(v) => v.moments.iter().map(|m| kelvin(m.lowest)).collect(),
                _ => Vec::new(),
            },
        ),
    ],
    fields: &[Shown::Temperature],
    step: Some(("ana_moment", Quantity::Time)),
};

/// Of a rotor case.
pub(super) const OF_ROTOR: Gives = Gives {
    numbers: &[
        one(
            "critical_speed",
            "ana_critical_speed",
            Quantity::AngularVelocity,
            |v| match v {
                Values::Rotor(v) => v.first().into_iter().collect(),
                _ => Vec::new(),
            },
        ),
        list(
            "critical_speeds",
            "f_ana_criticals",
            Quantity::AngularVelocity,
            |v| match v {
                Values::Rotor(v) => v.criticals.iter().map(|c| c.speed).collect(),
                _ => Vec::new(),
            },
        ),
        one(
            "stable_up_to",
            "f_ana_stable_up_to",
            Quantity::AngularVelocity,
            |v| match v {
                Values::Rotor(v) => v.stable_up_to.into_iter().collect(),
                _ => Vec::new(),
            },
        ),
        // Of a line that twists: the shaft first, then what is in front of
        // each disc of its machines.
        list(
            "swinging_torques",
            "f_ana_twist_torques",
            Quantity::Moment,
            |v| match v {
                Values::Rotor(v) => {
                    let all = v.twist.iter().flat_map(|t| &t.torques);
                    all.map(|t| t.most).collect()
                }
                _ => Vec::new(),
            },
        ),
    ],
    fields: &[Shown::Displacement],
    step: Some(("ana_critical_speed", Quantity::AngularVelocity)),
};

/// Of a response case.
pub(super) const OF_RESPONSE: Gives = Gives {
    numbers: &[
        one(
            "max_displacement",
            "ana_max_displacement",
            Quantity::Length,
            |v| match v {
                Values::Response(v) => vec![v.displacement.value],
                _ => Vec::new(),
            },
        ),
        one(
            "max_von_mises",
            "ana_max_von_mises",
            Quantity::Pressure,
            |v| match v {
                Values::Response(v) => vec![v.von_mises.value],
                _ => Vec::new(),
            },
        ),
        // g.
        one(
            "max_acceleration",
            "ana_max_acceleration",
            Quantity::Real,
            |v| match v {
                Values::Response(v) => vec![v.acceleration.value],
                _ => Vec::new(),
            },
        ),
        list(
            "frequencies",
            "ana_frequencies",
            Quantity::Frequency,
            |v| match v {
                Values::Response(v) => v.frequencies.clone(),
                _ => Vec::new(),
            },
        ),
    ],
    fields: &[Shown::VonMises, Shown::Displacement],
    step: None,
};

/// Of a nonlinear case.
pub(super) const OF_YIELDING: Gives = Gives {
    numbers: &[
        one(
            "max_displacement",
            "ana_max_displacement",
            Quantity::Length,
            |v| match v {
                Values::Nonlinear(v) => vec![v.most(|s| s.displacement).value],
                _ => Vec::new(),
            },
        ),
        one(
            "max_von_mises",
            "ana_max_von_mises",
            Quantity::Pressure,
            |v| match v {
                Values::Nonlinear(v) => vec![v.most(|s| s.von_mises).value],
                _ => Vec::new(),
            },
        ),
        one(
            "plastic_strain",
            "ana_plastic_strain",
            Quantity::Real,
            |v| match v {
                Values::Nonlinear(v) => vec![v.most(|s| s.plastic_strain).value],
                _ => Vec::new(),
            },
        ),
        one(
            "load_reached",
            "ana_load_reached",
            Quantity::Real,
            |v| match v {
                Values::Nonlinear(v) => vec![v.reached],
                _ => Vec::new(),
            },
        ),
        one(
            "creep_strain",
            "ana_creep_strain",
            Quantity::Real,
            |v| match v {
                Values::Nonlinear(v) => v.creep_strain().into_iter().collect(),
                _ => Vec::new(),
            },
        ),
        // Along the way of the place that moves most, state after state.
        list("path", "ana_path_out", Quantity::Length, |v| match v {
            Values::Nonlinear(v) => v.states.iter().map(|s| s.path).collect(),
            _ => Vec::new(),
        }),
    ],
    fields: &[
        Shown::VonMises,
        Shown::Displacement,
        Shown::PlasticStrain,
        Shown::CreepStrain,
        Shown::ContactPressure,
        Shown::WornDepth,
    ],
    step: Some(("ana_state", Quantity::Real)),
};

/// Of a flow, in SI units.
pub(super) const OF_FLOW: Gives = Gives {
    numbers: &[
        // Pa.
        one("pressure_loss", "ana_flow_loss", Quantity::Real, |v| {
            of_flow(v, |v| v.loss().into_iter().collect())
        }),
        // m³/s.
        one("flow_rate", "ana_flow_rate", Quantity::Real, |v| {
            of_flow(v, |v| match v.ends.is_empty() {
                true => Vec::new(),
                false => vec![v.rate()],
            })
        }),
        // m/s.
        one("fastest", "ana_flow_fastest", Quantity::Real, |v| {
            of_flow(v, |v| vec![v.fastest])
        }),
        one("mach", "ana_flow_mach", Quantity::Real, |v| {
            of_flow(v, |v| v.mach.into_iter().collect())
        }),
        one("flow_force", "ana_flow_force", Quantity::Force, |v| {
            of_flow(v, |v| vec![v.push()])
        }),
        one("drag", "ana_flow_drag", Quantity::Real, |v| {
            of_flow(v, |v| v.stream.iter().map(|s| s.drag).collect())
        }),
        one("lift", "ana_flow_lift", Quantity::Real, |v| {
            of_flow(v, |v| v.stream.iter().map(|s| s.lift).collect())
        }),
        one("heat", "ana_flow_heat", Quantity::Power, |v| {
            of_flow(v, |v| v.heat.into_iter().collect())
        }),
        // Hz.
        one("beats", "ana_flow_beats", Quantity::Frequency, |v| {
            of_flow(v, |v| v.beats().into_iter().collect())
        }),
        // Of the fuel that burns, W; parts of the dry gas and of the fuel; °C.
        one("burning_power", "ana_fire_power", Quantity::Power, |v| {
            of_flow(v, |v| v.fire.iter().map(|b| b.power).collect())
        }),
        one("unburnt", "ana_fire_unburnt", Quantity::Real, |v| {
            of_flow(v, |v| v.fire.iter().map(|b| b.unburnt).collect())
        }),
        one("monoxide", "ana_fire_monoxide", Quantity::Real, |v| {
            of_flow(v, |v| v.fire.iter().map(|b| b.monoxide).collect())
        }),
        one(
            "hottest_out",
            "ana_fire_hottest_out",
            Quantity::Temperature,
            |v| {
                of_flow(v, |v| {
                    v.fire.iter().map(|b| b.hottest_out + 273.15).collect()
                })
            },
        ),
        // Of all grains.
        one("caught", "ana_flow_caught", Quantity::Real, |v| {
            of_flow(v, |v| v.grains.iter().map(|g| g.caught).collect())
        }),
        // Of what they do beside flying: the push on the flow, N, what dries, how deep they eat.
        one("dried", "ana_flow_dried", Quantity::Real, |v| {
            of_flow(v, |v| v.grains.iter().map(|g| g.dried).collect())
        }),
        one("worn", "ana_flow_worn_deepest", Quantity::Length, |v| {
            of_flow(v, |v| {
                let done = v.grains.iter().filter_map(|g| g.done?.worn);
                done.map(|w| w.deepest).collect()
            })
        }),
        one("film", "ana_flow_film_thickest", Quantity::Length, |v| {
            of_flow(v, |v| {
                let done = v.grains.iter().filter_map(|g| g.done?.film);
                done.map(|f| f.thickest).collect()
            })
        }),
        // Of a cloud: kg of ice, how thick, and the heat that keeps faces free of it.
        one("ice", "ana_ice_mass", Quantity::Mass, |v| {
            of_flow(v, |v| v.ice.iter().map(|i| i.ice).collect())
        }),
        one("ice_thickest", "ana_ice_thickest", Quantity::Length, |v| {
            of_flow(v, |v| v.ice.iter().map(|i| i.thickest).collect())
        }),
        one("ice_heat", "ana_ice_heat", Quantity::Power, |v| {
            of_flow(v, |v| v.ice.iter().filter_map(|i| i.heat).collect())
        }),
        // Of the substance where fluid leaves: how far it is off its mean, over it.
        one("unevenness", "ana_flow_uneven", Quantity::Real, |v| {
            of_flow(v, |v| v.unevenness().into_iter().collect())
        }),
        // Of the air of a room: s, s, kg/s, a part, a vote, and percent.
        one("age_of_air", "ana_air_age", Quantity::Time, |v| {
            of_air(v, |a| a.age.map(|g| g.mean))
        }),
        one(
            "air_changes_in",
            "ana_air_changes_in",
            Quantity::Time,
            |v| of_air(v, |a| a.age.map(|g| g.changes_in)),
        ),
        one("dew", "ana_air_dew", Quantity::Real, |v| {
            of_air(v, |a| a.dew)
        }),
        one("wettest", "ana_air_wettest", Quantity::Real, |v| {
            of_air(v, |a| a.wettest)
        }),
        one("worst_vote", "ana_air_vote", Quantity::Real, |v| {
            of_air(v, AirValues::worst_vote)
        }),
        one("worst_draught", "ana_air_draught", Quantity::Real, |v| {
            of_air(v, AirValues::worst_draught)
        }),
        one("poor_air", "ana_air_poor", Quantity::Real, |v| {
            of_air(v, |a| a.poor)
        }),
        // Of each end, by the order of the loads, m³/s.
        list("ends", "ana_flow_ends", Quantity::Real, |v| {
            of_flow(v, |v| v.ends.iter().map(|e| e.volume).collect())
        }),
    ],
    fields: &[
        Shown::FlowPressure,
        Shown::Speed,
        Shown::Mach,
        Shown::Share,
        Shown::Unburnt,
        Shown::Gas(0),
        Shown::Gas(1),
        Shown::Gas(2),
        Shown::Age,
        Shown::Felt,
        Shown::WallShear,
        Shown::Temperature,
        Shown::HeatFlux,
        Shown::Film,
        Shown::Form(FieldId(&GRAIN_WORN)),
        Shown::Form(FieldId(&DROP_FILM)),
        Shown::Form(FieldId(&ICE_THICK)),
        Shown::Form(FieldId(&ICE_SHARE)),
        Shown::Form(FieldId(&ICE_FROZEN)),
        Shown::Form(FieldId(&ICE_WATER)),
        Shown::Form(FieldId(&ICE_WALL)),
    ],
    step: Some(("ana_moment", Quantity::Time)),
};

fn of_air(v: &Values, read: impl Fn(&AirValues) -> Option<f64>) -> Vec<f64> {
    match v {
        Values::Flow(v) => v.air.as_ref().and_then(read).into_iter().collect(),
        _ => Vec::new(),
    }
}

fn of_flow(v: &Values, read: fn(&FlowValues) -> Vec<f64>) -> Vec<f64> {
    match v {
        Values::Flow(v) => read(v),
        _ => Vec::new(),
    }
}

/// Of a fatigue case.
pub(super) const OF_LIFE: Gives = Gives {
    numbers: &[
        one(
            "fatigue_safety",
            "ana_fatigue_safety",
            Quantity::Real,
            |v| match v {
                Values::Fatigue(v) => vec![v.safety],
                _ => Vec::new(),
            },
        ),
        // None when it is endless.
        one("life", "ana_life", Quantity::Real, |v| match v {
            Values::Fatigue(v) => v.life.into_iter().collect(),
            _ => Vec::new(),
        }),
        one("damage", "ana_damage", Quantity::Real, |v| match v {
            Values::Fatigue(v) => vec![v.damage],
            _ => Vec::new(),
        }),
    ],
    fields: &[Shown::FatigueSafety, Shown::Life, Shown::Damage],
    step: None,
};

impl Study {
    /// The number `id` of its last solution, when its kind gives one. Only
    /// while the solution is up to date does it say something of the part:
    /// see `analysis_state::current_solution`.
    pub fn number(&self, id: &str) -> Option<Vec<f64>> {
        if id == super::VON_MISES_AWAY {
            return Some(vec![self.peaks()?.away()?.von_mises]);
        }
        let given = self
            .kind
            .about()
            .gives
            .numbers
            .iter()
            .find(|g| g.id == id)?;
        let values = given.read(&self.solution.as_ref()?.values);
        (!values.is_empty()).then_some(values)
    }
}
