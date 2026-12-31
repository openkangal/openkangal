// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces, edges and vertices by name: every tool that takes one accepts the
//! same names (docs/design/mcp.md §4, "Names of faces, edges and vertices"),
//! and the faces a message names are given back with their names.

use crate::state::{self, OnSolid};
use kangal_core::build::Shape;
use kangal_core::doc::FeatureId;
use kangal_core::naming::SubRef;
use kangal_core::session::Session;
use serde_json::{json, Value};

/// Every face, edge and vertex of a shape, faces first.
pub fn all_subs(shape: &Shape) -> impl Iterator<Item = SubRef> {
    (0..shape.solid.faces.len())
        .map(SubRef::Face)
        .chain((0..shape.solid.edges.len()).map(SubRef::Edge))
        .chain((0..shape.solid.vertices.len()).map(SubRef::Vertex))
}

/// Are two topological names the same but for the order of the faces they
/// list? `Edge(Pad.1:Side.4,Pad.1:Side.1)` is `Edge(Pad.1:Side.1,Pad.1:Side.4)`.
pub(crate) fn same_faces(a: &str, b: &str) -> bool {
    a == b
        || match (listed(a), listed(b)) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
}

/// The kind, the sorted faces and the number of an edge's or vertex's name.
/// A comma inside a face's own brackets separates no faces.
fn listed(name: &str) -> Option<(&str, Vec<&str>, &str)> {
    let (kind, rest) = name.split_once('(')?;
    if !["Edge", "Vertex"].contains(&kind) {
        return None;
    }
    let (faces, number) = rest.rsplit_once(')')?;
    let mut depth = 0i32;
    let mut list: Vec<&str> = faces
        .split(|c| {
            depth += i32::from(c == '(') - i32::from(c == ')');
            c == ',' && depth == 0
        })
        .map(str::trim)
        .collect();
    list.sort_unstable();
    Some((kind, list, number.trim()))
}

/// How the names are written, with placeholders (a real-looking example
/// would be taken for a face the message names).
pub const HOW_NAMES_ARE_WRITTEN: &str = "a name is written Face(<feature>:<role>.<n>), \
     <feature> Face.<n> (Edge.<n>, Vertex.<n>) or <feature>\\<role>.<n> (list_subs and find_subs \
     give them)";

pub(crate) fn unknown(name: &str, of: &str) -> String {
    format!(
        "no face, edge or vertex named '{name}'{of}; {}",
        HOW_NAMES_ARE_WRITTEN
    )
}

/// A face, edge or vertex of `feature`'s solid by any of its names.
pub fn sub_by_name(s: &Session, feature: FeatureId, name: &str) -> Result<SubRef, String> {
    let shape =
        s.cx.build
            .shape(feature)
            .ok_or_else(|| format!("{} has no solid", state::feature_name(s, feature)))?;
    sub_on(&OnSolid::new(s, shape), feature, name)
        .ok_or_else(|| unknown(name, &format!(" in {}", state::feature_name(s, feature))))
}

/// The face, edge or vertex of one solid called `name`, asked for on
/// `feature`.
pub fn sub_on(on: &OnSolid, feature: FeatureId, name: &str) -> Option<SubRef> {
    let name = name.trim();
    all_subs(on.shape).find(|&sub| on.is_called(feature, sub, name))
}

/// A face, edge or vertex by any of its names, in `feature`'s solid when
/// given, else in any body's (the body in work first): the feature to click
/// it with and the sub. Of the components of a product several may have a
/// face of that name: then it must be written with its component.
pub fn find_sub(
    s: &Session,
    feature: Option<FeatureId>,
    name: &str,
) -> Result<(FeatureId, SubRef), String> {
    if let Some(f) = feature {
        return sub_by_name(s, f, name).map(|sub| (f, sub));
    }
    let work = s.cx.doc.in_work_body();
    let mut shapes: Vec<&Shape> = s.cx.build.shapes.iter().collect();
    shapes.sort_by_key(|shape| Some(shape.feature) != work);
    let mut found: Vec<(FeatureId, SubRef, String)> = Vec::new();
    for shape in shapes {
        let on = OnSolid::new(s, shape);
        let Some(sub) = sub_on(&on, shape.feature, name) else {
            continue;
        };
        if on.names.solid().is_empty() || state::is_old(name.trim()) {
            return Ok((shape.feature, sub));
        }
        let whole = on.label(sub).unwrap_or_else(|| on.display(sub));
        found.push((shape.feature, sub, whole));
    }
    match &found[..] {
        [] => Err(unknown(name, "")),
        [(feature, sub, _)] => Ok((*feature, *sub)),
        several => {
            let whole: Vec<&str> = several.iter().take(6).map(|f| f.2.as_str()).collect();
            let more = if several.len() > 6 { ", ..." } else { "" };
            Err(format!(
                "{SEVERAL} are called '{name}'; write it with its component: {}{more}",
                whole.join(", ")
            ))
        }
    }
}

