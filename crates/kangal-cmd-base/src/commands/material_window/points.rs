// SPDX-License-Identifier: AGPL-3.0-or-later
//! The page of tables and curves in the material window: the points of a
//! value over temperature or of a curve ([`super::curves`]), with a chart (docs/design/materials.md, "The window").

use super::curves::{add_ratio, celsius, ratios, CurveOf};
use super::values::{number_of, number_text, Subject};
use crate::command::{Axis, Cell, Chart, Field, FieldValue, Series, Sheet, SheetRow};
use kangal_matdata::curve::CurveAt;
use kangal_matdata::{
    csv, Data, Interpolation, Material, Outside, Quality, Slot, Table, TemperatureUnit, Unit, Value,
};

type Refused = Result<(), &'static str>;

pub(super) const SUBJECT_KEYS: &[&str] = &[
    "f_mat_density",
    "f_mat_young",
    "f_mat_poisson",
    "f_mat_yield",
    "matw_tensile",
    "f_mat_expansion",
    "matw_conductivity",
    "matw_heat_capacity",
    "matw_viscosity",
    "matw_emissivity",
    "matw_remanence",
    "matw_coercivity",
    "matw_sn",
    "matw_stress_strain",
    "matw_flux",
    "matw_flux_across",
    "matw_rupture",
    "matw_master",
];
/// What the Table row offers; a value along an axis is chosen in the sheet of
/// the values.
const SUBJECTS: [Subject; 18] = [
    Subject::Slot(Slot::Density),
    Subject::Slot(Slot::Young),
    Subject::Slot(Slot::Poisson),
    Subject::Slot(Slot::Yield),
    Subject::Slot(Slot::Tensile),
    Subject::Slot(Slot::Expansion),
    Subject::Slot(Slot::Conductivity),
    Subject::Slot(Slot::HeatCapacity),
    Subject::Slot(Slot::Viscosity),
    Subject::Slot(Slot::Emissivity),
    Subject::Slot(Slot::Remanence),
    Subject::Slot(Slot::Coercivity),
    Subject::Curve(CurveOf::Sn(0)),
    Subject::Curve(CurveOf::StressStrain),
    Subject::Curve(CurveOf::Flux),
    Subject::Curve(CurveOf::FluxAcross),
    Subject::Curve(CurveOf::Rupture),
    Subject::Curve(CurveOf::Master),
];

/// The temperature a first point gets.
pub(super) const FIRST_CELSIUS: f64 = 20.0;

