// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solids a `find_subs` query goes over and what it finds on them: one
//! body of a part, every component of a product or every solid of an
//! analysis.

use super::{cheap_match, edge_distance, edge_middle, query, row, triangle_distance, Args, Query};
use crate::names::{all_subs, sub_on};
use crate::state::{self, num, OnSolid};
use kangal_core::build::Shape;
use kangal_core::doc::FeatureId;
use kangal_core::kernel::geom::Tri;
use kangal_core::naming::SubRef;
use kangal_core::session::Session;
use kangal_core::DVec3;
use serde_json::{json, Value};
use std::collections::HashSet;

/// The filters that name faces.
const NEIGHBOURS: [&str; 3] = ["between", "adjacent_to", "of_face"];

/// Which edges a face has and which faces an edge and a vertex (each once).
struct Adjacency {
    face_edges: Vec<Vec<usize>>,
    edge_faces: Vec<Vec<usize>>,
    vertex_faces: Vec<Vec<usize>>,
}

impl Adjacency {
    fn of(shape: &Shape) -> Adjacency {
        let solid = &shape.solid;
        let mut near = Adjacency {
            face_edges: vec![Vec::new(); solid.faces.len()],
            edge_faces: vec![Vec::new(); solid.edges.len()],
            vertex_faces: vec![Vec::new(); solid.vertices.len()],
        };
        let add = |list: &mut Vec<usize>, i: usize| {
            if !list.contains(&i) {
                list.push(i);
            }
        };
        for (f, face) in solid.faces.iter().enumerate() {
            for co in face.loops.iter().flatten() {
                add(&mut near.face_edges[f], co.edge);
                let Some(edge) = solid.edges.get(co.edge) else {
                    continue;
                };
                add(&mut near.edge_faces[co.edge], f);
                add(&mut near.vertex_faces[edge.start], f);
                add(&mut near.vertex_faces[edge.end], f);
            }
        }
        near
    }

    /// The faces `sub` is, or lies on.
    fn faces_of(&self, sub: SubRef) -> Vec<usize> {
        match sub {
            SubRef::Face(i) => vec![i],
            SubRef::Edge(e) => self.edge_faces[e].clone(),
            SubRef::Vertex(v) => self.vertex_faces[v].clone(),
        }
    }
}

/// One solid a query goes over.
struct Searched<'a> {
    on: OnSolid<'a>,
    /// The feature the agent asked with: names may leave it out.
    owner: FeatureId,
    near: Adjacency,
    tris: Vec<Vec<&'a Tri>>,
    /// A face's area, centre and box, found when first needed.
    extents: Vec<Option<Value>>,
    /// What the filters that name faces leave.
    only: Option<HashSet<SubRef>>,
    /// Only what these features made.
    made_by: Option<HashSet<FeatureId>>,
}

