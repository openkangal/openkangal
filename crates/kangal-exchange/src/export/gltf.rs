// SPDX-License-Identifier: AGPL-3.0-or-later
//! The light copy of a part or a product: binary glTF 2.0 (`.glb`), written
//! from the model a STEP file is written from (docs/design/light-copy.md).
//! Written from the published specification (Khronos glTF 2.0, ISO/IEC
//! 12113).
//!
//! Every part's triangles are in the file once; each instance is a node with
//! its name and place that points to them. glTF counts in metres with Y up:
//! lengths are written in metres, and one node at the top turns the model's
//! Z up.

use super::step::{Body, Model, Product};
use super::{budget, Tolerance};
use glam::{DMat3, DVec3};
use kangal_kernel::brep::BodyKind;
use kangal_kernel::geom::{Mesh, Tri};
use kangal_kernel::transform::Transform;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// A written file.
#[derive(Clone, Debug, Default)]
pub struct Written {
    pub bytes: Vec<u8>,
    /// The bodies without faces (curves, points), left out, by name.
    pub skipped: Vec<String>,
    /// The bodies meshed coarser than asked, and how far off they are, mm.
    pub coarser: Vec<(String, f64)>,
}

/// Why a file could not be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GltfError {
    /// No product, or a child that points past the products.
    BadModel,
    /// A product that contains itself.
    Cycle,
    /// Nothing in it has a face.
    Empty,
    /// More than a file of this kind can hold: 4 GB, or [`MOST_NODES`].
    TooLarge,
}

/// The most places of parts in one file.
pub const MOST_NODES: usize = 2_000_000;

/// The grey of a body without a colour.
const PLAIN: [u8; 3] = [178, 184, 192];
const METRE: f64 = 1e-3;

// The numbers of the specification.
const FLOAT: u32 = 5126;
const UNSIGNED_INT: u32 = 5125;
const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;

/// The part of a colour (0-255, sRGB) glTF writes: linear, 0 to 1.
fn linear(c: u8) -> f64 {
    let s = f64::from(c) / 255.0;
    let v = if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    };
    (v * 1e6).round() / 1e6
}

/// Triangles that share their points where the surface goes on smoothly.
#[derive(Default)]
struct Points {
    at: Vec<[f32; 3]>,
    normal: Vec<[f32; 3]>,
    index: Vec<u32>,
}

fn key(p: DVec3) -> [i64; 3] {
    (p * 1e7).round().to_array().map(|v| v as i64)
}

/// The triangles `tris` with a normal at every point: over one face of a
/// solid the mean of its triangles there, so round faces look round; a mesh
/// without faces (`flat`) keeps the normal of each triangle.
fn points(tris: &[&Tri], flat: bool) -> Points {
    let mut sums: HashMap<(u32, [i64; 3]), DVec3> = HashMap::new();
    let real: Vec<(&Tri, DVec3)> = tris
        .iter()
        .map(|t| (*t, super::normal_of(t.p)))
        .filter(|(_, n)| *n != DVec3::ZERO)
        .collect();
    if !flat {
        for (t, n) in &real {
            for k in 0..3 {
                let (a, b) = (t.p[(k + 1) % 3] - t.p[k], t.p[(k + 2) % 3] - t.p[k]);
                *sums.entry((t.face, key(t.p[k]))).or_default() += *n * a.angle_between(b);
            }
        }
    }
    let mut known: HashMap<([i64; 3], [i64; 3]), u32> = HashMap::new();
    let mut out = Points::default();
    for (t, n) in &real {
        let corners = t.p.map(|p| {
            let mean = sums.get(&(t.face, key(p))).copied().unwrap_or(*n);
            let normal = mean.try_normalize().unwrap_or(*n);
            let at = *known.entry((key(p), key(normal))).or_insert_with(|| {
                out.at.push((p * METRE).as_vec3().to_array());
                // Of length 1 as it is written, too.
                out.normal.push(normal.as_vec3().normalize().to_array());
                (out.at.len() - 1) as u32
            });
            at
        });
        let [a, b, c] = corners;
        if a != b && b != c && c != a {
            out.index.extend(corners);
        }
    }
    out
}

/// The two buffers of the file while it is written, and what points to them.
#[derive(Default)]
struct Writer {
    points: Vec<u8>,
    index: Vec<u8>,
    accessors: Vec<Value>,
    materials: Vec<Value>,
    /// The materials by colour, name and whether both sides are seen.
    known: HashMap<([u8; 3], Option<String>, bool), usize>,
    meshes: Vec<Value>,
    nodes: Vec<Value>,
    skipped: Vec<String>,
    coarser: Vec<(String, f64)>,
}

/// What an instance of a product is made of.
struct Made {
    /// Its bodies: their names and meshes.
    bodies: Vec<(String, usize)>,
}

