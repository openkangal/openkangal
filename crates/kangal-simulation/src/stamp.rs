// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stamps: a hash of exactly what a result depends on
//! (docs/design/study-frame.md, "Stamps"). Names, labels, views and
//! places in the graph are never in one. The order of conditions, of
//! supports and of JSON members does not count, nor whether a number is
//! written `2` or `2.0`.

use crate::feeds::Feed;
use crate::items::{Condition, Geometry, Mesh, Study};
use crate::kind::StudyKind;
use crate::state::MaterialNow;
use serde_json::Value;
use std::fmt::Write;

/// The rules by which stamps are made; another number makes every stored
/// result out of date.
const VERSION: &str = "kangal-study 1";

/// FNV-1a, 128 bits, in hex: the same on every platform and build, as it
/// is stored in files.
pub fn digest(text: &str) -> String {
    const PRIME: u128 = (1 << 88) + 0x13b;
    let mut h: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for b in text.bytes() {
        h = (h ^ u128::from(b)).wrapping_mul(PRIME);
    }
    format!("{h:032x}")
}

/// `v` as text, the same for equal values however they were written.
pub fn canonical(v: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, v);
    out
}

fn write_value(out: &mut String, v: &Value) {
    match v {
        Value::Number(n) => match n.as_f64() {
            // Whole numbers a float holds exactly read the same both ways;
            // larger ones (ids) keep every digit.
            Some(x) if n.is_f64() && x.fract() == 0.0 && x.abs() < 9e15 => {
                let _ = write!(out, "{}", x as i64);
            }
            _ => {
                let _ = write!(out, "{n}");
            }
        },
        Value::Array(list) => {
            out.push('[');
            for (i, v) in list.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(out, v);
            }
            out.push(']');
        }
        Value::Object(map) => {
            // Sorted here: the map keeps the order of the file when some
            // crate of the build switches that on. An empty place is the
            // same as none.
            let mut members: Vec<_> = map.iter().filter(|(_, v)| !v.is_null()).collect();
            members.sort_by_key(|(k, _)| k.as_str());
            out.push('{');
            for (i, (k, v)) in members.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{}:", Value::from(k.as_str()));
                write_value(out, v);
            }
            out.push('}');
        }
        // Null, true, false; strings with their quotes and escapes.
        _ => {
            let _ = write!(out, "{v}");
        }
    }
}

fn sorted(mut list: Vec<String>) -> String {
    list.sort_unstable();
    format!("[{}]", list.join(","))
}

/// The parts of a stamp, one to a line. JSON text has no line ends inside,
/// so no two inputs give the same text.
fn stamp(parts: &[(&str, String)]) -> String {
    let mut text = VERSION.to_owned();
    for (name, value) in parts {
        let _ = write!(text, "\n{name} {value}");
    }
    digest(&text)
}

fn quoted(text: &str) -> String {
    Value::from(text).to_string()
}

/// A condition without its id and names. Two equal loads count twice, a
/// face named twice in one of them once.
fn condition(c: &Condition) -> String {
    let mut supports: Vec<String> = (c.supports.iter())
        .map(|s| canonical(&Value::Object(s.reference.clone())))
        .collect();
    supports.sort_unstable();
    supports.dedup();
    format!(
        "[{},{},{}]",
        quoted(&c.kind),
        canonical(&Value::Object(c.values.clone())),
        sorted(supports)
    )
}

/// The stamp of a geometry whose shape has the fingerprint `shape`.
pub(crate) fn of_geometry(g: &Geometry, shape: &str) -> String {
    stamp(&[
        ("item", "geometry".into()),
        ("shape", quoted(shape)),
        ("settings", canonical(&Value::Object(g.settings.clone()))),
    ])
}

/// The stamp of a mesh on the geometry with stamp `geometry`.
pub(crate) fn of_mesh(m: &Mesh, geometry: &str) -> String {
    let local = m.local.iter().filter(|c| c.active).map(condition).collect();
    stamp(&[
        ("item", "mesh".into()),
        ("geometry", geometry.into()),
        ("settings", canonical(&Value::Object(m.settings.clone()))),
        ("local", sorted(local)),
    ])
}

/// The stamp of a study: only what its kind reads.
pub(crate) fn of_study(
    kind: &dyn StudyKind,
    study: &Study,
    mesh: &str,
    material: &MaterialNow,
    feeds: &[(Feed, String)],
) -> String {
    let reads = kind.reads(study);
    let mut properties = reads.properties;
    properties.sort_unstable();
    properties.dedup();
    let bodies = (material.bodies.iter()).map(|(body, values)| {
        let read = properties.iter().map(|p| {
            let value = values.get(*p).map_or_else(|| "null".into(), canonical);
            format!("{}:{value}", quoted(p))
        });
        format!(
            "{}:{{{}}}",
            quoted(body),
            read.collect::<Vec<_>>().join(",")
        )
    });
    let options = (reads.options.iter()).map(|(k, v)| format!("{}:{}", quoted(k), canonical(v)));
    let conditions = (study.active())
        .filter(|c| kind.reads_condition(study, c))
        .map(condition);
    let feeds = feeds.iter().map(|(f, source)| {
        // Without the id: only what the source holds counts.
        let link = serde_json::to_value(Feed { from: None, ..*f }).unwrap_or_default();
        format!("[{},{}]", quoted(source), canonical(&link))
    });
    stamp(&[
        ("item", "study".into()),
        ("kind", quoted(kind.key())),
        ("mesh", mesh.into()),
        ("material", sorted(bodies.collect())),
        ("options", sorted(options.collect())),
        ("conditions", sorted(conditions.collect())),
        ("feeds", sorted(feeds.collect())),
    ])
}
