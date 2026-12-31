// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values at a point carried by shape functions, with or without keeping the
//! volume integral. See docs/design/field-exchange.md.

use super::rows::{check_options, check_values, totals, Rows};
use super::{MapError, MapOptions, MapReport, Mapped, Outside, PointReport, Totals};
use crate::shape::volume_points;
use crate::{
    check_shapes, element_volumes, node_volumes, ElementSearch, Field, FieldKind, FieldLocation,
    FieldSeries, Mesh, MeshFault, Place,
};

/// Weights from the nodes or elements of a source mesh to those of a target.
/// Built once, used for every field and step on the same pair of meshes.
///
/// * To nodes: the source value at the node.
/// * To elements: the mean over the element.
/// * From nodes: the shape functions of the element that holds the point.
/// * From elements: the value of the element that holds the point; the mean
///   of all that hold it when it lies on their common boundary.
pub struct FieldMap {
    from: FieldLocation,
    to: FieldLocation,
    rows: Rows,
    points: PointReport,
    /// Volume that belongs to each source and target item.
    source_volumes: Vec<f64>,
    target_volumes: Vec<f64>,
    options: MapOptions,
}

impl FieldMap {
    pub fn new(
        source: &Mesh,
        from: FieldLocation,
        target: &Mesh,
        to: FieldLocation,
        options: &MapOptions,
    ) -> Result<FieldMap, MapError> {
        check_options(options)?;
        let search = ElementSearch::new(source).map_err(MapError::Source)?;
        check_shapes(target).map_err(MapError::Target)?;
        let source_volumes = volumes(source, from)?;
        let target_volumes = volumes(target, to)?;
        let mut map = FieldMap {
            from,
            to,
            rows: Rows::default(),
            points: PointReport::default(),
            source_volumes,
            target_volumes,
            options: *options,
        };
        match to {
            FieldLocation::Node => {
                for &p in &target.nodes {
                    map.add_row(&search, &[(p, 1.0)]);
                }
            }
            FieldLocation::Element => {
                for (element, ty, conn) in target.elements() {
                    let mut points = volume_points(target, ty, conn);
                    let volume: f64 = points.iter().map(|r| r.1).sum();
                    // The corners are checked; curved edges can still fold an
                    // element to nothing.
                    if !(volume > 0.0) {
                        return Err(MapError::Target(MeshFault::NotPositive { element }));
                    }
                    points.iter_mut().for_each(|p| p.1 /= volume);
                    map.add_row(&search, &points);
                }
            }
        }
        Ok(map)
    }

    fn add_row(&mut self, search: &ElementSearch, points: &[([f64; 3], f64)]) {
        let mut row = Vec::new();
        let mut whole = true;
        for &(p, share) in points {
            let places = search.places(p);
            if !self.points.note(places.first(), self.options.tolerance) {
                whole = false;
                continue;
            }
            match self.from {
                FieldLocation::Node => add_shape(&mut row, search, &places[0], share),
                FieldLocation::Element => {
                    let part = share / places.len() as f64;
                    row.extend(places.iter().map(|q| (q.element as u32, part)));
                }
            }
        }
        if !whole {
            self.points.outside.push(self.rows.len() as u32);
            row.clear();
        }
        self.rows.push(row);
    }

    /// Where the target points were found.
    pub fn points(&self) -> &PointReport {
        &self.points
    }

    /// Map a stored field.
    pub fn apply_field(&self, field: &Field) -> Result<Mapped, MapError> {
        if field.location != self.from {
            return Err(MapError::WrongLocation {
                expected: self.from,
            });
        }
        self.apply(field.kind, &field.data)
    }

