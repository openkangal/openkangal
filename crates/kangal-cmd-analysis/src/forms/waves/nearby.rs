// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands near an antenna and what it sends at a distance: the field at
//! places, people, limits, and where its waves seem to come from.

use super::outcome::driven_by;
use super::GIGA;
use crate::analysis::{FormCell, FormValues, Settings, Weight};
use crate::forms::room::{cell, text};
use kangal_analysis::waves::{
    AntennaResult, AntennaWanted, EmissionAsked, Near, PortsResult, Signal, Tissue, WaveCase, SKIN,
};

/// kg.
const GRAM: f64 = 1e-3;
/// Per metre out of per millimetre, and per square metre.
const METRE: f64 = 1e3;
const SQUARE: f64 = 1e6;
/// MHz in a GHz.
const MEGA: f64 = 1e3;
const NANO: f64 = 1e-9;
/// rad: from here on one place does not stand for the antenna.
const LOOSE: f64 = 10.0 * std::f64::consts::PI / 180.0;

/// The mass the mean is taken over, kg.
pub(super) fn tissue(s: &Settings) -> Option<f64> {
    match s.chosen("tissue") {
        "one" => Some(GRAM),
        "ten" => Some(10.0 * GRAM),
        _ => None,
    }
}

fn near(s: &Settings) -> Option<Near> {
    let axis = ["x", "y", "z"]
        .iter()
        .position(|a| *a == s.chosen("near_axis"))?;
    let (from, size, count) = (
        s.get("near_from"),
        s.get("near_size"),
        s.count("near_count"),
    );
    match s.chosen("near") {
        "line" => Some(Near::Line {
            axis,
            from,
            length: size,
            count,
        }),
        "plane" => Some(Near::Plane {
            axis,
            at: from,
            half: 0.5 * size,
            count,
        }),
        "ball" => Some(Near::Ball {
            radius: from.abs(),
            count,
        }),
        _ => None,
    }
}

fn emission(s: &Settings) -> Option<EmissionAsked> {
    let points = s.count("emission");
    (points > 0).then(|| EmissionAsked {
        points,
        distance: s.get("emission_distance"),
        signal: match s.chosen("signal") {
            "pulses" => Signal::Pulses {
                height: s.get("pulse_height"),
                repeats: GIGA * s.get("pulse_repeats"),
                wide: NANO * s.get("pulse_wide"),
                rise: NANO * s.get("pulse_rise"),
            },
            _ => Signal::Power(s.get("power")),
        },
        ground: s.chosen("ground") == "ground",
    })
}

/// Puts what is asked for here into `out`.
pub(super) fn asked(s: &Settings, out: &mut AntennaWanted) {
    out.cone = Some(s.get("cone")).filter(|c| *c > 0.0);
    out.near = near(s);
    out.emission = emission(s);
    out.tissue = tissue(s);
}

/// The row of what `of` leaves in the bodies.
pub(super) fn by_mass(of: String, case: &WaveCase, t: &Tissue) -> Vec<FormCell> {
    let at = |k: usize| cell(t.mean.map(|(_, at)| at[k]));
    vec![
        of.into(),
        text(&case.bodies[t.body].name),
        t.peak.into(),
        cell(t.mean.map(|m| m.0)),
        at(0),
        at(1),
        at(2),
    ]
}

/// What has to be said of such means.
pub(super) fn by_mass_told<'a>(
    mut out: FormValues,
    all: impl Iterator<Item = &'a Tissue> + Clone,
) -> FormValues {
    if all.clone().next().is_none() {
        return out;
    }
    out = out.say(
        Weight::Note,
        "Power by mass: people are not made of simple blocks, and the cubes at the skin are chosen \
         nearly, not exactly, as the standards for such tests do. Take it as an estimate, not as \
         proof that a limit is kept.",
    );
    if all.clone().any(|t| t.is_part) {
        out = out.say(
            Weight::Note,
            "The bodies are too large for fine cubes everywhere: the mean was looked for around \
             the strongest place only.",
        );
    }
    if all.clone().any(|t| t.mean.is_none()) {
        out = out.say(
            Weight::Warning,
            "The bodies that take power hold no cube of the mass asked for: there is no mean.",
        );
    }
    out
}

