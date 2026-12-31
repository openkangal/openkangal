// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a flow in Results (docs/design/flow-case.md).

use super::numbers::{push_table, several};
use super::Results;
use crate::air_tables;
use crate::analysis::{FlowSwing, FlowValues};
use crate::command::{Field, FieldValue};
use crate::flow_tables as tables;
use crate::i18n::tr;
use crate::units::Quantity as Q;

/// What passes each opening.
pub(super) const ENDS: &str = "f_ana_flow_ends";
/// Where the grains of each size went.
pub(super) const BY_SIZE: &str = "f_ana_flow_by_size";
/// How people feel in a room, by height.
pub(super) const FELT: &str = "f_ana_air_felt";
/// What did not balance, round after round.
pub(super) const ROUNDS_CHART: &str = "f_ana_flow_settling";
/// The force, step after step.
pub(super) const COURSE: &str = "f_ana_flow_course";
/// How strongly the force swings at each frequency.
pub(super) const SPECTRUM: &str = "f_ana_flow_spectrum";
/// The moments a picture is kept of.
pub(super) const FLOW_MOMENTS: &str = "f_ana_flow_moments";

impl Results {
    pub(super) fn flow_rows(&self, v: &FlowValues, out: &mut Vec<Field>) {
        let text = |key| Field {
            key,
            value: FieldValue::Text,
        };
        let rows = [
            ("f_ana_flow_grade", true),
            ("f_ana_flow_loss", v.loss().is_some()),
            ("f_ana_flow_rate", !v.ends.is_empty()),
            ("f_ana_flow_drag", v.stream.is_some()),
            ("f_ana_flow_force", true),
            ("f_ana_flow_friction", true),
            ("f_ana_flow_fastest", true),
            ("f_ana_flow_mach", v.mach.is_some()),
            ("f_ana_flow_pressures", true),
            ("f_ana_fire_power", v.fire.is_some()),
            ("f_ana_fire_left", v.fire.is_some()),
            ("f_ana_fire_oxygen", v.fire.is_some()),
            ("f_ana_fire_hottest", v.fire.is_some()),
            ("f_ana_fire_uneven", v.fire.is_some()),
            ("f_ana_flow_wall_heat", v.heat.is_some()),
            ("f_ana_flow_degrees", v.temperatures.is_some()),
            ("f_ana_flow_mean_force", v.course.is_some()),
            ("f_ana_flow_swing", v.course.is_some()),
            ("f_ana_flow_beats", v.beats().is_some()),
            ("f_ana_flow_caught", v.grains.is_some()),
            (
                "f_ana_flow_hits",
                (v.grains.as_ref()).is_some_and(|g| g.hits.is_some()),
            ),
            (
                "f_ana_flow_stay",
                (v.grains.as_ref()).is_some_and(|g| g.stay.is_some()),
            ),
            (
                "f_ana_flow_bounces",
                (v.grains.as_ref()).is_some_and(|g| g.bounces.is_some()),
            ),
            ("f_ana_flow_reynolds", true),
            ("f_ana_flow_balance", true),
        ];
        out.extend(rows.into_iter().filter(|r| r.1).map(|r| text(r.0)));
        let done = v.grains.iter().flat_map(|g| tables::spray(&self.format, g));
        out.extend(done.map(|r| text(r.0)));
        let ice = v.ice.iter().flat_map(|i| tables::ice(&self.format, i));
        out.extend(ice.map(|r| text(r.0)));
        let read = v.course.iter().flat_map(|c| tables::read(&self.format, c));
        out.extend(read.map(|r| text(r.0)));
        let air = v.air.iter().flat_map(|a| air_tables::read(&self.format, a));
        out.extend(air.map(|r| text(r.0)));
        push_table(out, ENDS, &self.tables.ends, None);
        if v.air.as_ref().is_some_and(|a| !a.felt.is_empty()) {
            push_table(out, FELT, &self.tables.felt, None);
        }
        if v.grains.as_ref().is_some_and(|g| !g.by_size.is_empty()) {
            push_table(out, BY_SIZE, &self.tables.by_size, None);
        }
        if v.course.is_some() {
            let step = Some(self.picture.step);
            push_table(out, FLOW_MOMENTS, &self.tables.modes, step);
            out.push(Field {
                key: COURSE,
                value: FieldValue::Chart,
            });
            if self.tables.spectrum.is_some() {
                out.push(Field {
                    key: SPECTRUM,
                    value: FieldValue::Chart,
                });
            }
        }
        out.push(Field {
            key: ROUNDS_CHART,
            value: FieldValue::Chart,
        });
    }

