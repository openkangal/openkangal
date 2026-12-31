// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a generator gives back, read from its last message and its files.

use kangal_core::doc::{FeatureId, FeatureKind};
use kangal_core::implicit::voxel::{Dense, Frame, Sparse};
use kangal_core::implicit::{read_graph_text, ImplicitBody, StoredGrid};
use kangal_core::session::Session;
use kangal_core::DVec3;
use serde_json::Value;
use std::collections::BTreeMap;

/// The longest file that is read.
pub(super) const LONGEST: u64 = 400 << 20;

impl Given {
    /// The features it becomes; `picked` is what the rows of the dialog hold.
    pub fn features(
        &self,
        s: &Session,
        picked: &BTreeMap<String, Vec<FeatureId>>,
    ) -> Result<Vec<FeatureKind>, String> {
        let file = |ending: &str| match self.name.as_str() {
            "" => format!("generated.{ending}"),
            name => format!("{name}.{ending}"),
        };
        Ok(match &self.what {
            Shape::Solid(bytes) => s.solids_of(&file("step"), bytes)?,
            Shape::Mesh(bytes) => vec![s.mesh_of(&file("stl"), bytes)?],
            Shape::Voxels(grid) => {
                let grids = vec![(**grid).clone()];
                let body = ImplicitBody::from_grids(None, Vec::new(), Vec::new(), grids, None);
                vec![FeatureKind::Implicit(body)]
            }
            Shape::Expression { text, inputs } => {
                let (graph, params) = read_graph_text(text)?;
                let mut of = Vec::new();
                for row in inputs {
                    let there = picked.get(row).filter(|p| !p.is_empty());
                    of.extend(there.ok_or_else(|| format!("nothing is picked in the row {row}"))?);
                }
                vec![FeatureKind::Implicit(ImplicitBody::graph(
                    graph, of, params,
                ))]
            }
        })
    }
}

/// A shape that waits for its place in the part.
#[derive(Clone, Debug)]
pub(crate) struct Given {
    /// What the feature is to be called; empty: its usual name.
    pub name: String,
    pub what: Shape,
}