/// The level of the limit at a frequency (MHz), straight between its points
/// over the logarithm of the frequency; `None` outside of them.
fn limit_at(limit: &[[f64; 2]], mhz: f64) -> Option<f64> {
    let pair = limit
        .windows(2)
        .find(|w| w[0][0] <= mhz && mhz <= w[1][0])?;
    let [a, b] = [pair[0], pair[1]];
    if a[0] <= 0.0 || b[0] == a[0] {
        // A step: the lower one counts.
        return Some(a[1].min(b[1]));
    }
    let part = (mhz / a[0]).ln() / (b[0] / a[0]).ln();
    Some(a[1] + part * (b[1] - a[1]))
}

fn emitted(mut out: FormValues, r: &PortsResult, s: &Settings, limit: &[[f64; 2]]) -> FormValues {
    if r.emission.is_empty() {
        return out;
    }
    // dB over 1 µV/m.
    let level = |[f, e]: &[f64; 2]| [f / GIGA, 20.0 * (e * 1e6).log10()];
    let sent: Vec<[f64; 2]> = r.emission.iter().map(level).collect();
    let margins = sent.iter().filter_map(|[f, l]| {
        let own = limit_at(limit, MEGA * f)?;
        Some([*f, own - l])
    });
    let least = margins.reduce(|a, b| if b[1] < a[1] { b } else { a });
    // What is not sent has no level.
    let sent = sent.into_iter().filter(|p| p[1].is_finite()).collect();
    let mut lines = vec![("Sent, the largest in any direction".to_owned(), sent)];
    if !limit.is_empty() {
        let own = limit.iter().map(|[f, l]| [f / MEGA, *l]).collect();
        lines.push(("Limit".to_owned(), own));
    }
    out = out.chart("antenna_emission", lines);
    if let Some([at, margin]) = least {
        out = out.number("margin", margin);
        if !margin.is_finite() {
            // The least margin is without end only when nothing is sent anywhere.
            let text = "Nothing is judged: nothing is sent at any frequency the limit speaks of.";
            return out.say(Weight::Warning, text);
        }
        let text = match margin >= 0.0 {
            true => format!("It stays {margin:.1} dB below the limit; nearest at {at:.4} GHz."),
            false => format!("It is {:.1} dB above the limit at {at:.4} GHz.", -margin),
        };
        let weight = if margin >= 0.0 {
            Weight::Good
        } else {
            Weight::Critical
        };
        out = out.say(weight, text);
    } else if !limit.is_empty() {
        out = out.say(
            Weight::Warning,
            "The limit says nothing at the frequencies that were computed.",
        );
    }
    if s.chosen("signal") == "pulses" {
        out = out.say(
            Weight::Note,
            "The pulses are taken by the lines that bound their parts at each frequency: real ones \
             lie on them or below. A resonance between two of the frequencies is missed; take more \
             where the curve is steep.",
        );
    }
    out
}

fn drawn_near(mut out: FormValues, a: &AntennaResult, s: &Settings) -> FormValues {
    let row = |p: &kangal_analysis::waves::NearPoint| -> Vec<FormCell> {
        let [e, h] = p.sizes();
        let numbers = [
            p.at[0],
            p.at[1],
            p.at[2],
            METRE * e,
            METRE * h,
            SQUARE * p.flow(),
        ];
        numbers.into_iter().map(FormCell::from).collect()
    };
    if !a.near.is_empty() {
        out = out.table("antenna_near", a.near.iter().map(row).collect());
    }
    if let (Some(Near::Line { axis, .. }), Some(centre)) = (near(s), a.near_middle) {
        let points = a
            .near
            .iter()
            .map(|p| [p.at[axis] - centre[axis], METRE * p.sizes()[0]]);
        let points: Vec<_> = points.collect();
        if !points.is_empty() {
            out = out.chart(
                "antenna_near_line",
                vec![("Electric field, largest".to_owned(), points)],
            );
        }
    }
    if a.too_near > 0 {
        out = out.say(
            Weight::Warning,
            format!(
                "{} places are inside the room the antenna was computed in, or behind a plane: \
                 they are left out. There the pictures show the field.",
                a.too_near
            ),
        );
    }
    out
}

