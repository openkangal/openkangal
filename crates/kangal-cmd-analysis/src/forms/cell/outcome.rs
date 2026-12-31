// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a cell gave, as numbers, a table, curves and sentences.

use super::running::Waves;
use super::warmth::Both;
use crate::analysis::{FormCell, FormValues, Line, Weight, CELL};
use kangal_generate::{Directions, EvenCell, Stop};
use kangal_topology::elastic::stiffness::isotropic;

/// One filled share of a pattern, or the drawn body.
pub(super) struct Row {
    /// The wall or the radius of a bar as a part of the cell.
    pub(super) size: Option<f64>,
    pub(super) cell: EvenCell,
}

/// A honeycomb, by formula.
pub(super) struct OfFoil {
    pub(super) along: Directions,
    pub(super) share: f64,
    /// The upper bound of its shear stiffness along the ribbon.
    pub(super) shear_most: f64,
}

pub(super) struct Found {
    /// The name of what it is made of.
    pub(super) material: String,
    /// That is not the same along all axes.
    pub(super) has_directions: bool,
    pub(super) both: Both,
    /// One of the built-in ones, alike along all axes.
    pub(super) is_pattern: bool,
    /// The row the numbers are of.
    pub(super) wanted: usize,
    pub(super) rows: Vec<Row>,
    /// Shares of the range that no wall or bar gives, percent.
    pub(super) left_out: Vec<f64>,
    pub(super) foil: Option<OfFoil>,
    /// Laid by chance: the largest part by which one box is off the mean.
    pub(super) doubt: Option<f64>,
    pub(super) waves: Option<Waves>,
}

/// Boxes that differ by more than this are too small, percent.
const DOUBTFUL: f64 = 5.0;

/// A change by the fineness above this wants smaller voxels, percent.
const MUCH: f64 = 5.0;
/// Pulls and shears going together above this are told.
const COUPLED: f64 = 0.02;
/// Stiffness that differs by less is the same in all directions.
const EVEN: f64 = 0.03;

pub(in crate::forms) const WARMTH: [&str; 6] = [
    "growth_x",
    "growth_y",
    "growth_z",
    "conductivity_x",
    "conductivity_y",
    "conductivity_z",
];

/// A line of the table of growth and conductivity; what is not known is empty.
pub(in crate::forms) fn warmth_row((share, all): &(f64, [Option<f64>; 6])) -> Vec<FormCell> {
    let cell = |v: &Option<f64>| match v {
        Some(v) => FormCell::from(*v),
        None => FormCell::from(String::new()),
    };
    let first = FormCell::from(100.0 * share);
    std::iter::once(first).chain(all.iter().map(cell)).collect()
}

impl Found {
    fn density(&self, share: f64) -> f64 {
        self.both.density(share)
    }

    /// Growth in 1e-6/K and conductivity of each line, as far as known.
    fn warmth(&self) -> Vec<(f64, [Option<f64>; 6])> {
        let of = |grows: Option<[f64; 3]>, k: [Option<f64>; 3]| {
            let a = grows.map(|a| a.map(|a| 1e6 * a));
            let a = [0, 1, 2].map(|i| a.map(|a| a[i]));
            [a[0], a[1], a[2], k[0], k[1], k[2]]
        };
        let rows = self.rows.iter().map(|r| {
            let own = &r.cell.fine;
            let k = [0, 1, 2].map(|i| own.conductivity.map(|k| k[i]));
            (own.share, of(self.both.grows(own), k))
        });
        // A honeycomb passes heat along its cells by what stands there.
        let solid = &self.both.solid;
        let foil = self.foil.iter().map(|f| {
            let along = solid.conductivity.map(|k| f.share * k);
            (
                f.share,
                of(solid.growth.map(|a| [a; 3]), [None, None, along]),
            )
        });
        rows.chain(foil).collect()
    }

    /// The share, the constants and what the fineness changed.
    fn all(&self) -> Vec<(f64, Directions, Option<f64>)> {
        let rows = self.rows.iter();
        let rows = rows.map(|r| (r.cell.fine.share, r.cell.fine.along, Some(r.cell.change())));
        let foil = self.foil.iter().map(|f| (f.share, f.along, None));
        rows.chain(foil).collect()
    }

    fn table(&self) -> Vec<Vec<FormCell>> {
        let row = |(share, d, change): (f64, Directions, Option<f64>)| {
            let mut out = vec![100.0 * share, self.density(share)];
            out.extend(d.young);
            out.extend(d.poisson);
            out.extend(d.shear);
            let mut cells: Vec<FormCell> = out.into_iter().map(FormCell::from).collect();
            cells.push(match change {
                Some(c) => FormCell::from(100.0 * c),
                None => FormCell::from(String::new()),
            });
            cells
        };
        self.all().into_iter().map(row).collect()
    }