impl Writer {
    fn material(&mut self, colour: [u8; 3], name: Option<&str>, open: bool) -> usize {
        let key = (colour, name.map(str::to_owned), open);
        if let Some(i) = self.known.get(&key) {
            return *i;
        }
        let [r, g, b] = colour.map(linear);
        let mut made = json!({
            "pbrMetallicRoughness": {
                "baseColorFactor": [r, g, b, 1.0],
                "metallicFactor": 0.1,
                "roughnessFactor": 0.6,
            },
        });
        if let Some(name) = name.filter(|n| !n.is_empty()) {
            made["name"] = json!(name);
        }
        if open {
            made["doubleSided"] = json!(true);
        }
        self.materials.push(made);
        self.known.insert(key, self.materials.len() - 1);
        self.materials.len() - 1
    }

    /// `three` numbers for each point, after those before; its accessor.
    fn vectors(&mut self, values: &[[f32; 3]], bounds: bool) -> usize {
        let start = self.points.len();
        for v in values.iter().flatten() {
            self.points.extend(v.to_le_bytes());
        }
        let mut made = json!({
            "bufferView": 0,
            "byteOffset": start,
            "componentType": FLOAT,
            "count": values.len(),
            "type": "VEC3",
        });
        if bounds {
            let of = |pick: fn(f32, f32) -> f32| {
                values
                    .iter()
                    .copied()
                    .reduce(|a, b| std::array::from_fn(|i| pick(a[i], b[i])))
            };
            made["min"] = json!(of(f32::min));
            made["max"] = json!(of(f32::max));
        }
        self.accessors.push(made);
        self.accessors.len() - 1
    }

    fn indices(&mut self, values: &[u32]) -> usize {
        let start = self.index.len();
        for v in values {
            self.index.extend(v.to_le_bytes());
        }
        self.accessors.push(json!({
            "bufferView": 1,
            "byteOffset": start,
            "componentType": UNSIGNED_INT,
            "count": values.len(),
            "type": "SCALAR",
        }));
        self.accessors.len() - 1
    }

    /// The mesh of `body`: a piece for each colour. `None`: it has no face.
    fn body(&mut self, body: &Body, tol: Tolerance) -> Option<usize> {
        let mesh: Mesh = match &body.mesh {
            Some(m) => m.clone(),
            None => {
                let (mesh, off) = budget::mesh_within(&body.solid, tol);
                self.coarser.extend(off.map(|off| (body.name.clone(), off)));
                mesh
            }
        };
        let own = body.colour.unwrap_or(PLAIN);
        let painted: HashMap<u32, [u8; 3]> = (body.face_colours.iter())
            .map(|(k, c)| (*k as u32, *c))
            .collect();
        // The body's own colour first, then the others as they come.
        let mut pieces: Vec<([u8; 3], Vec<&Tri>)> = vec![(own, Vec::new())];
        for t in &mesh.tris {
            let colour = painted.get(&t.face).copied().unwrap_or(own);
            match pieces.iter_mut().find(|p| p.0 == colour) {
                Some(p) => p.1.push(t),
                None => pieces.push((colour, vec![t])),
            }
        }
        // A surface is seen from both sides; so is a mesh, which may be open.
        let open = body.mesh.is_some() || body.solid.kind() != Some(BodyKind::Solid);
        let mut primitives = Vec::new();
        for (colour, tris) in pieces {
            let p = points(&tris, body.mesh.is_some());
            if p.index.is_empty() {
                continue;
            }
            let name = body.material.as_deref().filter(|_| colour == own);
            let material = self.material(colour, name, open);
            let at = self.vectors(&p.at, true);
            let normal = self.vectors(&p.normal, false);
            let index = self.indices(&p.index);
            primitives.push(json!({
                "attributes": {"POSITION": at, "NORMAL": normal},
                "indices": index,
                "material": material,
            }));
        }
        if primitives.is_empty() {
            self.skipped.push(body.name.clone());
            return None;
        }
        self.meshes
            .push(json!({"name": body.name, "primitives": primitives}));
        Some(self.meshes.len() - 1)
    }

    fn node(&mut self, node: Map<String, Value>) -> Result<usize, GltfError> {
        if self.nodes.len() >= MOST_NODES {
            return Err(GltfError::TooLarge);
        }
        self.nodes.push(Value::Object(node));
        Ok(self.nodes.len() - 1)
    }

