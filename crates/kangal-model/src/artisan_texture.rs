// SPDX-License-Identifier: AGPL-3.0-or-later
//! *Texture to part* (docs/design/artisan-core.md §20): the block whose
//! fields or meshes become the Artisan feature's result, a Generative
//! Texture result like any other. Holes and patterns act on it, it is
//! exported and converted to a solid.
//!
//! It is a block of its own, beside *Output to part*, so that the part knows
//! from the graph as stored, before any update, which kind of result the
//! feature has.

use crate::artisan::{Artisan, Results};
use crate::artisan_fields::{FieldShape, MeshShape, Mix};
use crate::artisan_nodes::{list, node, num, port};
use crate::artisan_part::face_name;
use crate::body::{Body, Detail, Failure};
use crate::doc::FeatureId;
use crate::implicit::{made_from, Expression, LeafSource, Made};
use kangal_artisan::node::{Call, Group, NodeDef};
use kangal_artisan::{GeometryKind, Value, ValueType as T};
use kangal_mesh::{boolean, MeshOp};
use std::sync::Arc;

/// The node type whose fields or meshes become the feature's texture.
pub const TEXTURE: &str = "part.texture@1";

impl Artisan {
    /// Does the graph give the part a texture (a field or a mesh)?
    pub fn gives_texture(&self) -> bool {
        self.graph.graph.nodes.iter().any(|n| n.ty == TEXTURE)
    }
}

fn kind_of(v: &Value) -> Option<GeometryKind> {
    v.geometry().map(|g| g.kind())
}

fn is_mesh(v: &Value) -> bool {
    kind_of(v) == Some(GeometryKind::Mesh)
}

fn run(c: &mut Call) -> Result<(), String> {
    let values = c.list(0);
    let fits = |v: &Value| {
        use GeometryKind::{Body, Field, Mesh};
        matches!(kind_of(v), Some(Body | Field | Mesh))
    };
    if let Some(v) = values.iter().find(|v| !fits(v)) {
        return Err(format!(
            "only fields, bodies and meshes make a texture, not {}",
            v.ty().name()
        ));
    }
    if values.iter().any(is_mesh) && !values.iter().all(is_mesh) {
        return Err(
            "meshes and fields cannot be joined: make a mesh of the fields, or wire only fields"
                .into(),
        );
    }
    let size = c.num(1)?;
    if !(size.is_finite() && size >= 0.0) {
        return Err(format!(
            "the size of the triangles must not be below zero (it is {size})"
        ));
    }
    c.set_list(0, values);
    c.set(1, num(size));
    Ok(())
}

/// The blocks of this file, for the part's registry.
pub fn texture_nodes() -> Vec<NodeDef> {
    vec![node(
        TEXTURE,
        "Texture to part",
        Group::Output,
        "Makes fields, or meshes, the Artisan feature's result in the part, joined into one. Holes and patterns act on it as on every texture.",
        vec![
            list("texture", T::Any, "The fields and bodies, or the meshes."),
            port(
                "triangle",
                T::Number,
                "The size of the triangles a field is shown with, in mm (0: from its thinnest wall).",
            )
            .default(num(0.0)),
        ],
        vec![
            list("texture", T::Any, "The same, passed on."),
            port("triangle", T::Number, "The size asked for."),
        ],
        vec![],
        run,
    )]
}

/// What the blocks of this kind were given in one run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextureOutput {
    pub values: Vec<Value>,
    /// The smallest size of triangles asked for; 0: none was.
    pub triangle: f64,
}

impl TextureOutput {
    pub(crate) fn add(&mut self, values: Vec<Value>, triangle: f64) {
        self.values.extend(values);
        if triangle > 0.0 && (self.triangle == 0.0 || triangle < self.triangle) {
            self.triangle = triangle;
        }
    }
}

fn fail(e: String) -> Failure {
    Failure {
        key: "err_artisan",
        detail: Some(Detail::raw(e)),
    }
}

/// The faces of the bodies behind a field, named for the feature `me`: they
/// have no names of their own on a wire.
fn named(me: FeatureId, sources: Vec<LeafSource>) -> Vec<LeafSource> {
    sources
        .into_iter()
        .enumerate()
        .map(|(n, s)| {
            if s.body.faces.iter().all(|f| f.feature != UNNAMED) {
                return s;
            }
            let faces = (0..s.body.solid.faces.len())
                .map(|k| face_name(me, n as u32, k))
                .collect();
            LeafSource {
                leaf: s.leaf,
                body: Arc::new(Body::new(s.body.solid.clone(), faces)),
            }
        })
        .collect()
}

/// The feature of face names on a wire, before the part names them.
pub(crate) const UNNAMED: FeatureId = FeatureId(u64::MAX);

fn joined_meshes(values: &[Value]) -> Result<Made, String> {
    let meshes: Vec<&MeshShape> = values
        .iter()
        .filter_map(|v| v.geometry()?.downcast::<MeshShape>())
        .collect();
    let (first, rest) = meshes.split_first().ok_or("there is no mesh")?;
    if rest.is_empty() {
        return first.as_made();
    }
    let mut all = (*first.mesh).clone();
    for m in rest {
        all = boolean(&all, &m.mesh, MeshOp::Union)
            .map_err(|e| format!("the meshes cannot be joined: {e}"))?;
    }
    MeshShape::new(Arc::new(all)).as_made()
}

fn joined_fields(values: &[Value]) -> Result<FieldShape, String> {
    let mut m = Mix::default();
    let mut root = None;
    for v in values {
        let next = m.take(v)?;
        root = Some(match root {
            None => next,
            Some(all) => m.graph.union(all, next).map_err(|e| e.to_string())?,
        });
    }
    m.into_field(root.ok_or("there is no field")?)
}

type MadeOrFailure = Result<(Made, Option<Failure>), Failure>;

/// The texture the run `r` of feature `me` gives the part: its result and a
/// warning, or none when nothing was wired.
pub(crate) fn made(me: FeatureId, r: &Results) -> Option<MadeOrFailure> {
    let values = &r.texture.values;
    if r.error.is_some() || values.is_empty() {
        return None;
    }
    if r.geometry.iter().any(|(_, given)| !given.is_empty()) {
        return Some(Err(fail(
            "a graph gives the part exact geometry or a texture, not both: take one of the output blocks away"
                .into(),
        )));
    }
    if values.iter().all(is_mesh) {
        return Some(joined_meshes(values).map(|m| (m, None)).map_err(fail));
    }
    if values.iter().any(is_mesh) {
        return Some(Err(fail(
            "meshes and fields cannot be joined: make a mesh of the fields".into(),
        )));
    }
    let field = expression(me, r).map_err(fail);
    Some(field.and_then(|e| made_from(e, r.texture.triangle)))
}

/// The expression of the fields the run `r` of feature `me` gives the part.
pub(crate) fn expression(me: FeatureId, r: &Results) -> Result<Expression, String> {
    let mut e = joined_fields(&r.texture.values)?.expression()?;
    e.sources = named(me, e.sources);
    Ok(e)
}
