// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values read at points and along paths of a solved part
//! (docs/design/analysis-results-kept.md, "Values at points" and "Values
//! along a path"), as chart and as tables.

use crate::analysis::{Course, PathValues, PointValues, Shown, SystemAxes};
use crate::analysis_state::edge_of;
use crate::command::{Axis, Chart, Series};
use crate::i18n::tr;
use crate::picture::inside::BodyReader;
use crate::picture::{name_of, of_stress, values, Probe, Solved, Values, Words};
use crate::result_tables::{at_points, number_cell};
use crate::table::{head, Cell, Table};
use crate::units::Quantity as Q;
use glam::{DMat3, DVec3};
use kangal_analysis::{Mix, Reader};

/// A point this part of the diagonal off the part is taken to the nearest
/// point of it: a clicked point of a round face lies beside the mesh.
const REACH: f64 = 0.01;

/// Reads one value anywhere in a part.
pub(crate) struct Gauge<'a> {
    solved: &'a Solved,
    pub(crate) values: Values,
    /// Inside the part, while the mesh is at hand.
    readers: Option<Vec<BodyReader>>,
    reach: f64,
}

impl<'a> Gauge<'a> {
    /// `None` when `step` has no value `shown`.
    pub(crate) fn of(
        solved: &'a Solved,
        shown: Shown,
        step: usize,
        system: Option<SystemAxes>,
    ) -> Option<Gauge<'a>> {
        let own = solved.fields.steps.get(step)?;
        let (lo, hi) = solved.fields.skin.bounds();
        Some(Gauge {
            values: values(solved, own, shown, &solved.frame(None, system), false)?,
            readers: solved.readers(shown),
            reach: REACH * lo.distance(hi),
            solved,
        })
    }

    /// Body `i` alone: where it is read, and its values. `None` without its
    /// mesh.
    pub(crate) fn of_body(&self, i: usize) -> Option<(&Reader, &[f64])> {
        let own = self.readers.as_ref()?.get(i)?;
        let on = self.values.on_nodes.get(own.nodes[0]..own.nodes[1])?;
        Some((&own.reader, on))
    }

    /// The value at `p`; `None` off the part, or inside without the mesh.
    pub(crate) fn at(&self, p: DVec3) -> Option<f64> {
        let on = &self.values.on_nodes;
        if let Some(readers) = &self.readers {
            let (body, mix) = body_at(readers, p, self.reach)?;
            let on = &on[body.nodes[0]..];
            return Some(mix.iter().map(|(n, w)| on[*n as usize] * w).sum());
        }
        let skin = &self.solved.fields.skin;
        let probe = Probe::nearest(skin, p)?;
        let place = probe.place(skin, &Default::default());
        let value = (place.at.distance(p) <= self.reach).then(|| probe.value(on));
        value.filter(|v| v.is_finite())
    }
}

/// The body `p` is in, else one it is beside within `reach`, and its place
/// there. Where bodies touch the first of the list counts.
pub(crate) fn body_at(readers: &[BodyReader], p: DVec3, reach: f64) -> Option<(&BodyReader, Mix)> {
    let within = |reach: f64| {
        let mut all = readers.iter();
        all.find_map(|b| Some((b, b.reader.at(p, reach)?)))
    };
    within(0.0).or_else(|| within(reach))
}

/// `own_axes`: along other axes than those of the part.
fn title(words: &Words, shown: Shown, own_axes: bool) -> &'static str {
    tr(words.lang, name_of(shown, own_axes))
}

/// The table of kept points; `None` while there is nothing to read.
pub(crate) fn points(solved: &Solved, kept: &PointValues, words: &Words) -> Option<Table> {
    let gauge = Gauge::of(solved, kept.shown, kept.step, kept.system)?;
    let read = |p: &[f64; 3]| (DVec3::from(*p), gauge.at((*p).into()));
    let all: Vec<_> = kept.at.iter().map(read).collect();
    let name = title(words, kept.shown, kept.system.is_some());
    Some(at_points(words, name, gauge.values.what, &all))
}

/// A place on a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Reading {
    /// Along the path from its start, mm.
    pub(crate) along: f64,
    pub(crate) at: DVec3,
    pub(crate) value: Option<f64>,
}

/// A stress through a wall as a constant and a straight part.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Split {
    /// The strength of the body the line runs through, MPa.
    yields: f64,
    membrane: [f64; 6],
    /// At the start; the other sign at the end.
    bending: [f64; 6],
    total: [[f64; 6]; 2],
    /// The directions of components in the middle of the line, as columns.
    frame: DMat3,
}

impl Split {
    /// Membrane and bending together at `t` of the way, 0 to 1.
    fn joined(&self, t: f64) -> [f64; 6] {
        std::array::from_fn(|i| self.membrane[i] + (1.0 - 2.0 * t) * self.bending[i])
    }

