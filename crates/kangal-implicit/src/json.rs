// SPDX-License-Identifier: AGPL-3.0-or-later
//! JSON form of an expression (docs/design/implicit-core.md §3).
//!
//! ```json
//! { "format": "kangal-implicit", "version": 1, "root": 2,
//!   "nodes": [ { "op": "sphere@1", "radius": 5.0 },
//!              { "op": "box@1", "half": [4.0, 4.0, 4.0] },
//!              { "op": "union@1", "a": 0, "b": 1 } ] }
//! ```
//!
//! Op names carry a version (`"sphere@1"`); a changed meaning gets a new
//! version and the reader keeps the old one. An unknown op is an error that
//! names it, never a silent drop. Nodes refer to earlier nodes by position,
//! so a document cannot hold a cycle. Leaves are saved by name and resolved
//! by the caller when reading. Numbers round-trip exactly.
//! Named parameters: wherever a node takes a number, a document may give
//! `{"param": "Cell"}` instead, and the reader takes the value from the caller's
//! parameter table ([`Graph::from_json_with_params`]). A feature stores its
//! graph this way, so its numbers stay parameters (editable, driven by
//! formulas).

use crate::dag::{CellGrading, Graph, LatticeKind, NodeId, Op, TpmsKind};
use crate::error::JsonError;
use crate::leaf::DistanceLeaf;
use glam::{DQuat, DVec3};
use serde_json::{json, Map, Value};
use std::sync::Arc;

const FORMAT: &str = "kangal-implicit";
/// The version written and read.
pub const VERSION: u64 = 1;

fn v3(v: DVec3) -> Value {
    json!([v.x, v.y, v.z])
}

