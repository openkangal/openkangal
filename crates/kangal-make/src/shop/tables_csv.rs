// SPDX-License-Identifier: AGPL-3.0-or-later
//! A table of a shop out of a spreadsheet. The first line names the columns
//! and, in brackets, their units: `Thickness (mm)`, `Radius [in]`. A row that
//! is not understood is named with its line; none is dropped in silence.

use super::{Datum, Holds, RowFlaw, TableKind, Tables};
use kangal_base::csv;
use kangal_base::workshop::{Legs, StampForm, Way};

/// Why a line was not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WhyBad {
    /// The cell of this column is not understood.
    Cell(String),
    Flaw(RowFlaw),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadLine {
    pub line: usize,
    pub why: WhyBad,
}

/// What came out of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Read {
    pub added: usize,
    pub bad: Vec<BadLine>,
    /// Columns that say nothing here.
    pub unknown: Vec<String>,
}

/// A column of the file: where it goes, what its numbers are worth in mm or
/// degrees, and the way of telling a bend that its name says.
struct Head {
    column: usize,
    name: String,
    factor: f64,
    way: Option<Way>,
}

/// What a unit is worth in mm or degrees.
fn worth(unit: &str) -> Option<f64> {
    Some(match unit.trim() {
        "" | "mm" | "deg" | "°" | "-" => 1.0,
        "cm" => 10.0,
        "m" => 1000.0,
        "in" | "inch" | "\"" => 25.4,
        "rad" => 180.0 / std::f64::consts::PI,
        _ => return None,
    })
}

/// Other names of the columns.
fn meant(name: &str) -> (&str, Option<Way>) {
    match name {
        "id" | "no" => ("name", None),
        "t" | "gauge" => ("thickness", None),
        "r" | "inside radius" => ("radius", None),
        "a" | "angle turned" => ("angle", None),
        "length" | "bend length" | "allowance" | "ba" => ("value", Some(Way::Length)),
        "deduction" | "bend deduction" | "bd" => ("value", Some(Way::Deduction)),
        "k" | "factor" | "k factor" => ("value", Some(Way::Factor)),
        "given as" => ("way", None),
        "legs to" => ("legs", None),
        "opening" | "die opening" | "v" => ("die", None),
        "measured by" => ("source", None),
        "thinnest" => ("from", None),
        "thickest" => ("to", None),
        "shortest piece" => ("piece", None),
        name => (name, None),
    }
}

fn head(kind: TableKind, text: &str) -> Option<Head> {
    let low = text.trim().to_lowercase();
    let (name, unit) = match low.split_once(['(', '[']) {
        Some((name, unit)) => (name.trim(), unit.trim_end_matches([')', ']'])),
        None => (low.as_str(), ""),
    };
    let (key, way) = meant(name);
    // The opening of a die is its width in the table of dies.
    let key = match (kind, key) {
        (TableKind::Dies, "die") => "width",
        (TableKind::Punches, "diameter") => "width",
        (TableKind::Punches, "height") => "depth",
        (_, key) => key,
    };
    Some(Head {
        column: kind.columns().iter().position(|c| c.key == key)?,
        name: text.trim().to_owned(),
        factor: worth(unit)?,
        way,
    })
}

/// The cell `text` as what its column holds; `None`: it is not that.
fn datum(holds: Holds, text: &str, separator: char, factor: f64) -> Option<Datum> {
    let number = |t: &str| csv::number(t, separator).map(|v| v * factor);
    let low = text.to_lowercase();
    // Several stand in one cell with a semicolon, or a slash, between them.
    let parts = || text.split([';', '/']).filter(|p| !p.trim().is_empty());
    Some(match holds {
        Holds::Text => Datum::Text(text.to_owned()),
        Holds::Length | Holds::Angle | Holds::Number => Datum::Number(Some(number(text)?)),
        Holds::Lengths => Datum::Numbers(parts().map(number).collect::<Option<_>>()?),
        Holds::Pairs => {
            let pair = |p: &str| {
                let (a, b) = p.split_once(['x', 'X', '×'])?;
                Some([number(a)?, number(b)?])
            };
            Datum::Pairs(parts().map(pair).collect::<Option<_>>()?)
        }
        Holds::Way => Datum::Way(match low.as_str() {
            "length" => Way::Length,
            "deduction" => Way::Deduction,
            "factor" | "k" | "k factor" => Way::Factor,
            _ => return None,
        }),
        Holds::Legs => Datum::Legs(match low.as_str() {
            "sharp" | "corner" => Legs::Sharp,
            "outermost" => Legs::Outermost,
            _ => return None,
        }),
        Holds::Form => Datum::Form(match low.as_str() {
            "dimple" => StampForm::Dimple,
            "field" | "embossed field" | "emboss" => StampForm::Field,
            "bead" => StampForm::Bead,
            "louvre" | "louver" => StampForm::Louvre,
            "bridge" => StampForm::Bridge,
            "tab" | "lance" => StampForm::Tab,
            "collar" | "drawn collar" => StampForm::Collar,
            "part way" | "partway" | "pressed part way" => StampForm::PartWay,
            _ => return None,
        }),
    })
}

impl Tables {
    /// Adds the rows of `text` to the table `kind`.
    pub fn read_csv(&mut self, kind: TableKind, text: &str) -> Read {
        let separator = csv::separator(text);
        let mut rows = csv::rows(text, separator).rows.into_iter();
        let mut read = Read::default();
        let Some(first) = rows.next() else {
            return read;
        };
        let heads: Vec<Option<Head>> = first.cells.iter().map(|t| head(kind, t)).collect();
        let unknown = first
            .cells
            .iter()
            .zip(&heads)
            .filter(|(t, h)| h.is_none() && !t.is_empty());
        read.unknown = unknown.map(|(t, _)| t.clone()).collect();
        for row in rows {
            let at = self.add(kind);
            let why = self.read_row(kind, at, &heads, &row.cells, separator);
            let why = why.or_else(|| self.flaw(kind, at).map(WhyBad::Flaw));
            match why {
                Some(why) => {
                    self.remove(kind, at);
                    read.bad.push(BadLine {
                        line: row.line,
                        why,
                    });
                }
                None => read.added += 1,
            }
        }
        read
    }

    fn read_row(
        &mut self,
        kind: TableKind,
        at: usize,
        heads: &[Option<Head>],
        cells: &[String],
        separator: char,
    ) -> Option<WhyBad> {
        let named = heads.iter().zip(cells);
        let given: Vec<(&Head, &String)> = named
            .filter_map(|(h, t)| Some((h.as_ref()?, t)))
            .filter(|(_, t)| !t.is_empty())
            .collect();
        // First how a bend is told: it says what its value is.
        let is_way = |h: &Head| kind.columns()[h.column].holds == Holds::Way;
        let order = given.iter().filter(|g| is_way(g.0));
        for (h, text) in order.chain(given.iter().filter(|g| !is_way(g.0))) {
            if let (Some(way), Some(b)) = (h.way, self.bends.get_mut(at)) {
                b.way = way;
            }
            let bad = || Some(WhyBad::Cell(h.name.clone()));
            let Some(holds) = self.holds(kind, at, h.column) else {
                return bad();
            };
            // A factor has no unit, whatever the head says.
            let factor = if holds == Holds::Number {
                1.0
            } else {
                h.factor
            };
            let Some(new) = datum(holds, text, separator, factor) else {
                return bad();
            };
            if !self.set(kind, at, h.column, new) {
                return bad();
            }
        }
        None
    }
}
