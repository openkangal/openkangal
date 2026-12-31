// SPDX-License-Identifier: AGPL-3.0-or-later
//! Material from Cell (docs/design/even-cell.md): the constants a Cell
//! Constants or a Fibres in Resin case found become a material of the user's library, with
//! directions.

use super::analysis_cases::{text_row, Cases, KEY as CASES};
use crate::analysis::{FormCell, Study, Values, CELL, MIXTURE};
use crate::analysis_state::{material, status, Status};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::Lang;
use crate::material::library::Shelf;
use crate::material::Material;
use kangal_matdata::{Directional, Elasticity, Expansion, ExpansionKind};
use kangal_matdata::{Material as Data, Orthotropic, Quality, Unit, Value};

const ROWS: &str = "f_ana_cell_row";
const NAME: &str = "f_ana_cell_name";
/// Names tried with a number behind them.
const TRIED: usize = 1000;

/// A line of the table of a case.
struct Line {
    /// The share in percent, the density, the moduli, the ratios and the shear
    /// moduli.
    v: [f64; 11],
    /// Expansion in 1e-6/K, then conductivity in W/(m K), along the axes.
    growth: Option<[f64; 3]>,
    conductivity: Option<[f64; 3]>,
    /// What tells it from others of the same share.
    name: String,
}

/// The lines of the table of `study` a material can be made of.
fn lines(study: &Study) -> Vec<Line> {
    let Some(Values::Form(v)) = study.solution.as_ref().map(|s| &s.values) else {
        return Vec::new();
    };
    let form = study.kind.form().map(|f| f.of.id);
    let has_constants = form.is_some_and(|id| id == CELL.id || id == MIXTURE.id);
    let Some(rows) = v.tables.get("constants").filter(|_| has_constants) else {
        return Vec::new();
    };
    let number = |c: &FormCell| match c {
        FormCell::Number(v) => Some(*v),
        _ => None,
    };
    let warmth = v.tables.get("warmth");
    let of = |(n, row): (usize, &Vec<FormCell>)| -> Option<Line> {
        let all: Option<Vec<f64>> = row.iter().take(11).map(number).collect();
        let own: [f64; 11] = all?.try_into().ok()?;
        let more = warmth.and_then(|w| w.get(n));
        let three = |from: usize| -> Option<[f64; 3]> {
            let all: Option<Vec<f64>> = more?.get(from..from + 3)?.iter().map(number).collect();
            all?.try_into().ok()
        };
        let name = match row.get(11) {
            Some(FormCell::Text(t)) => t.clone(),
            _ => String::new(),
        };
        // Tests of a ply say no density.
        (own[1] > 0.0).then(|| Line {
            v: own,
            growth: three(1),
            conductivity: three(4),
            name,
        })
    };
    rows.iter().enumerate().filter_map(of).collect()
}

/// What the cell is made of, as far as an empty cell has it too.
fn made_of(solid: &Data, is_empty: bool) -> Data {
    let mut out = Data::new("", solid.family);
    out.color = solid.color;
    // An empty cell grows with the warmth as its walls do, and takes as much
    // heat for each kilogram.
    if is_empty && solid.expansion.as_ref().is_some_and(|e| e.alpha.is_same()) {
        out.expansion = solid.expansion.clone();
    }
    if is_empty {
        out.heat_capacity = solid.heat_capacity.clone();
    }
    out
}

/// A line of the table of the case `from` as a material.
fn material_of(line: &Line, from: &str, name: &str, mut base: Data) -> Data {
    let v = &line.v;
    let source = format!("computed, {from}, {:.1} % filled", v[0]);
    let value = |v: f64, unit| Value::constant(v, unit).sourced(Quality::Estimated, &source);
    let three = |at: usize, unit| [0, 1, 2].map(|i| value(v[at + i], unit));
    base.name = name.trim().to_owned();
    base.density = Some(value(v[1], Unit::KgPerM3));
    base.elasticity = Some(Elasticity::Orthotropic(Box::new(Orthotropic {
        young: three(2, Unit::MPa),
        poisson: three(5, Unit::One),
        shear: three(8, Unit::MPa),
    })));
    let along = |all: [f64; 3], unit| match all[0] == all[1] && all[1] == all[2] {
        true => Directional::Same(value(all[0], unit)),
        false => Directional::Axes(Box::new(all.map(|v| value(v, unit)))),
    };
    if let Some(all) = line.growth.filter(|_| base.expansion.is_none()) {
        base.expansion = Some(Expansion {
            alpha: along(all, Unit::MicroPerK),
            kind: ExpansionKind::Tangent,
        });
    }
    // A cell that passes no heat along an axis has none to give.
    if let Some(all) = line.conductivity.filter(|k| k.iter().all(|k| *k > 0.0)) {
        base.conductivity = Some(along(all, Unit::WPerMK));
    }
    base
}

#[derive(Default)]
pub struct CellMaterial {
    cases: Cases,
    lines: Vec<Line>,
    row: usize,
    name: String,
    /// The user wrote it: it no longer follows the choice.
    named: bool,
}