/// One of a few settings of a table or curve: its row, its texts, the one
/// chosen.
pub(super) type Setting = (&'static str, &'static [&'static str], usize);

const OUTSIDE: [Outside; 3] = [Outside::Refuse, Outside::Hold, Outside::Extrapolate];
const BETWEEN: [Interpolation; 2] = [Interpolation::Linear, Interpolation::Step];

pub(super) fn index_of<T: PartialEq>(all: &[T], one: &T) -> usize {
    all.iter().position(|x| x == one).unwrap_or(0)
}

/// The state of the page.
pub(super) struct Points {
    pub subject: Subject,
    /// Which curve, of several at different temperatures.
    pub curve: usize,
    /// The point chosen.
    pub row: Option<usize>,
}

impl Default for Points {
    fn default() -> Self {
        Points {
            subject: Subject::Slot(Slot::Young),
            curve: 0,
            row: None,
        }
    }
}

impl Points {
    pub fn subject_index(&self) -> usize {
        // One along an axis has no row: none is shown as chosen.
        let found = SUBJECTS.iter().position(|s| *s == self.subject);
        found.unwrap_or(SUBJECTS.len())
    }

    pub fn choose(&mut self, index: usize) {
        if let Some(s) = SUBJECTS.get(index) {
            self.show(*s);
        }
    }

    pub fn show(&mut self, subject: Subject) {
        *self = Points {
            subject,
            ..Points::default()
        };
    }

    /// The points as they stand: temperature in °C and value, or those of the
    /// curve. A constant has none.
    pub fn points(&self, m: &Material) -> Vec<[f64; 2]> {
        match self.subject {
            Subject::Slot(s) => match m.slot(s).map(|v| &v.data) {
                Some(Data::Table(t)) => (t.kelvins().into_iter().zip(&t.values))
                    .map(|(k, v)| [celsius(k), *v])
                    .collect(),
                _ => Vec::new(),
            },
            Subject::Curve(c) => c.points(m, self.curve),
        }
    }

    pub fn unit(&self, m: &Material) -> Unit {
        match self.subject {
            Subject::Slot(s) => m.slot(s).map_or(s.usual_unit(), |v| v.unit),
            Subject::Curve(c) => c.unit(m),
        }
    }

    /// Writes `points` back, in rising order of the first number.
    pub fn write(&self, m: &mut Material, mut points: Vec<[f64; 2]>) -> Refused {
        points.sort_by(|a, b| a[0].total_cmp(&b[0]));
        if points.windows(2).any(|w| w[0][0] == w[1][0]) {
            return Err("err_matw_twice");
        }
        match self.subject {
            Subject::Slot(s) => write_table(m, s, &points),
            Subject::Curve(c) => {
                c.write(m, self.curve, points);
                Ok(())
            }
        }
    }

    /// The names of the two columns.
    fn columns(&self, m: &Material) -> [String; 2] {
        let unit = self.unit(m).text();
        let of = |name: &str| match unit {
            "1" => name.to_owned(),
            _ => format!("{name} ({unit})"),
        };
        match self.subject {
            Subject::Slot(s) => ["Temperature (\u{b0}C)".into(), of(s.label())],
            Subject::Curve(c) => {
                let names = c.columns();
                std::array::from_fn(|i| match i == c.unit_column() {
                    true => of(names[i]),
                    false => names[i].to_owned(),
                })
            }
        }
    }

    pub fn sheet(&self, m: &Material, edit: bool) -> Sheet {
        let cell = |v: f64| Cell::typed(number_text(v), edit);
        let row = |(i, p): (usize, [f64; 2])| {
            SheetRow::of(vec![
                Cell::text((i + 1).to_string()),
                cell(p[0]),
                cell(p[1]),
            ])
        };
        let [x, y] = self.columns(m);
        Sheet {
            columns: vec!["Point".into(), x, y],
            rows: self.points(m).into_iter().enumerate().map(row).collect(),
        }
    }

    pub fn set(&self, m: &mut Material, (row, column): (usize, usize), text: &str) -> Refused {
        let v = number_of(text)?;
        let mut points = self.points(m);
        let point = points.get_mut(row).ok_or("err_field_disabled")?;
        point[column.saturating_sub(1).min(1)] = v;
        self.write(m, points)
    }

    /// Rows pasted from a spreadsheet, or read from a file.
    pub fn paste(&self, m: &mut Material, text: &str) -> Refused {
        let points = csv::read_points(text).map_err(|_| "err_matw_rows")?;
        if points.is_empty() {
            return Err("err_matw_rows");
        }
        self.write(m, points)
    }

    pub fn text(&self, m: &Material) -> String {
        let columns = self.columns(m);
        csv::write_points([&columns[0], &columns[1]], &self.points(m))
    }

    /// A further point, behind the last one.
    pub fn add(&mut self, m: &mut Material) -> Refused {
        let mut points = self.points(m);
        let next = match (self.subject, points.last().copied()) {
            (Subject::Slot(_), Some([t, v])) => [t + 100.0, v],
            (Subject::Slot(s), None) => [FIRST_CELSIUS, constant_of(m, s)],
            (Subject::Curve(c), last) => c.next(last),
        };
        points.push(next);
        self.row = Some(points.len() - 1);
        self.write(m, points)
    }

    /// Takes the chosen point away, the last one when none is chosen. A value
    /// whose last point goes is not given any more.
    pub fn remove(&mut self, m: &mut Material) -> Refused {
        let mut points = self.points(m);
        let last = points.len().checked_sub(1).ok_or("err_matw_no_points")?;
        points.remove(self.row.take().unwrap_or(last).min(last));
        match self.subject {
            _ if !points.is_empty() => self.write(m, points),
            Subject::Slot(s) => {
                // A value the others cannot be without takes them along.
                if m.set_slot(s, None).is_err() {
                    m.clear(s.property());
                }
                Ok(())
            }
            Subject::Curve(c) if self.count(m) <= 1 => {
                c.clear(m);
                self.show(match c {
                    CurveOf::Sn(_) => Subject::Curve(CurveOf::Sn(0)),
                    c => Subject::Curve(c),
                });
                Ok(())
            }
            Subject::Curve(c) => {
                if let Some(all) = c.by_temperature_mut(m) {
                    all.remove(self.curve);
                }
                self.curve = 0;
                Ok(())
            }
        }
    }

    /// One value for every temperature: the one at room temperature, else the
    /// first of the table.
    pub fn make_constant(&self, m: &mut Material) -> Refused {
        let Subject::Slot(s) = self.subject else {
            return Err("err_matw_curve_constant");
        };
        let old = m.slot(s).cloned().ok_or("err_matw_no_points")?;
        let v = constant_of(m, s);
        let value = Value {
            data: Data::Constant(v),
            ..old
        };
        m.set_slot(s, Some(value)).map_err(|_| "err_matw_unit")
    }

    /// Another curve, at a temperature of its own.
    pub fn add_curve(&mut self, m: &mut Material) -> Refused {
        let all = self.by_temperature_mut(m)?;
        let kelvin = |c: f64| TemperatureUnit::Celsius.to_kelvin(c);
        let last = all.last().cloned().unwrap_or_else(|| CurveAt::any(&[]));
        let at = last.temperature.unwrap_or(kelvin(FIRST_CELSIUS));
        // The one there until now held at every temperature.
        if let Some(c) = all.last_mut() {
            c.temperature = Some(at);
        }
        all.push(CurveAt::at(at + 100.0, &last.points));
        self.curve = all.len() - 1;
        self.row = None;
        Ok(())
    }

    /// The curves by temperature of the subject, to change.
    fn by_temperature_mut<'a>(
        &self,
        m: &'a mut Material,
    ) -> Result<&'a mut Vec<CurveAt>, &'static str> {
        let Subject::Curve(c) = self.subject else {
            return Err("err_matw_only_curves");
        };
        c.by_temperature_mut(m).ok_or("err_matw_only_curves")
    }

    /// How many curves there are, at least one.
    pub fn count(&self, m: &Material) -> usize {
        match self.subject {
            Subject::Slot(_) => 1,
            Subject::Curve(c) => c.by_temperature(m).len().max(1),
        }
    }

    /// The stress ratio shown and how many there are; `None` for what has no
    /// stress ratio.
    pub fn ratio(&self, m: &Material) -> Option<(usize, usize)> {
        match self.subject {
            Subject::Curve(CurveOf::Sn(at)) => Some((at, ratios(m))),
            _ => None,
        }
    }

    pub fn show_ratio(&mut self, m: &Material, at: usize) {
        self.show(Subject::Curve(CurveOf::Sn(at.min(ratios(m) - 1))));
    }

    /// S-N curves at one more stress ratio.
    pub fn add_ratio(&mut self, m: &mut Material) -> Refused {
        if self.ratio(m).is_none() || m.sn_curve.is_none() {
            return Err("err_matw_only_curves");
        }
        self.show(Subject::Curve(CurveOf::Sn(add_ratio(m))));
        Ok(())
    }

    /// Whether the curves stand for a temperature each.
    pub fn has_temperatures(&self) -> bool {
        matches!(self.subject, Subject::Curve(c) if c != CurveOf::Master)
    }

    /// Whether one point already says something, as one creep test does.
    pub fn takes_one_point(&self) -> bool {
        self.subject == Subject::Curve(CurveOf::Rupture)
    }

    /// The temperature of the curve in °C; empty: it holds at every one.
    pub fn temperature_text(&self, m: &Material) -> String {
        let Subject::Curve(c) = self.subject else {
            return String::new();
        };
        let at = c.by_temperature(m).get(self.curve);
        let at = at.and_then(|c| c.temperature);
        at.map_or_else(String::new, |k| number_text(celsius(k)))
    }

    pub fn set_temperature(&mut self, m: &mut Material, text: &str) -> Refused {
        let at = match text.trim() {
            "" => None,
            text => Some(TemperatureUnit::Celsius.to_kelvin(number_of(text)?)),
        };
        let all = self.by_temperature_mut(m)?;
        let taken = |(i, c): (usize, &CurveAt)| i != self.curve && c.temperature == at;
        if at.is_none() && all.len() > 1 || all.iter().enumerate().any(taken) {
            return Err("err_matw_curve_temperature");
        }
        if let Some(c) = all.get_mut(self.curve) {
            c.temperature = at;
        }
        all.sort_by(|a, b| (a.temperature.unwrap_or(0.0)).total_cmp(&b.temperature.unwrap_or(0.0)));
        self.curve = all.iter().position(|c| c.temperature == at).unwrap_or(0);
        Ok(())
    }

    /// The rows with one number beside the points, as shown.
    pub fn numbers(&self, m: &Material) -> Vec<(&'static str, String)> {
        match self.subject {
            Subject::Slot(_) => Vec::new(),
            Subject::Curve(c) => c.numbers(m),
        }
    }

    pub fn set_number(&self, m: &mut Material, key: &str, text: &str) -> Refused {
        let Subject::Curve(c) = self.subject else {
            return Err("err_matw_only_curves");
        };
        let v = match text.trim() {
            "" => None,
            text => Some(number_of(text)?),
        };
        c.set_number(m, key, v);
        Ok(())
    }

    /// Reads the numbers in another unit of the same kind: they stay as they
    /// are written, for a table pasted from a sheet in other units.
    pub fn set_unit(&self, m: &mut Material, text: &str) -> Refused {
        let unit = Unit::parse(text).ok_or("err_matw_unit")?;
        if unit.dimension() != self.unit(m).dimension() {
            return Err("err_matw_unit");
        }
        match self.subject {
            Subject::Curve(c) => c.set_unit(m, unit),
            Subject::Slot(s) => {
                let old = m.slot(s).cloned().ok_or("err_matw_no_points")?;
                let new = Some(Value { unit, ..old });
                m.set_slot(s, new).map_err(|_| "err_matw_unit")?;
            }
        }
        Ok(())
    }

    /// What holds between and beyond the points, and what the numbers of a
    /// curve measure.
    fn settings(&self, m: &Material) -> Vec<Setting> {
        const OUTSIDE_KEYS: &[&str] = &["matw_refuse", "matw_hold", "matw_extrapolate"];
        const BETWEEN_KEYS: &[&str] = &["matw_linear", "matw_step"];
        match self.subject {
            Subject::Slot(s) => match m.slot(s).map(|v| &v.data) {
                Some(Data::Table(t)) => vec![
                    (
                        "f_matw_between",
                        BETWEEN_KEYS,
                        index_of(&BETWEEN, &t.interpolation),
                    ),
                    (
                        "f_matw_outside",
                        OUTSIDE_KEYS,
                        index_of(&OUTSIDE, &t.outside),
                    ),
                ],
                _ => Vec::new(),
            },
            Subject::Curve(c) => c.settings(m),
        }
    }

    pub fn setting_fields(&self, m: &Material) -> Vec<Field> {
        let field = |(key, options, selected)| Field {
            key,
            value: FieldValue::Choice { options, selected },
        };
        self.settings(m).into_iter().map(field).collect()
    }

    /// Choice `selected` of setting `key`; false: no setting of this page.
    pub fn set_setting(&self, m: &mut Material, key: &str, selected: usize) -> bool {
        if let Subject::Slot(s) = self.subject {
            let Some(mut value) = m.slot(s).cloned() else {
                return false;
            };
            if let Data::Table(t) = &mut value.data {
                match key {
                    "f_matw_between" => t.interpolation = BETWEEN[selected.min(1)],
                    "f_matw_outside" => t.outside = OUTSIDE[selected.min(2)],
                    _ => return false,
                }
            }
            return m.set_slot(s, Some(value)).is_ok();
        }
        if let Subject::Curve(c) = self.subject {
            c.set_setting(m, key, selected);
        }
        true
    }

    pub fn chart(&self, m: &Material) -> Chart {
        let [x, y] = self.columns(m);
        let named = |name: String, points| Series { name, points };
        let one = || vec![named(String::new(), self.points(m))];
        let (logarithmic, series) = match self.subject {
            Subject::Slot(_) => ([false; 2], one()),
            Subject::Curve(CurveOf::Sn(_)) if ratios(m) > 1 => {
                let of = |at| (CurveOf::Sn(at).by_temperature(m).iter()).map(move |c| (at, c));
                let name = |at, c: &CurveAt| {
                    let ratio = CurveOf::Sn(at).numbers(m).swap_remove(0).1;
                    match degrees(c) {
                        text if text.is_empty() => format!("R = {ratio}"),
                        text => format!("R = {ratio}, {text}"),
                    }
                };
                let all = (0..ratios(m)).flat_map(of);
                let all = all.map(|(at, c)| named(name(at, c), c.points.clone()));
                ([true; 2], all.collect())
            }
            Subject::Curve(CurveOf::Master) => (CurveOf::Master.logarithmic(), one()),
            Subject::Curve(c) => {
                let all = c.by_temperature(m).iter();
                let all = all.map(|c| named(degrees(c), c.points.clone()));
                (c.logarithmic(), all.collect())
            }
        };
        let axis = |title, logarithmic| Axis { title, logarithmic };
        Chart {
            x: axis(x, logarithmic[0]),
            y: axis(y, logarithmic[1]),
            series,
        }
    }
}

/// The temperature of a curve; empty: it holds at every one.
fn degrees(c: &CurveAt) -> String {
    let text = |k| format!("{} \u{b0}C", celsius(k));
    c.temperature.map_or_else(String::new, text)
}

/// One number for `slot`: at room temperature, else the first given, else
/// zero.
fn constant_of(m: &Material, slot: Slot) -> f64 {
    let Some(v) = m.slot(slot) else { return 0.0 };
    let first = match &v.data {
        Data::Constant(v) => Some(*v),
        Data::Table(t) => t.values.first().copied(),
    };
    let at_room = v.in_unit_at(kangal_matdata::ROOM_TEMPERATURE, v.unit).ok();
    at_room.or(first).unwrap_or(0.0)
}

/// Writes a table over °C into `slot`, with the rules and the source it had.
fn write_table(m: &mut Material, slot: Slot, points: &[[f64; 2]]) -> Refused {
    let points: Vec<(f64, f64)> = points.iter().map(|p| (p[0], p[1])).collect();
    let mut table = Table::new(TemperatureUnit::Celsius, &points);
    let old = m.slot(slot).cloned();
    if let Some(Data::Table(t)) = old.as_ref().map(|v| &v.data) {
        (table.interpolation, table.outside) = (t.interpolation, t.outside);
    }
    let value = match old {
        Some(old) => Value {
            data: Data::Table(table),
            quality: Quality::User,
            ..old
        },
        None => Value::table(table, slot.usual_unit()),
    };
    m.set_slot(slot, Some(value)).map_err(|e| match e {
        kangal_matdata::SlotError::NeedsYoung => "err_matw_needs_young",
        _ => "err_matw_unit",
    })
}
