// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a restraint and a load are, in one line of words: for the report of
//! an analysis and for saying what changed since it was computed
//! (docs/design/analysis-document.md, "What changed").

use crate::analysis::{
    Amount, DownAxis, FlowZone, Item, Load, Motion, PointAxes, PointHold, Restraint, Sees,
    SupportAxes,
};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity as Q};

/// `(1, 2, 3) N`.
pub fn triple(f: &NumberFormat, q: Q, v: [f64; 3]) -> String {
    format!("({}){}", f.result_list(q, &v), f.result_suffix(q))
}

/// What a restraint is.
pub fn restraint(lang: Lang, r: &Restraint, f: &NumberFormat) -> String {
    let name = tr(lang, r.command());
    match r {
        Restraint::Clamp | Restraint::SurfaceSlider | Restraint::Wheel | Restraint::AsInStudy => {
            name.to_owned()
        }
        Restraint::ShaftBearing {
            stiffness,
            damping,
            faster,
            uneven,
        } => {
            let both = |stiffness, damping| {
                let [k, d] = [stiffness, damping].map(|v| f.result_number(Q::Real, v));
                format!("{k} N/mm, {d} N\u{b7}s/mm")
            };
            let mut text = format!("{name}: {}", both(*stiffness, *damping));
            if let Some(at) = faster {
                let speed = f.result(Q::AngularVelocity, at.speed);
                text += &format!("; {speed}: {}", both(at.stiffness, at.damping));
            }
            if let Some(u) = uneven {
                let list = |v: &[f64; 2]| f.result_list(Q::Real, v);
                let down = tr(lang, DownAxis::KEYS[u.down as usize]);
                text += &format!("; {down}: {}", both(u.stiffness, u.damping));
                let (k, d) = (&u.coupled_stiffness, &u.coupled_damping);
                if [k, d].into_iter().flatten().any(|v| *v != 0.0) {
                    let word = tr(lang, "ana_bearing_coupled");
                    text += &format!("; {word}: {} N/mm, {} N\u{b7}s/mm", list(k), list(d));
                }
            }
            text
        }
        Restraint::Directions { axes, values } => {
            let along = match axes {
                SupportAxes::Part => "ana_axes_part",
                SupportAxes::Face => "ana_axes_face",
            };
            let free = tr(lang, "ana_rep_free");
            let each = values.map(|v| v.map_or(free.to_owned(), |v| f.result(Q::Length, v)));
            format!("{}; {}", tr(lang, along), each.join(", "))
        }
        Restraint::Point(own) => from_point(lang, own, f),
        Restraint::Resting { across, along } => {
            let only = tr(lang, "ana_only_presses");
            match across {
                None => format!("{name}: {only}"),
                Some(across) => format!(
                    "{name}: {} / {}, {only}",
                    f.result(Q::Stiffness, *across),
                    f.result(Q::Stiffness, *along)
                ),
            }
        }
        Restraint::Elastic { across, along } => format!(
            "{name}: {} / {}",
            f.result(Q::Stiffness, *across),
            f.result(Q::Stiffness, *along)
        ),
    }
}

fn point_axes(lang: Lang, axes: PointAxes, f: &NumberFormat) -> String {
    let name = tr(lang, PointAxes::KEYS[axes.index()]);
    match axes {
        PointAxes::Turned(by) => format!("{name} {}", triple(f, Q::Angle, by)),
        _ => name.to_owned(),
    }
}

/// Where a point holds, and what it does with each of the six motions.
fn from_point(lang: Lang, own: &PointHold, f: &NumberFormat) -> String {
    let each = own.motions.iter().enumerate().map(|(k, m)| match *m {
        Motion::Free => tr(lang, "ana_rep_free").to_owned(),
        Motion::Held => f.result(if k < 3 { Q::Length } else { Q::Angle }, 0.0),
        Motion::Driven(by) => f.result(if k < 3 { Q::Length } else { Q::Angle }, by),
        Motion::Elastic(stiff) => {
            let unit = if k < 3 { "N/mm" } else { "N\u{b7}m/rad" };
            format!("{} {unit}", f.result_number(Q::Real, stiff))
        }
    });
    let each: Vec<String> = each.collect();
    let mut text = tr(lang, "ana_from_point").to_owned();
    if let Some(at) = own.at {
        text += &format!(" {}", triple(f, Q::Length, at));
    }
    text += &format!("; {}; {}", point_axes(lang, own.axes, f), each.join(", "));
    if own.stiff {
        text += &format!("; {}", tr(lang, "ana_link_stiff"));
    }
    if let Some(within) = own.within {
        text += &format!("; \u{2264} {}", f.result(Q::Length, within));
    }
    text
}

/// The values of a load as it stands in a study: also how it differs from place
/// to place.
pub fn load_item(lang: Lang, l: &Item<Load>, f: &NumberFormat) -> String {
    match (&l.varies, &l.what) {
        (Some(own), Load::Pressure(times) | Load::HeatFlux(times)) => own.said(&times.to_string()),
        (Some(own), Load::Convection { film, around, .. }) => {
            format!("{}; {}", own.said(&film.to_string()), degrees(f, *around))
        }
        (Some(own), Load::FixedTemperature(t)) => {
            format!("{} + ({})", degrees(f, *t), own.said("1"))
        }
        (_, what) => load(lang, what, f),
    }
}