    pub(super) fn flow_text(&self, key: &str, v: &FlowValues) -> String {
        let f = &self.format;
        let number = |v| f.result_number(Q::Real, v);
        let word = |key| tr(self.lang, key);
        let mut read = v.course.iter().flat_map(|c| tables::read(f, c));
        if let Some(said) = read.find(|r| r.0 == key) {
            return said.1;
        }
        let mut air = v.air.iter().flat_map(|a| air_tables::read(f, a));
        if let Some(said) = air.find(|r| r.0 == key) {
            return said.1;
        }
        if let Some(b) = &v.fire {
            if let Some(said) = tables::fire(f, b).into_iter().find(|r| r.0 == key) {
                return said.1;
            }
        }
        if let Some(g) = &v.grains {
            if let Some(said) = tables::spray(f, g).into_iter().find(|r| r.0 == key) {
                return said.1;
            }
        }
        if let Some(i) = &v.ice {
            if let Some(said) = tables::ice(f, i).into_iter().find(|r| r.0 == key) {
                return said.1;
            }
        }
        match key {
            "f_ana_flow_grade" => word(v.quality.grade.key()).to_owned(),
            "f_ana_flow_loss" => v
                .loss()
                .map_or_else(String::new, |p| format!("{} Pa", number(p))),
            "f_ana_flow_rate" => {
                let rate = v.rate();
                format!(
                    "{} l/min, {} kg/s",
                    number(6e4 * rate),
                    number(v.mass_rate())
                )
            }
            "f_ana_flow_drag" => v.stream.map_or_else(String::new, |s| {
                format!("{} / {}", number(s.drag), number(s.lift))
            }),
            "f_ana_flow_force" => several(f, Q::Force, v.force),
            "f_ana_flow_friction" => several(f, Q::Force, v.friction),
            "f_ana_flow_mean_force" | "f_ana_flow_swing" => {
                v.course.as_ref().map_or_else(String::new, |c| {
                    let mean = key == "f_ana_flow_mean_force";
                    let of = |s: FlowSwing| if mean { s.mean } else { s.half };
                    several(f, Q::Force, c.force.map(of))
                })
            }
            "f_ana_flow_beats" => v
                .beats()
                .map_or_else(String::new, |b| f.result(Q::Frequency, b)),
            "f_ana_flow_caught" => v.grains.as_ref().map_or_else(String::new, |g| {
                let all = [g.caught, g.left, g.lingers].map(|p| number(100.0 * p));
                format!("{} %", all.join(" / "))
            }),
            "f_ana_flow_hits" => (v.grains.as_ref().and_then(|g| g.hits))
                .map_or_else(String::new, |p| format!("{} %", number(100.0 * p))),
            "f_ana_flow_stay" => {
                let stay = v.grains.as_ref().and_then(|g| g.stay);
                stay.map_or_else(String::new, |t| f.result(Q::Time, t))
            }
            "f_ana_flow_bounces" => {
                let times = v.grains.as_ref().and_then(|g| g.bounces);
                times.map_or_else(String::new, number)
            }
            "f_ana_flow_fastest" => {
                let place = several(f, Q::Length, v.fastest_at);
                format!("{} m/s ({place})", number(v.fastest))
            }
            "f_ana_flow_mach" => v.mach.map_or_else(String::new, number),
            "f_ana_flow_pressures" => {
                let [low, high] = v.pressures.map(number);
                format!("{low} ... {high} Pa")
            }
            "f_ana_flow_wall_heat" => v.heat.map_or_else(String::new, |q| f.result(Q::Power, q)),
            "f_ana_flow_degrees" => tables::degrees(f, v).unwrap_or_default(),
            "f_ana_flow_reynolds" => {
                let how = match v.turbulent {
                    true => "ana_swirls_turbulent",
                    false => "ana_swirls_laminar",
                };
                format!("{}, {}", number(v.reynolds), word(how))
            }
            "f_ana_flow_balance" => {
                let q = &v.quality;
                let percent = |part: f64| format!("{} %", number(100.0 * part));
                format!(
                    "{} / {} / {}; y+ {}",
                    percent(q.mass),
                    percent(q.momentum),
                    percent(q.heat),
                    number(q.y_plus)
                )
            }
            _ => String::new(),
        }
    }
}
