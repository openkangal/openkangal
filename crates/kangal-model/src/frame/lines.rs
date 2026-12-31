// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nodes and bars of the picked lines (docs/design/frame.md, "Lines").

use super::{Cut, Frame, MOST};
use crate::body::{Body, Detail, Failure};
use crate::build::{self, Build};
use crate::doc::{Document, FeatureId, Reference};
use crate::operations::BodyOf;
use crate::transformation::{resolve, Geometry};
use glam::{DVec2, DVec3};
use kangal_kernel::curve::Curve;
use kangal_kernel::profile::Curve2;
use std::sync::Arc;

/// Ends nearer than this are one node, mm.
const NEAR: f64 = 1e-4;
/// The sine under which two lines run the same way.
const SAME_WAY: f64 = 1e-6;
/// The sine to `up` under which a bar stands upright.
const UPRIGHT: f64 = 1e-3;

/// A bar before it is cut.
#[derive(Clone, Debug)]
pub struct Bar {
    /// The number of its line in the frame; of a line of a sketch or of a curve
    /// with its own number there after it.
    pub key: Vec<u32>,
    pub ends: [DVec3; 2],
    /// The nodes of its ends.
    pub nodes: [usize; 2],
    pub cut: Arc<Cut>,
    /// The directions of the width and the height of its section.
    pub u: DVec3,
    pub v: DVec3,
    /// Other lines it took in, because they go on straight.
    pub took: Vec<Vec<u32>>,
}

impl Bar {
    /// Unit, from its beginning.
    pub fn along(&self) -> DVec3 {
        (self.ends[1] - self.ends[0]).normalize()
    }

    pub fn length(&self) -> f64 {
        self.ends[0].distance(self.ends[1])
    }

    /// How far its section reaches along the unit `d`, square to the bar.
    pub(super) fn reach(&self, d: DVec3) -> f64 {
        self.cut.reach(self.flat(d))
    }

    /// `d` in the plane of its section.
    pub(super) fn flat(&self, d: DVec3) -> DVec2 {
        DVec2::new(d.dot(self.u), d.dot(self.v)).normalize_or_zero()
    }

    /// Away from the node at `end`.
    pub(super) fn away(&self, end: usize) -> DVec3 {
        match end {
            0 => self.along(),
            _ => -self.along(),
        }
    }

    pub(super) fn is(&self, key: &[u32]) -> bool {
        self.key == key || self.took.iter().any(|k| k == key)
    }
}

/// The skeleton of a frame.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub nodes: Vec<DVec3>,
    pub bars: Vec<Bar>,
    /// For each node the bars that only pass it.
    pub passing: Vec<Vec<usize>>,
    /// Curves that are not straight and were left out.
    pub curved: usize,
}

impl Layout {
    /// The bars that end at `node`, each with the end.
    pub fn ending(&self, node: usize) -> Vec<(usize, usize)> {
        let all = self.bars.iter().enumerate();
        all.flat_map(|(b, bar)| {
            (0..2)
                .filter(move |e| bar.nodes[*e] == node)
                .map(move |e| (b, e))
        })
        .collect()
    }

    pub fn find(&self, key: &[u32]) -> Option<usize> {
        self.bars.iter().position(|b| b.is(key))
    }

    /// Two bars that cross between their ends, where no node parts them.
    pub(super) fn crossing(&self) -> Option<[usize; 2]> {
        for (i, a) in self.bars.iter().enumerate() {
            for (j, b) in self.bars.iter().enumerate().skip(i + 1) {
                let (p, q) = (a.along(), b.along());
                let n = p.cross(q);
                if n.length() < SAME_WAY {
                    continue;
                }
                let w = b.ends[0] - a.ends[0];
                let square = n.length_squared();
                let s = w.cross(q).dot(n) / square;
                let t = w.cross(p).dot(n) / square;
                let inside = |x: f64, l: f64| x > NEAR && x < l - NEAR;
                if inside(s, a.length())
                    && inside(t, b.length())
                    && (a.ends[0] + p * s).distance(b.ends[0] + q * t) < NEAR
                {
                    return Some([i, j]);
                }
            }
        }
        None
    }
}

/// A line with the key of its bar.
pub(super) type Found = (Vec<u32>, [DVec3; 2]);