/// What was asked for here, of all that was driven; `limit`: MHz and dB over
/// 1 µV/m.
pub(super) fn told(
    mut out: FormValues,
    case: &WaveCase,
    r: &PortsResult,
    s: &Settings,
    limit: &[[f64; 2]],
) -> FormValues {
    let all = || {
        r.driven
            .iter()
            .filter_map(|d| Some((driven_by(r, d), d.antenna.as_ref()?)))
    };
    let centres = all().filter_map(|(name, a)| {
        let c = a.centre?;
        Some(vec![
            text(name),
            c.at[0].into(),
            c.at[1].into(),
            c.at[2].into(),
            c.rest.into(),
        ])
    });
    let centres: Vec<_> = centres.collect();
    if !centres.is_empty() {
        out = out.table("antenna_centre", centres);
        if all().any(|(_, a)| a.centre.is_some_and(|c| c.rest > LOOSE)) {
            out = out.say(
                Weight::Note,
                "The waves of this antenna do not come from one place: more than 10 deg are left. \
                 A narrower cone has a better one.",
            );
        }
    }
    if let Some((_, first)) = all().next() {
        out = drawn_near(out, first, s);
    }
    let tissues = r
        .driven
        .iter()
        .filter_map(|d| Some((driven_by(r, d), d.tissue.as_ref()?)));
    let tissues: Vec<_> = tissues.collect();
    if let Some((_, first)) = tissues.first() {
        if let Some((mean, _)) = first.mean {
            out = out.number("by_mass", mean);
        }
        let rows = tissues
            .iter()
            .map(|(name, t)| by_mass((*name).to_owned(), case, t));
        out = out.table("wave_tissue", rows.collect());
        out = by_mass_told(out, tissues.iter().map(|(_, t)| *t));
    }
    if let Some(flow) = &r.skin_flow {
        let names = r.driven.iter().map(|d| driven_by(r, d));
        let alone = names.zip(&flow.alone);
        let mut rows: Vec<Vec<FormCell>> = alone
            .map(|(name, v)| vec![text(name), (SQUARE * v).into()])
            .collect();
        if rows.len() > 1 {
            rows.push(vec![
                text("All, each with this power, at the worst phases"),
                (SQUARE * flow.all).into(),
            ]);
            rows.push(vec![
                text("This power once, shared out in the worst way"),
                (SQUARE * flow.shared).into(),
            ]);
        }
        out = out.table("antenna_skin", rows).say(
            Weight::Note,
            format!(
                "Power through the skin is the mean over {:.0} cm2 of it, the largest anywhere.",
                0.01 * SKIN
            ),
        );
    }
    emitted(out, r, s, limit)
}

