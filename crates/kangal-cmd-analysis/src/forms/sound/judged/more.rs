// SPDX-License-Identifier: AGPL-3.0-or-later
//! The results of a Judged Sound study beside those of the ear: its spectrum,
//! the dose of a day, orders and power of a recording.

use super::recorded::Taken;
use super::POINTS;
use crate::analysis::{FormCell, FormValues, Line, Settings, Weight};
use kangal_sound::heard::{day_level, dose, Orders, Power, Spectrum};
use kangal_sound::levels::{of_power, of_pressure, IN_AIR};

/// The spectrum is drawn between these, Hz.
const DRAWN: [f64; 2] = [20.0, 20_000.0];
/// So many of the strongest orders are drawn.
const DRAWN_ORDERS: usize = 6;
/// Weaker lines only make the chart high, dB below the strongest.
const DEEP: f64 = 100.0;

/// Levels over the frequency, the highest line of each piece of the
/// logarithmic axis.
pub(super) fn spectrum(own: &Spectrum, s: &Settings) -> Vec<Line> {
    // Under Hann's window a tone has two thirds of its energy in its line,
    // and noise the energy of 1.5 lines, which the energies already count.
    let by = match s.chosen("lines") {
        "noise" => 1.0 / own.line,
        _ => 1.5,
    };
    let wide = (DRAWN[1] / DRAWN[0]).ln() / POINTS as f64;
    let mut points: Vec<[f64; 2]> = Vec::new();
    let mut last = None;
    for (k, energy) in own.energy.iter().enumerate() {
        let frequency = k as f64 * own.line;
        if !(DRAWN[0]..DRAWN[1]).contains(&frequency) || *energy <= 0.0 {
            continue;
        }
        let level = of_power(by * energy, IN_AIR * IN_AIR);
        let piece = ((frequency / DRAWN[0]).ln() / wide) as usize;
        match points.last_mut().filter(|_| last == Some(piece)) {
            Some(p) if p[1] >= level => {}
            Some(p) => *p = [frequency, level],
            None => points.push([frequency, level]),
        }
        last = Some(piece);
    }
    let most = points
        .iter()
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    points.iter_mut().for_each(|p| p[1] = p[1].max(most - DEEP));
    vec![(s.chosen("lines").to_owned(), points)]
}

/// What hours beside the sound do in a day.
pub(super) fn day(out: FormValues, level: f64, s: &Settings) -> FormValues {
    let hours = s.get("hours");
    if hours <= 0.0 {
        return out;
    }
    let (limit, step) = (s.get("day_limit"), s.get("day_step"));
    let part = dose(&[[hours, level]], limit, step);
    let out = out
        .number("dose", part)
        .number("day_level", day_level(part, limit, step));
    if part <= 100.0 {
        return out;
    }
    let allowed = hours * 100.0 / part;
    out.say(
        Weight::Warning,
        format!("Without protection only {allowed:.1} hours a day are allowed beside it."),
    )
}

pub(super) fn of_recording(
    mut out: FormValues,
    taken: &Taken,
    orders: Option<&Orders>,
    power: Option<&Power>,
) -> FormValues {
    if taken.is_overloaded() {
        let text = "The recorder was overloaded: several values in a row are the highest the \
                    file can hold. The true sound was louder.";
        out = out.say(Weight::Warning, text.to_owned());
    }
    if let Some(p) = power {
        out = out
            .number("power_level", p.level)
            .number("power_silent", p.silent)
            .number("power_walls", p.walls);
        if p.is_at_most {
            let text = "The machine is less than 6 dB louder than the room without it: its power \
                        is at most the one given.";
            out = out.say(Weight::Warning, text.to_owned());
        }
    }
    let Some(orders) = orders else { return out };
    let level = |peak: f64| of_pressure(peak.max(1e-3 * IN_AIR), IN_AIR);
    let mut lines: Vec<Line> = Vec::new();
    let mut rows = Vec::new();
    for order in orders.strongest(DRAWN_ORDERS) {
        let course = orders.over_speed(order).into_iter();
        let course: Vec<[f64; 2]> = course.map(|[n, peak]| [n, level(peak)]).collect();
        if let Some([speed, most]) = course.iter().max_by(|a, b| a[1].total_cmp(&b[1])) {
            rows.push([order, *most, *speed].map(FormCell::from).to_vec());
        }
        // The table has the highest of all of them.
        let every = course.len().div_ceil(POINTS).max(1);
        let drawn = course.into_iter().step_by(every).collect();
        lines.push((format!("order {order}"), drawn));
    }
    if orders.jumps > 0 {
        let text = format!(
            "The speed jumps {} times by more than 30 % from one mark to the next: the orders \
             leave these moments out.",
            orders.jumps
        );
        out = out.say(Weight::Warning, text);
    }
    out.table("orders", rows).chart("orders", lines)
}