    /// The moduli over the filled share; one line where they are all the same.
    fn lines(&self, names: [&str; 3], of: impl Fn(&Directions) -> [f64; 3]) -> Vec<Line> {
        let all = self.all();
        let line = |i: usize, name: &str| -> Line {
            let points = all.iter().map(|(share, d, _)| [100.0 * share, of(d)[i]]);
            (name.to_owned(), points.collect())
        };
        match self.is_pattern {
            true => vec![line(0, "Along the edges of the cell")],
            false => (0..3).map(|i| line(i, names[i])).collect(),
        }
    }

    pub(super) fn values(&self) -> FormValues {
        let all = self.all();
        let (share, d, change) = &all[self.wanted];
        let mut out = FormValues::of(&CELL)
            .number("share", 100.0 * share)
            .number("density", self.density(*share))
            .table("constants", self.table());
        let moduli = ["young_x", "young_y", "young_z"].into_iter().zip(d.young);
        let shear = ["shear_yz", "shear_xz", "shear_xy"]
            .into_iter()
            .zip(d.shear);
        for (id, v) in moduli.chain(shear) {
            out = out.number(id, v);
        }
        if let Some(c) = change {
            out = out.number("change", 100.0 * c);
        }
        if let Some(row) = self.rows.get(self.wanted) {
            if let Some(filler) = self.both.softer() {
                let solid = isotropic(self.both.solid.young, self.both.solid.poisson);
                let most = row.cell.of_most(&solid, filler);
                out = out.number("of_most", 100.0 * most);
            }
            if let Some(size) = row.size {
                out = out.number("size", size);
            }
        }
        let warmth = self.warmth();
        for (id, v) in WARMTH.into_iter().zip(warmth[self.wanted].1) {
            if let Some(v) = v {
                out = out.number(id, v);
            }
        }
        if warmth.iter().any(|(_, w)| w.iter().any(Option::is_some)) {
            out = out.table("warmth", warmth.iter().map(warmth_row).collect());
        }
        if let Some(doubt) = self.doubt {
            out = out.number("doubt", 100.0 * doubt);
        }
        if let Some(w) = &self.waves {
            out = out.chart("waves", w.lines());
            let rows = w.bands.stops.iter().map(|s| {
                let wide = 200.0 * (s.to - s.from) / (s.to + s.from);
                let all = [s.above as f64, s.from, s.to, wide];
                all.map(FormCell::from).to_vec()
            });
            out = out.table("stops", rows.collect());
            let wide = |s: &&Stop| s.to / s.from;
            let widest = w.bands.stops.iter();
            let widest = widest.max_by(|a, b| wide(a).total_cmp(&wide(b)));
            if let Some(s) = widest {
                out = out.number("stop_from", s.from).number("stop_to", s.to);
            }
        }
        if all.len() > 1 {
            let young = self.lines(["Along X", "Along Y", "Along Z"], |d| d.young);
            let shear = self.lines(["In YZ", "In XZ", "In XY"], |d| d.shear);
            out = out.chart("young", young).chart("shear", shear);
        }
        for (weight, text) in self.said() {
            out = out.say(weight, text);
        }
        out
    }

    fn said(&self) -> Vec<(Weight, String)> {
        let mut out = Vec::new();
        if let Some(row) = self.rows.get(self.wanted) {
            out.push(said_of_fineness(row));
            out.push(said_of_directions(&row.cell.fine.along));
            let c = row.cell.fine.along.coupled;
            if c > COUPLED {
                let text = format!(
                    "A pull along an axis also shears this cell (by {c:.2} of what it can be): its \
                     own directions lie askew to X, Y and Z, and the nine constants leave that \
                     out. Turn the body so that they fall together."
                );
                out.push((Weight::Warning, text));
            }
        }
        if let Some(f) = &self.foil {
            out.push(said_of_foil(f));
        }
        if let Some(doubt) = self.doubt {
            out.push(said_of_chance(100.0 * doubt));
        }
        if let Some(w) = &self.waves {
            out.extend(said_of_waves(w));
        }
        if self.both.filler.is_some() && self.warmth()[self.wanted].1[0].is_none() {
            let text = "How it grows with the temperature is not told: the growth of the solid or \
                        of what fills the gaps is not given.";
            out.push((Weight::Note, text.to_owned()));
        }
        if !self.left_out.is_empty() {
            let all: Vec<String> = self.left_out.iter().map(|v| format!("{v:.1}")).collect();
            let text = format!(
                "No wall or bar of this pattern fills {} % of its cell: these are left out.",
                all.join(", ")
            );
            out.push((Weight::Note, text));
        }
        if self.has_directions {
            let text = format!(
                "{} has values for each direction; those along its X axis were taken for all.",
                self.material
            );
            out.push((Weight::Warning, text));
        }
        let text = "These are the constants inside a large block of many cells. A part with few \
                    cells across is softer at its open faces, and no strength is told: a wall can \
                    break or buckle long before the block does.";
        out.push((Weight::Note, text.to_owned()));
        out
    }
}

