// SPDX-License-Identifier: AGPL-3.0-or-later
//! What studies took on this computer, and what the next one will take
//! (docs/design/told-before.md). Nothing is known before the first one of a
//! kind; with every further one the foretelling holds better. The list stays
//! on the computer: a front end keeps it with the preferences of its user.

use serde::{Deserialize, Serialize};

/// The key a front end keeps the list under.
pub const PAST_KEY: &str = "past_runs";
/// So many are kept in all, and so many of a kind are looked at.
const KEPT: usize = 400;
const LOOKED_AT: usize = 20;
/// With fewer runs the span is half to double.
const ENOUGH: usize = 5;
/// Meshes that differ by less say nothing of how the equations grow.
const APART: f64 = 1.2;
/// How the memory and the work of a factor grow with the elements of a compact
/// body, while no two meshes of it say so.
const GROWTH: [f64; 2] = [4.0 / 3.0, 2.0];
/// The kind of a mesh that was made without a study.
const MESH: &str = "mesh";
/// The time of a mesh from a few others, against the middle of them: of the
/// same part, and of other parts. A part whose first try fails takes many
/// times as long as one of the same size that succeeds at once.
const OWN: [f64; 2] = [0.5, 2.0];
const OTHER: [f64; 2] = [0.2, 10.0];

/// One study as it was computed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Past {
    /// Its kind, with the order of its elements.
    pub kind: String,
    /// The permanent id of the part or product.
    pub part: String,
    pub elements: usize,
    pub threads: usize,
    /// Without the mesh.
    pub seconds: f64,
    /// Of the meshes made for it, if any were.
    pub mesh_seconds: Option<f64>,
    /// The factors made: 0 when all was solved by iteration.
    pub factors: usize,
    /// The memory of the largest.
    pub bytes: usize,
    /// The multiplications of all of them.
    pub work: f64,
}

/// A study to be computed.
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
    pub kind: &'a str,
    pub part: &'a str,
    pub elements: usize,
    pub threads: usize,
    /// Its mesh has to be made first.
    pub meshes: bool,
    /// Nobody knows how many rounds it takes: the time of one is told.
    pub by_round: bool,
}

/// From, most likely, up to.
pub type Span = [f64; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Told {
    /// The memory of the equations; none when they are solved by iteration.
    pub bytes: Option<f64>,
    /// Of the whole study, or of one round, s.
    pub seconds: Span,
    /// The runs this comes from.
    pub runs: usize,
}

/// What a mesh will take.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshTold {
    pub seconds: Span,
    /// The meshes this comes from.
    pub runs: usize,
    /// They are of the same part.
    pub own: bool,
}

/// All that is known, the oldest first.
#[derive(Clone, Debug, Default)]
pub struct History {
    runs: Vec<Past>,
    changed: bool,
}

/// What the time of a run is made of: its elements and its multiplications.
#[derive(Clone, Copy)]
struct Point {
    elements: f64,
    work: f64,
    seconds: f64,
}

impl Point {
    fn row(&self) -> [f64; 3] {
        [1.0, self.elements, self.work]
    }
}

impl History {
    pub fn add(&mut self, run: Past) {
        let good = run.seconds.is_finite() && run.seconds > 0.0 && run.work.is_finite();
        if !good || run.elements == 0 {
            return;
        }
        self.runs.push(run);
        let too_many = self.runs.len().saturating_sub(KEPT);
        self.runs.drain(..too_many);
        self.changed = true;
    }

    /// A mesh of `part` was made by itself, of which `elements` were foreseen.
    pub fn add_mesh(&mut self, part: &str, elements: usize, threads: usize, seconds: f64) {
        self.add(Past {
            kind: MESH.to_owned(),
            part: part.to_owned(),
            elements,
            threads,
            seconds,
            mesh_seconds: Some(seconds),
            factors: 0,
            bytes: 0,
            work: 0.0,
        });
    }