/// How much a load is; empty where it is a matter of a form (its workbench
/// has the words of forms).
pub fn load(lang: Lang, l: &Load, f: &NumberFormat) -> String {
    match l {
        Load::Form(_) => String::new(),
        Load::Pressure(p) => f.result(Q::Pressure, *p),
        Load::NormalForce(v) => f.result(Q::Force, *v),
        Load::DistributedForce(v) | Load::Bearing(v) => triple(f, Q::Force, *v),
        Load::Remote {
            force,
            moment,
            at,
            axes,
            follows,
        } => {
            let at = at.map_or(String::new(), |p| format!(" @ {}", triple(f, Q::Length, p)));
            let force = triple(f, Q::Force, *force);
            let mut text = format!("{force}, {}{at}", triple(f, Q::Moment, *moment));
            if !axes.is_part() {
                text += &format!("; {}", point_axes(lang, *axes, f));
            }
            if *follows {
                text += &format!("; {}", tr(lang, "ana_follows"));
            }
            text
        }
        Load::Liquid { density, level, up } => format!(
            "{}, {} along {}",
            f.result(Q::Density, *density),
            f.result(Q::Length, *level),
            triple(f, Q::Real, *up)
        ),
        Load::Acceleration(a) => triple(f, Q::Acceleration, *a),
        Load::Rotation { speed, spin_up, .. } => format!(
            "{}, {}",
            f.result(Q::AngularVelocity, *speed),
            f.result(Q::AngularAcceleration, *spin_up)
        ),
        Load::Temperature(t) => f.result(Q::TemperatureDifference, *t),
        Load::FixedTemperature(t) => degrees(f, *t),
        Load::HeatFlow(q) | Load::HeatSource(q) | Load::FrictionHeat(q) => f.result(Q::Power, *q),
        Load::HeatFlux(q) => f.result(Q::HeatFlux, *q),
        Load::Convection { film, around, .. } => {
            format!(
                "{}, {}",
                f.result(Q::HeatTransfer, *film),
                degrees(f, *around)
            )
        }
        Load::Radiation {
            emissivity,
            around,
            sees,
        } => {
            let own = f.result_number(Q::Real, *emissivity);
            match sees {
                Sees::Surroundings => format!("{own}, {}", degrees(f, *around)),
                Sees::EachOther => format!(
                    "{own}, {}, {}",
                    degrees(f, *around),
                    tr(lang, "ana_sees_each_other")
                ),
                Sees::Closed => format!("{own}, {}", tr(lang, "ana_sees_closed")),
            }
        }
        Load::StillAir { around, .. } => {
            format!(
                "{}, {}",
                tr(lang, "ana_film_still_air"),
                degrees(f, *around)
            )
        }
        Load::HeatSymmetry => String::new(),
        Load::MovingHeat(m) => format!(
            "{}, R {}, {}",
            f.result(Q::Power, m.power),
            f.result(Q::Length, m.radius),
            f.result(Q::Velocity, m.speed)
        ),
        Load::Voltage(v) => format!("{} V", f.result_number(Q::Real, *v)),
        Load::Current { amps, .. } => format!("{} A", f.result_number(Q::Real, *amps)),
        Load::Inlet {
            amount,
            temperature,
            ..
        } => {
            let unit = match amount {
                Amount::Speed(_) => "m/s",
                Amount::Volume(_) => "l/min",
                Amount::Mass(_) => "kg/s",
            };
            let much = f.result_number(Q::Real, amount.value());
            format!("{much} {unit}, {}", degrees(f, *temperature))
        }
        Load::Zone(zone) => match zone {
            FlowZone::Filter { linear, square } => {
                let [a, b] = [linear, square].map(|v| f.result_number(Q::Real, *v));
                format!("{a} v + {b} v\u{b2} Pa/m")
            }
            FlowZone::Fan { rise, .. } => format!("{} Pa", f.result_number(Q::Real, *rise)),
            FlowZone::Rotor { turns, .. } => f.result(Q::AngularVelocity, *turns),
            FlowZone::Heater(q) => f.result(Q::Power, *q),
            FlowZone::Bed { grain, open } => {
                let part = f.result_number(Q::Real, 100.0 * open);
                format!("{}, {part} %", f.result(Q::Length, *grain))
            }
            FlowZone::Plate { open, .. } => {
                format!("{} %", f.result_number(Q::Real, 100.0 * open))
            }
            FlowZone::Honeycomb { linear, square, .. } => {
                let [a, b] = [linear, square].map(|v| f.result_number(Q::Real, *v));
                format!("{a} v + {b} v\u{b2} Pa/m")
            }
            FlowZone::Curve {
                rise, most, turns, ..
            } => {
                let [p, q, n] = [*rise, *most, 100.0 * turns].map(|v| f.result_number(Q::Real, v));
                format!("{p} Pa, {q} l/min, {n} %")
            }
        },
        Load::OpenEnd {
            pressure,
            temperature,
            ..
        } => {
            let pressure = f.result_number(Q::Real, *pressure);
            format!("{pressure} Pa, {}", degrees(f, *temperature))
        }
        Load::MovingWall { slips: true, .. } => tr(lang, "f_ana_wall_slips").to_owned(),
        Load::MovingWall {
            slides,
            turns,
            roughness,
            ..
        } => format!(
            "{}, ({}) m/s, k {}",
            f.result(Q::AngularVelocity, *turns),
            f.result_list(Q::Real, slides),
            f.result(Q::Length, *roughness)
        ),
    }
}

/// A temperature held in °C.
pub fn degrees(f: &NumberFormat, celsius: f64) -> String {
    f.result(Q::Temperature, celsius + ZERO_CELSIUS)
}