    /// The nodes of product `k` named `name` at `place` and all below it.
    fn instance(
        &mut self,
        model: &Model,
        made: &[Made],
        k: usize,
        (name, place): (&str, Option<&Transform>),
        above: &mut Vec<usize>,
    ) -> Result<usize, GltfError> {
        if above.contains(&k) {
            return Err(GltfError::Cycle);
        }
        let product: &Product = model.products.get(k).ok_or(GltfError::BadModel)?;
        above.push(k);
        let mut node = Map::new();
        node.insert("name".into(), json!(name));
        if let Some(m) = place.and_then(matrix) {
            node.insert("matrix".into(), json!(m));
        }
        let mut extras = Map::new();
        for (key, text) in [
            ("partNumber", &product.part_number),
            ("description", &product.description),
        ] {
            if !text.is_empty() {
                extras.insert(key.into(), json!(text));
            }
        }
        if !extras.is_empty() {
            node.insert("extras".into(), Value::Object(extras));
        }
        let mut children = Vec::new();
        match made[k].bodies.as_slice() {
            [(_, mesh)] => {
                node.insert("mesh".into(), json!(mesh));
            }
            several => {
                for (name, mesh) in several {
                    let mut body = Map::new();
                    body.insert("name".into(), json!(name));
                    body.insert("mesh".into(), json!(mesh));
                    children.push(self.node(body)?);
                }
            }
        }
        for c in &product.children {
            let place = (c.name.as_str(), Some(&c.placement));
            children.push(self.instance(model, made, c.product, place, above)?);
        }
        if !children.is_empty() {
            node.insert("children".into(), json!(children));
        }
        above.pop();
        self.node(node)
    }
}

/// `t` as glTF writes it, column by column, the way in metres; `None` for one
/// that moves nothing.
fn matrix(t: &Transform) -> Option<[f64; 16]> {
    if t.rot == DMat3::IDENTITY && t.translation == DVec3::ZERO {
        return None;
    }
    let mut m = [0.0; 16];
    for (i, axis) in [t.rot.x_axis, t.rot.y_axis, t.rot.z_axis]
        .iter()
        .enumerate()
    {
        m[4 * i..4 * i + 3].copy_from_slice(&axis.to_array());
    }
    m[12..15].copy_from_slice(&(t.translation * METRE).to_array());
    m[15] = 1.0;
    Some(m.map(super::clean))
}

/// The `.glb` file of `model`, its solids meshed within `tol`.
pub fn write(model: &Model, tol: Tolerance) -> Result<Written, GltfError> {
    let root = model.products.first().ok_or(GltfError::BadModel)?;
    let mut w = Writer::default();
    let mut made = Vec::with_capacity(model.products.len());
    for product in &model.products {
        let mut bodies = Vec::new();
        for body in &product.bodies {
            if let Some(mesh) = w.body(body, tol) {
                bodies.push((body.name.clone(), mesh));
            }
        }
        made.push(Made { bodies });
    }
    if w.meshes.is_empty() {
        return Err(GltfError::Empty);
    }
    let top = (root.part_number.as_str(), None);
    let top = w.instance(model, &made, 0, top, &mut Vec::new())?;
    // The model's Z is up: a quarter turn back about X.
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let mut up = Map::new();
    up.insert("rotation".into(), json!([-half, 0.0, 0.0, half]));
    up.insert("children".into(), json!([top]));
    let up = w.node(up)?;

    let split = w.points.len();
    let mut data = w.points;
    data.extend(&w.index);
    let mut head = json!({
        "asset": {
            "version": "2.0",
            "generator": format!("{} {}", kangal_base::name::SHOWN, env!("CARGO_PKG_VERSION")),
        },
        "scene": 0,
        "scenes": [{"nodes": [up]}],
        "nodes": w.nodes,
        "meshes": w.meshes,
        "materials": w.materials,
        "accessors": w.accessors,
        "bufferViews": [
            {
                "buffer": 0, "byteOffset": 0, "byteLength": split,
                "byteStride": 12, "target": ARRAY_BUFFER,
            },
            {
                "buffer": 0, "byteOffset": split, "byteLength": data.len() - split,
                "target": ELEMENT_ARRAY_BUFFER,
            },
        ],
        "buffers": [{"byteLength": data.len()}],
    })
    .to_string()
    .into_bytes();
    // Both parts end on a multiple of four; all the data here does.
    head.resize(head.len().next_multiple_of(4), b' ');
    let total = 12 + 8 + head.len() + 8 + data.len();
    let size = |n: usize| u32::try_from(n).map_err(|_| GltfError::TooLarge);
    let mut bytes = Vec::with_capacity(total);
    bytes.extend(b"glTF");
    for v in [2, size(total)?, size(head.len())?] {
        bytes.extend(v.to_le_bytes());
    }
    bytes.extend(b"JSON");
    bytes.extend(&head);
    bytes.extend(size(data.len())?.to_le_bytes());
    bytes.extend(b"BIN\0");
    bytes.extend(&data);
    Ok(Written {
        bytes,
        skipped: w.skipped,
        coarser: w.coarser,
    })
}

#[cfg(test)]
#[path = "gltf_tests.rs"]
pub(crate) mod tests;