/// The straight pieces of what was picked; how many bent ones there were.
fn pieces(
    doc: &Document,
    built: &Build,
    data: &Frame,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
) -> Result<(Vec<Found>, usize), Failure> {
    let mut out: Vec<Found> = Vec::new();
    let mut curved = 0;
    for line in &data.lines {
        if let Some(me) = feature {
            if line.of.features().iter().any(|f| doc.is_downstream(*f, me)) {
                return Err("err_ref_later".into());
            }
        }
        let mut add = |own: Option<u32>, a: DVec3, b: DVec3| {
            let key = std::iter::once(line.id).chain(own).collect();
            out.push((key, [a, b]));
        };
        match &line.of {
            Reference::Plane(id) if doc.sketch(*id).is_some() => {
                let plane = build::profile_plane(doc, built, *id).map_err(|_| "err_upstream")?;
                let sketch = doc.sketch(*id).ok_or("err_ref_missing")?;
                for e in sketch.profile_elements() {
                    match &e.curve {
                        Curve2::Line { a, b } => {
                            add(Some(e.id.0), plane.point(*a, 0.0), plane.point(*b, 0.0));
                        }
                        Curve2::Point { .. } => {}
                        _ => curved += 1,
                    }
                }
            }
            Reference::Plane(id) => {
                if let Some((a, b)) = crate::rib::reference_line(doc, built, *id) {
                    add(None, a, b);
                    continue;
                }
                let wire = crate::operations::input(doc, built, &line.of, body_of)
                    .map_err(|_| Failure::from("err_frame_line"))?;
                for (e, own) in wire.solid.edges.iter().zip(1..) {
                    match &e.curve {
                        Curve::Line(_) => add(Some(own), e.eval(e.t0), e.eval(e.t1)),
                        _ => curved += 1,
                    }
                }
            }
            Reference::Element { sketch, element } => {
                let plane =
                    build::profile_plane(doc, built, *sketch).map_err(|_| "err_upstream")?;
                let own = doc.sketch(*sketch).and_then(|s| s.element(*element));
                match &own.ok_or("err_ref_missing")?.curve {
                    Curve2::Line { a, b } => {
                        add(None, plane.point(*a, 0.0), plane.point(*b, 0.0));
                    }
                    _ => return Err("err_frame_line".into()),
                }
            }
            Reference::Sub(name) => {
                let (body, sub) = build::locate(doc, built, input, feature, name)?;
                let crate::naming::SubRef::Edge(e) = sub else {
                    return Err("err_frame_line".into());
                };
                let e = &body.solid.edges[e];
                match &e.curve {
                    Curve::Line(_) => add(None, e.eval(e.t0), e.eval(e.t1)),
                    _ => return Err("err_frame_line".into()),
                }
            }
            Reference::Frame(_) => return Err("err_frame_line".into()),
        }
    }
    Ok((out, curved))
}

/// The width and the height of a section on a line along `t`.
fn sides(t: DVec3, up: Option<DVec3>, turn: f64) -> (DVec3, DVec3) {
    let tries = [up.unwrap_or(DVec3::Z), DVec3::Z, DVec3::X, DVec3::Y];
    let across = tries.into_iter().map(|r| r - t * r.dot(t));
    let v0 = across.clone().find(|r| r.length() > UPRIGHT);
    let v0 = v0.unwrap_or_else(|| t.any_orthonormal_vector()).normalize();
    let u0 = v0.cross(t);
    let (sin, cos) = turn.sin_cos();
    (u0 * cos + v0 * sin, v0 * cos - u0 * sin)
}

/// The words for some bars in a message.
pub(super) fn named(bars: &[&Bar]) -> Option<Detail> {
    let one = |b: &&Bar| {
        let key: Vec<String> = b.key.iter().map(u32::to_string).collect();
        format!("{} ({})", key.join("."), b.cut.name)
    };
    let all: Vec<String> = bars.iter().map(one).collect();
    Some(Detail::raw(all.join(", ")))
}

/// Nodes and bars, those that follow each other straight taken together.
pub fn layout(
    doc: &Document,
    built: &Build,
    data: &Frame,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
) -> Result<Layout, Failure> {
    let (found, curved) = pieces(doc, built, data, feature, input, body_of)?;
    if found.is_empty() {
        return Err("err_frame_no_line".into());
    }
    if found.len() > MOST {
        return Err("err_frame_many".into());
    }
    let up = match &data.up {
        None => None,
        Some(r) => {
            let own: Geometry = resolve(doc, built, input, feature, r)?;
            Some(own.direction().ok_or("err_frame_up")?.normalize())
        }
    };
    joined(doc, data, (found, curved), up)
}

