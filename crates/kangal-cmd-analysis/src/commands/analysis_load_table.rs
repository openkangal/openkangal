// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table of a load whose value changes over time, as rows of its dialog
//! and as a line of the report (docs/design/heat.md, "In the window").

use super::analysis_heat_values::{TABLE_OF, TABLE_OF_WAYS};
use super::analysis_values::choice;
use super::shaking::table::{typed, written};
use crate::analysis::{Item, Load, Restraint};
use crate::command::{Axis, Chart, Field, FieldValue, Series};
use crate::i18n::{tr, Lang};

const CHART: &str = "f_ana_load_chart";
/// Of a load in a blow, and of what a restraint moves its faces by.
const FACTOR: &str = "f_ana_table_factor";
const MOVED: &str = "f_ana_table_moved";

/// The text key of the table of `l`, which says what its numbers are; `None`
/// when it has none.
fn key_of(l: Load) -> Option<&'static str> {
    Some(match l {
        Load::Convection {
            film_over_time: true,
            ..
        } => "f_ana_table_film",
        Load::FixedTemperature(_)
        | Load::Convection { .. }
        | Load::StillAir { .. }
        | Load::Radiation { .. } => "f_ana_table_degrees",
        Load::HeatFlow(_) | Load::HeatSource(_) | Load::FrictionHeat(_) => "f_ana_table_power",
        Load::HeatFlux(_) => "f_ana_table_heat_flux",
        Load::Voltage(_) => "f_ana_table_volts",
        Load::Current { .. } => "f_ana_table_amps",
        l if l.scales_over_time() => FACTOR,
        _ => return None,
    })
}

/// Times, s, and values as the document keeps them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct LoadTable(Vec<[f64; 2]>);

impl LoadTable {
    pub(super) fn of<T>(item: &Item<T>) -> LoadTable {
        LoadTable(item.over_time.clone())
    }

    /// The table as it goes into the load `l`.
    pub(super) fn into_load(self, l: Load) -> Vec<[f64; 2]> {
        match key_of(l) {
            Some(_) => self.0,
            None => Vec::new(),
        }
    }

    /// Can `l` have it? Its values may have been typed for another one.
    pub(super) fn fits(&self, l: Load) -> bool {
        key_of(l).is_none() || l.takes_table(&self.0)
    }

    pub(super) fn push_rows(&self, l: Load, out: &mut Vec<Field>) {
        let Some(key) = key_of(l) else { return };
        if let Load::Convection { film_over_time, .. } = l {
            out.push(choice(TABLE_OF, TABLE_OF_WAYS, usize::from(film_over_time)));
        }
        let value = FieldValue::Edit;
        out.push(Field { key, value });
        if self.0.len() > 1 {
            let value = FieldValue::Chart;
            out.push(Field { key: CHART, value });
        }
    }

    /// The table of a restraint that moves its faces, in a blow.
    pub(super) fn push_moved(&self, r: Restraint, out: &mut Vec<Field>) {
        if matches!(r, Restraint::Directions { .. }) {
            let value = FieldValue::Edit;
            out.push(Field { key: MOVED, value });
        }
    }

    pub(super) fn into_restraint(self, r: Restraint) -> Vec<[f64; 2]> {
        match r {
            Restraint::Directions { .. } => self.0,
            _ => Vec::new(),
        }
    }

    pub(super) fn text_moved(&self, key: &str) -> Option<String> {
        (key == MOVED).then(|| written(&self.0))
    }

    pub(super) fn set_moved(
        &mut self,
        r: Restraint,
        key: &str,
        text: &str,
    ) -> Result<(), &'static str> {
        if key != MOVED {
            return Ok(());
        }
        let points = typed(text)?;
        if !r.takes_table(&points) {
            return Err("err_ana_table_values");
        }
        self.0 = points;
        Ok(())
    }

    pub(super) fn text(&self, l: Load, key: &str) -> Option<String> {
        (key_of(l) == Some(key)).then(|| written(&self.0))
    }

    /// The user typed `text` into row `key`, which may be another's.
    pub(super) fn set_text(&mut self, l: Load, key: &str, text: &str) -> Result<(), &'static str> {
        if key_of(l) != Some(key) {
            return Ok(());
        }
        let points = typed(text)?;
        if !l.takes_table(&points) {
            return Err("err_ana_table_values");
        }
        self.0 = points;
        Ok(())
    }

    pub(super) fn chart(&self, l: Load, lang: Lang) -> Chart {
        let axis = |key| Axis {
            title: tr(lang, key).to_owned(),
            logarithmic: false,
        };
        let mut points = self.0.clone();
        // It stays as it is from the last time on.
        if let Some(&[at, value]) = points.last() {
            points.push([at * 1.1, value]);
        }
        Chart {
            x: axis("ana_axis_time"),
            y: axis(key_of(l).unwrap_or(CHART)),
            series: vec![Series {
                name: String::new(),
                points,
            }],
        }
    }
}

/// The table of `item` in the report; empty without one.
pub(crate) fn said(item: &Item<Load>, lang: Lang) -> String {
    match key_of(item.what) {
        Some(key) if !item.over_time.is_empty() => {
            format!("; {}: {}", tr(lang, key), written(&item.over_time))
        }
        _ => String::new(),
    }
}

/// The same of a restraint that moves its faces.
pub(crate) fn said_moved(item: &Item<Restraint>, lang: Lang) -> String {
    match item.over_time.is_empty() {
        true => String::new(),
        false => format!("; {}: {}", tr(lang, MOVED), written(&item.over_time)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_is_typed_for_the_load_it_fits() {
        let l = Load::HeatFlow(5.0);
        let mut t = LoadTable::default();
        assert_eq!(
            t.set_text(l, "f_ana_table_power", "0 0; 10 40; 10 0"),
            Ok(())
        );
        assert_eq!(t.text(l, "f_ana_table_power").unwrap(), "0 0; 10 40; 10 0");
        // Times that fall, and a temperature that cannot be.
        assert!(t.set_text(l, "f_ana_table_power", "5 1; 2 1").is_err());
        let warm = Load::FixedTemperature(20.0);
        assert!(t.set_text(warm, "f_ana_table_degrees", "0 -300").is_err());
        assert_eq!(t.clone().into_load(l).len(), 3);
        // Of a load of strength it is a factor, which may turn its way.
        let push = Load::Pressure(2.0);
        assert!(t.set_text(push, FACTOR, "0 0; 0.001 1; 0.002 -1").is_ok());
        let moves = Restraint::Directions {
            axes: crate::analysis::SupportAxes::Part,
            values: [None, None, Some(1.0)],
        };
        assert!(t.set_moved(moves, MOVED, "0 0; 0.001 1").is_ok());
        assert!(t.set_moved(moves, MOVED, "0 0; 0 1").is_err());
        assert!(t.set_moved(Restraint::Clamp, MOVED, "0 0; 1 1").is_err());
    }
}