impl Graph {
    /// The JSON document of `root` and the nodes it uses.
    pub fn to_json(&self, root: NodeId) -> Option<String> {
        self.node(root)?;
        // Nodes reachable from root, in id order (children first).
        let mut used = vec![false; root.index() + 1];
        used[root.index()] = true;
        for i in (0..=root.index()).rev() {
            if used[i] {
                for c in self.nodes()[i].op.children() {
                    used[c.index()] = true;
                }
            }
        }
        let mut pos = vec![u64::MAX; root.index() + 1];
        let mut nodes = Vec::new();
        for i in 0..=root.index() {
            if !used[i] {
                continue;
            }
            pos[i] = nodes.len() as u64;
            let r = |n: NodeId| json!(pos[n.index()]);
            let v = match self.nodes()[i].op {
                Op::Sphere { radius } => json!({"op": "sphere@1", "radius": radius}),
                Op::Box { half } => json!({"op": "box@1", "half": v3(half)}),
                Op::RoundedBox { half, radius } => {
                    json!({"op": "rounded_box@1", "half": v3(half), "radius": radius})
                }
                Op::Cylinder {
                    radius,
                    half_height,
                } => json!({"op": "cylinder@1", "radius": radius, "height": half_height * 2.0}),
                Op::Cone {
                    r_bottom,
                    r_top,
                    half_height,
                } => json!({"op": "cone@1", "r_bottom": r_bottom, "r_top": r_top,
                            "height": half_height * 2.0}),
                Op::Torus { major, minor } => {
                    json!({"op": "torus@1", "major": major, "minor": minor})
                }
                Op::HalfSpace { normal, offset } => {
                    json!({"op": "half_space@1", "normal": v3(normal), "offset": offset})
                }
                Op::Union(a, b) => json!({"op": "union@1", "a": r(a), "b": r(b)}),
                Op::Intersection(a, b) => json!({"op": "intersection@1", "a": r(a), "b": r(b)}),
                Op::Difference(a, b) => json!({"op": "difference@1", "a": r(a), "b": r(b)}),
                Op::SmoothUnion { a, b, radius } => {
                    json!({"op": "smooth_union@1", "a": r(a), "b": r(b), "radius": radius})
                }
                Op::SmoothDifference { a, b, radius } => {
                    json!({"op": "smooth_difference@1", "a": r(a), "b": r(b), "radius": radius})
                }
                Op::Offset { a, distance } => {
                    json!({"op": "offset@1", "a": r(a), "distance": distance})
                }
                Op::Shell { a, thickness } => {
                    json!({"op": "shell@1", "a": r(a), "thickness": thickness})
                }
                Op::Translate { a, by } => json!({"op": "translate@1", "a": r(a), "by": v3(by)}),
                Op::Rotate { a, rotation: q } => {
                    json!({"op": "rotate@1", "a": r(a), "quat": [q.x, q.y, q.z, q.w]})
                }
                Op::Scale { a, factor } => {
                    json!({"op": "scale@1", "a": r(a), "factor": v3(factor)})
                }
                Op::Tpms {
                    kind,
                    cell,
                    thickness,
                } => json!({"op": kind.op_name(), "cell": cell, "thickness": thickness}),
                Op::TpmsSide { kind, cell } => {
                    json!({"op": "tpms_side@1", "type": kind.name(), "cell": cell})
                }
                Op::Remap { a, from, to } => {
                    json!({"op": "remap@1", "a": r(a), "from": from, "to": to})
                }
                Op::Clamp { a, lo, hi } => json!({"op": "clamp@1", "a": r(a), "lo": lo, "hi": hi}),
                Op::Leaf(l) => json!({"op": "leaf@1", "name": self.leaves()[l as usize].name()}),
                Op::Axis { origin, dir } => {
                    json!({"op": "axis@1", "origin": v3(origin), "dir": v3(dir)})
                }
                Op::Constant(v) => json!({"op": "const@1", "value": v}),
                Op::Add(a, b) => json!({"op": "add@1", "a": r(a), "b": r(b)}),
                Op::Mul(a, b) => json!({"op": "mul@1", "a": r(a), "b": r(b)}),
                Op::Mix { a, b, t } => json!({"op": "mix@1", "a": r(a), "b": r(b), "t": r(t)}),
                Op::Distance(a) => json!({"op": "distance@1", "a": r(a)}),
                Op::ShellField { a, thickness } => {
                    json!({"op": "shell_field@1", "a": r(a), "thickness": r(thickness)})
                }
                Op::TpmsGraded {
                    kind,
                    grading: g,
                    thickness,
                } => json!({"op": "tpms_graded@1", "type": kind.name(), "cell": g.cells,
                            "origin": v3(g.origin), "dir": v3(g.dir), "length": g.length,
                            "thickness": r(thickness)}),
                Op::Lattice {
                    kind,
                    cell,
                    radius,
                    blend,
                } => json!({"op": "lattice@1", "type": kind.name(), "cell": cell,
                            "radius": r(radius), "blend": blend}),
            };
            nodes.push(v);
        }
        let doc = json!({
            "format": FORMAT,
            "version": VERSION,
            "root": pos[root.index()],
            "nodes": nodes,
        });
        Some(doc.to_string())
    }

    /// Reads a document into a new graph; `resolve` turns leaf names into
    /// leaves. Returns the graph and the root.
    pub fn from_json(
        text: &str,
        resolve: &dyn Fn(&str) -> Option<Arc<dyn DistanceLeaf>>,
    ) -> Result<(Graph, NodeId), JsonError> {
        Graph::from_json_with_params(text, resolve, &|_| None)
    }

    /// As [`Graph::from_json`], with `params` giving the value of every
    /// `{"param": name}` the document uses (an unknown name is
    /// [`JsonError::UnknownParam`]).
    pub fn from_json_with_params(
        text: &str,
        resolve: &dyn Fn(&str) -> Option<Arc<dyn DistanceLeaf>>,
        params: &dyn Fn(&str) -> Option<f64>,
    ) -> Result<(Graph, NodeId), JsonError> {
        let doc: Value =
            serde_json::from_str(text).map_err(|e| JsonError::Syntax(e.to_string()))?;
        let doc = doc
            .as_object()
            .ok_or_else(|| JsonError::Format("the document is not an object".into()))?;
        if doc.get("format").and_then(Value::as_str) != Some(FORMAT) {
            return Err(JsonError::Format(
                "\"format\" is not \"kangal-implicit\"".into(),
            ));
        }
        let version = doc
            .get("version")
            .and_then(Value::as_u64)
            .ok_or_else(|| JsonError::Format("\"version\" is missing".into()))?;
        if version != VERSION {
            return Err(JsonError::Version(version));
        }
        let nodes = doc
            .get("nodes")
            .and_then(Value::as_array)
            .ok_or_else(|| JsonError::Format("\"nodes\" is missing".into()))?;
        let mut g = Graph::new();
        let mut ids: Vec<NodeId> = Vec::with_capacity(nodes.len());
        for (i, v) in nodes.iter().enumerate() {
            let o = v
                .as_object()
                .ok_or_else(|| JsonError::Format(format!("node {i} is not an object")))?;
            let id = read_node(&mut g, &ids, i, o, resolve, params)?;
            ids.push(id);
        }
        let root = doc
            .get("root")
            .and_then(Value::as_u64)
            .ok_or_else(|| JsonError::Format("\"root\" is missing".into()))?;
        let root = *ids.get(root as usize).ok_or(JsonError::BadReference {
            node: nodes.len(),
            to: root,
        })?;
        Ok((g, root))
    }
}

