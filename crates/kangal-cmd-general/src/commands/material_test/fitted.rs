// SPDX-License-Identifier: AGPL-3.0-or-later
//! The law through the tests, and what the window shows of it.

use super::table::Measured;
use super::{Kind, Wishes};
use crate::command::{Axis, Cell, Chart, Series, Sheet, SheetRow};
use kangal_calibrate::{
    creep, cycles, metal, relaxation, rubber, shifted, CalibrationError, Fit, StrainAs, Test,
};
use kangal_matdata::{CreepRateAt, TemperatureUnit, Unit};

pub(super) enum Law {
    Metal(metal::Metal),
    Rubber(rubber::Rubber),
    Relaxation(relaxation::Series),
    /// The same over temperature.
    Shifted(shifted::Shifted),
    Creep(CreepRateAt),
    Loops(cycles::Loops),
}

#[derive(Default)]
pub(super) struct Fitted {
    pub law: Option<Law>,
    pub chart: Chart,
    /// How far it is off, one line.
    pub off: String,
    /// What has to be known of it, or why there is none.
    pub notes: String,
}

pub(super) fn fit(kind: Kind, tests: &[Measured], wishes: &Wishes) -> Fitted {
    // An empty table is one still to be filled, no mistake.
    let filled: Vec<&Measured> = tests.iter().filter(|t| !t.points.is_empty()).collect();
    if filled.is_empty() {
        return Fitted {
            notes: "Type, paste or open the points of a test.".into(),
            ..Fitted::default()
        };
    }
    let found = match kind {
        Kind::Metal => of_metal(filled[0], wishes),
        Kind::Rubber => of_rubber(&filled, wishes),
        Kind::Relaxation => of_relaxation(&filled),
        Kind::Cycles => of_cycles(filled[0]),
        Kind::Creep => of_creep(&filled, wishes),
    };
    found.unwrap_or_else(|why| Fitted {
        notes: why.to_string(),
        ..Fitted::default()
    })
}

fn read(t: &Measured) -> Result<Test, CalibrationError> {
    Test::read(&t.name, &t.points, &t.how)
}

fn shown<L>(fit: Fit<L>, axes: [&str; 2], logarithmic: bool, law: fn(L) -> Law) -> Fitted {
    let axis = |title: &str, logarithmic| Axis {
        title: title.into(),
        logarithmic,
    };
    let measured = fit.measured.into_iter().map(|c| (c, "measured"));
    let computed = fit.computed.into_iter().map(|c| (c, "law"));
    let series = measured.chain(computed).map(|(c, what)| Series {
        name: format!("{}, {what}", c.name),
        // A logarithmic axis has no zero.
        points: (c.points.into_iter())
            .filter(|p| !logarithmic || p[0] > 0.0)
            .collect(),
    });
    Fitted {
        chart: Chart {
            x: axis(axes[0], logarithmic),
            y: axis(axes[1], false),
            series: series.collect(),
        },
        off: format!(
            "{:.1} % in the mean, {:.1} % at the worst point, of the largest measured value",
            100.0 * fit.mean_off,
            100.0 * fit.most_off
        ),
        notes: fit.notes.join("\n"),
        law: Some(law(fit.law)),
    }
}

fn of_metal(t: &Measured, wishes: &Wishes) -> Result<Fitted, CalibrationError> {
    let young = (wishes.young > 0.0).then_some(wishes.young);
    let form = metal::Form::ALL[wishes.metal.min(metal::Form::ALL.len() - 1)];
    let found = metal::fit(&read(t)?, form, young, wishes.up_to)?;
    let axes = ["Plastic strain", "True stress, MPa"];
    Ok(shown(found, axes, false, Law::Metal))
}

fn of_rubber(tests: &[&Measured], wishes: &Wishes) -> Result<Fitted, CalibrationError> {
    let tests: Vec<Test> = tests.iter().map(|t| read(t)).collect::<Result<_, _>>()?;
    let found = rubber::fit(&tests, rubber::Form::ALL[wishes.rubber.min(6)])?;
    let axes = ["Strain", "Stress over the first area, MPa"];
    Ok(shown(found, axes, false, Law::Rubber))
}