pub(in crate::forms) const TEXT: &[(&str, &str, &str)] = &[
    ("f_ana_wave_tissue", "Power by mass, as in tissue", ""),
    ("ana_wave_tissue_none", "not asked for", ""),
    ("ana_wave_tissue_one", "mean over cubes of 1 g", ""),
    ("ana_wave_tissue_ten", "mean over cubes of 10 g", ""),
    ("ana_wave_by_mass", "Largest mean power by mass, W/kg", ""),
    ("f_ana_wave_tissue_table", "Power by mass", ""),
    ("ana_col_wave_tissue_of", "Of", ""),
    ("ana_col_wave_tissue_body", "Strongest in", ""),
    ("ana_col_wave_tissue_peak", "At one place, W/kg", ""),
    ("ana_col_wave_tissue_mean", "Largest mean, W/kg", ""),
    ("ana_col_wave_x", "X", ""),
    ("ana_col_wave_y", "Y", ""),
    ("ana_col_wave_z", "Z", ""),
    (
        "f_ana_antenna_cone",
        "Where it seems to stand, seen within (0: not asked)",
        "",
    ),
    ("f_ana_antenna_near", "Field near it", ""),
    ("ana_antenna_near_none", "not asked for", ""),
    ("ana_antenna_near_line", "along a line", ""),
    ("ana_antenna_near_plane", "on a square", ""),
    ("ana_antenna_near_ball", "on a ball", ""),
    ("f_ana_antenna_near_axis", "Along, or square to", ""),
    ("ana_antenna_near_x", "X", ""),
    ("ana_antenna_near_y", "Y", ""),
    ("ana_antenna_near_z", "Z", ""),
    (
        "f_ana_antenna_near_from",
        "From the middle of the antenna",
        "",
    ),
    ("f_ana_antenna_near_size", "Length", ""),
    ("f_ana_antenna_near_count", "Places along it", ""),
    (
        "f_ana_antenna_emission",
        "What it sends at a distance: frequencies (0: not asked)",
        "",
    ),
    ("f_ana_antenna_emission_distance", "Distance", ""),
    ("f_ana_antenna_ground", "Around it", ""),
    ("ana_antenna_ground_free", "nothing", ""),
    (
        "ana_antenna_ground_below",
        "ground that throws the wave back, both added",
        "",
    ),
    ("f_ana_antenna_signal", "Driven by", ""),
    (
        "ana_antenna_signal_power",
        "the same power at every frequency",
        "",
    ),
    ("ana_antenna_signal_pulses", "pulses of a voltage", ""),
    ("f_ana_antenna_pulse_height", "Height of a pulse", ""),
    ("f_ana_antenna_pulse_repeats", "Pulses in a second", ""),
    ("f_ana_antenna_pulse_wide", "Width of a pulse, ns", ""),
    ("f_ana_antenna_pulse_rise", "Time to rise, ns", ""),
    ("f_ana_antenna_limited", "Hold it against a limit", ""),
    ("f_ana_antenna_limit", "Limit", ""),
    ("ana_axis_megahertz", "Frequency (MHz)", ""),
    ("ana_axis_field_level", "Field, dB over 1 \u{b5}V/m", ""),
    ("ana_antenna_margin", "Below the limit by, dB", ""),
    (
        "f_ana_antenna_centre",
        "Where the waves seem to come from",
        "",
    ),
    ("ana_col_antenna_rest", "Phase that is left", ""),
    ("f_ana_antenna_near_table", "Field near it", ""),
    (
        "ana_col_antenna_near_electric",
        "Electric field, largest, V/m",
        "",
    ),
    (
        "ana_col_antenna_near_magnetic",
        "Magnetic field, largest, A/m",
        "",
    ),
    ("ana_col_antenna_near_flow", "Power flow", ""),
    ("ana_col_antenna_near_from", "From the middle", ""),
    (
        "f_ana_antenna_near_line",
        "Electric field along the line",
        "",
    ),
    ("f_ana_antenna_skin", "Power through the skin of tissue", ""),
    ("ana_col_antenna_skin_flow", "Largest mean", ""),
    (
        "f_ana_antenna_emission_chart",
        "Field at the distance over the frequency",
        "",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, ANTENNA};

    #[test]
    fn nothing_is_asked_for_until_it_is() {
        let usual = Filled::usual(&ANTENNA);
        let mut own = AntennaWanted::default();
        asked(&usual.settings, &mut own);
        assert_eq!(own, AntennaWanted::default());
        let all = usual.with("near", 2.0).unwrap();
        let all = all.with("near_axis", 2.0).unwrap();
        let all = all.with("emission", 5.0).unwrap().with("signal", 1.0);
        let all = all.unwrap().with("tissue", 2.0).unwrap();
        asked(&all.settings, &mut own);
        assert_eq!(own.tissue, Some(0.01));
        let Some(Near::Plane { axis, half, .. }) = own.near else {
            panic!("a square");
        };
        assert_eq!((axis, half), (2, 250.0));
        let Some(EmissionAsked {
            signal: Signal::Pulses { repeats, wide, .. },
            ..
        }) = own.emission
        else {
            panic!("pulses");
        };
        assert!((repeats - 1e8).abs() < 1.0 && (wide - 5e-9).abs() < 1e-18);
    }

    #[test]
    fn a_limit_is_straight_over_the_logarithm() {
        let limit = [[30.0, 40.0], [230.0, 40.0], [230.0, 47.0], [2300.0, 57.0]];
        assert_eq!(limit_at(&limit, 100.0), Some(40.0));
        assert_eq!(limit_at(&limit, 230.0), Some(40.0));
        let middle = limit_at(&limit, 230.0 * 10f64.sqrt()).unwrap();
        assert!((middle - 52.0).abs() < 1e-9);
        assert_eq!(limit_at(&limit, 10.0), None);
        let r = PortsResult {
            // 200 µV/m are 46 dB.
            emission: vec![[1e8, 1e-4], [2e8, 2e-4]],
            ..PortsResult::default()
        };
        let s = Filled::usual(&ANTENNA).settings;
        let v = emitted(FormValues::of(&ANTENNA), &r, &s, &limit);
        assert!(v.fits(&ANTENNA));
        assert_eq!(v.said[0].weight, Weight::Critical);
        assert!(
            v.said[0].text.contains("6.0 dB above"),
            "{}",
            v.said[0].text
        );
    }
}
