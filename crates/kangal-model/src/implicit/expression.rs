// SPDX-License-Identifier: AGPL-3.0-or-later
//! An expression as it is meshed for display, whoever wrote it: a feature's
//! dialog or a graph (docs/design/artisan-core.md §20).

use super::*;

/// An expression with its leaves bound, ready to be meshed.
pub(crate) struct Expression {
    pub graph: Graph,
    pub root: NodeId,
    pub bounds: (DVec3, DVec3),
    pub sources: Vec<LeafSource>,
    pub params: Vec<Param>,
}

/// The preview of an expression no feature dialog wrote (a graph's): cells
/// of `cell`, or half its thinnest wall when that is 0.
pub(crate) fn made_from(e: Expression, cell: f64) -> Result<(Made, Option<Failure>), Failure> {
    grids::check_reach(&e.graph, e.root)?;
    let thin = e.graph.thinnest(e.root);
    let diag = (e.bounds.1 - e.bounds.0).length() / 100.0;
    let cell = if cell > 0.0 {
        cell
    } else {
        let wall = thin.map_or(diag, |t| (0.5 * t).min(diag));
        wall.max(diag / 20.0).max(1e-4)
    };
    previewed(e, cell, thin, PREVIEW_MAX_CELLS, COARSEN_STEPS, false).map(|(m, n, _)| (m, n))
}