/// The part of a strain that `v` stands for in the table.
fn part_of(t: &Measured) -> f64 {
    match t.how.strain {
        StrainAs::Percent => 0.01,
        _ => 1.0,
    }
}

/// One test is one series; tests at several temperatures are moved onto one.
fn of_relaxation(tests: &[&Measured]) -> Result<Fitted, CalibrationError> {
    let points = |t: &Measured| -> Vec<[f64; 2]> {
        let point = |p: &[f64; 2]| [t.time.to_interface(p[0]), t.how.unit.to_interface(p[1])];
        t.points.iter().map(point).collect()
    };
    let axes = ["Time, s", "Stress, MPa"];
    if let [t] = tests {
        let found = relaxation::fit(&points(t), &t.name)?;
        return Ok(shown(found, axes, true, Law::Relaxation));
    }
    let held = |t: &&Measured| shifted::Held {
        name: t.name.clone(),
        kelvin: TemperatureUnit::Celsius.to_kelvin(t.celsius),
        points: points(t),
    };
    let tests: Vec<shifted::Held> = tests.iter().map(held).collect();
    Ok(shown(shifted::fit(&tests)?, axes, true, Law::Shifted))
}

fn of_cycles(t: &Measured) -> Result<Fitted, CalibrationError> {
    let point = |p: &[f64; 2]| [part_of(t) * p[0], t.how.unit.to_interface(p[1])];
    let points: Vec<[f64; 2]> = t.points.iter().map(point).collect();
    let axes = [
        "Half the swing of plastic strain",
        "Half the swing of stress, MPa",
    ];
    Ok(shown(
        cycles::fit(&points, &t.name)?,
        axes,
        false,
        Law::Loops,
    ))
}

/// `(name, value, unit)` of a series.
fn series_rows(s: &relaxation::Series) -> Vec<(String, f64, &'static str)> {
    let mut out = vec![("Stress at once".to_owned(), s.at_once, "MPa")];
    for (k, [share, time]) in s.branches.iter().enumerate() {
        out.push((format!("Share {}", k + 1), *share, ""));
        out.push((format!("Time {}", k + 1), *time, "s"));
    }
    let whole: f64 = s.branches.iter().map(|b| b[0]).sum();
    out.push(("Share that stays".into(), 1.0 - whole, ""));
    out
}

fn of_creep(tests: &[&Measured], wishes: &Wishes) -> Result<Fitted, CalibrationError> {
    let hours = |t: &Measured, v: f64| t.time.to_interface(v) / Unit::Hour.to_interface(1.0);
    let test = |t: &&Measured| creep::Test {
        name: t.name.clone(),
        stress: t.level,
        kelvin: TemperatureUnit::Celsius.to_kelvin(t.celsius),
        points: (t.points.iter())
            .map(|p| [hours(t, p[0]), part_of(t) * p[1]])
            .collect(),
    };
    let tests: Vec<creep::Test> = tests.iter().map(test).collect();
    let activation = (wishes.activation > 0.0).then_some(1e3 * wishes.activation);
    let found = creep::fit(&tests, activation)?;
    Ok(shown(found, ["Time, h", "Creep strain"], false, Law::Creep))
}

fn celsius(kelvin: f64) -> f64 {
    TemperatureUnit::Celsius.of_kelvin(kelvin)
}

/// Five figures.
fn figures(v: f64) -> String {
    match v == 0.0 || (0.001..1e6).contains(&v.abs()) {
        true => {
            let after = (4 - v.abs().max(1e-9).log10().floor() as i32).clamp(0, 8) as usize;
            let text = format!("{v:.after$}");
            match text.contains('.') {
                true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
                false => text,
            }
        }
        false => format!("{v:.4e}"),
    }
}