impl CellMaterial {
    fn study<'a>(&self, cx: &'a Cx) -> Option<&'a Study> {
        cx.doc.analysis()?.study(self.cases.chosen()?)
    }

    /// Reads the lines of the chosen case anew.
    fn read(&mut self, cx: &Cx) {
        self.lines = self.study(cx).map(lines).unwrap_or_default();
        let (share, young) = (self.wanted(cx, "share"), self.wanted(cx, "young_x"));
        let away = |l: &Line| (l.v[0] - share).abs() + (l.v[2] / young.max(1e-12) - 1.0).abs();
        let near = (0..self.lines.len())
            .min_by(|a, b| away(&self.lines[*a]).total_cmp(&away(&self.lines[*b])));
        self.row = near.unwrap_or(0);
        self.propose(cx);
    }

    /// A number of the case, which is that of the line asked for first.
    fn wanted(&self, cx: &Cx, id: &str) -> f64 {
        let values = self.study(cx).and_then(|s| s.solution.as_ref());
        let Some(Values::Form(v)) = values.map(|s| &s.values) else {
            return 0.0;
        };
        let own = v.numbers.get(id).and_then(|n| n.first());
        own.copied().unwrap_or(0.0)
    }

    /// A name no library has.
    fn propose(&mut self, cx: &Cx) {
        if self.named {
            return;
        }
        let Some((study, line)) = self.study(cx).zip(self.lines.get(self.row)) else {
            return;
        };
        let base = format!("{} {:.0} %", study.name, line.v[0]);
        let is_free = |n: &String| cx.library.place_of(n).is_none();
        let more = (2..TRIED).map(|n| format!("{base} ({n})"));
        let free = std::iter::once(base.clone()).chain(more).find(is_free);
        self.name = free.unwrap_or(base);
    }

    fn made(&self, cx: &Cx) -> Result<Data, &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let study = self.study(cx).ok_or("err_ana_cell_none")?;
        let line = self.lines.get(self.row).ok_or("err_ana_cell_none")?;
        if status(a, study, &cx.analysis) != Status::UpToDate {
            return Err("err_ana_shape_old");
        }
        if self.name.trim().is_empty() {
            return Err("err_ana_cell_name");
        }
        let own = study.kind.form().map(|f| f.settings);
        let is_cell = study.kind.form().is_some_and(|f| f.of.id == CELL.id);
        let is_empty = is_cell && own.is_some_and(|s| s.get("filler") == 0.0);
        let source = cx.analysis.source.as_ref();
        let solid = source.and_then(|s| material(a, study, s));
        let base = match solid {
            Some(m) => made_of(&m.full_data(), is_empty),
            None => Data::new("", Default::default()),
        };
        let out = material_of(line, &study.name, &self.name, base);
        match Material::from_data(&out).is_valid() {
            true => Ok(out),
            false => Err("err_material_values"),
        }
    }
}

impl Command for CellMaterial {
    fn id(&self) -> &'static str {
        "ana_cell_material"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_cell_material"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.analysis().ok_or("err_ana_only")?;
        self.cases = Cases::of(cx, |s| !lines(s).is_empty());
        self.cases.chosen().ok_or("err_ana_cell_none")?;
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.cases.push_field(&mut out);
        if self.lines.len() > 1 {
            out.push(Field {
                key: ROWS,
                value: FieldValue::List {
                    rows: self.lines.len(),
                    selected: Some(self.row),
                },
            });
        }
        out.push(Field {
            key: NAME,
            value: FieldValue::Edit,
        });
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let line = |l: &Line| {
            let [share, density, x, y, z, ..] = &l.v;
            let name = &l.name;
            let gap = if name.is_empty() { "" } else { ", " };
            text_row(format!(
                "{share:.1} % filled, {density:.0} kg/m\u{b3}, E {x:.4} / {y:.4} / {z:.4} MPa{gap}{name}"
            ))
        };
        match key {
            CASES => self.cases.rows(),
            ROWS => self.lines.iter().map(line).collect(),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            CASES => {
                self.cases.select(row);
                self.read(cx);
            }
            ROWS => {
                self.row = row.filter(|r| *r < self.lines.len()).unwrap_or(self.row);
                self.propose(cx);
            }
            _ => {}
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            NAME => self.name.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == NAME {
            self.name = text.to_owned();
            self.named = true;
        }
        Ok(())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let made = self.made(cx)?;
        cx.library.put_on(Shelf::Own, made)?;
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_matdata::ROOM_TEMPERATURE;

    /// The directions stay where they were: in the order of the library.
    #[test]
    fn a_line_becomes_a_material_with_directions() {
        let v = [
            20.0, 1600.0, 900.0, 1000.0, 5000.0, 0.05, 0.06, 0.4, 700.0, 600.0, 300.0,
        ];
        let steel = crate::material::builtin("Steel").unwrap().full_data();
        let mut line = Line {
            v,
            growth: Some([12.0, 12.0, 30.0]),
            conductivity: Some([4.0; 3]),
            name: String::new(),
        };
        let own = material_of(&line, "Cell Constants.1", " Core ", made_of(&steel, true));
        assert_eq!(own.name, "Core");
        assert_eq!(own.first_error(), None);
        let d = own.stiffness_at(ROOM_TEMPERATURE).unwrap();
        assert_eq!([d[3][3], d[4][4], d[5][5]], [700.0, 600.0, 300.0]);
        assert!(d[2][2] > d[1][1] && d[1][1] > d[0][0]);
        assert_eq!(own.expansion, steel.expansion);
        assert_eq!(own.conductivity_at(ROOM_TEMPERATURE).unwrap(), [4.0; 3]);
        assert_eq!(made_of(&steel, false).expansion, None);
        assert!(Material::from_data(&own).is_valid());
        // Filled gaps grow in their own way, and one axis may pass no heat.
        line.conductivity = Some([4.0, 0.0, 4.0]);
        let filled = material_of(&line, "Fibres in Resin.1", "Ply", made_of(&steel, false));
        let grows = filled.thermal_strain_at(ROOM_TEMPERATURE + 1.0, ROOM_TEMPERATURE);
        assert!((grows.unwrap()[2] - 30e-6).abs() < 1e-12);
        assert!(filled.conductivity.is_none() && filled.first_error().is_none());
    }
}
