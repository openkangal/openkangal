// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solids as they are shown, without the results they came from: what a
//! computation in another process gets of a document
//! (docs/design/simulation-jobs.md, "A study in the worker"). Both ends are
//! the same program, so there is no version: this is in no file.

use super::names::{read_body, read_id, write_body, write_id};
use crate::body::Body;
use crate::build::{Form, Shape, ShapeData};
use glam::DMat3;
use kangal_kernel::stored::pool::whole;
use kangal_kernel::stored::{mesh, Damaged, Pool, PoolReader, Reader, Writer};
use kangal_kernel::transform::Transform;

/// Where a product shows a shape, or that it is where its part has it.
fn write_moved(w: &mut Writer, moved: Option<&Transform>) {
    w.flag(moved.is_some());
    if let Some(t) = moved {
        [t.rot.x_axis, t.rot.y_axis, t.rot.z_axis, t.translation]
            .into_iter()
            .for_each(|v| w.vec3(v));
    }
}

fn read_moved(r: &mut Reader) -> Result<Option<Transform>, Damaged> {
    if !r.flag()? {
        return Ok(None);
    }
    let turn = DMat3::from_cols(r.vec3()?, r.vec3()?, r.vec3()?);
    let moved = Transform::from_parts(turn, r.vec3()?);
    moved.map(Some).ok_or(Damaged("not a motion"))
}

/// Writes `shapes` with their curves and surfaces.
pub fn write<'a>(w: &mut Writer, shapes: impl Iterator<Item = &'a Shape>) {
    let mut pool = Pool::default();
    let mut records = Vec::new();
    for shape in shapes {
        let mut own = Writer::default();
        write_id(&mut own, shape.feature);
        write_moved(&mut own, shape.moved.as_ref());
        let body = Body {
            solid: shape.solid.clone(),
            faces: shape.faces.clone(),
            merged: shape.merged.clone(),
            lone: shape.lone.clone(),
        };
        write_body(&mut own, &mut pool, &body);
        mesh::write_corners(&mut own, &shape.mesh.lent());
        match own.finish() {
            Some(bytes) => records.push(bytes),
            None => w.spoil(),
        }
    }
    pool.write(w);
    w.records(records.iter().map(Vec::as_slice));
}

/// The shapes [`write`] wrote.
pub fn read(r: &mut Reader) -> Result<Vec<Shape>, Damaged> {
    let pool = PoolReader::read(r)?;
    let one = |r: &mut Reader| {
        let feature = read_id(r)?;
        let moved = read_moved(r)?;
        let Body {
            solid,
            faces,
            merged,
            lone,
        } = read_body(r, &pool)?;
        let mesh = mesh::read(r, solid.faces.len(), solid.edges.len())?;
        let form = Form::new(mesh, &solid.vertices);
        Ok(Shape::new(ShapeData {
            feature,
            solid,
            mesh: form.mesh(),
            faces,
            merged,
            lone,
            moved,
            index: form.index(),
            from: None,
        }))
    };
    let records = r.records()?;
    records
        .into_iter()
        .map(|bytes| whole(bytes, &one))
        .collect()
}
