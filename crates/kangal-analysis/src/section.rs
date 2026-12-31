// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part cut open by a plane, and the surface where a result has one
//! value, both with the values of nodal results at their points
//! (docs/design/analysis-results-kept.md, "Pictures").

use crate::Meshed;
use glam::DVec3;
use kangal_field::{FieldKind, Mesh};
use kangal_heat::LinearPieces;
use kangal_post::{
    cut_away, iso_surface, FieldInfo, Location, Model, Plane, PostError, Quantity, ResultField,
    Sheet,
};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Triangles in the part with values at their points.
#[derive(Clone, Debug, Default)]
pub struct Cut {
    /// On the part as designed.
    pub points: Vec<DVec3>,
    /// For each of the nodal results given, its value at each point.
    pub values: Vec<Vec<f64>>,
    /// Outwards; those from `cap` on are the cut itself.
    pub triangles: Vec<[u32; 3]>,
    pub cap: usize,
}

/// A result with a value for each node.
fn nodal(model: &Model, data: &[f64]) -> Result<ResultField, PostError> {
    let info = FieldInfo::default();
    ResultField::new(model, info, Location::Node, FieldKind::Scalar, data.into())
}

/// Adds the triangles of `sheet` with the values of `fields`.
fn add(
    out: &mut Cut,
    model: &Model,
    sheet: &Sheet,
    fields: &[ResultField],
) -> Result<(), PostError> {
    // The points come in the same order with and without values.
    let plain = sheet.plain();
    let first = out.points.len() as u32;
    out.points.extend(plain.points);
    let shifted = plain.triangles.iter().map(|t| t.map(|n| n + first));
    out.triangles.extend(shifted);
    for (all, field) in out.values.iter_mut().zip(fields) {
        all.extend(sheet.paint(model, field, Quantity::Component(0))?.values);
    }
    Ok(())
}

fn collect(model: &Model, sheets: &[&Sheet], fields: &[ResultField]) -> Result<Cut, PostError> {
    let mut out = Cut {
        values: vec![Vec::new(); fields.len()],
        ..Cut::default()
    };
    for sheet in sheets {
        out.cap = out.triangles.len();
        add(&mut out, model, sheet, fields)?;
    }
    Ok(out)
}

/// How results run between the nodes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Between {
    /// As the elements have it.
    #[default]
    Elements,
    /// Linear in the pieces the temperatures of a course over time are
    /// computed on.
    Pieces,
}

impl Between {
    pub(crate) fn read(self, of: &Meshed) -> Read {
        match (self == Between::Pieces).then(|| of.in_pieces()).flatten() {
            Some(pieces) => Read::Pieces(Box::new(pieces)),
            None => Read::Whole(of.mesh.clone()),
        }
    }
}

/// The elements results are read in.
#[derive(Clone, Debug)]
pub(crate) enum Read {
    Whole(Arc<Mesh>),
    Pieces(Box<LinearPieces>),
}

impl Read {
    pub fn mesh(&self) -> Arc<Mesh> {
        match self {
            Read::Whole(mesh) => mesh.clone(),
            Read::Pieces(own) => Arc::new(own.mesh.clone()),
        }
    }

    /// `of` with a value for each node of the part, for each node of [`Read::mesh`].
    pub fn values<'a>(&self, of: &'a [f64]) -> Cow<'a, [f64]> {
        match self {
            Read::Pieces(own) if own.added() > 0 => Cow::Owned(own.widened(of)),
            _ => Cow::Borrowed(of),
        }
    }

    /// Shares of nodes of [`Read::mesh`] as shares of those of the part, each once.
    pub fn told(&self, mix: impl Iterator<Item = (u32, f64)>) -> Vec<(u32, f64)> {
        let Read::Pieces(own) = self else {
            return mix.collect();
        };
        let mut out: BTreeMap<u32, f64> = BTreeMap::new();
        for (n, share) in mix.flat_map(|(n, share)| own.told(n, share)) {
            *out.entry(n).or_insert(0.0) += share;
        }
        out.into_iter().collect()
    }
}

/// Takes away what lies in front of the plane through `point` (on the side
/// of `normal`). `results` have a value for each node of the mesh.
pub fn cut(
    meshed: &Meshed,
    point: DVec3,
    normal: DVec3,
    results: &[Vec<f64>],
    between: Between,
) -> Result<Cut, PostError> {
    let read = between.read(meshed);
    let model = Model::new(read.mesh())?;
    let open = cut_away(&model, Plane::new(point, normal)?);
    let fields: Result<Vec<_>, _> = (results.iter())
        .map(|r| nodal(&model, &read.values(r)))
        .collect();
    collect(&model, &[&open.skin, &open.cap], &fields?)
}

/// The surface inside the part where `of` is `level`, turned to its larger
/// values.
pub fn level_surface(
    meshed: &Meshed,
    of: &[f64],
    level: f64,
    results: &[Vec<f64>],
    between: Between,
) -> Result<Cut, PostError> {
    let read = between.read(meshed);
    let model = Model::new(read.mesh())?;
    let sheet = iso_surface(
        &model,
        &nodal(&model, &read.values(of))?,
        Quantity::Component(0),
        level,
    )?;
    let fields: Result<Vec<_>, _> = (results.iter())
        .map(|r| nodal(&model, &read.values(r)))
        .collect();
    collect(&model, &[&sheet], &fields?)
}