    /// What is left of the whole at the start or the end.
    fn peak(&self, end: usize) -> [f64; 6] {
        let joined = self.joined(end as f64);
        std::array::from_fn(|i| self.total[end][i] - joined[i])
    }
}

/// The values along a path.
#[derive(Clone, Debug)]
pub(crate) struct Path {
    shown: Shown,
    own_axes: bool,
    what: Q,
    pub(crate) readings: Vec<Reading>,
    pub(crate) split: Option<Split>,
}

/// The corners of the line `course` runs along.
pub(crate) fn corners(solved: &Solved, course: &Course) -> Option<Vec<DVec3>> {
    match course {
        Course::Points(points) => Some(points.iter().map(|p| DVec3::from(*p)).collect()),
        Course::Edge(on) => {
            let solid = solved.solid_of(on)?;
            let edge = edge_of(solid, on)? as u32;
            let all = solid.mesh.edges.iter().zip(&solid.mesh.edge_of);
            chained(all.filter(|e| *e.1 == edge).map(|e| *e.0).collect())
        }
        Course::Sketch(id) => chained(solved.reference.sketch(*id)?.pieces.clone()),
    }
}

/// The pieces of a line put end to end, in whichever order they come.
fn chained(mut pieces: Vec<[DVec3; 2]>) -> Option<Vec<DVec3>> {
    let near = |a: DVec3, b: DVec3| a.distance_squared(b) < 1e-12;
    let first = pieces.pop()?;
    let mut line = std::collections::VecDeque::from(first);
    while !pieces.is_empty() {
        let (start, end) = (*line.front()?, *line.back()?);
        let touches = |p: &[DVec3; 2]| p.iter().any(|q| near(*q, start) || near(*q, end));
        let next = pieces.iter().position(touches)?;
        let [a, b] = pieces.remove(next);
        if near(a, end) {
            line.push_back(b);
        } else if near(b, end) {
            line.push_back(a);
        } else if near(a, start) {
            line.push_front(b);
        } else {
            line.push_front(a);
        }
    }
    Some(line.into())
}

/// A place on the line through some corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    /// From the start of the line, mm.
    pub(crate) along: f64,
    pub(crate) at: DVec3,
    /// The number of the corner it goes towards, from 1.
    pub(crate) piece: usize,
}

/// `count` places at equal distances along the line through `corners`; a
/// single one stands at its start.
pub(crate) fn spread(corners: &[DVec3], count: usize) -> Vec<Place> {
    let mut starts = vec![0.0];
    for pair in corners.windows(2) {
        starts.push(starts[starts.len() - 1] + pair[0].distance(pair[1]));
    }
    let whole = starts[starts.len() - 1];
    let place = |i: usize| {
        let along = whole * i as f64 / (count - 1).max(1) as f64;
        let piece = starts
            .partition_point(|s| *s <= along)
            .clamp(1, starts.len() - 1);
        let long = starts[piece] - starts[piece - 1];
        let part = if long > 0.0 {
            (along - starts[piece - 1]) / long
        } else {
            0.0
        };
        Place {
            along,
            at: corners[piece - 1].lerp(corners[piece], part),
            piece,
        }
    };
    (0..count).map(place).collect()
}

/// Reads along the path; else the text key of what stands in the way.
pub(crate) fn path(solved: &Solved, kept: &PathValues) -> Result<Path, &'static str> {
    let corners = corners(solved, &kept.course).ok_or("ana_path_lost")?;
    let gauge =
        Gauge::of(solved, kept.shown, kept.step, kept.system).ok_or("ana_note_no_picture")?;
    let places = spread(&corners, kept.count as usize);
    if places.last().is_none_or(|p| p.along <= 0.0) {
        return Err("ana_path_short");
    }
    let read = |Place { along, at, .. }: Place| Reading {
        along,
        at,
        value: gauge.at(at),
    };
    let readings: Vec<Reading> = places.into_iter().map(read).collect();
    if readings.iter().all(|r| r.value.is_none()) {
        return Err("ana_path_outside");
    }
    let split = if kept.split && kept.shown.of_stress() {
        Some(split(solved, kept, &gauge, &corners)?)
    } else {
        None
    };
    Ok(Path {
        shown: kept.shown,
        own_axes: kept.system.is_some(),
        what: gauge.values.what,
        readings,
        split,
    })
}

