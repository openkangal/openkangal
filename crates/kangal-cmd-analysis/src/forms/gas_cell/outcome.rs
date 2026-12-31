// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a cell gave, as the numbers, tables, curves and sentences of the study.

use super::super::room::text;
use super::{why, Found, PERCENT};
use crate::analysis::{FormCell, FormValues, Weight, GAS_CELL};
use kangal_analysis::AnalysisError;
use kangal_battery::gas_cell::{hydrogen, work_for_hydrogen, HYDROGEN, WATER, WHOLE};

/// Points of the curve, and how far it goes beyond the current of the case.
const POINTS: usize = 80;
const BEYOND: f64 = 2.0;
/// g in a kg, mg in a kg, and s in an hour and in a minute.
const G: f64 = 1e3;
const MG: f64 = 1e6;
const HOUR: f64 = 3600.0;
const MINUTE: f64 = 60.0;
/// Litres of a mol at 0 °C and 1 atm.
const LITRES: f64 = 22.414;
/// kg/mol
const OXYGEN: f64 = 31.998e-3;
const NITROGEN: f64 = 28.013e-3;

impl Found {
    fn voltage(&self, density: f64) -> Result<Option<f64>, AnalysisError> {
        let parts = self.cell.parts(&self.place, density).map_err(why)?;
        Ok(parts.map(|p| if self.gives { p.gives() } else { p.takes() }))
    }

    /// A/cm² and V.
    fn curve(&self) -> Result<Vec<[f64; 2]>, AnalysisError> {
        let mut end = BEYOND * self.density;
        if let Some(most) = self.cell.most {
            end = end.max(most);
        }
        let mut out = Vec::with_capacity(POINTS);
        for i in 1..=POINTS {
            // Closer together at the start, where it bends.
            let x = end * (i as f64 / POINTS as f64).powi(2);
            let own = self.voltage(x)?;
            out.extend(own.filter(|v| *v > 0.0).map(|v| [x, v]));
        }
        Ok(out)
    }

    /// Name, mol/s and kg/mol.
    fn gases(&self) -> Vec<(&'static str, f64, f64)> {
        let used = hydrogen(self.current, self.cells);
        if !self.gives {
            let made = self.makes * used;
            return vec![
                ("Water in", made, WATER),
                ("Hydrogen out", made, HYDROGEN),
                ("Oxygen out", 0.5 * made, OXYGEN),
            ];
        }
        let air = self.fed.air * 0.5 * used;
        let rest = air * (1.0 / self.place.oxygen - 1.0);
        vec![
            ("Hydrogen in", self.fed.hydrogen * used, HYDROGEN),
            ("Hydrogen used", used, HYDROGEN),
            ("Oxygen in", air, OXYGEN),
            ("Oxygen used", 0.5 * used, OXYGEN),
            ("Nitrogen through", rest, NITROGEN),
            ("Water made", used, WATER),
        ]
    }

