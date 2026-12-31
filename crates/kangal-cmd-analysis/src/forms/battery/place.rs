// SPDX-License-Identifier: AGPL-3.0-or-later
//! The drawn bodies that are cells: which they are, their size and place,
//! what lies between them, and their skins for the pictures.

use super::why;
use crate::analysis::{Filled, Item, Load as Kept, Settings, SolvedBody, BATTERY_CELLS};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::engines::{BodyOf, Job, Parts};
use crate::forms::room::on_bodies;
use glam::DVec3;
use kangal_analysis::AnalysisError;
use std::f64::consts::{FRAC_PI_4, PI, TAU};
use std::sync::Arc;

/// Cells closer than this are taken so far apart, mm: no two touch with
/// their whole skins.
const LEAST_GAP: f64 = 0.05;
/// mm in a m.
const METRE: f64 = 1e-3;

/// What a cell looks like. It stands along one of the axes of the product.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Form {
    /// The axis (0 to 2), the diameter and the length.
    Round(usize, f64, f64),
    Block,
    /// It leans, or is neither.
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct CellBody {
    /// Its number among the bodies of the study.
    pub body: usize,
    pub name: String,
    pub form: Form,
    pub low: DVec3,
    pub high: DVec3,
    /// mm² and mm³.
    pub area: f64,
    pub volume: f64,
}

impl CellBody {
    fn of(body: usize, name: &str, triangles: impl Iterator<Item = [DVec3; 3]>) -> CellBody {
        let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let (mut area, mut volume) = (0.0, 0.0);
        for p in triangles {
            for q in p {
                (low, high) = (low.min(q), high.max(q));
            }
            area += 0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length();
            volume += p[0].cross(p[1]).dot(p[2]) / 6.0;
        }
        let size = high - low;
        CellBody {
            body,
            name: name.to_owned(),
            form: form(size, volume),
            low,
            high,
            area,
            volume,
        }
    }

    pub fn middle(&self) -> DVec3 {
        0.5 * (self.low + self.high)
    }
}

fn form(size: DVec3, volume: f64) -> Form {
    let alike = |a: f64, b: f64| (a - b).abs() <= 0.02 * a.max(b);
    let filled = volume / (size.x * size.y * size.z);
    if filled > 0.9 {
        return Form::Block;
    }
    let round = |k: &usize| alike(size[(k + 1) % 3], size[(k + 2) % 3]);
    // Of a flat can the two alike sides are the diameter, whatever its length.
    match (0..3).find(round) {
        Some(k) if (0.9..1.03).contains(&(filled / FRAC_PI_4)) => {
            Form::Round(k, 0.5 * (size[(k + 1) % 3] + size[(k + 2) % 3]), size[k])
        }
        _ => Form::Other,
    }
}

/// The one Battery Cells of the study.
pub(super) fn load<'a>(job: &'a Job) -> Result<(&'a Item<Kept>, Settings), AnalysisError> {
    let own = |l: &'a Item<Kept>| match &l.what {
        Kept::Form(Filled { of, settings }) if of.id == BATTERY_CELLS.id => Some((l, *settings)),
        _ => None,
    };
    let mut all = job.study.loads.iter().filter_map(own);
    match (all.next(), all.next()) {
        (Some(one), None) => Ok(one),
        (Some(_), Some(_)) => Err(why(
            "two Battery Cells stand in the study: all cells of a pack are of one kind, so pick \
             them all in one",
        )),
        _ => Err(why("say with Battery Cells which bodies are the cells")),
    }
}

/// The bodies that are cells, in the order they were picked; all bodies when
/// none was.
pub(super) fn cells(
    job: &Job,
    bodies: &[BodyOf],
    l: &Item<Kept>,
) -> Result<Vec<CellBody>, AnalysisError> {
    let supports = job.a.with_groups(&l.supports, &l.groups);
    let mut numbers: Vec<usize> = Vec::new();
    for on in on_bodies(job, bodies, &supports) {
        if !numbers.contains(&on.body) {
            numbers.push(on.body);
        }
    }
    if supports.is_empty() {
        numbers = (0..bodies.len()).collect();
    }
    if numbers.is_empty() {
        return Err(why("the bodies picked as cells take no part in the study"));
    }
    let of = |n: usize| {
        let b = &bodies[n];
        CellBody::of(n, b.name, b.solid.mesh.tris.iter().map(|t| t.p))
    };
    Ok(numbers.into_iter().map(of).collect())
}