fn split(
    solved: &Solved,
    kept: &PathValues,
    gauge: &Gauge,
    corners: &[DVec3],
) -> Result<Split, &'static str> {
    let [from, to] = corners else {
        return Err("ana_split_straight");
    };
    // The parts of a stress have no one strength to be held against.
    let step = solved.fields.steps.get(kept.step);
    let step = step.ok_or("ana_split_stress")?;
    if kept.shown == Shown::Safety && !step.reserve.is_empty() {
        return Err("ana_split_by_place");
    }
    let readers = gauge.readers.as_ref().ok_or("ana_split_mesh")?;
    let middle = (*from + *to) / 2.0;
    let (body, _) = body_at(readers, middle, gauge.reach).ok_or("ana_split_leaves")?;
    // The largest values of a response have no parts of a stress.
    let stress = step.stress.get(body.nodes[0]..body.nodes[1]);
    let stress = stress.ok_or("ana_split_stress")?;
    let parts = body.reader.split(stress, *from, *to, gauge.reach);
    let parts = parts.map_err(|_| "ana_split_leaves")?;
    let six = |v: &Vec<f64>| std::array::from_fn(|i| v[i]);
    Ok(Split {
        yields: body.yields,
        membrane: six(&parts.membrane),
        bending: six(&parts.bending),
        total: parts.total.each_ref().map(six),
        frame: solved.frame(None, kept.system).at(middle),
    })
}

impl Path {
    fn of(&self, split: &Split, stress: &[f64; 6]) -> f64 {
        of_stress(self.shown, split.yields, stress, &split.frame)
    }

    /// Membrane and bending together where the reading `r` is.
    fn joined(&self, split: &Split, r: &Reading) -> f64 {
        let long = self.readings.last().map_or(1.0, |r| r.along);
        self.of(split, &split.joined(r.along / long))
    }

    pub(crate) fn chart(&self, words: &Words) -> Chart {
        let f = words.format;
        // No value: a gap.
        let shown = |r: &Reading, v: Option<f64>| {
            let v = v.map_or(f64::NAN, |v| f.to_display(self.what, v));
            [f.to_display(Q::Length, r.along), v]
        };
        let name = title(words, self.shown, self.own_axes);
        let own = |r: &Reading| shown(r, r.value);
        let mut series = vec![Series {
            name: name.to_owned(),
            points: self.readings.iter().map(own).collect(),
        }];
        if let Some(split) = &self.split {
            let membrane = self.of(split, &split.membrane);
            let mut line = |key, value: &dyn Fn(&Reading) -> f64| {
                series.push(Series {
                    name: tr(words.lang, key).to_owned(),
                    points: (self.readings.iter())
                        .map(|r| shown(r, Some(value(r))))
                        .collect(),
                });
            };
            line("ana_membrane", &|_| membrane);
            line("ana_membrane_bending", &|r| self.joined(split, r));
        }
        let axis = |title| Axis {
            title,
            logarithmic: false,
        };
        Chart {
            x: axis(head(tr(words.lang, "ana_col_distance"), f, Q::Length)),
            y: axis(head(name, f, self.what)),
            series,
        }
    }

    pub(crate) fn table(&self, words: &Words) -> Table {
        let f = words.format;
        let mut heads = vec![head(tr(words.lang, "ana_col_distance"), f, Q::Length)];
        heads.push(head(title(words, self.shown, self.own_axes), f, self.what));
        if self.split.is_some() {
            let name = tr(words.lang, "ana_membrane_bending");
            heads.push(head(name, f, self.what));
        }
        heads.extend(["X", "Y", "Z"].map(|axis| head(axis, f, Q::Length)));
        let row = |r: &Reading| {
            let mut row = vec![Cell::of(f, Q::Length, r.along)];
            row.push(number_cell(f, self.what, r.value));
            let joined = self.split.as_ref().map(|s| self.joined(s, r));
            row.extend(joined.map(|v| Cell::of(f, self.what, v)));
            row.extend(r.at.to_array().map(|v| Cell::of(f, Q::Length, v)));
            row
        };
        let rows = self.readings.iter().map(row).collect();
        Table { heads, rows }
    }

    /// The parts of the stress at both ends of the path.
    pub(crate) fn split_table(&self, words: &Words) -> Option<Table> {
        let split = self.split.as_ref()?;
        let (lang, f) = (words.lang, words.format);
        let heads = vec![
            title(words, self.shown, self.own_axes).to_owned(),
            head(tr(lang, "ana_at_start"), f, self.what),
            head(tr(lang, "ana_at_end"), f, self.what),
        ];
        let turned = split.bending.map(|v| -v);
        let rows = [
            ("ana_membrane", [split.membrane; 2]),
            ("ana_bending", [split.bending, turned]),
            (
                "ana_membrane_bending",
                [split.joined(0.0), split.joined(1.0)],
            ),
            ("ana_peak", [split.peak(0), split.peak(1)]),
            ("ana_total", split.total),
        ];
        let row = |(key, ends): (&str, [[f64; 6]; 2])| {
            let mut row = vec![Cell::text(tr(lang, key))];
            row.extend(ends.map(|s| Cell::of(f, self.what, self.of(split, &s))));
            row
        };
        let rows = rows.into_iter().map(row).collect();
        Some(Table { heads, rows })
    }
}

#[cfg(test)]
#[path = "reading_tests.rs"]
pub(crate) mod tests;
