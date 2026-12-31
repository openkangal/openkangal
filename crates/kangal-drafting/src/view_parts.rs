// SPDX-License-Identifier: AGPL-3.0-or-later
//! The things drawn in a view by name (docs/design/drafting.md, "17. A
//! drawing by its things"): `Edge.3`, `Thread.1`, `Axis.2`, numbered from 1
//! in the order the view holds them, and the ends, middles and centres of
//! them (`Edge.3.start`). A name leads to a place on the sheet where a click
//! picks that thing: the tools themselves know only clicks.

use crate::drawing::{CachedEdge, CachedMark, CachedPrim, DrawingSheet, View};
use crate::drawing_dim::{pick_any_edge, pick_edge, GeomRef, RefPoint, PICK_TOLERANCE};
use crate::sheet_pick::{edge_at, thread_line, Picker, VERTEX_TOLERANCE};
use glam::DVec2;
use std::f64::consts::TAU;

/// What a part of a view is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    /// A line, circle, arc or curve seen of the 3D.
    Edge,
    /// A thin line of a cosmetic thread.
    Thread,
    /// An axis line or a centre mark.
    Axis,
}

impl PartKind {
    pub const ALL: [PartKind; 3] = [PartKind::Edge, PartKind::Thread, PartKind::Axis];

    /// `Edge`, `Thread`, `Axis`.
    pub fn word(self) -> &'static str {
        match self {
            PartKind::Edge => "Edge",
            PartKind::Thread => "Thread",
            PartKind::Axis => "Axis",
        }
    }
}

/// The name of a part of a view, or of a point of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartName {
    pub kind: PartKind,
    /// Its place among those of its kind, from 0.
    pub index: usize,
    /// The point meant; absent: the whole of it.
    pub point: Option<RefPoint>,
}

/// The words for the points of a part.
const POINTS: [(&str, RefPoint); 8] = [
    ("start", RefPoint::Start),
    ("end", RefPoint::End),
    ("middle", RefPoint::Mid),
    ("center", RefPoint::Center),
    ("left", RefPoint::Left),
    ("right", RefPoint::Right),
    ("bottom", RefPoint::Bottom),
    ("top", RefPoint::Top),
];

impl PartName {
    pub fn whole(kind: PartKind, index: usize) -> PartName {
        PartName {
            kind,
            index,
            point: None,
        }
    }

    /// Reads `Edge.3` or `Edge.3.start`; the letters may be of either case.
    pub fn parse(text: &str) -> Option<PartName> {
        let mut words = text.trim().split('.');
        let word = words.next()?;
        let kind = (PartKind::ALL.into_iter()).find(|k| k.word().eq_ignore_ascii_case(word))?;
        let number: usize = words.next()?.parse().ok()?;
        let point = match words.next() {
            None => None,
            Some(word) => Some(POINTS.iter().find(|p| p.0.eq_ignore_ascii_case(word))?.1),
        };
        words.next().is_none().then_some(PartName {
            kind,
            index: number.checked_sub(1)?,
            point,
        })
    }
}

impl std::fmt::Display for PartName {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{}", self.kind.word(), self.index + 1)?;
        match POINTS.iter().find(|p| Some(p.1) == self.point) {
            Some((word, _)) => write!(f, ".{word}"),
            None => Ok(()),
        }
    }
}

/// Where on the sheet a click picks a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Sheet mm.
    pub at: DVec2,
    /// An end or a centre lies so near that a tool which takes points takes
    /// that instead of the edge.
    pub near_vertex: bool,
}

/// Why no click picks a part of a view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoPlace {
    /// The view has no part of that name.
    Unknown,
    /// A circle has no start, a line no centre.
    NoSuchPoint,
    /// It lies in what the view leaves out (a detail, a break).
    NotShown,
    /// Axis lines and centre marks are only drawn; their points can be
    /// clicked.
    OnlyDrawn,
    /// It comes from no edge of the 3D, so nothing can refer to it.
    NoModelEdge,
    /// Other edges lie over all of it.
    Covered,
}

impl NoPlace {
    /// The key of the reason in words.
    pub fn key(self) -> &'static str {
        match self {
            NoPlace::Unknown => "refuse_view_part_unknown",
            NoPlace::NoSuchPoint => "refuse_view_part_no_point",
            NoPlace::NotShown => "refuse_view_part_not_shown",
            NoPlace::OnlyDrawn => "refuse_view_part_only_drawn",
            NoPlace::NoModelEdge => "refuse_view_part_no_edge",
            NoPlace::Covered => "refuse_view_part_covered",
        }
    }
}

/// Where along an edge a click is tried, the middle first.
const TRIED: [f64; 11] = [
    0.5, 0.25, 0.75, 0.375, 0.625, 0.125, 0.875, 0.45, 0.55, 0.3, 0.7,
];

fn v2(p: [f64; 2]) -> DVec2 {
    DVec2::from_array(p)
}

/// The point of `prim` at `t` of its length, 0 to 1.
fn along(prim: &CachedPrim, t: f64) -> Option<DVec2> {
    let on_circle = |center: [f64; 2], radius: f64, angle: f64| {
        Some(v2(center) + DVec2::from_angle(angle) * radius)
    };
    match prim {
        CachedPrim::Line { a, b } => Some(v2(*a).lerp(v2(*b), t)),
        CachedPrim::Circle { center, radius } => on_circle(*center, *radius, t * TAU),
        CachedPrim::Arc {
            center,
            radius,
            start,
            end,
        } => on_circle(*center, *radius, start + t * (end - start).rem_euclid(TAU)),
        CachedPrim::Polyline { points, .. } => {
            let step = |w: &[[f64; 2]]| v2(w[0]).distance(v2(w[1]));
            let mut left = t * points.windows(2).map(step).sum::<f64>();
            for w in points.windows(2) {
                let long = step(w);
                if long > 0.0 && left <= long {
                    return Some(v2(w[0]).lerp(v2(w[1]), left / long));
                }
                left -= long;
            }
            points.last().map(|p| v2(*p))
        }
    }
}

