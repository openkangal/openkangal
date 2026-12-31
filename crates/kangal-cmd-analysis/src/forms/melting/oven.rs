// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part of powder in an oven: how dense it gets, how it shrinks and sags.

use super::{refuse, ZERO};
use crate::analysis::{FormValues, Settings, Weight, MELTING};
use crate::material::Material;
use kangal_additive::formula::{Densified, Green, Span};
use kangal_analysis::AnalysisError;

/// kJ/mol over this and K is an exponent.
const GAS: f64 = 8.314_462_618e-3;
const GRAVITY: f64 = 9.806_65;
const HOUR: f64 = 3600.0;
/// Two rows of a table at one time are this far apart, s.
const JUMP: f64 = 1e-3;
/// Moments of the curves.
const KEPT: usize = 120;
/// A sag of more than this part of the height is no small one.
const SMALL: f64 = 0.5;
/// Percent: denser than this its pores are closed.
const CLOSED: f64 = 92.0;

/// Seconds and K.
fn course(s: &Settings, table: &[[f64; 2]]) -> Vec<[f64; 2]> {
    if s.chosen("course") != "table" {
        let warm = s.get("warmth");
        return vec![[0.0, warm], [s.get("hold"), warm]];
    }
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(table.len());
    for [hours, celsius] in table {
        let least = out.last().map_or(f64::MIN, |p| p[0] + JUMP);
        out.push([(hours * HOUR).max(least), celsius + ZERO]);
    }
    out
}

pub(super) fn of(
    s: &Settings,
    table: &[[f64; 2]],
    m: &Material,
) -> Result<FormValues, AnalysisError> {
    let course = course(s, table);
    let at = s.get("measured_at");
    // How much sooner things go at `t` than where they were measured.
    let sooner = |energy: f64, t: f64| (energy / GAS * (1.0 / at - 1.0 / t)).exp();
    let (eta, energy) = (s.get("viscosity"), s.get("energy"));
    let viscosity = |t: f64| eta * t / at / sooner(energy, t);
    let (coarsens, by) = (s.get("coarsens"), s.get("coarsens_energy"));
    // µm³ in mm³.
    let grows = |t: f64| 1e-9 * coarsens * sooner(by, t);
    let span = (s.get("span") > 0.0).then(|| Span {
        length: s.get("span"),
        height: s.get("height"),
        weight: m.density_per_mm3() * GRAVITY,
    });
    let green = Green {
        solid: 0.01 * s.get("solid"),
        course: &course,
        viscosity: &viscosity,
        // N/m in N/mm.
        surface: 1e-3 * s.get("surface"),
        // µm in mm.
        grain: 1e-3 * s.get("grain"),
        grows: &grows,
        pull: s.get("pull"),
        span,
    };
    let all = green.densified(KEPT).ok_or_else(|| {
        refuse(
            "the course of the oven cannot be followed: check the viscosity, the temperature it \
             was measured at and the times",
        )
    })?;
    let [first, .., last] = &all[..] else {
        return Err(refuse("the course of the oven has no length"));
    };
    let line = |of: &dyn Fn(&Densified) -> f64| -> Vec<[f64; 2]> {
        all.iter().map(|d| [d.time - first.time, of(d)]).collect()
    };
    let one = |name: &str, points| vec![(name.to_owned(), points)];
    let length = last.length();
    let mut values = FormValues::of(&MELTING)
        .number("solid", 100.0 * last.solid)
        .number("shrinks", 100.0 * (1.0 - length))
        .number("oversize", 100.0 / length)
        .number("held", green.held())
        .chart("solid", one("Solid", line(&|d| 100.0 * d.solid)))
        .chart("warmth", one("Oven", line(&|d| d.warmth)));
    if span.is_some() {
        values = values
            .number("sag", last.sag)
            .chart("sag", one("Middle of the span", line(&|d| d.sag)));
    }
    Ok(said(values, s, last))
}

fn said(mut values: FormValues, s: &Settings, last: &Densified) -> FormValues {
    let solid = 100.0 * last.solid;
    let length = last.length();
    let is_free = s.get("pull") == 0.0;
    values = values.say(
        Weight::Note,
        format!(
            "It comes out {solid:.1} % solid and {:.2} % shorter{}: print it {:.2} % as large as \
             wanted.",
            100.0 * (1.0 - length),
            if is_free { "" } else { " across the pull" },
            100.0 / length
        ),
    );
    if solid > CLOSED {
        values = values.say(
            Weight::Note,
            "The law holds while the pores are open: what gas is shut in them, and grains that \
             run ahead, keep the last few per cent from closing.",
        );
    }
    if s.get("span") > 0.0 && last.sag > SMALL * s.get("height") {
        values = values.say(
            Weight::Warning,
            format!(
                "The span sinks by {:.2} mm, which is no longer small beside its height: it needs \
                 a support. The number is too large for such a sag.",
                last.sag
            ),
        );
    }
    if s.get("energy") == 0.0 {
        values = values.say(
            Weight::Warning,
            "The viscosity hardly changes with the temperature, as no activation energy is given: \
             the result holds only where it was measured.",
        );
    }
    values.say(
        Weight::Note,
        "Viscosity, energy and growth of the grains belong to one powder and one gas: measure \
         them on a rod in the oven. What the part loses when its binder burns out has to be \
         taken off before. Drag over the base is left out: a part held at its length is pulled \
         by the stress told here.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    fn oven(set: &[(&str, f64)]) -> Settings {
        let usual = Filled::usual(&MELTING).with("what", 3.0).unwrap();
        let all = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        all.settings
    }

    #[test]
    fn a_table_of_the_oven_becomes_seconds_and_kelvin() {
        let own = course(
            &oven(&[("course", 1.0)]),
            &[[0.0, 20.0], [1.0, 20.0], [1.0, 1000.0]],
        );
        assert_eq!(own[1], [3600.0, 293.15]);
        assert!(own[2][0] > 3600.0 && own[2][1] == 1273.15);
        let held = course(&oven(&[]), &[]);
        assert_eq!(held.len(), 2);
    }

    /// The usual values are those of the known answer.
    #[test]
    fn it_shrinks_as_known() {
        let m = crate::material::builtin("Steel").unwrap();
        let v = of(&oven(&[]), &[], &m).unwrap();
        assert!((v.numbers["solid"][0] - 79.852_515_3).abs() < 1e-4);
        assert!((v.numbers["shrinks"][0] - 9.088_068_8).abs() < 1e-4);
        assert!((v.numbers["held"][0] - 0.587_829).abs() < 1e-5);
        assert!(!v.numbers.contains_key("sag"));
        assert!(v.fits(&MELTING));
    }
}