fn field<'a>(o: &'a Map<String, Value>, i: usize, name: &str) -> Result<&'a Value, JsonError> {
    o.get(name)
        .ok_or_else(|| JsonError::Format(format!("node {i}: \"{name}\" is missing")))
}

/// A number: given, or a parameter reference `{"param": "Cell"}`.
fn value(
    v: &Value,
    i: usize,
    name: &str,
    params: &dyn Fn(&str) -> Option<f64>,
) -> Result<f64, JsonError> {
    if let Some(x) = v.as_f64() {
        return Ok(x);
    }
    if let Some(p) = v
        .as_object()
        .and_then(|o| o.get("param"))
        .and_then(Value::as_str)
    {
        return params(p).ok_or_else(|| JsonError::UnknownParam(p.to_string()));
    }
    Err(JsonError::Format(format!(
        "node {i}: \"{name}\" is not a number or a parameter"
    )))
}

fn num(
    o: &Map<String, Value>,
    i: usize,
    name: &str,
    params: &dyn Fn(&str) -> Option<f64>,
) -> Result<f64, JsonError> {
    value(field(o, i, name)?, i, name, params)
}

fn nums<const N: usize>(
    o: &Map<String, Value>,
    i: usize,
    name: &str,
    params: &dyn Fn(&str) -> Option<f64>,
) -> Result<[f64; N], JsonError> {
    let bad = || JsonError::Format(format!("node {i}: \"{name}\" is not {N} numbers"));
    let a = field(o, i, name)?.as_array().ok_or_else(bad)?;
    if a.len() != N {
        return Err(bad());
    }
    let mut out = [0.0; N];
    for (x, v) in out.iter_mut().zip(a) {
        *x = value(v, i, name, params)?;
    }
    Ok(out)
}

fn text<'a>(o: &'a Map<String, Value>, i: usize, name: &str) -> Result<&'a str, JsonError> {
    field(o, i, name)?
        .as_str()
        .ok_or_else(|| JsonError::Format(format!("node {i}: \"{name}\" is not text")))
}

/// The wave pattern a node names.
fn wave(o: &Map<String, Value>, i: usize) -> Result<TpmsKind, JsonError> {
    let kind = text(o, i, "type")?;
    TpmsKind::from_name(kind)
        .ok_or_else(|| JsonError::Format(format!("node {i}: unknown TPMS \"{kind}\"")))
}

