// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces, edges and vertices in a macro: by the feature that made them and
//! their part in it, as everywhere in the program (docs/design/naming.md).
//!
//! `face(f, "EndCap.1")` is a face; `edge([a, b])` the edge between two
//! faces, `vertex([a, b, c])` the corner of three. What a script holds is
//! the journal's own form of the name, as a map.

use kangal_core::naming::{role_text, FaceName, Meet, SubName};
use kangal_script::{quoted, Object, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) const FEATURE: &str = "feature";

pub(crate) fn feature(id: u64) -> Value {
    Value::Object(Object { kind: FEATURE, id })
}

pub(crate) fn map(entries: Vec<(&str, Value)>) -> Result<Value, String> {
    let entries: BTreeMap<Arc<str>, Value> =
        entries.into_iter().map(|(k, v)| (k.into(), v)).collect();
    Value::map(entries)
}

/// `face(feature, "Side.2")`, with the piece of a face that was split,
/// `"Side.2[1]"`; for a face of a pattern's copy the feature that made the
/// original and the number of the copy follow.
pub(crate) fn face(arguments: &[Value]) -> Result<Value, String> {
    let wrong = "face needs a feature and a part of it, like \"Side.2\" or \"EndCap.1\"";
    let (Some(made @ Value::Object(_)), Some(part)) =
        (arguments.first(), arguments.get(1).and_then(Value::as_text))
    else {
        return Err(wrong.into());
    };
    let (part, piece) = match part.split_once('[') {
        Some((part, piece)) => (part, piece.trim_end_matches(']').parse::<u32>()),
        None => (part, Ok(0)),
    };
    let (Some((role, element)), Ok(piece)) = (part.split_once('.'), piece) else {
        return Err(wrong.into());
    };
    let Ok(element) = element.parse::<u32>() else {
        return Err(wrong.into());
    };
    let mut entries = vec![
        ("feature", made.clone()),
        ("role", Value::from(role)),
        ("element", Value::Number(element.into())),
    ];
    if piece > 0 {
        entries.push(("piece", Value::Number(piece.into())));
    }
    if let (Some(of @ Value::Object(_)), Some(number)) = (arguments.get(2), arguments.get(3)) {
        let instance = map(vec![("of", of.clone()), ("number", number.clone())])?;
        entries.push(("instance", instance));
    }
    map(vec![("Face", map(entries)?)])
}

/// `edge(faces)`, `edge(faces, number)`, `edge(faces, number, ends)`, and
/// `vertex` alike; `kind` is `Edge` or `Vertex`.
pub(crate) fn meet(kind: &str, arguments: &[Value]) -> Result<Value, String> {
    let faces = faces_of(arguments.first())?;
    let mut entries = vec![("faces", faces)];
    if let Some(k) = arguments.get(1) {
        entries.push(("k", k.clone()));
    }
    if let Some(ends) = arguments.get(2) {
        let ends = ends
            .as_list()
            .ok_or("the ends of an edge are lists of faces")?;
        let ends: Result<Vec<Value>, String> = ends.iter().map(|e| faces_of(Some(e))).collect();
        entries.push(("ends", Value::list(ends?)?));
    }
    map(vec![(kind, map(entries)?)])
}

/// The bare names of a list of faces.
fn faces_of(list: Option<&Value>) -> Result<Value, String> {
    let list = list
        .and_then(Value::as_list)
        .ok_or("an edge or vertex is named by a list of its faces")?;
    let bare: Option<Vec<Value>> = list.iter().map(bare_face).collect();
    Value::list(bare.ok_or("an edge or vertex is named by faces: face(feature, \"Side.1\")")?)
}

/// The face name in what `face` gives.
pub(crate) fn bare_face(face: &Value) -> Option<Value> {
    face.as_map()?.get("Face").cloned()
}

// ---- writing ------------------------------------------------------------------

/// How a feature is written, by its id.
pub(crate) type FeatureText<'a> = &'a dyn Fn(u64) -> String;

pub(crate) fn face_call(f: &FaceName, name: FeatureText) -> String {
    let mut part = format!("{}.{}", role_text(f.role), f.element.0);
    if f.piece > 0 {
        part += &format!("[{}]", f.piece);
    }
    let made = name(f.feature.0);
    match f.instance {
        Some(i) => format!(
            "face({made}, {}, {}, {})",
            quoted(&part),
            name(i.of.0),
            i.number
        ),
        None => format!("face({made}, {})", quoted(&part)),
    }
}

pub(crate) fn sub_call(sub: &SubName, name: FeatureText) -> String {
    let list = |faces: &[FaceName]| {
        let calls: Vec<String> = faces.iter().map(|f| face_call(f, name)).collect();
        format!("[{}]", calls.join(", "))
    };
    let meet = |kind: &str, m: &Meet| {
        let mut out = format!("{kind}({}", list(&m.faces));
        if m.k > 0 || !m.ends.is_empty() {
            out += &format!(", {}", m.k);
        }
        if !m.ends.is_empty() {
            let ends: Vec<String> = m.ends.iter().map(|e| list(e)).collect();
            out += &format!(", [{}]", ends.join(", "));
        }
        out + ")"
    };
    match sub {
        SubName::Face(f) => face_call(f, name),
        SubName::Edge(m) => meet("edge", m),
        SubName::Vertex(m) => meet("vertex", m),
    }
}