    /// Map values given item by item. Totals are compared but not corrected.
    pub fn apply(&self, kind: FieldKind, values: &[f64]) -> Result<Mapped, MapError> {
        let n = kind.components();
        check_values(values, n * self.source_volumes.len())?;
        let mut out = vec![0.0; n * self.rows.len()];
        for (i, item) in out.chunks_exact_mut(n).enumerate() {
            for (id, w) in self.rows.row(i) {
                for (c, v) in item.iter_mut().enumerate() {
                    *v += w * values[n * id + c];
                }
            }
        }
        let fill = match self.options.outside {
            Outside::Missing => f64::NAN,
            Outside::Value(v) => v,
        };
        for &i in &self.points.outside {
            out[n * i as usize..n * (i as usize + 1)].fill(fill);
        }
        let lacking = !self.points.outside.is_empty() && fill.is_nan();
        let totals = (!lacking).then(|| {
            let (source, scale) = totals(values, n, |i| self.source_volumes[i]);
            let (target, _) = totals(&out, n, |i| self.target_volumes[i]);
            Totals {
                source,
                target,
                scale,
            }
        });
        Ok(Mapped {
            values: out,
            report: MapReport {
                points: self.points.clone(),
                totals,
                correction: Vec::new(),
            },
            lacking,
        })
    }

    /// Map a density (heat per volume, force per volume) and then change
    /// every value by the same part of its size, up or down, so that the
    /// volume integral of each component is that of the source. Zero stays
    /// zero. Refused when values are missing or when the part is larger than
    /// [`MapOptions::max_correction`].
    pub fn apply_keeping_total(&self, kind: FieldKind, values: &[f64]) -> Result<Mapped, MapError> {
        let mut mapped = self.apply(kind, values)?;
        let Some(sums) = mapped.report.totals.as_mut() else {
            return Err(MapError::Outside {
                count: self.points.outside.len(),
                largest_distance: self.points.largest_distance,
            });
        };
        let n = kind.components();
        for c in 0..n {
            let gap = sums.source[c] - sums.target[c];
            // Total that a change by the whole size of each value brings.
            let reach: f64 = mapped
                .values
                .chunks_exact(n)
                .zip(&self.target_volumes)
                .map(|(item, v)| v * item[c].abs())
                .sum();
            let part = if gap == 0.0 {
                0.0
            } else if reach > 0.0 {
                gap / reach
            } else {
                f64::INFINITY
            };
            if part.abs() > self.options.max_correction {
                return Err(MapError::CorrectionTooLarge {
                    component: c,
                    needed: part.abs(),
                    allowed: self.options.max_correction,
                });
            }
            for item in mapped.values.chunks_exact_mut(n) {
                item[c] += part * item[c].abs();
            }
            mapped.report.correction.push(part);
        }
        sums.target = totals(&mapped.values, n, |i| self.target_volumes[i]).0;
        Ok(mapped)
    }

    /// Map every step of a series; refused when a target value is missing.
    /// One report per step.
    pub fn apply_series(
        &self,
        series: &FieldSeries,
    ) -> Result<(FieldSeries, Vec<MapReport>), MapError> {
        if series.info().location != self.from {
            return Err(MapError::WrongLocation {
                expected: self.from,
            });
        }
        let mut info = series.info().clone();
        info.location = self.to;
        let mut out = FieldSeries::new(
            info,
            series.step_kind(),
            self.rows.len(),
            series.precision(),
        );
        let mut reports = Vec::with_capacity(series.len());
        for (i, step) in series.steps().iter().enumerate() {
            let mapped = self.apply(series.info().kind, &series.values(i))?;
            reports.push(mapped.report.clone());
            let values = mapped.complete()?;
            // The steps come from a valid series and the values are finite
            // unless they overflowed.
            out.push(step.clone(), &values)
                .map_err(|_| MapError::NotFinite { index: i })?;
        }
        Ok((out, reports))
    }
}

/// Add the shape functions at `place`, times `share`, to a row.
pub(super) fn add_shape(
    row: &mut Vec<(u32, f64)>,
    search: &ElementSearch,
    place: &Place,
    share: f64,
) {
    row.extend(search.weights(place).map(|(n, w)| (n, share * w)));
}

fn volumes(mesh: &Mesh, location: FieldLocation) -> Result<Vec<f64>, MapError> {
    match location {
        FieldLocation::Node => Ok(node_volumes(mesh)),
        FieldLocation::Element if mesh.blocks.len() > 1 => Err(MapError::SeveralBlocks),
        FieldLocation::Element => Ok(element_volumes(mesh)),
    }
}