    pub(super) fn values(&self) -> Result<FormValues, AnalysisError> {
        let parts = self.cell.parts(&self.place, self.density).map_err(why)?;
        let parts = parts.ok_or_else(|| {
            AnalysisError::Condition(format!(
                "{:.3} A/cm\u{b2} are more than the oxygen follows: take a larger cell or less \
                 current",
                self.density
            ))
        })?;
        let single = if self.gives {
            parts.gives()
        } else {
            parts.takes()
        };
        let each = self.along.as_ref().map_or(single, |a| a.voltage);
        if each <= 0.0 {
            return Err(AnalysisError::Condition(
                "the losses eat up all of the voltage: the cell cannot give this current"
                    .to_owned(),
            ));
        }
        let all = self.cells * each;
        let whole = self.cells * self.current;
        let heat = whole
            * if self.gives {
                WHOLE - each
            } else {
                each - WHOLE
            };
        let used = hydrogen(self.current, self.cells);
        let made = if self.gives { used } else { self.makes * used };
        let efficiency = match self.gives {
            // Of the hydrogen that is used; what is fed beyond it may come back.
            true => each / WHOLE,
            false => self.makes * WHOLE / each,
        };
        let sign = if self.gives { -1.0 } else { 1.0 };
        let mut rows = vec![("Without loss", parts.without_loss)];
        rows.push(("Slow side", sign * parts.slow));
        rows.push(("Membrane", sign * parts.membrane));
        rows.push(("Contacts", sign * parts.contact));
        if self.cell.most.is_some() {
            rows.push(("Supply of oxygen", sign * parts.supply));
        }
        rows.push(("A cell", single));
        if self.along.is_some() {
            rows.push(("A cell, with its channels", each));
        }
        let part = |(name, v): (&str, f64)| vec![text(name), FormCell::from(v)];
        let gas = |(name, mol, molar): (&str, f64, f64)| {
            let litres = mol * LITRES * MINUTE;
            vec![text(name), (MG * mol * molar).into(), litres.into()]
        };
        let curve = self.curve()?;
        let power = curve.iter().map(|[x, v]| [*x, x * v]).collect();
        let one = |name: &str, points: Vec<[f64; 2]>| vec![(name.to_owned(), points)];
        let mut out = FormValues::of(&GAS_CELL)
            .number("each", each)
            .number("all", all)
            .number("without_loss", parts.without_loss)
            .number("density", self.density)
            .number("power", all * self.current)
            .number("heat", heat)
            .number("efficiency", efficiency / PERCENT)
            .number("hydrogen", G * HOUR * made * HYDROGEN)
            .number("water", G * HOUR * made * WATER)
            .table("parts", rows.into_iter().map(part).collect())
            .table("gases", self.gases().into_iter().map(gas).collect())
            .chart("curve", one("A cell", curve))
            .chart("power", one("A cell", power));
        if !self.gives {
            out = out.number("work", work_for_hydrogen(each) / self.makes);
        }
        if let Some(a) = &self.along {
            let pieces = a.currents.len() as f64;
            let way = |(i, x): (usize, &f64)| [(i as f64 + 0.5) / pieces, *x];
            let largest = a.currents.iter().copied().fold(0.0, kangal_field::larger);
            out = out.number("uneven", largest / self.density).chart(
                "along",
                one(
                    "From the inlet on",
                    a.currents.iter().enumerate().map(way).collect(),
                ),
            );
        }
        for (weight, said) in self.said(each) {
            out = out.say(weight, said);
        }
        Ok(out)
    }

    fn said(&self, each: f64) -> Vec<(Weight, String)> {
        let mut out = Vec::new();
        let mut say = |weight, text: &str| out.push((weight, text.to_owned()));
        if self.gives && each < 0.5 {
            say(
                Weight::Warning,
                "Below half a volt more than two thirds of the hydrogen turn into heat, and a \
                 small change of the current changes much: such a cell is hard to run.",
            );
        }
        if !self.gives && each < WHOLE {
            say(
                Weight::Note,
                "It takes less voltage than all of the heat of the water: it cools, and heat has \
                 to be brought to it.",
            );
        }
        say(
            Weight::Note,
            match self.gives {
                true => {
                    "The platinum, the contacts and the largest current are fitted numbers: three \
                     of them fit nearly any one curve. Set them by curves measured at two \
                     pressures or two shares of oxygen."
                }
                false => {
                    "The current at rest and the part of the voltage that helps belong to one \
                     electrolyser: set them by its measured curve."
                }
            },
        );
        say(
            Weight::Note,
            "Not in it: the fast side with the hydrogen, a few millivolts; water that floods the \
             pores; ageing.",
        );
        if self.along.is_some() {
            say(
                Weight::Note,
                "Hydrogen and air run beside each other the same way. The table of losses is that \
                 of the inlet.",
            );
        }
        out
    }
}