impl<'a> Searched<'a> {
    fn new(s: &'a Session, owner: FeatureId, shape: &'a Shape) -> Searched<'a> {
        Searched {
            on: OnSolid::new(s, shape),
            owner,
            near: Adjacency::of(shape),
            tris: state::face_tris(shape),
            extents: vec![None; shape.solid.faces.len()],
            only: None,
            made_by: None,
        }
    }

    fn extent(&mut self, i: usize) -> &Value {
        let (shape, tris) = (self.on.shape, &self.tris[i]);
        self.extents[i].get_or_insert_with(|| {
            let mut row = json!({});
            state::face_extent(&mut row, &shape.solid, i, tris);
            row
        })
    }

    fn centre(&mut self, sub: SubRef) -> Option<DVec3> {
        let shape = self.on.shape;
        let solid = &shape.solid;
        match sub {
            SubRef::Face(i) => {
                let c = self.extent(i)["centre"].as_array()?;
                Some(DVec3::new(c[0].as_f64()?, c[1].as_f64()?, c[2].as_f64()?))
            }
            SubRef::Edge(i) => Some(edge_middle(&solid.edges[i])),
            SubRef::Vertex(i) => Some(solid.vertices[i]),
        }
    }

    fn distance(&self, sub: SubRef, p: DVec3) -> f64 {
        let solid = &self.on.shape.solid;
        match sub {
            SubRef::Face(i) => self.tris[i]
                .iter()
                .map(|t| triangle_distance(p, t))
                .fold(f64::INFINITY, f64::min),
            SubRef::Edge(i) => edge_distance(p, &solid.edges[i]),
            SubRef::Vertex(i) => p.distance(solid.vertices[i]),
        }
    }

    /// A face given to an adjacency filter, by its index or any of its
    /// names; `None` when this solid has no face of that name.
    fn face(&self, v: &Value, key: &str) -> Result<Option<usize>, String> {
        let wrong = || format!("'{key}' must be a face index or name");
        let count = self.on.shape.solid.faces.len();
        let sub = match v {
            Value::Number(n) => Some(SubRef::Face(n.as_u64().ok_or_else(wrong)? as usize)),
            Value::String(name) => sub_on(&self.on, self.owner, name),
            _ => return Err(wrong()),
        };
        match sub {
            None => Ok(None),
            Some(SubRef::Face(i)) if i < count => Ok(Some(i)),
            Some(SubRef::Face(i)) => Err(format!(
                "'{key}': face index {i} out of range (the solid has {count})"
            )),
            Some(_) => Err(format!("'{key}' must name a face, not an edge or vertex")),
        }
    }

    /// Applies the filters that name faces. `Ok(Some(name))`: the solid has
    /// no face of that name, and so nothing is found on it.
    fn restrict(&mut self, args: &Args) -> Result<Option<String>, String> {
        let vertices = args.get("kind").and_then(Value::as_str) == Some("vertex");
        for key in NEIGHBOURS {
            let Some(v) = args.get(key).filter(|v| !v.is_null()) else {
                continue;
            };
            let given: Vec<&Value> = match (key, v) {
                ("between", v) => {
                    let pair = v.as_array().filter(|a| a.len() == 2);
                    (pair.ok_or("'between' must be two faces [A, B]")?.iter()).collect()
                }
                (_, v) => vec![v],
            };
            let mut faces = Vec::new();
            for v in given {
                match self.face(v, key)? {
                    Some(f) => faces.push(f),
                    None => {
                        self.only = Some(HashSet::new());
                        return Ok(Some(v.as_str().unwrap_or_default().to_owned()));
                    }
                }
            }
            let (near, a) = (&self.near, faces[0]);
            let edges = near.face_edges[a].iter();
            let set: HashSet<SubRef> = match key {
                "between" => edges
                    .filter(|e| near.face_edges[faces[1]].contains(e))
                    .map(|&e| SubRef::Edge(e))
                    .collect(),
                "adjacent_to" => edges
                    .flat_map(|&e| near.edge_faces[e].iter().copied())
                    .filter(|&f| f != a)
                    .map(SubRef::Face)
                    .collect(),
                _ if vertices => edges
                    .flat_map(|&e| {
                        let edge = &self.on.shape.solid.edges[e];
                        [edge.start, edge.end]
                    })
                    .map(SubRef::Vertex)
                    .collect(),
                _ => edges.map(|&e| SubRef::Edge(e)).collect(),
            };
            self.only = Some(match self.only.take() {
                None => set,
                Some(old) => old.intersection(&set).copied().collect(),
            });
        }
        Ok(None)
    }

    /// The features of the solid's part that `v` names, on a solid of
    /// another document.
    fn makers(&self, v: &Value) -> HashSet<FeatureId> {
        let features = self.on.shape.faces.iter().map(|f| f.feature);
        let solid = self.on.names.solid();
        let is = |f: &FeatureId| match v {
            Value::Number(n) => n.as_u64() == Some(f.0),
            Value::String(text) => {
                let name = self.on.feature(*f);
                name == *text || format!("{solid}\\{name}") == *text || format!("#{}", f.0) == *text
            }
            _ => false,
        };
        features.filter(is).collect()
    }

    fn holds(&self, q: &Query, sub: SubRef) -> bool {
        cheap_match(q, self.on.shape, sub)
            && self.only.as_ref().is_none_or(|o| o.contains(&sub))
            && self.made_by.as_ref().is_none_or(|made_by| {
                let faces = self.near.faces_of(sub).into_iter();
                let names = faces.filter_map(|i| self.on.shape.faces.get(i));
                names.into_iter().any(|n| made_by.contains(&n.feature))
            })
    }
}

