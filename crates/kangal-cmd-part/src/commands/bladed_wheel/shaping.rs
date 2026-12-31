// SPDX-License-Identifier: AGPL-3.0-or-later
//! The curves of a blade in the Bladed Wheel dialog, moved by points that are
//! dragged in the chart or typed in the table, and how the blade stands
//! (docs/design/bladed-wheel.md, "Shaping by hand").

use super::report::rounded;
use super::rows::{choice, flag};
use super::BladedWheelCommand;
use crate::bladed_wheel::turbo::shaping::{Drawn, Line, Shaping, Stance};
use crate::bladed_wheel::turbo::Fibres;
use crate::command::{
    number_text, Axis, Cell, Chart, Field, FieldValue, Series, Sheet, SheetRow, Unit,
};

const ON: &str = "f_bw_hand";
const CURVE: &str = "f_bw_hand_curve";
pub(super) const CHART: &str = "f_bw_hand_chart";
pub(super) const POINTS: &str = "f_bw_hand_points";
const ADD: &str = "f_bw_hand_add";
const REMOVE: &str = "f_bw_hand_remove";
const RESET: &str = "f_bw_hand_reset";
const RESET_ALL: &str = "f_bw_hand_reset_all";

/// In the order of [`Line::ALL`].
const CURVES: &[&str] = &[
    "bw_line_hub",
    "bw_line_casing",
    "bw_angle_hub",
    "bw_angle_mean",
    "bw_angle_tip",
    "bw_thick_hub",
    "bw_thick_tip",
];
const STANDS: [&str; 5] = [
    "f_bw_wrap_hub",
    "f_bw_wrap_mean",
    "f_bw_wrap_tip",
    "f_bw_lean_front",
    "f_bw_lean_back",
];

type Refused = Result<(), &'static str>;

/// What the rows show; nothing of it is kept with the wheel.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shown {
    on: bool,
    line: Line,
    point: Option<usize>,
}

impl Shown {
    /// Open at once for a wheel that was shaped.
    pub fn of(hand: &Shaping) -> Shown {
        let shaped = Line::ALL.into_iter().find(|l| !hand.of(*l).is_empty());
        Shown {
            on: shaped.is_some(),
            line: shaped.unwrap_or(Line::Hub),
            point: None,
        }
    }
}

/// From the curve's own terms to those of the table: per cent and degrees.
fn scale(line: Line) -> [f64; 2] {
    match line {
        Line::Hub | Line::Casing => [1.0, 1.0],
        Line::Angle(_) => [100.0, 1f64.to_degrees()],
        Line::Thickness(_) => [100.0, 1.0],
    }
}

fn titles(line: Line) -> [&'static str; 2] {
    match line {
        Line::Hub | Line::Casing => ["Along the axis, mm", "Radius, mm"],
        Line::Angle(_) => ["Along the blade, %", "Blade angle, \u{b0}"],
        Line::Thickness(_) => ["Along the blade, %", "Thickness, mm"],
    }
}

fn number(text: &str) -> Result<f64, &'static str> {
    let v = text.trim().replace(',', ".").parse::<f64>();
    v.ok().filter(|v| v.is_finite()).ok_or("err_bw_hand_number")
}

fn angle(key: &'static str, value: f64) -> Field {
    Field {
        key,
        value: FieldValue::Reading {
            value: rounded(value, 4),
            unit: Unit::Angle,
            approx: false,
        },
    }
}

impl BladedWheelCommand {
    fn drawn(&self) -> Option<Drawn> {
        self.data.spec.drawn(self.shape.line).ok()
    }

    /// Whether the chosen curve does something: the sections of a blade with
    /// radial fibres leave no angle free.
    fn free(&self) -> bool {
        let fixed = self.data.spec.fibres == Fibres::Radial;
        !(fixed && matches!(self.shape.line, Line::Angle(_)))
    }

    pub(super) fn shape_rows(&self) -> Vec<Field> {
        let mut rows = vec![flag(ON, self.shape.on)];
        if !self.shape.on {
            return rows;
        }
        let at = Line::ALL.iter().position(|l| *l == self.shape.line);
        rows.push(choice(CURVE, CURVES, at));
        let mut push = |key, value| rows.push(Field { key, value });
        push(CHART, FieldValue::Chart);
        let points = self.data.spec.hand.of(self.shape.line).len();
        push(
            POINTS,
            FieldValue::Table {
                rows: points,
                selected: self.shape.point,
            },
        );
        for (key, enabled) in [
            (ADD, self.free()),
            (REMOVE, self.shape.point.is_some()),
            (RESET, points > 0),
            (RESET_ALL, !self.data.spec.hand.is_none()),
        ] {
            push(key, FieldValue::Button { enabled });
        }
        if let Ok(Stance { wrap, lean }) = self.data.spec.stance() {
            let values = wrap.into_iter().chain(lean);
            rows.extend(STANDS.into_iter().zip(values).map(|(k, v)| angle(k, v)));
        }
        rows
    }