/// Sorts `cells` as `order` says: `picked`, or along an axis, then along the
/// other two.
pub(super) fn sort(cells: &mut [CellBody], order: &str) {
    let first = match order {
        "x" => 0,
        "y" => 1,
        "z" => 2,
        _ => return,
    };
    // Places a tenth of a millimetre apart are the same.
    let key = |c: &CellBody| {
        let m = c.middle();
        [0, 1, 2].map(|k| (10.0 * m[(first + k) % 3]).round() as i64)
    };
    cells.sort_by_key(key);
}

/// What lies between two cells: heat it conducts for each W/(m·K) of the
/// filling, m, and what each sees of the other, m².
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Between {
    pub cells: [usize; 2],
    pub conducts: f64,
    pub sees: f64,
    /// mm.
    pub gap: f64,
}

/// The cells next to each other, no further apart than `reach`, mm.
pub(super) fn neighbours(cells: &[CellBody], reach: f64) -> Result<Vec<Between>, AnalysisError> {
    let mut out = Vec::new();
    for (i, a) in cells.iter().enumerate() {
        for (j, b) in cells.iter().enumerate().skip(i + 1) {
            let apart = (a.low - b.high).max(b.low - a.high);
            if apart.max_element() > reach {
                continue;
            }
            if let Some((conducts, sees, gap)) = between(a, b, apart)? {
                if gap <= reach {
                    out.push(Between {
                        cells: [i, j],
                        conducts: conducts * METRE,
                        sees: sees * METRE * METRE,
                        gap,
                    });
                }
            }
        }
    }
    Ok(out)
}

/// mm, mm² and the gap in mm; `None`: they do not face each other.
fn between(
    a: &CellBody,
    b: &CellBody,
    apart: DVec3,
) -> Result<Option<(f64, f64, f64)>, AnalysisError> {
    // How far they lie side by side along each axis.
    let shared = -apart;
    let facing = |k: usize, area: f64| {
        let gap = apart[k].max(LEAST_GAP);
        (area > 0.0).then_some((area / gap, area, gap))
    };
    match (a.form, b.form) {
        (Form::Round(k, d, _), Form::Round(m, e, _)) if k == m => {
            let across = (a.middle() - b.middle()).with_axis(k, 0.0).length();
            if shared[k] <= 0.0 {
                // One behind the other.
                let area = if across < 0.25 * d.min(e) {
                    FRAC_PI_4 * d.min(e).powi(2)
                } else {
                    0.0
                };
                return Ok(facing(k, area));
            }
            let gap = (across - 0.5 * (d + e)).max(LEAST_GAP);
            let w = gap + 0.5 * (d + e);
            // Two cylinders in a filling without end.
            let ratio = (4.0 * w * w - d * d - e * e) / (2.0 * d * e);
            let conducts = TAU * shared[k] / ratio.acosh();
            // By crossed strings, for the mean diameter.
            let mean = 0.5 * (d + e);
            let x = w / mean;
            let sees = mean * shared[k] * ((x * x - 1.0).sqrt() + (1.0 / x).asin() - x);
            debug_assert!(sees <= PI * mean * shared[k]);
            Ok(Some((conducts, sees, gap)))
        }
        (Form::Block, Form::Block) => {
            // The axis they are apart along.
            let k = (0..3)
                .max_by(|x, y| apart[*x].total_cmp(&apart[*y]))
                .unwrap_or(0);
            let [m, n] = [(k + 1) % 3, (k + 2) % 3];
            let area = shared[m].max(0.0) * shared[n].max(0.0);
            Ok(facing(k, area))
        }
        _ => Err(why(format!(
            "{} and {} are near each other, but how heat passes between them is only known for \
             round cells along one axis and for blocks, both upright in the axes of the product",
            a.name, b.name
        ))),
    }
}

/// The cells with one temperature each, at some times.
pub(super) fn picture(
    bodies: &[BodyOf],
    cells: &[CellBody],
    moments: impl Iterator<Item = (f64, Vec<f64>)>,
) -> (Fields, Parts) {
    let mut skin = Skin::default();
    let mut solved = Vec::new();
    let mut counts = Vec::with_capacity(cells.len());
    for c in cells {
        let b = &bodies[c.body];
        let (nodes, triangles) = (skin.nodes.len(), skin.triangles.len());
        for t in &b.solid.mesh.tris {
            let first = skin.nodes.len() as u32;
            skin.nodes.extend(t.p);
            skin.triangles.push([first, first + 1, first + 2]);
            skin.faces.push(t.face as u32);
        }
        counts.push(skin.nodes.len() - nodes);
        solved.extend(b.id.map(|body| SolvedBody {
            body,
            nodes: [nodes, skin.nodes.len()],
            skin: [triangles, skin.triangles.len()],
        }));
    }
    let step = |(at, kelvin): (f64, Vec<f64>)| Step {
        at,
        temperature: (kelvin.iter().zip(&counts))
            .flat_map(|(t, n)| std::iter::repeat_n(*t, *n))
            .collect(),
        ..Step::default()
    };
    let fields = Fields {
        steps: moments.map(step).collect(),
        skin: Arc::new(skin),
    };
    let parts = Parts {
        bodies: solved,
        ..Parts::default()
    };
    (fields, parts)
}

