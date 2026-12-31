// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a solution is worst: the largest share of the error, the largest
//! jump of the stress, and elements of a bad shape where the stress is high.

use super::{BodyJudged, Quality};
use crate::i18n::tr;
use crate::picture::Words;
use crate::result_tables::number_cell;
use crate::table::{head, Cell, Table};
use crate::units::Quantity as Q;
use glam::DVec3;
use kangal_analysis::{QualityLimits, WorstElement};

/// So many places of each kind.
const EACH: usize = 3;
/// Places nearer to each other than so many elements are one.
const APART: f64 = 3.0;
/// A stress from this part of the largest one counts as high.
const HIGH: f64 = 0.5;
/// So many of the worst elements are looked through.
const LOOKED: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    Error,
    Jump,
    /// A bad shape under a high stress.
    Shape,
}

#[derive(Clone, Debug)]
pub(crate) struct Spot {
    pub(crate) why: Why,
    /// The place of its body among those judged, and the element.
    pub(crate) body: usize,
    pub(crate) element: usize,
    pub(crate) at: DVec3,
    /// The size of the element, mm.
    pub(crate) size: f64,
    /// Percent of the error, or MPa of the jump or of the stress.
    pub(crate) value: f64,
}

impl Why {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Why::Error => "ana_spot_error",
            Why::Jump => "ana_spot_jump",
            Why::Shape => "ana_spot_shape",
        }
    }
}

fn spot(body: usize, b: &BodyJudged, why: Why, element: usize, value: f64) -> Option<Spot> {
    Some(Spot {
        why,
        body,
        element,
        at: b.meshed.middle(element)?,
        size: b.meshed.size_of(element)?,
        value,
    })
}

/// The largest of `values` that lie apart from each other.
fn largest(q: &Quality, why: Why, values: impl Fn(&BodyJudged) -> &[f64]) -> Vec<Spot> {
    let mut all: Vec<(usize, usize, f64)> = Vec::new();
    for (i, b) in q.bodies.iter().enumerate() {
        all.extend(values(b).iter().enumerate().map(|(e, v)| (i, e, *v)));
    }
    all.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut out: Vec<Spot> = Vec::new();
    for (i, e, v) in all.into_iter().filter(|a| a.2 > 0.0) {
        let Some(own) = spot(i, &q.bodies[i], why, e, v) else {
            continue;
        };
        let near = |s: &Spot| s.body == i && s.at.distance(own.at) < APART * own.size.max(s.size);
        if !out.iter().any(near) {
            out.push(own);
        }
        if out.len() == EACH {
            break;
        }
    }
    out
}

/// The elements beyond a limit of shape where the stress is high, the
/// highest first.
fn bad_shapes(q: &Quality, limits: &QualityLimits) -> Vec<Spot> {
    let mut out = Vec::new();
    for (i, b) in q.bodies.iter().enumerate() {
        let most = b.judged.stress.iter().copied().fold(0.0, f64::max);
        let worst = b.meshed.quality_within(limits, LOOKED);
        let worst: Vec<WorstElement> = worst.map_or_else(|_| Vec::new(), |r| r.worst);
        let doubtful = b.meshed.outside_of(
            kangal_analysis::Shown {
                cut: None,
                doubtful: true,
            },
            limits,
        );
        // The worst ones are listed also when nothing is wrong with them.
        let marked = doubtful.map_or(0, |o| o.elements);
        let own = worst.iter().take(marked).filter_map(|w| {
            let stress = *b.judged.stress.get(w.element)?;
            let high = stress > HIGH * most;
            high.then(|| spot(i, b, Why::Shape, w.element, stress))?
        });
        out.extend(own);
    }
    out.sort_by(|a, b| b.value.total_cmp(&a.value));
    out.truncate(EACH);
    out
}

/// Where to look, by kind.
pub(crate) fn spots(q: &Quality, limits: &QualityLimits) -> Vec<Spot> {
    let mut out = largest(q, Why::Error, |b| &b.judged.share);
    if q.modes.is_empty() {
        out.extend(largest(q, Why::Jump, |b| &b.judged.jump));
        out.extend(bad_shapes(q, limits));
    }
    out
}

pub(crate) fn table(q: &Quality, spots: &[Spot], words: &Words) -> Table {
    let (lang, f) = (words.lang, words.format);
    let several = q.bodies.len() > 1;
    let mut heads = vec![tr(lang, "ana_col_what").to_owned()];
    if several {
        heads.push(tr(lang, "ana_col_body").to_owned());
    }
    heads.push(tr(lang, "ana_col_value").to_owned());
    heads.push(head(tr(lang, "ana_col_element_size"), f, Q::Length));
    let row = |s: &Spot| {
        let mut cells = vec![Cell::text(tr(lang, s.why.key()))];
        if several {
            cells.push(Cell::text(&q.bodies[s.body].name));
        }
        cells.push(Cell::text(match s.why {
            Why::Error => format!("{:.1} %", s.value),
            Why::Jump | Why::Shape => f.result(Q::Pressure, s.value),
        }));
        cells.push(number_cell(f, Q::Length, Some(s.size)));
        cells
    };
    Table {
        rows: spots.iter().map(row).collect(),
        heads,
    }
}