fn said_of_fineness(row: &Row) -> (Weight, String) {
    let (change, fine) = (100.0 * row.cell.change(), row.cell.fine.voxels);
    let coarse = row.cell.coarse.voxels;
    match change > MUCH {
        true => (
            Weight::Warning,
            format!(
                "From {coarse} to {fine} voxels across a cell a stiffness still changed by \
                 {change:.1} %: take more voxels, or thicker walls."
            ),
        ),
        false => (
            Weight::Good,
            format!(
                "From {coarse} to {fine} voxels across a cell no stiffness changed by more than \
                 {change:.1} %."
            ),
        ),
    }
}

fn said_of_directions(d: &Directions) -> (Weight, String) {
    let least = d.young.into_iter().fold(f64::INFINITY, f64::min);
    let most = d.young.into_iter().fold(f64::NEG_INFINITY, f64::max);
    if most > (1.0 + EVEN) * least {
        let axis = |v: f64| ["X", "Y", "Z"][d.young.iter().position(|y| *y == v).unwrap_or(0)];
        let text = format!(
            "It is {:.2} times as stiff along {} as along {}.",
            most / least,
            axis(most),
            axis(least)
        );
        return (Weight::Note, text);
    }
    // 1 when a cube with these constants is as stiff along its diagonal.
    let zener = 2.0 * d.shear[2] * (1.0 + d.poisson[2]) / d.young[0];
    let text = match zener {
        z if z > 1.0 + EVEN => format!(
            "It is equally stiff along X, Y and Z and stiffer along the diagonals between them \
             (Zener ratio {z:.2})."
        ),
        z if z < 1.0 - EVEN => format!(
            "It is equally stiff along X, Y and Z and softer along the diagonals between them \
             (Zener ratio {z:.2})."
        ),
        _ => "It is about equally stiff in every direction.".to_owned(),
    };
    (Weight::Note, text)
}

fn said_of_chance(doubt: f64) -> (Weight, String) {
    let text = format!(
        "The pieces were laid three times at other places and once with twice as many: the largest \
         difference of a stiffness from the mean shown is {doubt:.1} %."
    );
    match doubt > DOUBTFUL {
        true => (Weight::Warning, format!("{text} Take more pieces.")),
        false => (Weight::Good, text),
    }
}

fn said_of_waves(w: &Waves) -> Vec<(Weight, String)> {
    let b = &w.bands;
    let mut out = Vec::new();
    let highest = b.frequencies.iter().filter_map(|f| f.last());
    let highest = highest.fold(f64::INFINITY, |m, v| m.min(*v));
    if b.stops.is_empty() {
        let text = format!(
            "Below {highest:.0} Hz a wave runs through this cell at every frequency, in one way or \
             another."
        );
        out.push((Weight::Note, text));
    }
    for s in &b.stops {
        let text = format!(
            "From {:.0} to {:.0} Hz no wave runs through a block of these cells along any of the \
             ways looked at.",
            s.from, s.to
        );
        out.push((Weight::Note, text));
    }
    let text = format!(
        "The waves are those of an endless block, on {} voxels along a cell, where they come out a \
         few per cent too fast, more with thin walls. The ways go from corner to corner of all \
         directions: {}. Damping is left out.",
        b.voxels,
        w.way()
    );
    out.push((Weight::Note, text));
    out
}

fn said_of_foil(f: &OfFoil) -> (Weight, String) {
    let least = f.along.shear[0];
    let text = match f.shear_most > (1.0 + 1e-6) * least {
        true => format!(
            "Z runs along the cells and Y along the ribbon. The shear stiffness in YZ lies between \
             {least:.1} and {:.1} MPa; the lower one is given, which a high core comes near.",
            f.shear_most
        ),
        false => "Z runs along the cells.".to_owned(),
    };
    (Weight::Note, text)
}
