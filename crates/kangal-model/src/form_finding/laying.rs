// SPDX-License-Identifier: AGPL-3.0-or-later
//! The net between the curves of a Form Finding, before it is brought into
//! balance, with what its sides lie on (docs/design/form-finding.md).

use crate::body::Failure;
use crate::gsd_surface::failure;
use glam::DVec3;
use kangal_form::{Net, NetError};
use kangal_kernel::gsd_surface::{
    corner_count, matched, paired, sides_of, Chain, Netting, Paced, Pair,
};

/// Fewest steps of a net across.
const FEWEST: usize = 8;

/// How many times the steps asked for a closed row has: about as fine as a
/// net inside the same curve.
const AROUND: usize = 3;

pub(super) struct Laid {
    pub net: Net,
    /// The rows are closed and without corners.
    smooth: bool,
    creases: [Vec<usize>; 2],
    /// The curves of the first and the last row and column.
    held: [Option<Paced>; 4],
}

fn length(chain: &Chain) -> f64 {
    chain.curves.iter().map(|c| c.length()).sum()
}

fn degenerate(_: NetError) -> Failure {
    "err_gsd_surface_degenerate".into()
}

/// A net inside a closed curve.
pub(super) fn inside(boundary: &Chain, cells: usize, corners_only: bool) -> Result<Laid, Failure> {
    if !boundary.closed {
        return Err("err_form_open".into());
    }
    if corners_only && corner_count(boundary) < 4 {
        return Err("err_form_four_corners".into());
    }
    let [bottom, right, top, left] = sides_of(boundary).map_err(failure)?;
    let long = [
        0.5 * (length(&bottom) + length(&top)),
        0.5 * (length(&left) + length(&right)),
    ];
    let steps = long.map(|l| {
        let own = cells as f64 * l / long[0].max(long[1]);
        (own.round() as usize).max(FEWEST)
    });
    let pair = |a: &Chain, b: Chain, steps: usize| paired(a, &b, steps).map_err(failure);
    let across: Pair = pair(&bottom, top.reversed(), steps[0])?;
    let up: Pair = pair(&left.reversed(), right, steps[1])?;
    let [low, high] = across.sides.each_ref().map(Paced::points);
    let [mut left, mut right] = up.sides.each_ref().map(Paced::points);
    // A corner belongs to two sides: the same point on both.
    let (wide, tall) = (low.len(), left.len());
    (left[0], left[tall - 1]) = (low[0], high[0]);
    (right[0], right[tall - 1]) = (low[wide - 1], high[wide - 1]);
    let back = |side: &[DVec3]| -> Vec<DVec3> { side.iter().rev().copied().collect() };
    let mut net = Net::inside([&low, &right, &back(&high), &back(&left)]).map_err(degenerate)?;
    if corners_only {
        for (n, held) in net.fixed.iter_mut().enumerate() {
            let (row, column) = (n / wide, n % wide);
            *held = [0, tall - 1].contains(&row) && [0, wide - 1].contains(&column);
        }
    }
    let [first, last] = across.sides;
    let [start, end] = up.sides;
    let held = if corners_only {
        [None, None, None, None]
    } else {
        [Some(first), Some(last), Some(start), Some(end)]
    };
    Ok(Laid {
        net,
        smooth: false,
        creases: [across.breaks, up.breaks],
        held,
    })
}

/// A net from one curve to another, both open or both closed.
pub(super) fn between(a: &Chain, b: &Chain, cells: usize) -> Result<Laid, Failure> {
    let [a, b] = matched(a, b).map_err(failure)?;
    let steps = if a.closed { AROUND * cells } else { cells };
    let pair = paired(&a, &b, steps).map_err(failure)?;
    let [mut from, mut to] = pair.sides.each_ref().map(Paced::points);
    if a.closed {
        from.pop();
        to.pop();
    }
    let gap = from.iter().zip(&to).map(|(p, q)| p.distance(*q));
    let gap = gap.sum::<f64>() / from.len() as f64;
    let step = 0.5 * (pair.sides[0].length() + pair.sides[1].length()) / steps as f64;
    let rows = ((gap / step).round() as usize).clamp(cells, 2 * cells);
    let rows = 2 * rows.div_ceil(2) + 1;
    let net = Net::between(&from, &to, rows, a.closed).map_err(degenerate)?;
    let [first, last] = pair.sides;
    Ok(Laid {
        net,
        smooth: pair.smooth,
        creases: [pair.breaks, Vec::new()],
        held: [Some(first), Some(last), None, None],
    })
}

impl Laid {
    /// What the sheet through `net`, the net of this one in balance, is made
    /// from.
    pub fn netting<'a>(&'a self, net: &'a Net) -> Netting<'a> {
        Netting {
            points: &net.points,
            wide: net.rows[1],
            round: net.round,
            smooth: self.smooth,
            creases: self.creases.each_ref().map(Vec::as_slice),
            held: self.held.each_ref().map(Option::as_ref),
        }
    }

    /// The points along every edge that nothing holds.
    pub fn free_edges(&self) -> Vec<Vec<u32>> {
        let [tall, wide] = self.net.rows;
        let at = |row: usize, column: usize| (row * wide + column) as u32;
        let row = |r: usize| (0..wide).map(|c| at(r, c)).collect::<Vec<u32>>();
        let column = |c: usize| (0..tall).map(|r| at(r, c)).collect::<Vec<u32>>();
        let mut out = Vec::new();
        if self.held[0].is_none() {
            out.extend([row(0), row(tall - 1)]);
        }
        if self.held[2].is_none() && !self.net.round {
            out.extend([column(0), column(wide - 1)]);
        }
        out
    }
}