trait WithAxis {
    fn with_axis(self, k: usize, v: f64) -> Self;
}

impl WithAxis for DVec3 {
    fn with_axis(mut self, k: usize, v: f64) -> DVec3 {
        self[k] = v;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(form: Form, middle: DVec3, size: DVec3) -> CellBody {
        CellBody {
            body: 0,
            name: "Cell".into(),
            form,
            low: middle - 0.5 * size,
            high: middle + 0.5 * size,
            area: 1.0,
            volume: 1.0,
        }
    }

    #[test]
    fn a_drawn_cell_is_known_by_its_size() {
        let filled = |d: f64, l: f64| FRAC_PI_4 * d * d * l;
        let can = DVec3::new(18.6, 65.2, 18.6);
        assert_eq!(
            form(can, 0.98 * filled(18.6, 65.2)),
            Form::Round(1, 18.6, 65.2)
        );
        assert_eq!(
            form(DVec3::new(20.0, 90.0, 140.0), 0.97 * 252_000.0),
            Form::Block
        );
        assert_eq!(form(DVec3::splat(10.0), 300.0), Form::Other);
    }

    /// Against thin gaps, where plates and cylinders have simple limits.
    #[test]
    fn what_passes_between_two_cells() {
        let size = DVec3::new(20.0, 20.0, 70.0);
        let round = Form::Round(2, 20.0, 70.0);
        let a = cell(round, DVec3::ZERO, size);
        let b = cell(round, DVec3::new(22.0, 0.0, 0.0), size);
        let near = neighbours(&[a.clone(), b.clone()], 5.0).unwrap()[0];
        let by_hand = TAU * 0.07 / (2.0 * 1.21 - 1.0f64).acosh();
        assert!((near.conducts / by_hand - 1.0).abs() < 1e-9 && (near.gap - 2.0).abs() < 1e-9);
        assert!(near.sees > 0.0 && near.sees < 0.25 * PI * 0.02 * 0.07);
        // Too far, and the diagonal one a little further.
        assert!(neighbours(&[a.clone(), b], 1.0).unwrap().is_empty());
        let c = cell(round, DVec3::new(0.0, 0.0, 71.0), size);
        let behind = neighbours(&[a.clone(), c], 5.0).unwrap()[0];
        assert!((behind.sees - FRAC_PI_4 * 4e-4).abs() < 1e-9);

        let size = DVec3::new(30.0, 150.0, 100.0);
        let p = cell(Form::Block, DVec3::ZERO, size);
        let q = cell(Form::Block, DVec3::new(32.0, 50.0, 0.0), size);
        let flat = neighbours(&[p.clone(), q], 5.0).unwrap()[0];
        assert!((flat.conducts - 0.1 * 0.1 / 2e-3).abs() < 1e-9);
        assert!((flat.sees - 0.01).abs() < 1e-12);
        let near = cell(
            round,
            DVec3::new(26.0, 0.0, 0.0),
            DVec3::new(20.0, 20.0, 70.0),
        );
        assert!(neighbours(&[p, near], 5.0).is_err());
    }

    #[test]
    fn rows_follow_an_axis() {
        let at = |x: f64, y: f64| cell(Form::Block, DVec3::new(x, y, 0.0), DVec3::ONE);
        let mut all = vec![at(20.0, 0.0), at(0.0, 20.0), at(0.02, 0.0), at(20.0, 20.0)];
        sort(&mut all, "x");
        let known = [[0.02, 0.0], [0.0, 20.0], [20.0, 0.0], [20.0, 20.0]];
        assert_eq!(all.len(), known.len());
        for (c, [x, y]) in all.iter().zip(known) {
            let place = c.middle();
            assert!(place.distance(DVec3::new(x, y, 0.0)) < 1e-12, "{place}");
        }
    }
}