#[derive(Clone, Debug)]
pub(crate) enum Shape {
    /// The bytes of a STEP file.
    Solid(Vec<u8>),
    /// The bytes of an STL file, mm.
    Mesh(Vec<u8>),
    Voxels(Box<StoredGrid>),
    /// An expression with its parameters, and the rows whose bodies it reads
    /// as `in0` and `in1`.
    Expression {
        text: String,
        inputs: Vec<String>,
    },
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Answer {
    pub shapes: Vec<Given>,
    /// Steps in the language of macros; without them every shape is placed.
    pub script: Option<String>,
    pub says: String,
}

impl Answer {
    /// `done` is the last message; `file` reads a file of the folder.
    pub fn read(
        done: &Value,
        file: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Answer, String> {
        let text = |key: &str| done.get(key).and_then(Value::as_str);
        let none = Vec::new();
        let list = match done.get("results") {
            None | Some(Value::Null) => &none,
            Some(v) => v.as_array().ok_or("\"results\" is no list")?,
        };
        let shapes = list.iter().enumerate();
        let shapes =
            shapes.map(|(i, v)| shape(v, file).map_err(|e| format!("result {}: {e}", i + 1)));
        let out = Answer {
            shapes: shapes.collect::<Result<_, _>>()?,
            script: text("script").map(str::to_owned),
            says: text("says").unwrap_or_default().to_owned(),
        };
        if out.shapes.is_empty() && out.script.is_none() && out.says.is_empty() {
            return Err("it gave nothing back".into());
        }
        Ok(out)
    }

    /// The script that takes the shapes into the part.
    pub fn steps(&self) -> String {
        let places = (1..=self.shapes.len()).map(|n| format!("place({n});\n"));
        let mut out = self.script.clone().unwrap_or_else(|| places.collect());
        if !self.says.is_empty() {
            out += &format!("\nprint({});\n", kangal_script::quoted(&self.says));
        }
        out
    }
}

fn shape(v: &Value, file: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Result<Given, String> {
    let text = |key: &str| v.get(key).and_then(Value::as_str);
    let bytes = || file(text("file").ok_or("it has no \"file\"")?);
    let what = match text("kind").unwrap_or_default() {
        "solid" => Shape::Solid(bytes()?),
        "mesh" => Shape::Mesh(bytes()?),
        "voxels" => Shape::Voxels(Box::new(voxels(v, &bytes()?)?)),
        "expression" => {
            let e = v.get("expression").filter(|e| e.is_object());
            let inputs = match v.get("inputs") {
                None => Vec::new(),
                Some(rows) => serde_json::from_value(rows.clone())
                    .map_err(|_| "\"inputs\" is a list of rows")?,
            };
            Shape::Expression {
                text: e.ok_or("\"expression\" is no object")?.to_string(),
                inputs,
            }
        }
        other => {
            return Err(format!(
                "the kind '{other}' is none of solid, mesh, voxels, expression"
            ))
        }
    };
    let name = text("name").unwrap_or_default().to_owned();
    Ok(Given { name, what })
}

/// Distances as 32-bit numbers, the lowest byte first, along x, then y, then
/// z; below zero inside.
fn voxels(v: &Value, bytes: &[u8]) -> Result<StoredGrid, String> {
    let numbers =
        |key: &str| -> Option<[f64; 3]> { serde_json::from_value(v.get(key)?.clone()).ok() };
    let dims: Option<[usize; 3]> = v
        .get("dims")
        .and_then(|d| serde_json::from_value(d.clone()).ok());
    let cell = v.get("cell").and_then(Value::as_f64);
    let origin = numbers("origin").map(DVec3::from);
    let (Some(dims), Some(cell), Some(origin)) = (dims, cell, origin) else {
        return Err("voxels need \"dims\", \"cell\" and \"origin\"".into());
    };
    if !(cell.is_finite() && cell > 0.0 && origin.is_finite()) {
        return Err("the size and the origin of the voxels must be numbers above zero".into());
    }
    let count = dims.iter().try_fold(1usize, |a, b| a.checked_mul(*b));
    let count = count.filter(|n| *n > 0 && n.checked_mul(4) == Some(bytes.len()));
    if count.is_none() {
        return Err("the file does not hold four bytes for each voxel".into());
    }
    let values: Vec<f32> = bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    if values.iter().any(|v| !v.is_finite()) {
        return Err("a distance is no number".into());
    }
    let frame = Frame { origin, cell, dims };
    frame.check_dense().map_err(|e| e.to_string())?;
    let grid = Sparse::of_dense(&Dense::new(frame, values), 4.0 * cell);
    let grid = grid.map_err(|e| e.to_string())?;
    StoredGrid::distance(&grid).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(done: Value) -> Result<Answer, String> {
        Answer::read(&done, &|name| match name {
            "ball.f32" => Ok((0..512u32)
                .flat_map(|n| {
                    let at = [n % 8, n / 8 % 8, n / 64].map(|v| f64::from(v) - 3.5);
                    let d = DVec3::from(at).length() - 2.5;
                    (d as f32).to_le_bytes()
                })
                .collect()),
            _ => Err(format!("{name} is missing")),
        })
    }

    #[test]
    fn what_does_not_fit_is_said_in_words() {
        let wrong = |v: Value| read(v).unwrap_err();
        assert!(wrong(json!({})).contains("nothing"));
        assert!(wrong(json!({"results": 1})).contains("list"));
        assert!(wrong(json!({"results": [{"kind": "cloud"}]})).contains("cloud"));
        assert!(wrong(json!({"results": [{"kind": "mesh"}]})).contains("file"));
        assert!(wrong(json!({"results": [{"kind": "mesh", "file": "a"}]})).contains("a is missing"));
        let short = json!({"kind": "voxels", "file": "ball.f32", "cell": 1.0,
            "origin": [0, 0, 0], "dims": [8, 8, 9]});
        assert!(wrong(json!({"results": [short]})).contains("four bytes"));
        let none = json!({"kind": "voxels", "file": "ball.f32", "cell": 0.0,
            "origin": [0, 0, 0], "dims": [8, 8, 8]});
        assert!(wrong(json!({"results": [none]})).contains("above zero"));
    }

    #[test]
    fn shapes_are_placed_one_after_the_other_unless_a_script_does_it() {
        let ball = json!({"kind": "voxels", "file": "ball.f32", "cell": 1.0,
            "origin": [0, 0, 0], "dims": [8, 8, 8], "name": "Ball"});
        let two = read(json!({"results": [ball, ball]})).unwrap();
        assert_eq!(two.shapes[0].name, "Ball");
        assert_eq!(two.steps(), "place(1);\nplace(2);\n");
        let own = read(json!({"results": [ball], "script": "place(1);"})).unwrap();
        assert_eq!(own.steps(), "place(1);");
    }
}