    /// Takes one of these rows; false: not its own.
    pub(super) fn set_shape(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (ON, FieldValue::Bool(on)) => self.shape.on = *on,
            (CURVE, FieldValue::Choice { selected, .. }) => {
                if let Some(&line) = Line::ALL.get(*selected) {
                    self.shape.line = line;
                    self.shape.point = None;
                }
            }
            (POINTS, FieldValue::Table { selected, .. }) => self.choose_point(*selected),
            _ => return false,
        }
        true
    }

    pub(super) fn choose_point(&mut self, row: Option<usize>) {
        let count = self.data.spec.hand.of(self.shape.line).len();
        self.shape.point = row.filter(|r| *r < count);
    }

    /// A button of these rows; `None`: not its own.
    pub(super) fn press_shape(&mut self, key: &str) -> Option<Refused> {
        if key == ADD {
            return Some(self.add_shape_point());
        }
        let line = self.shape.line;
        let hand = &mut self.data.spec.hand;
        match key {
            REMOVE => {
                let points = hand.of_mut(line);
                let at = self.shape.point.take().filter(|at| *at < points.len());
                if let Some(at) = at {
                    points.remove(at);
                }
            }
            RESET => {
                hand.of_mut(line).clear();
                self.shape.point = None;
            }
            RESET_ALL => {
                *hand = Shaping::default();
                self.shape.point = None;
            }
            _ => return None,
        }
        Some(Ok(()))
    }

    fn add_shape_point(&mut self) -> Refused {
        if !self.free() {
            return Err("err_bw_hand_radial");
        }
        let added = self.data.spec.add_point(self.shape.line);
        self.shape.point = Some(added.map_err(|_| "err_bw_hand_full")?);
        Ok(())
    }

    /// Puts a point where the table or the chart says, in their terms; the
    /// wheel is left as it was when that is no point of a curve.
    fn put(&mut self, at: usize, [x, y]: [f64; 2]) -> Refused {
        let line = self.shape.line;
        let [a, b] = scale(line);
        let placed = self.data.spec.put_point(line, at, [x / a, y / b]);
        placed.map_err(|_| "err_bw_hand")?;
        self.shape.point = Some(at);
        Ok(())
    }

    pub(super) fn shape_sheet(&self) -> Sheet {
        let line = self.shape.line;
        let [a, b] = scale(line);
        let cell = |v: f64| Cell::typed(number_text(v, 3), true);
        let row = |(k, p): (usize, [f64; 2])| {
            SheetRow::of(vec![
                Cell::text((k + 1).to_string()),
                cell(p[0] * a),
                cell(p[1] * b),
            ])
        };
        let points = self.drawn().map_or_else(Vec::new, |d| d.points);
        let [x, y] = titles(line).map(String::from);
        Sheet {
            columns: vec!["Point".into(), x, y],
            rows: points.into_iter().enumerate().map(row).collect(),
        }
    }

    pub(super) fn set_shape_cell(&mut self, (row, column): (usize, usize), text: &str) -> Refused {
        let points = self.drawn().ok_or("err_bw_hand")?.points;
        let point = points.get(row).ok_or("err_bw_hand")?;
        let [a, b] = scale(self.shape.line);
        let mut to = [point[0] * a, point[1] * b];
        *to.get_mut(column.wrapping_sub(1)).ok_or("err_bw_hand")? = number(text)?;
        self.put(row, to)
    }

    /// The points of the chart that can be dragged.
    pub(super) fn shape_handles(&self) -> Vec<[f64; 2]> {
        let [a, b] = scale(self.shape.line);
        let points = self.drawn().map_or_else(Vec::new, |d| d.points);
        points.into_iter().map(|[x, y]| [x * a, y * b]).collect()
    }

    pub(super) fn move_shape_handle(&mut self, at: usize, to: [f64; 2]) -> Refused {
        self.put(at, to)
    }

    pub(super) fn shape_chart(&self) -> Chart {
        let line = self.shape.line;
        let [x, y] = titles(line).map(|t| Axis {
            title: t.into(),
            logarithmic: false,
        });
        let [a, b] = scale(line);
        let series = |name: &str, points: Vec<[f64; 2]>| Series {
            name: name.into(),
            points: points.into_iter().map(|[x, y]| [x * a, y * b]).collect(),
        };
        let mut all = Vec::new();
        if let Some(d) = self.drawn() {
            all.push(series("Now", d.now));
            if !d.points.is_empty() {
                all.push(series("As sized", d.sized));
            }
        }
        // Both lines of the flow path belong together.
        let other = match line {
            Line::Hub => Some((Line::Casing, "Casing")),
            Line::Casing => Some((Line::Hub, "Hub")),
            _ => None,
        };
        if let Some((other, name)) = other {
            let drawn = self.data.spec.drawn(other).ok();
            all.extend(drawn.map(|d| series(name, d.now)));
        }
        Chart { x, y, series: all }
    }
}
