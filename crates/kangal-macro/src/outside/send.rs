// SPDX-License-Identifier: AGPL-3.0-or-later
//! The first message to a generator: the values of its dialog, the picked
//! geometry as files, and the part itself.

use super::INTERFACE;
use kangal_core::build::Shape;
use kangal_core::doc::FeatureId;
use kangal_core::export::{self, step};
use kangal_core::kernel::geom::Tri;
use kangal_core::naming::{SubName, SubRef};
use kangal_core::plugin_script::ScriptCall;
use kangal_core::workspace::Workspace;
use kangal_core::DVec3;
use serde_json::{json, Value};

/// A file of the folder: its name and what it holds.
pub(super) type File = (String, Vec<u8>);

/// The message, and the files it names.
pub(super) fn message(
    ws: &Workspace,
    call: &ScriptCall,
    folder: &str,
    agent: Option<[String; 2]>,
) -> (Value, Vec<File>) {
    let mut files = Vec::new();
    let mut values = call.values.clone();
    for (key, value) in &mut values {
        match value {
            Value::Array(list) => {
                for (i, one) in list.iter_mut().enumerate() {
                    picked(ws, &format!("{key}_{}", i + 1), one, &mut files);
                }
            }
            one => picked(ws, key, one, &mut files),
        }
    }
    files.push(("part.kpart".into(), ws.document_text().into_bytes()));
    let message = json!({
        "openkangal_generator": INTERFACE,
        "do": "generate",
        "generator": call.result.command,
        "version": call.result.version,
        "again": call.again.is_some(),
        "values": values,
        "part": "part.kpart",
        "folder": folder,
        "agent": agent,
    });
    (message, files)
}

/// Adds to the pick `value` of row `key` what the generator reads of it.
fn picked(ws: &Workspace, key: &str, value: &mut Value, files: &mut Vec<File>) {
    let Some(id) = value.get("feature").and_then(Value::as_u64) else {
        return;
    };
    let id = FeatureId(id);
    let Some(shape) = ws.cx.build.shape(ws.cx.build.home(id)) else {
        return;
    };
    let name = value.get("name").cloned();
    let sub = name.map(serde_json::from_value::<SubName>);
    match sub {
        None => body(ws, key, shape, value, files),
        Some(Ok(sub)) => match shape.resolve(&sub) {
            Ok(SubRef::Face(n)) => face(key, shape, n, value, files),
            Ok(SubRef::Edge(n)) => {
                let lines = shape.mesh.edges.iter().zip(&shape.mesh.edge_of);
                let lines = lines.filter(|(_, e)| **e as usize == n);
                let lines: Vec<_> = lines.map(|(l, _)| l.map(|p| p.to_array())).collect();
                value["lines"] = json!(lines);
            }
            _ => {}
        },
        Some(Err(_)) => {}
    }
}

fn body(ws: &Workspace, key: &str, shape: &Shape, value: &mut Value, files: &mut Vec<File>) {
    if let Some((lo, hi)) = shape.extents() {
        value["box"] = json!([lo.to_array(), hi.to_array()]);
    }
    let stl = format!("{key}.stl");
    files.push((stl.clone(), triangles(shape.mesh.tris.iter())));
    value["stl"] = json!(stl);
    if shape.is_mesh() {
        return;
    }
    let model = step::Model::part(key, "", vec![export::step_body(&ws.cx.doc, shape, key)]);
    let name = format!("{key}.step");
    if let Ok(written) = step::write(&model, &step::Options::default(), &name) {
        files.push((name.clone(), written.bytes));
        value["step"] = json!(name);
    }
}

fn face(key: &str, shape: &Shape, n: usize, value: &mut Value, files: &mut Vec<File>) {
    let own = || shape.mesh.tris.iter().filter(|t| t.face as usize == n);
    let stl = format!("{key}.stl");
    files.push((stl.clone(), triangles(own())));
    value["stl"] = json!(stl);
    // A flat face is told as such: a place on it and the way out.
    let normal = |t: &Tri| (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]);
    let all: DVec3 = own().map(normal).sum();
    let Some(out) = all.try_normalize() else {
        return;
    };
    let flat = own().all(|t| normal(t).normalize_or_zero().dot(out) > 1.0 - 1e-9);
    if let Some(first) = own().next().filter(|_| flat) {
        value["plane"] = json!({"at": first.p[0].to_array(), "normal": out.to_array()});
    }
}

/// A binary STL file, mm.
fn triangles<'a>(tris: impl Iterator<Item = &'a Tri>) -> Vec<u8> {
    let mut out = vec![0u8; 84];
    let mut count = 0u32;
    for t in tris {
        for v in [t.normal, t.p[0], t.p[1], t.p[2]] {
            for c in v.to_array() {
                out.extend_from_slice(&(c as f32).to_le_bytes());
            }
        }
        out.extend_from_slice(&[0, 0]);
        count += 1;
    }
    out[80..84].copy_from_slice(&count.to_le_bytes());
    out
}