/// The nodes and bars of straight pieces.
pub(super) fn joined(
    doc: &Document,
    data: &Frame,
    (found, curved): (Vec<Found>, usize),
    up: Option<DVec3>,
) -> Result<Layout, Failure> {
    let mut nodes: Vec<DVec3> = Vec::new();
    let mut node = |p: DVec3| -> usize {
        nodes
            .iter()
            .position(|n| n.distance(p) < NEAR)
            .unwrap_or_else(|| {
                nodes.push(p);
                nodes.len() - 1
            })
    };
    struct Raw {
        key: Vec<u32>,
        nodes: [usize; 2],
        took: Vec<Vec<u32>>,
    }
    let mut raw: Vec<Raw> = Vec::new();
    for (key, [a, b]) in found {
        let own = [node(a), node(b)];
        if own[0] == own[1] {
            continue;
        }
        if raw
            .iter()
            .any(|r| r.nodes == own || r.nodes == [own[1], own[0]])
        {
            return Err("err_frame_twice".into());
        }
        raw.push(Raw {
            key,
            nodes: own,
            took: Vec::new(),
        });
    }
    if !data.parted {
        let way = |r: &Raw, from: usize| {
            let to = r.nodes[usize::from(r.nodes[0] == from)];
            (nodes[to] - nodes[from]).normalize()
        };
        for n in 0..nodes.len() {
            let here: Vec<usize> = (0..raw.len())
                .filter(|i| raw[*i].nodes.contains(&n))
                .collect();
            let goes_on = |i: usize, j: usize| {
                let (a, b) = (way(&raw[i], n), way(&raw[j], n));
                a.dot(b) < 0.0
                    && a.cross(b).length() < SAME_WAY
                    && data.section_of(&raw[i].key) == data.section_of(&raw[j].key)
            };
            let pair = (0..here.len()).find_map(|a| {
                let rest = here[a + 1..].iter();
                let mut fits = rest.filter(|j| goes_on(here[a], **j));
                fits.next().map(|j| (here[a], *j))
            });
            if let Some((i, j)) = pair {
                let gone = raw.remove(j);
                let far = gone.nodes[usize::from(gone.nodes[0] == n)];
                let own = &mut raw[i];
                own.nodes[usize::from(own.nodes[1] == n)] = far;
                own.took.push(gone.key);
                own.took.extend(gone.took);
            }
        }
    }
    let mut cuts: Vec<(&super::Section, Arc<Cut>)> = Vec::new();
    let mut bars = Vec::with_capacity(raw.len());
    for r in raw {
        let section = data.section_of(&r.key);
        let known = cuts.iter().find(|c| c.0 == section).map(|c| c.1.clone());
        let cut = match known {
            Some(cut) => cut,
            None => {
                let cut = Arc::new(Cut::of(doc, section)?);
                cuts.push((section, cut.clone()));
                cut
            }
        };
        let ends = r.nodes.map(|n| nodes[n]);
        let t = (ends[1] - ends[0]).normalize();
        let (u, v) = sides(t, up, section.turn);
        bars.push(Bar {
            key: r.key,
            ends,
            nodes: r.nodes,
            cut,
            u,
            v,
            took: r.took,
        });
    }
    let on = |p: DVec3, bar: &Bar| {
        let t = bar.along();
        let x = (p - bar.ends[0]).dot(t);
        x > NEAR && x < bar.length() - NEAR && (bar.ends[0] + t * x).distance(p) < NEAR
    };
    let passing = nodes.iter().map(|p| {
        let all = bars.iter().enumerate();
        all.filter(|(_, b)| on(*p, b)).map(|(i, _)| i).collect()
    });
    let passing = passing.collect();
    Ok(Layout {
        nodes,
        bars,
        passing,
        curved,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_section_stands_up_and_turns_about_its_line() {
        let (u, v) = sides(DVec3::X, None, 0.0);
        assert_eq!((u, v), (DVec3::Z.cross(DVec3::X), DVec3::Z));
        assert!((u.cross(v) - DVec3::X).length() < 1e-12);
        let (_, v) = sides(DVec3::Z, None, 0.0);
        assert_eq!(v, DVec3::X, "upright: X");
        let (u, v) = sides(DVec3::X, None, 0.5);
        assert!((u.cross(v) - DVec3::X).length() < 1e-12);
        assert!((v.dot(DVec3::Z) - 0.5f64.cos()).abs() < 1e-12);
    }
}