fn read_node(
    g: &mut Graph,
    ids: &[NodeId],
    i: usize,
    o: &Map<String, Value>,
    resolve: &dyn Fn(&str) -> Option<Arc<dyn DistanceLeaf>>,
    params: &dyn Fn(&str) -> Option<f64>,
) -> Result<NodeId, JsonError> {
    let op = field(o, i, "op")?
        .as_str()
        .ok_or_else(|| JsonError::Format(format!("node {i}: \"op\" is not text")))?;
    let child = |name: &str| -> Result<NodeId, JsonError> {
        let to = field(o, i, name)?
            .as_u64()
            .ok_or_else(|| JsonError::Format(format!("node {i}: \"{name}\" is not a node")))?;
        ids.get(to as usize)
            .copied()
            .ok_or(JsonError::BadReference { node: i, to })
    };
    let vec3 = |name: &str| nums::<3>(o, i, name, params).map(DVec3::from_array);
    let n = |name: &str| num(o, i, name, params);
    let built = match op {
        "sphere@1" => g.sphere(n("radius")?),
        "box@1" => g.cuboid(vec3("half")?),
        "rounded_box@1" => g.rounded_box(vec3("half")?, n("radius")?),
        "cylinder@1" => g.cylinder(n("radius")?, n("height")?),
        "cone@1" => g.cone(n("r_bottom")?, n("r_top")?, n("height")?),
        "torus@1" => g.torus(n("major")?, n("minor")?),
        "half_space@1" => g.half_space(vec3("normal")?, n("offset")?),
        "union@1" => g.union(child("a")?, child("b")?),
        "intersection@1" => g.intersection(child("a")?, child("b")?),
        "difference@1" => g.difference(child("a")?, child("b")?),
        "smooth_union@1" => g.smooth_union(child("a")?, child("b")?, n("radius")?),
        "smooth_difference@1" => g.smooth_difference(child("a")?, child("b")?, n("radius")?),
        "offset@1" => g.offset(child("a")?, n("distance")?),
        "shell@1" => g.shell(child("a")?, n("thickness")?),
        "translate@1" => g.translate(child("a")?, vec3("by")?),
        "rotate@1" => {
            let q = nums::<4>(o, i, "quat", params)?;
            g.rotate_quat(child("a")?, DQuat::from_xyzw(q[0], q[1], q[2], q[3]))
        }
        "scale@1" => g.scale(child("a")?, vec3("factor")?),
        "gyroid@1" => g.tpms(TpmsKind::Gyroid, n("cell")?, n("thickness")?),
        "schwarz_p@1" => g.tpms(TpmsKind::SchwarzP, n("cell")?, n("thickness")?),
        "diamond@1" => g.tpms(TpmsKind::Diamond, n("cell")?, n("thickness")?),
        "iwp@1" => g.tpms(TpmsKind::Iwp, n("cell")?, n("thickness")?),
        "neovius@1" => g.tpms(TpmsKind::Neovius, n("cell")?, n("thickness")?),
        "frd@1" => g.tpms(TpmsKind::Frd, n("cell")?, n("thickness")?),
        "remap@1" => g.remap(
            child("a")?,
            nums(o, i, "from", params)?,
            nums(o, i, "to", params)?,
        ),
        "clamp@1" => g.clamp(child("a")?, n("lo")?, n("hi")?),
        "axis@1" => g.axis(vec3("origin")?, vec3("dir")?),
        "const@1" => g.constant(n("value")?),
        "add@1" => g.add_nodes(child("a")?, child("b")?),
        "mul@1" => g.mul_nodes(child("a")?, child("b")?),
        "mix@1" => g.mix(child("a")?, child("b")?, child("t")?),
        "distance@1" => g.distance_to(child("a")?),
        "shell_field@1" => g.shell_field(child("a")?, child("thickness")?),
        "tpms_side@1" => g.tpms_side(wave(o, i)?, n("cell")?),
        "tpms_graded@1" => {
            let kind = wave(o, i)?;
            let grading = CellGrading {
                cells: nums(o, i, "cell", params)?,
                origin: vec3("origin")?,
                dir: vec3("dir")?,
                length: n("length")?,
            };
            g.tpms_graded(kind, grading, child("thickness")?)
        }
        "lattice@1" => {
            let kind = text(o, i, "type")?;
            let kind = LatticeKind::from_name(kind).ok_or_else(|| {
                JsonError::Format(format!("node {i}: unknown lattice \"{kind}\""))
            })?;
            g.lattice(kind, n("cell")?, child("radius")?, n("blend")?)
        }
        "leaf@1" => {
            let name = field(o, i, "name")?
                .as_str()
                .ok_or_else(|| JsonError::Format(format!("node {i}: \"name\" is not text")))?;
            let leaf = resolve(name).ok_or_else(|| JsonError::UnknownLeaf(name.to_string()))?;
            Ok(g.leaf(leaf))
        }
        other => return Err(JsonError::UnknownOp(other.to_string())),
    };
    built.map_err(|error| JsonError::Build { node: i, error })
}