impl Law {
    /// `(name, value, unit)` of everything the law says.
    fn constants(&self) -> Vec<(String, f64, &'static str)> {
        let row = |name: &str, v: f64, unit| (name.to_owned(), v, unit);
        match self {
            Law::Metal(m) => {
                let mut out = vec![
                    row("Young's modulus", m.young, "MPa"),
                    row("0.2 % proof stress", m.proof, "MPa"),
                    row("Strength", m.strength, "MPa"),
                    row("Plastic strain up to necking", m.even, ""),
                ];
                let names = match m.form {
                    metal::Form::Best | metal::Form::Points => return out,
                    metal::Form::Voce => [("s0", "MPa"), ("q", "MPa"), ("b", "")],
                    metal::Form::Swift => [("k", "MPa"), ("e0", ""), ("n", "")],
                    metal::Form::Ludwik => [("s0", "MPa"), ("k", "MPa"), ("n", "")],
                };
                let own = names.iter().zip(m.constants);
                out.extend(own.map(|((name, unit), v)| row(name, v, *unit)));
                out
            }
            Law::Rubber(r) => {
                let c = &r.constants;
                let mut out = vec![row("Shear modulus", c.shear(), "MPa")];
                let plain = [
                    ("C10", c.c10),
                    ("C01", c.c01),
                    ("C20", c.c20),
                    ("C30", c.c30),
                ];
                let given = plain.into_iter().filter(|p| p.1 != 0.0);
                out.extend(given.map(|(name, v)| row(name, v, "MPa")));
                for (k, [m, a]) in c.ogden.iter().enumerate() {
                    out.push((format!("m{}", k + 1), *m, "MPa"));
                    out.push((format!("a{}", k + 1), *a, ""));
                }
                out
            }
            Law::Relaxation(s) => series_rows(s),
            Law::Shifted(s) => {
                let mut out = series_rows(&s.series);
                out.push(row("Temperature of the times", celsius(s.from), "\u{b0}C"));
                match s.shift {
                    shifted::Shift::Wlf { c1, c2 } => {
                        out.push(row("C1", c1, ""));
                        out.push(row("C2", c2, "K"));
                    }
                    shifted::Shift::Energy(energy) => {
                        out.push(row("Activation energy", 1e-3 * energy, "kJ/mol"));
                    }
                }
                let lg = |m: &[f64; 2]| {
                    let name = format!("lg a at {:.0} \u{b0}C", celsius(m[0]));
                    (name, m[1], "")
                };
                out.extend(s.moved.iter().skip(1).map(lg));
                out
            }
            Law::Loops(l) => {
                let mut out = vec![row("First yield stress", l.first, "MPa")];
                for (k, [stiffness, forgets]) in l.middles.iter().enumerate() {
                    out.push((format!("Part {}, stiffness", k + 1), *stiffness, "MPa"));
                    out.push((format!("Part {}, forgetting", k + 1), *forgets, ""));
                }
                out
            }
            Law::Creep(c) => vec![
                row("ln A (MPa, h)", c.log_factor, ""),
                row("Stress exponent n", c.stress_exponent, ""),
                row("Time exponent p", c.time_exponent, ""),
                row("Activation energy", 1e-3 * c.activation, "kJ/mol"),
            ],
        }
    }

    pub fn sheet(&self) -> Sheet {
        let line = |[a, b, c]: [String; 3]| SheetRow::of([a, b, c].map(Cell::text).into());
        let mut rows: Vec<SheetRow> = (self.constants().into_iter())
            .map(|(name, v, unit)| line([name, figures(v), unit.into()]))
            .collect();
        if let Law::Rubber(r) = self {
            rows.push(SheetRow::heading("Stable for strains"));
            rows.extend(r.stable.iter().map(|(mode, [from, to])| {
                let between = format!("{from:.2} to {to:.2}");
                line([mode.label().into(), between, String::new()])
            }));
        }
        Sheet {
            columns: ["Constant", "Value", "Unit"].map(String::from).into(),
            rows,
        }
    }

    /// The name of the law, for the note beside its values.
    pub fn name(&self) -> &'static str {
        match self {
            Law::Metal(m) => m.form.label(),
            Law::Rubber(r) => r.form.label(),
            Law::Relaxation(_) => "Sum of shares that die away",
            Law::Shifted(_) => "Sum of shares that die away, over temperature",
            Law::Creep(_) => "Norton and Bailey",
            Law::Loops(_) => "Yield that drifts, from settled loops",
        }
    }
}
