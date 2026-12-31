// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the result says of the forces on the stator, of a rotor off the
//! middle, of the switches of the supply and of a slant.

use super::asked::Asked;
use super::outcome::percent;
use crate::analysis::{FormCell, FormValues, Weight};
use kangal_analysis::machine::{MachineResult, Trembling};
use std::f64::consts::TAU;

/// mH in a H.
const MILLI: f64 = 1e3;
/// Rows of the waves of force, and waves over time told of each tooth.
const PUSHES: usize = 24;
const OF_TOOTH: usize = 6;

/// The waves of a row of values over half a period of the currents: size and
/// phase of `size cos(2 k ωt - phase)`, the mean first.
fn over_time(values: &[f64]) -> Vec<[f64; 2]> {
    let n = values.len();
    let wave = |k: usize| {
        let mut sum = [0.0; 2];
        for (j, v) in values.iter().enumerate() {
            let (s, c) = (TAU * (k * j % n) as f64 / n as f64).sin_cos();
            sum[0] += v * c / n as f64;
            sum[1] += v * s / n as f64;
        }
        match k {
            0 => [sum[0], 0.0],
            _ => [2.0 * sum[0].hypot(sum[1]), sum[1].atan2(sum[0])],
        }
    };
    (0..n.div_ceil(2).min(OF_TOOTH + 1)).map(wave).collect()
}

fn forces(mut out: FormValues, r: &MachineResult, asked: &Asked) -> FormValues {
    let own = &r.forces;
    let hertz = 2.0 * asked.case.asked.pairs as f64 * asked.case.speed / 60.0;
    let rows = own.pushes.iter().take(PUSHES).map(|p| {
        [f64::from(p.order), p.wave as f64 * hertz, p.size]
            .map(FormCell::from)
            .to_vec()
    });
    let rows: Vec<Vec<FormCell>> = rows.collect();
    if !rows.is_empty() {
        out = out.table("pushes", rows);
    }
    let mut rows = Vec::new();
    for tooth in 0..own.teeth.first().map_or(0, Vec::len) {
        let of = |k: usize| -> Vec<f64> { own.teeth.iter().map(|t| t[tooth][k]).collect() };
        let [away, aside, tilt] = [0, 1, 2].map(|k| over_time(&of(k)));
        for (k, ((o, a), t)) in away.iter().zip(&aside).zip(&tilt).enumerate() {
            let row = [
                (tooth + 1) as f64,
                k as f64 * hertz,
                o[0],
                o[1],
                a[0],
                a[1],
                // N m
                1e-3 * t[0],
                t[1],
            ];
            rows.push(row.map(FormCell::from).to_vec());
        }
    }
    if r.slots > 0 && !rows.is_empty() {
        out = out.table("teeth", rows);
    }
    let off = asked.case.aside;
    let Some(pulled) = r.pulled else {
        if off > 0.0 {
            return out.say(
                Weight::Note,
                "With one pair of poles the pull of a rotor off the middle hangs on the way the \
                 flux takes back through the shaft: it is not told.",
            );
        }
        return out;
    };
    out = out.number("pulled", pulled).say(
        Weight::Note,
        format!(
            "A rotor {off:.3} mm off the middle is pulled further aside by at most {pulled:.1} \
             N: on its shaft that is a spring of {:.1} N/mm. Slots, full iron, the depth of the \
             magnets and windings side by side make it less.",
            -pulled / off
        ),
    );
    if off > 0.3 * r.gap {
        out = out.say(
            Weight::Warning,
            "The rotor stands further off than 0.3 of the gap: the pull grows faster than told.",
        );
    }
    out
}

fn switched(out: FormValues, own: &Trembling, r: &MachineResult) -> FormValues {
    let heat = 3.0 * r.resistance.unwrap_or(0.0) * own.current * own.current;
    out.number("switched_current", own.current)
        .number("switched_heat", heat)
        .number("switched_torque", own.torque)
        .chart("switched", vec![("phase A".to_owned(), own.course.clone())])
        .say(
            Weight::Note,
            format!(
                "The switches make {} triangles in a period and use {:.0} % of the supply. Their \
                 heat is that of the resistance alone, beside the heat told above: at their \
                 frequency currents crowd in thick wires, and iron and magnets warm too.",
                own.triangles,
                percent(own.drive)
            ),
        )
}

pub(super) fn told(mut out: FormValues, r: &MachineResult, asked: &Asked) -> FormValues {
    out = forces(out, r, asked);
    if let Some(ends) = r.ends {
        out = out.number("ends", MILLI * ends);
    }
    if let Some(own) = &r.trembling {
        out = switched(out, own, r);
    }
    let slant = asked.case.slant;
    let over = slant.angle.abs() * r.slots as f64 / TAU;
    // As many slices as slots leave a wave of the slots whole.
    if slant.angle != 0.0 && (slant.slices as f64) < over + 1.0 {
        out = out.say(
            Weight::Warning,
            format!(
                "{} slices leave the ripple of the slots in the torque with current: the slant \
                 goes over {over:.1} slots and needs more of them.",
                slant.slices
            ),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_waves_of_a_tooth_come_back() {
        let of = |j: i32| 5.0 + 2.0 * (TAU * 3.0 * f64::from(j) / 24.0 - 0.7).cos();
        let all = over_time(&(0..24).map(of).collect::<Vec<f64>>());
        assert_eq!(all.len(), OF_TOOTH + 1);
        assert!((all[0][0] - 5.0).abs() < 1e-12 && all[1][0] < 1e-12);
        assert!((all[3][0] - 2.0).abs() < 1e-12 && (all[3][1] - 0.7).abs() < 1e-12);
    }
}