/// How a refusal starts when a name stands on several solids.
pub const SEVERAL: &str = "several faces, edges or vertices";

/// The faces of the current solids that `text` names by their labels
/// (`Shaft.1\Side.5`, as refusals and failures name faces), each with its
/// topological name and dialog name so that an agent can pick it: `[{label,
/// name, display, body}]`, in the order they appear. A face the solids no
/// longer have is left out.
pub fn faces_in_text(s: &Session, text: &str) -> Vec<Value> {
    if !text.contains('\\') {
        return Vec::new();
    }
    // Every label with its face, longest first so that `Pad.1\Side.1 (instance
    // 2 of ...)` is not taken for `Pad.1\Side.1`.
    let mut labels: Vec<(String, &Shape, usize)> = Vec::new();
    for shape in &s.cx.build.shapes {
        let on = s.names_on(shape.feature);
        let named = shape
            .faces
            .iter()
            .enumerate()
            .chain(shape.merged.iter().map(|(i, f)| (*i, f)));
        for (i, f) in named {
            labels.push((on.face(f), shape, i));
        }
    }
    labels.sort_by_key(|l| std::cmp::Reverse(l.0.len()));
    let mut taken: Vec<(usize, usize)> = Vec::new();
    let mut found: Vec<(usize, Value)> = Vec::new();
    for (label, shape, i) in &labels {
        if label.is_empty() {
            continue;
        }
        for (at, _) in text.match_indices(label.as_str()) {
            let end = at + label.len();
            let next = text[end..].chars().next();
            if next.is_some_and(|c| c.is_ascii_digit() || c == '[')
                || taken.iter().any(|&(a, b)| at < b && a < end)
            {
                continue;
            }
            taken.push((at, end));
            let sub = SubRef::Face(*i);
            found.push((
                at,
                json!({
                    "label": label,
                    "name": state::sub_text(s, shape.feature, &shape.name_of(sub)),
                    "display": state::sub_display(s, shape, sub),
                    "body": state::feature_name(s, shape.feature),
                }),
            ));
        }
    }
    found.sort_by_key(|f| f.0);
    let mut out: Vec<Value> = Vec::new();
    for (_, v) in found {
        if !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

/// Adds `named_faces` to a tool's summary when its messages (error, notice,
/// failed, changes, notes, the dialog's text rows) name faces.
pub fn add_named_faces(s: &Session, summary: &mut Value) {
    let mut text = String::new();
    for key in ["error", "notice", "failed"] {
        if let Some(t) = summary[key].as_str() {
            text.push_str(t);
            text.push('\n');
        }
    }
    let rows = ["changes", "notes"]
        .iter()
        .filter_map(|key| summary[*key].as_array())
        .flatten()
        .chain(summary["dialog"]["fields"].as_array().into_iter().flatten());
    for row in rows {
        if let Some(t) = row.as_str().or_else(|| row["value"].as_str()) {
            text.push_str(t);
            text.push('\n');
        }
    }
    let faces = faces_in_text(s, &text);
    if !faces.is_empty() {
        summary["named_faces"] = json!(faces);
    }
}

#[cfg(test)]
mod tests {
    use super::same_faces;

    #[test]
    fn the_faces_of_an_edge_stand_in_any_order() {
        let edge = "Edge(Pad.1:Side.1,Pad.1:Side.4)#2";
        assert!(same_faces(edge, "Edge(Pad.1:Side.4, Pad.1:Side.1)#2"));
        assert!(!same_faces(edge, "Edge(Pad.1:Side.4,Pad.1:Side.1)#1"));
        assert!(!same_faces(edge, "Edge(Pad.1:Side.4,Pad.1:Side.1)"));
        assert!(!same_faces(edge, "Vertex(Pad.1:Side.4,Pad.1:Side.1)#2"));
        assert!(!same_faces(edge, "Edge(Pad.1:Side.4)#2"));
        // A comma inside a face's own brackets stays with its face.
        assert!(same_faces("Edge(A.1:(1,2),B.1:C)", "Edge(B.1:C,A.1:(1,2))"));
        assert!(!same_faces(
            "Edge(A.1:(1,2),B.1:C)",
            "Edge(A.1:(2,1),B.1:C)"
        ));
    }
}