/// Point `which` of `prim`, when it has one.
pub fn point_of(prim: &CachedPrim, which: RefPoint) -> Option<DVec2> {
    let round = matches!(prim, CachedPrim::Circle { .. });
    match (which, prim) {
        (RefPoint::Center, CachedPrim::Circle { center, .. } | CachedPrim::Arc { center, .. }) => {
            Some(v2(*center))
        }
        (RefPoint::Center, _) => None,
        (RefPoint::Left | RefPoint::Right | RefPoint::Bottom | RefPoint::Top, _) => {
            crate::drawing_corner::side_of(prim, which)
        }
        _ if round => None,
        (RefPoint::Start, _) => along(prim, 0.0),
        (RefPoint::End, _) => along(prim, 1.0),
        (RefPoint::Mid, _) => along(prim, 0.5),
    }
}

/// Does `q` of the plane of `v` lie within the vertex tolerance of an end or
/// a centre of an edge a tool can refer to?
fn near_vertex(v: &View, q: DVec2) -> bool {
    let tol = VERTEX_TOLERANCE / v.scale;
    let edges = v
        .cache
        .edges
        .iter()
        .filter(|e| e.source.is_some() && !matches!(e.prim, CachedPrim::Polyline { .. }));
    let of = [RefPoint::Start, RefPoint::End, RefPoint::Center];
    edges
        .flat_map(|e| of.into_iter().filter_map(|k| point_of(&e.prim, k)))
        .any(|p| p.distance(q) <= tol)
}

impl View {
    /// The edge or thread line of that name.
    pub fn part_edge(&self, name: PartName) -> Option<&CachedEdge> {
        match name.kind {
            PartKind::Edge => self.cache.edges.get(name.index),
            PartKind::Thread => self.cache.threads.get(name.index),
            PartKind::Axis => None,
        }
    }

    /// The axis line or centre mark of that name.
    pub fn part_mark(&self, name: PartName) -> Option<&CachedMark> {
        let marks = self.cache.marks.get(name.index);
        marks.filter(|_| name.kind == PartKind::Axis)
    }

    /// The part, or the point of it, that `r` refers to: of an edge drawn in
    /// pieces the one just as it was taken, else the first.
    pub fn part_of(&self, r: &GeomRef) -> Option<PartName> {
        let alike = |e: &CachedEdge| {
            e.source == Some(r.edge)
                && std::mem::discriminant(&e.prim) == std::mem::discriminant(&r.last)
        };
        let of = |kind: PartKind, edges: &[CachedEdge]| {
            let same = edges.iter().position(|e| alike(e) && e.prim == r.last);
            let index = same.or_else(|| edges.iter().position(alike))?;
            Some(PartName {
                kind,
                index,
                point: r.point,
            })
        };
        of(PartKind::Edge, &self.cache.edges).or_else(|| of(PartKind::Thread, &self.cache.threads))
    }

    /// The point `name` means, in the plane of the view.
    fn part_point(&self, name: PartName, which: RefPoint) -> Result<DVec2, NoPlace> {
        if let Some(m) = self.part_mark(name) {
            let line = m.lines.first();
            return match which {
                RefPoint::Center | RefPoint::Mid => Some(v2(m.center)),
                _ => line.and_then(|l| point_of(l, which)),
            }
            .ok_or(NoPlace::NoSuchPoint);
        }
        let e = self.part_edge(name).ok_or(NoPlace::Unknown)?;
        point_of(&e.prim, which).ok_or(NoPlace::NoSuchPoint)
    }
}

/// Where a click on `sheet` picks part `name` of its view `v`, or where the
/// point it names lies.
pub fn place_of(sheet: &DrawingSheet, v: &View, name: PartName) -> Result<Place, NoPlace> {
    let shown = |q: DVec2| v.shows(q, PICK_TOLERANCE / v.scale);
    if let Some(which) = name.point {
        let q = v.part_point(name, which)?;
        return shown(q)
            .then(|| Place {
                at: v.to_sheet(q),
                near_vertex: false,
            })
            .ok_or(NoPlace::NotShown);
    }
    if v.part_mark(name).is_some() {
        return Err(NoPlace::OnlyDrawn);
    }
    let e = v.part_edge(name).ok_or(NoPlace::Unknown)?;
    let source = e.source.ok_or(NoPlace::NoModelEdge)?;
    let pick: Picker = match (name.kind, &e.prim) {
        (PartKind::Thread, _) => thread_line,
        (_, CachedPrim::Polyline { .. }) => pick_any_edge,
        _ => pick_edge,
    };
    let tried = TRIED.iter().filter_map(|t| along(&e.prim, *t));
    let tried: Vec<DVec2> = tried.filter(|q| shown(*q)).collect();
    if tried.is_empty() {
        return Err(NoPlace::NotShown);
    }
    let mut near = None;
    for q in tried {
        let at = v.to_sheet(q);
        let picks = edge_at(sheet, at, None, pick).is_some_and(|(view, r, _)| {
            view == v.id
                && r.edge == source
                && std::mem::discriminant(&r.last) == std::mem::discriminant(&e.prim)
        });
        if !picks {
            continue;
        }
        let near_vertex = near_vertex(v, q);
        if !near_vertex {
            return Ok(Place { at, near_vertex });
        }
        near.get_or_insert(Place { at, near_vertex });
    }
    near.ok_or(NoPlace::Covered)
}

#[cfg(test)]
#[path = "view_parts_tests.rs"]
mod tests;
