// SPDX-License-Identifier: AGPL-3.0-or-later
//! Totals per node (forces, heat flows) handed to the nodes of another mesh
//! without losing any. See docs/design/field-exchange.md.

use super::field_map::add_shape;
use super::rows::{check_options, check_values, totals, Rows};
use super::{MapError, MapOptions, MapReport, Mapped, PointReport, Totals};
use crate::{ElementSearch, FieldKind, Mesh, Place};

/// Spreads a load at each source point over the nodes of the target element
/// that holds it, by the shape functions. They add up to one, so the total is
/// kept; inside straight elements the moment is kept as well.
///
/// A load outside the target but within the tolerance goes to the nearest
/// point of the skin. One farther away is lost: it is listed, the totals show
/// it, and [`Mapped::complete`] refuses.
pub struct LoadMap {
    rows: Rows,
    /// Where each source point was found.
    places: Vec<Option<Place>>,
    target_nodes: usize,
    tolerance: f64,
}

impl LoadMap {
    /// `points` are the places of the loads, for example the nodes of the
    /// source mesh.
    pub fn new(points: &[[f64; 3]], target: &Mesh, tolerance: f64) -> Result<LoadMap, MapError> {
        check_options(&MapOptions::new(tolerance))?;
        let search = ElementSearch::new(target).map_err(MapError::Target)?;
        let mut rows = Rows::default();
        let mut places = Vec::with_capacity(points.len());
        for &p in points {
            let place = search.locate(p);
            let mut row = Vec::new();
            if let Some(q) = place.as_ref().filter(|q| q.distance <= tolerance) {
                add_shape(&mut row, &search, q, 1.0);
            }
            rows.push(row);
            places.push(place);
        }
        Ok(LoadMap {
            rows,
            places,
            target_nodes: target.nodes.len(),
            tolerance,
        })
    }

    /// Spread the loads, item by item in the order of the points. The report
    /// covers the points that carry a load.
    pub fn apply(&self, kind: FieldKind, loads: &[f64]) -> Result<Mapped, MapError> {
        let n = kind.components();
        check_values(loads, n * self.rows.len())?;
        let mut out = vec![0.0; n * self.target_nodes];
        let mut points = PointReport::default();
        for (i, load) in loads.chunks_exact(n).enumerate() {
            if load.iter().all(|v| *v == 0.0) {
                continue;
            }
            if !points.note(self.places[i].as_ref(), self.tolerance) {
                points.outside.push(i as u32);
            }
            for (node, w) in self.rows.row(i) {
                for (c, v) in load.iter().enumerate() {
                    out[n * node + c] += w * v;
                }
            }
        }
        let (source, scale) = totals(loads, n, |_| 1.0);
        let (target, _) = totals(&out, n, |_| 1.0);
        let lacking = !points.outside.is_empty();
        Ok(Mapped {
            values: out,
            report: MapReport {
                points,
                totals: Some(Totals {
                    source,
                    target,
                    scale,
                }),
                correction: Vec::new(),
            },
            lacking,
        })
    }
}
