// SPDX-License-Identifier: AGPL-3.0-or-later
//! What insulators let through and lose, as tables and in words
//! (docs/design/electro.md, "Insulators that leak").

use super::super::room::{cell, text};
use crate::analysis::{FormCell, FormValues, Weight};
use kangal_analysis::electro::{ElectricCase, ElectricResult, LeakResult, MadeOf, Stands};

/// More than this part between the heat and what is put in is reported.
const GOOD: f64 = 1e-3;

/// `v` with three figures and the prefix that suits it: `3.20 pA`.
pub(super) fn with_prefix(v: f64, unit: &str) -> String {
    const PREFIXES: [(f64, &str); 11] = [
        (1e15, "P"),
        (1e12, "T"),
        (1e9, "G"),
        (1e6, "M"),
        (1e3, "k"),
        (1.0, ""),
        (1e-3, "m"),
        (1e-6, "u"),
        (1e-9, "n"),
        (1e-12, "p"),
        (1e-15, "f"),
    ];
    if v == 0.0 || !v.is_finite() {
        return format!("0 {unit}");
    }
    let fits = PREFIXES.iter().find(|(size, _)| v.abs() >= 0.9995 * size);
    let (size, prefix) = fits.copied().unwrap_or(PREFIXES[10]);
    let own = v / size;
    let decimals = match own.abs() {
        a if a >= 99.95 => 0,
        a if a >= 9.995 => 1,
        _ => 2,
    };
    format!("{own:.decimals$} {prefix}{unit}")
}

fn time(seconds: f64) -> String {
    match seconds {
        s if s < 1.0 => with_prefix(s, "s"),
        s if s < 120.0 => format!("{s:.0} s"),
        s if s < 7200.0 => format!("{:.0} min", s / 60.0),
        s if s < 172_800.0 => format!("{:.0} h", s / 3600.0),
        s => format!("{:.0} days", s / 86_400.0),
    }
}

/// So many times `ε ρ` until next to nothing changes: 1 % is left.
const SETTLED: f64 = 4.6;

/// Said of a field at once whose insulators will share the voltage in another
/// way once they have leaked: from what time on.
pub(super) fn settling(case: &ElectricCase) -> Option<String> {
    if case.stands != Stands::AtOnce {
        return None;
    }
    let insulators = case.bodies.iter().filter_map(|b| match &b.made_of {
        MadeOf::Insulator(i) => Some(i),
        MadeOf::Conductor => None,
    });
    let all: Vec<_> = insulators.collect();
    let least = all.iter().filter_map(|i| i.forgets()).reduce(f64::min)?;
    // One alone keeps its field when it fills the way between the electrodes.
    (all.len() > 1).then(|| {
        format!(
            "This is the field just after the voltages are switched on. A direct voltage that \
             stays parts in another way, as the insulators leak: the first charges have moved \
             after about {}. Choose a direct voltage that has settled to see that field.",
            time(least)
        )
    })
}

fn resistances(r: &ElectricResult, leak: &LeakResult) -> Vec<Vec<FormCell>> {
    let mut out = Vec::new();
    for (i, a) in r.electrodes.iter().enumerate() {
        for (j, b) in r.electrodes.iter().enumerate().skip(i + 1) {
            let own = -leak.admittance[i][j][0];
            let resists = (own > 0.0).then(|| with_prefix(1.0 / own, "ohm"));
            out.push(vec![
                text(&a.name),
                text(&b.name),
                resists.map_or_else(|| cell(None), FormCell::from),
            ]);
        }
    }
    out
}

/// The tables and numbers of the leak, and what it means.
pub(super) fn told(r: &ElectricResult, mut out: FormValues) -> FormValues {
    let Some(leak) = &r.leak else { return out };
    let currents = r.electrodes.iter().zip(&leak.currents);
    let currents = currents.map(|(e, (size, share))| {
        vec![
            text(&e.name),
            with_prefix(*size, "A").into(),
            (*share).into(),
        ]
    });
    let heat = r.of_bodies.iter().zip(&leak.losses);
    let heat = heat.filter(|(b, _)| b.strongest.is_some());
    let heat = heat.map(|(b, w)| vec![text(&b.name), with_prefix(*w, "W").into()]);
    out = out
        .number("loss", leak.loss)
        .table("leaks", resistances(r, leak))
        .table("leak_currents", currents.collect())
        .table("leak_heat", heat.collect());
    let is_swinging = !r.capacitance.is_empty();
    // Of two electrodes, what 1 V at the first drives into the second.
    let only = match leak.admittance.as_slice() {
        [_, second] => second.first(),
        _ => None,
    };
    if let Some(y) = only {
        let [re, im] = [-y[0], -y[1]];
        if re > 0.0 {
            out = out.number("leak_resistance", 1.0 / re);
        }
        if is_swinging && im > 0.0 {
            out = out.number("loss_tangent", re / im);
        }
    }
    let warm = with_prefix(leak.loss, "W");
    out = if is_swinging {
        let text = format!(
            "The insulators lose {warm}. Voltages, charges and currents are effective values, the \
             fields are those at the peak: what a strength measured with a voltage that alternates \
             is given for is the effective one, so this is on the safe side."
        );
        out.say(Weight::Note, text)
    } else {
        let slowest = leak.slowest.map(|s| time(SETTLED * s)).unwrap_or_default();
        let text = format!(
            "This is the field once the voltage has stood for {slowest} or longer; before, it goes \
             over from the one at once. It rests on the resistivities, which change tenfold with \
             some ten degrees, moisture and the field itself: try the lowest and the highest. The \
             insulators lose {warm}."
        );
        out.say(Weight::Note, text)
    };
    for name in &leak.level {
        let text = format!(
            "{name} leaks but touches no electrode: all of it has come to one voltage, as if it \
             were metal."
        );
        out = out.say(Weight::Note, text);
    }
    if leak.balance > GOOD {
        let text = format!(
            "The heat and what the electrodes put in differ by {:.1} %: the insulators conduct too \
             differently for these numbers to be trusted.",
            100.0 * leak.balance
        );
        out = out.say(Weight::Warning, text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_far_apart_are_told_with_a_prefix() {
        assert_eq!(with_prefix(3.2e-12, "A"), "3.20 pA");
        assert_eq!(with_prefix(-0.0152, "W"), "-15.2 mW");
        assert_eq!(with_prefix(999.7, "ohm"), "1.00 kohm");
        assert_eq!(with_prefix(2.5e17, "ohm"), "250 Pohm");
        assert_eq!(with_prefix(0.0, "W"), "0 W");
        assert_eq!(time(18_000.0), "5 h");
        assert_eq!(time(0.02), "20.0 ms");
    }
}