    /// What a mesh of `part` with about `n` elements will take; `None`: none was
    /// made on this computer.
    ///
    /// Decision: it is told from what meshes really took here and never from a
    /// rule for all computers, and as a span: nobody knows before how many tries
    /// a part needs.
    pub fn tell_mesh(&self, part: &str, n: usize, threads: usize) -> Option<MeshTold> {
        let mut all: Vec<&Past> = (self.runs.iter().rev())
            .filter(|r| r.mesh_seconds.is_some())
            .collect();
        // Of the same part and with as many threads, as far as there are any.
        let own = all.iter().any(|r| r.part == part);
        all.retain(|r| !own || r.part == part);
        // Those made by themselves are kept with the elements foreseen, as `n` is.
        let by_itself = own && all.iter().any(|r| r.kind == MESH);
        all.retain(|r| !by_itself || r.kind == MESH);
        let alike = all.iter().any(|r| r.threads == threads);
        all.retain(|r| !alike || r.threads == threads);
        all.truncate(LOOKED_AT);
        let each = |r: &&Past| Some(r.mesh_seconds? / r.elements as f64);
        let mut each: Vec<f64> = all.iter().filter_map(each).collect();
        each.sort_by(f64::total_cmp);
        let at = |part: f64| place_in(&each, part).map(|s| s * n as f64);
        let middle = at(0.5)?;
        let span = if own { OWN } else { OTHER };
        let [least, most] = span.map(|by| by * middle);
        let seconds = match (each.len() >= ENOUGH, own) {
            (true, true) => [at(0.1)?, middle, at(0.9)?],
            (true, false) => [at(0.0)?, middle, at(1.0)?.max(most)],
            _ => [least, middle, most],
        };
        Some(MeshTold {
            seconds,
            runs: each.len(),
            own,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    /// Forgets all.
    pub fn wipe(&mut self) {
        self.changed |= !self.runs.is_empty();
        self.runs.clear();
    }

    /// The list to store, once, after it changed.
    pub fn take_change(&mut self) -> Option<String> {
        std::mem::take(&mut self.changed)
            .then(|| serde_json::to_string(&self.runs).unwrap_or_default())
    }

    /// The list a front end kept; one it cannot read is none.
    pub fn from_json(text: &str) -> History {
        History {
            runs: serde_json::from_str(text).unwrap_or_default(),
            changed: false,
        }
    }

    /// What `ask` will take; `None`: none of its kind was computed here with
    /// as many threads.
    pub fn tell(&self, ask: &Ask) -> Option<Told> {
        let same = |r: &&Past| r.kind == ask.kind && r.threads == ask.threads;
        let runs: Vec<&Past> = self
            .runs
            .iter()
            .rev()
            .filter(same)
            .take(LOOKED_AT)
            .collect();
        let n = ask.elements as f64;
        let far = |r: &Past| (n / r.elements as f64).ln().abs();
        let near = *(runs.iter()).min_by(|a, b| far(a).total_cmp(&far(b)))?;
        let grown = n / near.elements as f64;
        let [memory, work] = growth(&runs, ask.part);
        let rounds = |r: &Past| match ask.by_round {
            true => r.factors.max(1) as f64,
            false => 1.0,
        };
        let point = |r: &Past| Point {
            elements: r.elements as f64,
            work: r.work / rounds(r),
            seconds: r.seconds / rounds(r),
        };
        let wanted = Point {
            elements: n,
            work: point(near).work * grown.powf(work),
            seconds: 0.0,
        };
        let points: Vec<Point> = runs.iter().map(|r| point(r)).collect();
        let mut seconds = span(&points, point(near), &wanted);
        if ask.meshes && !ask.by_round {
            let mesh = self.tell_mesh(ask.part, ask.elements, ask.threads);
            let mesh = mesh.map_or([0.0; 3], |m| m.seconds);
            seconds.iter_mut().zip(mesh).for_each(|(s, m)| *s += m);
        }
        Some(Told {
            bytes: (near.bytes > 0).then(|| near.bytes as f64 * grown.powf(memory)),
            seconds,
            runs: runs.len(),
        })
    }
}

/// The exponents of the memory and of the work over the elements: of the last
/// two meshes of `part` that differ, else of a compact body.
fn growth(runs: &[&Past], part: &str) -> [f64; 2] {
    let mut own = (runs.iter()).filter(|r| r.part == part && r.bytes > 0 && r.work > 0.0);
    let Some(last) = own.next() else {
        return GROWTH;
    };
    let ratio = |r: &Past| last.elements as f64 / r.elements as f64;
    let Some(before) = own.find(|r| ratio(r).max(1.0 / ratio(r)) >= APART) else {
        return GROWTH;
    };
    let of = |a: f64, b: f64| (a / b).ln() / ratio(before).ln();
    let each = |r: &Past| r.work / r.factors.max(1) as f64;
    [
        of(last.bytes as f64, before.bytes as f64).clamp(1.0, 2.0),
        of(each(last), each(before)).clamp(1.0, 3.0),
    ]
}

/// The time of `wanted` after the runs `points`, of which `near` is alike in
/// size.
fn span(points: &[Point], near: Point, wanted: &Point) -> Span {
    // Between growing as the elements and growing as the multiplications.
    let ends = {
        let by_elements = near.seconds * wanted.elements / near.elements;
        let by_work = match near.work > 0.0 {
            true => near.seconds * wanted.work / near.work,
            false => by_elements,
        };
        [by_elements.min(by_work), by_elements.max(by_work)]
    };
    let Some(law) = law(points) else {
        return [ends[0] / 2.0, (ends[0] * ends[1]).sqrt(), ends[1] * 2.0];
    };
    let raw = at(&law, wanted);
    // How far each run is off what the others would have told of it.
    let mut off: Vec<f64> = Vec::new();
    for i in 0..points.len() {
        let mut others = points.to_vec();
        let own = others.swap_remove(i);
        let told = self::law(&others).map(|l| at(&l, &own));
        off.extend(told.filter(|t| *t > 0.0).map(|t| (own.seconds / t).ln()));
    }
    off.sort_by(f64::total_cmp);
    let place = |part: f64| place_in(&off, part).map(f64::exp);
    match (place(0.1), place(0.5), place(0.9)) {
        (Some(least), Some(middle), Some(most)) if off.len() >= ENOUGH => {
            [raw * least, raw * middle, raw * most]
        }
        _ => [raw / 2.0, raw, raw * 2.0],
    }
}

fn at(law: &[f64; 3], p: &Point) -> f64 {
    law.iter().zip(p.row()).map(|(a, x)| a * x).sum()
}

/// The value at `part` of the way through `sorted`, straight between two.
fn place_in(sorted: &[f64], part: f64) -> Option<f64> {
    let last = sorted.len().checked_sub(1)?;
    let at = part * last as f64;
    let below = at.floor() as usize;
    let above = (below + 1).min(last);
    Some(sorted[below] + (at - below as f64) * (sorted[above] - sorted[below]))
}

/// The time as a sum of parts, each not negative: one of its own, one of the
/// elements and one of the multiplications, with the least squares of the
/// RELATIVE errors, else the small runs would count nothing. `None`: fewer
/// than three sizes were computed.
fn law(points: &[Point]) -> Option<[f64; 3]> {
    let mut sizes: Vec<f64> = points.iter().map(|p| p.elements).collect();
    sizes.sort_by(f64::total_cmp);
    sizes.dedup_by(|a, b| *a / *b < APART);
    if sizes.len() < 3 {
        return None;
    }
    // Every column by its largest number, so that they are alike.
    let most = points.iter().fold([0.0f64; 3], |m, p| {
        let row = p.row();
        [0, 1, 2].map(|i| m[i].max(row[i]))
    });
    let rows: Vec<[f64; 3]> = points
        .iter()
        .map(|p| {
            let row = p.row();
            [0, 1, 2].map(|i| match most[i] > 0.0 {
                true => row[i] / most[i] / p.seconds,
                false => 0.0,
            })
        })
        .collect();
    // The least one is that of some of the columns alone: try all choices.
    let mut best: Option<(f64, [f64; 3])> = None;
    for choice in 1u8..8 {
        let on: Vec<usize> = (0..3).filter(|i| choice >> i & 1 == 1).collect();
        let Some(a) = least_squares(&rows, &on) else {
            continue;
        };
        let miss = |r: &[f64; 3]| (r.iter().zip(&a).map(|(r, a)| r * a).sum::<f64>() - 1.0).powi(2);
        let left: f64 = rows.iter().map(miss).sum();
        if best.is_none_or(|b| left < b.0) {
            best = Some((left, a));
        }
    }
    let (_, a) = best?;
    Some([0, 1, 2].map(|i| if most[i] > 0.0 { a[i] / most[i] } else { 0.0 }))
}

/// The numbers of the columns `on` that bring every row nearest to 1; `None`
/// when one is negative or they do not follow from the rows.
fn least_squares(rows: &[[f64; 3]], on: &[usize]) -> Option<[f64; 3]> {
    let n = on.len();
    let mut m = [[0.0f64; 4]; 3];
    for r in rows {
        for (i, a) in on.iter().enumerate() {
            for (k, b) in on.iter().enumerate() {
                m[i][k] += r[*a] * r[*b];
            }
            m[i][3] += r[*a];
        }
    }
    let size: [f64; 3] = [0, 1, 2].map(|i| m[i][i]);
    for i in 0..n {
        // Symmetric and not negative: no exchange of rows is needed.
        if m[i][i] <= 1e-9 * size[i] || size[i] <= 0.0 {
            return None;
        }
        for k in i + 1..n {
            let part = m[k][i] / m[i][i];
            for c in i..4 {
                m[k][c] -= part * m[i][c];
            }
        }
    }
    let mut out = [0.0; 3];
    for i in (0..n).rev() {
        let above: f64 = (i + 1..n).map(|k| m[i][k] * out[on[k]]).sum();
        out[on[i]] = (m[i][3] - above) / m[i][i];
    }
    out.iter().all(|a| *a >= 0.0).then_some(out)
}

/// A time as nobody can know it better: `about 4 min`, never seconds after
/// minutes.
pub fn about(seconds: f64) -> String {
    let to = |step: f64, unit: f64| ((seconds / unit / step).round() * step).max(step);
    match seconds {
        s if s < 10.0 => format!("{} s", to(1.0, 1.0)),
        s if s < 57.5 => format!("{} s", to(5.0, 1.0)),
        s if s < 570.0 => format!("{} min", to(1.0, 60.0)),
        s if s < 3450.0 => format!("{} min", to(5.0, 60.0)),
        s if s < 34200.0 => format!("{} h", to(0.5, 3600.0)),
        _ => format!("{} h", to(1.0, 3600.0)),
    }
}

#[cfg(test)]
#[path = "past_tests.rs"]
mod tests;