/// The solids a query goes over: that of `feature` (any feature of the
/// body, or the body; every solid of a component), else in a part the body in
/// work or the first one, and in a product or an analysis all of them.
fn solids(
    s: &Session,
    feature: Option<FeatureId>,
    by_index: bool,
) -> Result<Vec<(FeatureId, &Shape)>, String> {
    let shapes = &s.cx.build.shapes;
    let product = s.cx.doc.product();
    if let Some(f) = feature {
        let Some(shape) = s.cx.build.shape(f) else {
            return Err(format!("{} has no solid", state::feature_name(s, f)));
        };
        let mut found = vec![(f, shape)];
        let component = product.and_then(|p| kangal_core::product::component_at(p, f));
        if let Some(c) =
            component.filter(|c| kangal_core::product::view_id(c.id, 0) == f && !by_index)
        {
            let of = |k: &&Shape| {
                k.feature != f && kangal_core::product::component_of(k.feature) == c.id
            };
            found.extend(shapes.iter().filter(of).map(|k| (k.feature, k)));
        }
        return Ok(found);
    }
    let others = product.is_some() || s.is_analysis();
    let found: Vec<(FeatureId, &Shape)> = if others {
        let own = |k: &&Shape| !kangal_core::product::is_context_item(k.feature);
        let mine = shapes.iter().filter(own);
        mine.map(|k| (k.feature, k)).collect()
    } else {
        let in_work = s.cx.doc.in_work_body().and_then(|b| s.cx.build.shape(b));
        let one = in_work.or_else(|| shapes.first());
        one.map(|k| (k.feature, k)).into_iter().collect()
    };
    match found.len() {
        0 if others => Err("there is no solid yet".to_owned()),
        0 => Err("the part has no solid yet".to_owned()),
        1 => Ok(found),
        _ if by_index => {
            Err("a face given by its index needs 'feature': there are several solids".to_owned())
        }
        _ => Ok(found),
    }
}

/// The rows of the matches of `args` (the `find_subs` tool).
pub fn find_subs(
    s: &Session,
    args: &Args,
    feature: impl Fn(&Value) -> Result<FeatureId, String>,
) -> Result<Value, String> {
    let given = |key: &str| args.get(key).filter(|v| !v.is_null());
    let by_index = NEIGHBOURS.iter().any(|key| match given(key) {
        Some(Value::Array(pair)) => pair.iter().any(Value::is_number),
        Some(v) => v.is_number(),
        None => false,
    });
    let asked = given("feature").map(&feature).transpose()?;
    let q = query(args)?;
    let others = s.cx.doc.is_product() || s.is_analysis();
    // A solid of another document is called as its component is.
    let called = |on: &OnSolid| match on.names.solid() {
        "" => state::feature_name(s, on.shape.feature),
        solid => solid.to_owned(),
    };
    let mut searched: Vec<Searched> = (solids(s, asked, by_index)?.into_iter())
        .map(|(owner, shape)| Searched::new(s, owner, shape))
        .collect();
    // A face named in a filter is on some of the solids, or on none.
    let mut absent = Vec::new();
    for on in &mut searched {
        absent.extend(on.restrict(args)?);
    }
    if let Some(name) = absent.first().filter(|_| absent.len() == searched.len()) {
        let of = match &searched[..] {
            [one] => format!(" in {}", called(&one.on)),
            _ => String::new(),
        };
        return Err(crate::names::unknown(name, &of));
    }
    if let Some(v) = given("made_by") {
        let own = if others { None } else { Some(feature(v)?) };
        for on in &mut searched {
            on.made_by = Some(own.map_or_else(|| on.makers(v), |f| HashSet::from([f])));
        }
        if others && (searched.iter()).all(|on| on.made_by.as_ref().is_some_and(HashSet::is_empty))
        {
            return Err(format!("no feature called {v} made a face of these solids"));
        }
    }
    let mut found: Vec<(usize, SubRef, Option<f64>)> = Vec::new();
    for (k, on) in searched.iter_mut().enumerate() {
        for sub in all_subs(on.on.shape) {
            if !on.holds(&q, sub) {
                continue;
            }
            if let Some((lo, hi)) = q.within {
                let slack = DVec3::splat(1e-9);
                let inside = on
                    .centre(sub)
                    .is_some_and(|c| c.cmpge(lo - slack).all() && c.cmple(hi + slack).all());
                if !inside {
                    continue;
                }
            }
            found.push((k, sub, q.near.map(|p| on.distance(sub, p))));
        }
    }
    if q.near.is_some() {
        let far = |d: Option<f64>| d.unwrap_or(f64::INFINITY);
        found.sort_by(|a, b| far(a.2).total_cmp(&far(b.2)));
    }
    let count = found.len();
    found.truncate(q.limit.unwrap_or(usize::MAX));
    let mut matches = Vec::with_capacity(found.len());
    for (k, sub, distance) in found {
        let on = &mut searched[k];
        if let SubRef::Face(i) = sub {
            on.extent(i);
        }
        let extent = match sub {
            SubRef::Face(i) => on.extents[i].as_ref(),
            _ => None,
        };
        let mut row = row::row(&on.on, sub, &on.near.edge_faces, extent);
        if others {
            row["feature"] = json!(called(&on.on));
        }
        if let Some(d) = distance {
            row["distance"] = num(d);
        }
        matches.push(row);
    }
    let mut answer = json!({"count": count, "matches": matches});
    if let [one] = &searched[..] {
        answer["feature"] = json!(called(&one.on));
    }
    Ok(answer)
}
