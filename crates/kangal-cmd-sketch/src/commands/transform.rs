// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mirror, Symmetry, Translate, Rotate, Scale and Offset (the Operation
//! group): dialogs that work on the elements in their selection box.
//!
//! Each opens at once with its boxes; what is selected when it starts, and what
//! is clicked afterwards, fills them (the first box that is still empty takes
//! the next pick; click a box to make it the active one). Values come from
//! fields or from points clicked in the view. OK does the work as one undo
//! step; a dialog never fails for an empty selection, only refuses OK.
//!
//! Offset also takes edges of the solid (Offset of 3D elements): a
//! picked edge is projected onto the sketch plane and offset like a sketch
//! element, with the same propagation (along the edges of the solid that lie
//! in the sketch plane). OK adds the projection as a construction element
//! linked to the edge, as Project 3D Elements does, so the copy follows the
//! solid; an edge already projected into the sketch is used as it is.
//!
//! Copies (Mirror, Offset, and the others in Duplicate mode) are new
//! elements. Mirror ties every point of a copy to its original with a
//! symmetry constraint; Offset ties each chain of copies to its originals
//! with one offset constraint (one distance for all). The other copies bring the constraints that hold between the
//! copied elements. Moved elements (Symmetry, and the others without
//! Duplicate) keep the constraints that hold among themselves and lose those
//! that tie them to what stays behind.
//!
//! The constraint options: Translate has Keep internal constraints (on by
//! default) and Keep external constraints (off); Rotate and Scale have
//! Constraint conservation (off), which keeps the external ones. A kept
//! external dimension is measured again on the moved geometry (its value
//! changes, the tie stays); a kept external geometric constraint stays only
//! while it is still met. Copies get the external ties of their originals the
//! same way.

use super::modify::{curve_of, derived_role, ElementBox};
mod constraints;
mod end_caps;
mod offset_free;
mod round_corners;

pub(super) use constraints::copy_constraints;
use constraints::{holds, inside, refreshed, satisfied};

use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::constrain::on_current_branch;
use crate::doc::Reference;
use crate::geom2;
use crate::naming::SubName;
use crate::projection;
use crate::sketch::{
    ConstraintId, ConstraintKind, ElementId, ElementRole, Geom, LinkKind, OffsetJoint, OffsetLink,
    Part, Ref, Sketch, SketchEntity,
};
use glam::DVec2;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Mirror,
    Symmetry,
    Translate,
    Rotate,
    Scale,
    Offset,
}

/// A point transformation.
type PointMap = Box<dyn Fn(DVec2) -> DVec2>;

const ELEMENTS: &str = "f_elements";
const COUNT: &str = "f_count";
const AXIS: &str = "f_axis";
const CENTER: &str = "f_center";
const CX: &str = "f_cx";
const CY: &str = "f_cy";
const LENGTH: &str = "f_length";
const DISTANCE: &str = "f_distance";
const ANGLE: &str = "f_angle";
const FACTOR: &str = "f_factor";
const DUPLICATE: &str = "f_duplicate";
const INSTANCES: &str = "f_instances";
const REVERSED: &str = "f_reversed";
const PROPAGATION: &str = "f_propagation";
const BOTH_SIDES: &str = "f_both_sides";
const CAPS: &str = "f_offset_caps";
const ROUND: &str = "f_offset_round";
const KEEP_INTERNAL: &str = "f_keep_internal";
const KEEP_EXTERNAL: &str = "f_keep_external";
const CONSERVATION: &str = "f_conservation";

/// How far Offset follows the elements connected to the picked one (the
/// propagation): not at all, along tangent-continuous ones only, or along any
/// that share an end point. The options of the `PROPAGATION` row.
const PROPAGATIONS: [&str; 3] = [
    "offset_no_propagation",
    "offset_tangent_propagation",
    "offset_point_propagation",
];

/// The offset of one picked element or chain: new curves, one per element in
/// travel order, each in the orientation of its original.
#[derive(Clone)]
struct Offset {
    /// The elements offset, in travel order, and whether each is travelled
    /// from its end to its start.
    ids: Vec<ElementId>,
    reversed: Vec<bool>,
    /// How each copy meets the next one (the first after the last when the
    /// chain is closed).
    joints: Vec<OffsetJoint>,
    /// The side of each copy, as `OffsetLink::side` records it.
    sides: Vec<i8>,
    curves: Vec<SketchEntity>,
    /// The corner after each copy that an arc goes around; empty: none.
    round: Vec<Option<DVec2>>,
    /// How far, always positive.
    distance: f64,
}

/// Ids from here up stand for edges of the solid in the Offset dialog
/// (`SolidEdge`); a sketch never numbers its elements this high.
const SOLID_EDGE_IDS: u32 = 1 << 31;

fn is_solid_edge(id: ElementId) -> bool {
    id.0 >= SOLID_EDGE_IDS
}

/// Offset: an edge of the solid, projected onto the sketch plane. It is an
/// element of the dialog only (an id from `SOLID_EDGE_IDS`) until OK adds
/// the projection to the sketch.
struct SolidEdge {
    id: ElementId,
    source: Reference,
    /// Its projection (the stored curve when the sketch already has one).
    curve: SketchEntity,
    /// The sketch's element that already projects this edge, if any.
    existing: Option<ElementId>,
    /// The item clicked, and what the box shows for it, once picked.
    item: Option<(SelItem, Option<Pick>)>,
}

/// The elements one offset goes along, before a side or distance is known:
/// a circle on its own, or a chain of lines and arcs in travel order.
struct Run {
    ids: Vec<ElementId>,
    /// Each curve and whether it is travelled from its end to its start.
    links: Vec<(SketchEntity, bool)>,
    closed: bool,
}

pub struct Transform {
    kind: Kind,
    sketch: Option<crate::doc::FeatureId>,
    elems: ElementBox,
    /// The element curves as they were when picked (for the preview).
    curves: Vec<(ElementId, SketchEntity)>,
    axis: Option<Ref>,
    /// Origin and unit direction of the mirror line.
    axis_line: Option<(DVec2, DVec2)>,
    center: Option<Ref>,
    centre: DVec2,
    length: f64,
    /// The user typed the length or distance: a click does not replace it.
    length_typed: bool,
    angle: f64,
    factor: f64,
    duplicate: bool,
    instances: f64,
    reversed: bool,
    /// Offset: index into `PROPAGATIONS`.
    propagation: usize,
    /// Offset: both sides of the elements.
    both_sides: bool,
    /// Offset to both sides: index into `end_caps::CAPS`.
    caps: usize,
    /// Offset: outer corners get an arc instead of being drawn out.
    round: bool,
    /// Translate: Keep internal constraints.
    keep_internal: bool,
    /// Translate: Keep external constraints; Rotate and Scale: Constraint
    /// conservation.
    keep_external: bool,
    /// Offset: every element of the sketch (for propagation), as it was when
    /// the dialog opened or the last pick was made.
    all: Vec<(ElementId, SketchEntity, ElementRole)>,
    /// Offset: the edges of the solid picked, and those in the sketch plane
    /// that propagation can follow (gathered at the first edge picked).
    solid_edges: Vec<SolidEdge>,
    solid_edges_gathered: bool,
    /// Offset: why the last edge clicked was not taken.
    refused: Option<&'static str>,
    /// The box the next pick fills, when the user chose one.
    active: Option<usize>,
    /// Translate: the point clicked first. Rotate and Scale: the reference
    /// point.
    base: Option<DVec2>,
    /// Rotate and Scale: the centre was given (clicked, picked or typed); the next
    /// clicks are the reference point and the angle or value point.
    centre_given: bool,
    /// Selected items `begin` took into the boxes; the session offers them to
    /// `pick` once more, and those offers are ignored.
    preloaded: usize,
    cursor: DVec2,
}

impl Transform {
    pub fn new(kind: Kind) -> Self {
        Transform {
            kind,
            sketch: None,
            elems: ElementBox::default(),
            curves: Vec::new(),
            axis: None,
            axis_line: None,
            center: None,
            centre: DVec2::ZERO,
            length: 10.0,
            length_typed: false,
            angle: 0.0,
            factor: 2.0,
            // Duplicate mode is on by default for Translate and Rotate.
            duplicate: matches!(kind, Kind::Translate | Kind::Rotate),
            instances: 1.0,
            reversed: false,
            propagation: 0,
            both_sides: false,
            caps: 0,
            round: false,
            keep_internal: true,
            keep_external: false,
            all: Vec::new(),
            solid_edges: Vec::new(),
            solid_edges_gathered: false,
            refused: None,
            active: None,
            base: None,
            centre_given: false,
            preloaded: 0,
            cursor: DVec2::ZERO,
        }
    }

    /// The selection boxes of the dialog, in order.
    fn slots(&self) -> &'static [&'static str] {
        match self.kind {
            Kind::Mirror | Kind::Symmetry => &[ELEMENTS, AXIS],
            Kind::Rotate | Kind::Scale => &[ELEMENTS, CENTER],
            Kind::Translate | Kind::Offset => &[ELEMENTS],
        }
    }

    fn filled(&self, slot: &str) -> bool {
        match slot {
            ELEMENTS => !self.elems.ids.is_empty(),
            AXIS => self.axis.is_some(),
            CENTER => self.center.is_some(),
            _ => false,
        }
    }

    /// The box the next pick fills: the one the user chose, or the first that
    /// is still empty (the last when all are full).
    fn current(&self) -> usize {
        let slots = self.slots();
        self.active.unwrap_or_else(|| {
            slots
                .iter()
                .position(|s| !self.filled(s))
                .unwrap_or(slots.len() - 1)
        })
    }

    fn count(&self) -> usize {
        // Scale has no Instance(s) : one copy. Offset has them.
        if self.kind == Kind::Offset
            || self.duplicate && matches!(self.kind, Kind::Translate | Kind::Rotate)
        {
            self.instances.round().clamp(1.0, 500.0) as usize
        } else {
            1
        }
    }

    /// The map of instance `k` (1-based) and whether it reverses turning.
    fn map(&self, k: usize) -> Option<(PointMap, bool)> {
        let k = k as f64;
        match self.kind {
            Kind::Mirror | Kind::Symmetry => {
                let (o, d) = self.axis_line?;
                Some((Box::new(move |p| geom2::reflect(p, o, d)), true))
            }
            Kind::Translate => {
                let d = DVec2::from_angle(self.angle) * self.length * k;
                Some((Box::new(move |p| p + d), false))
            }
            Kind::Rotate => {
                let (c, a) = (self.centre, self.angle * k);
                Some((
                    Box::new(move |p| c + DVec2::from_angle(a).rotate(p - c)),
                    false,
                ))
            }
            Kind::Scale => {
                let (c, f) = (self.centre, self.factor.powf(k));
                Some((Box::new(move |p| c + (p - c) * f), false))
            }
            Kind::Offset => None,
        }
    }

    /// The chains the offset goes along. Without propagation the picked
    /// elements that share end points make one chain (a
    /// selected chain is offset as one); with it, the chain grows from each picked
    /// element through the sketch's elements of the same kind, along tangent
    /// joints only or along any shared point.
    fn runs(&self) -> Vec<Run> {
        let role_of = |id: ElementId| self.all.iter().find(|e| e.0 == id).map(|e| e.2);
        let mut out = Vec::new();
        let mut used: Vec<ElementId> = Vec::new();
        for (id, curve) in &self.curves {
            if used.contains(id) {
                continue;
            }
            if matches!(curve, SketchEntity::Circle { .. }) {
                // A circle is closed on its own: nothing to propagate to.
                used.push(*id);
                out.push(Run {
                    ids: vec![*id],
                    links: vec![((curve).clone(), false)],
                    closed: false,
                });
                continue;
            }
            // The elements that can be followed: the same kind of element
            // (an edge of the solid: other edges of the solid).
            let role = role_of(*id);
            let solid = is_solid_edge(*id);
            let same = |e: ElementId| {
                e == *id || (is_solid_edge(e) == solid && (solid || role_of(e) == role))
            };
            let pool: Vec<(ElementId, SketchEntity)> = if self.propagation == 0 {
                self.curves
                    .iter()
                    .filter(|e| !used.contains(&e.0) && same(e.0))
                    .cloned()
                    .collect()
            } else if solid {
                self.solid_edges
                    .iter()
                    .map(|e| (e.id, e.curve.clone()))
                    .collect()
            } else {
                self.all
                    .iter()
                    .filter(|e| same(e.0))
                    .map(|e| (e.0, e.1.clone()))
                    .collect()
            };
            let curves: Vec<SketchEntity> = pool.iter().map(|e| e.1.clone()).collect();
            let Some(start) = pool.iter().position(|e| e.0 == *id) else {
                continue;
            };
            let chain = geom2::chain_from(&curves, start, self.propagation == 1);
            let ids: Vec<ElementId> = chain.order.iter().map(|&(i, _)| pool[i].0).collect();
            used.extend(&ids);
            out.push(Run {
                ids,
                links: chain
                    .order
                    .iter()
                    .map(|&(i, rev)| (curves[i].clone(), rev))
                    .collect(),
                closed: chain.closed,
            });
        }
        out
    }

    /// Is the cursor on the left of the run's travel, judged at the element
    /// of the run nearest to it? (For a circle: outside it.) Reverse flips it.
    fn cursor_left(&self, run: &Run) -> bool {
        let near = run.links.iter().min_by(|a, b| {
            geom2::distance(&a.0, self.cursor).total_cmp(&geom2::distance(&b.0, self.cursor))
        });
        let natural = match near {
            Some(&(SketchEntity::Line { a, b }, rev)) => {
                let (s, e) = if rev { (b, a) } else { (a, b) };
                (e - s).perp_dot(self.cursor - s) >= 0.0
            }
            Some(&(SketchEntity::Arc { center, start, .. }, rev)) => {
                // Counter-clockwise travel has the centre on its left.
                let inside = center.distance(self.cursor) < start.distance(center);
                inside != rev
            }
            Some(&(SketchEntity::Circle { center, radius }, _)) => {
                center.distance(self.cursor) >= radius
            }
            Some(&(ref curve, rev)) => offset_free::left_of(curve, rev, self.cursor),
            None => true,
        };
        natural != self.reversed
    }

    /// The offsets of the picked elements, and of the chains they lead to,
    /// all to the side the cursor or the reverse flag chooses (both sides
    /// when asked). Without propagation an element or chain that cannot be
    /// offset is left out; with it, a chain that cannot be offset refuses the
    /// whole operation.
    fn plan(&self) -> Result<Vec<Offset>, &'static str> {
        self.plan_at(self.length)
    }

    /// The offsets at distance `len`; instance `k` of Offset Instance(s) lies
    /// at `k` times the distance.
    fn plan_at(&self, len: f64) -> Result<Vec<Offset>, &'static str> {
        let mut out: Vec<Offset> = Vec::new();
        // Why something was left out, said when nothing is left.
        let mut refused = None;
        for run in self.runs() {
            let first_left = self.cursor_left(&run);
            if let [(ref curve @ SketchEntity::Circle { .. }, _)] = run.links[..] {
                let sides: &[bool] = if self.both_sides {
                    &[first_left, !first_left]
                } else {
                    &[first_left]
                };
                for &outside in sides {
                    if let Some(new) = geom2::offset_curve(curve, len, outside) {
                        out.push(Offset {
                            ids: run.ids.clone(),
                            reversed: vec![false],
                            joints: vec![OffsetJoint::Open],
                            sides: vec![if outside { 1 } else { -1 }],
                            curves: vec![new],
                            round: Vec::new(),
                            distance: len,
                        });
                    }
                }
                continue;
            }
            if let [(ref curve, _)] = run.links[..] {
                if curve.is_closed_curve() {
                    let sides: &[bool] = if self.both_sides {
                        &[first_left, !first_left]
                    } else {
                        &[first_left]
                    };
                    for &outside in sides {
                        match offset_free::closed(&run.ids, curve, len, outside) {
                            Ok(offset) => out.push(offset),
                            Err(e) => refused = Some(e),
                        }
                    }
                    continue;
                }
            }
            // Positive distances run to the left of the travel.
            let first = if first_left { len } else { -len };
            let ds: &[f64] = if self.both_sides {
                &[first, -first]
            } else {
                &[first]
            };
            let links = &run.links;
            let n = links.len();
            let joints: Vec<OffsetJoint> = (0..n)
                .map(|k| {
                    let (a, b) = (&links[k], &links[(k + 1) % n]);
                    if n < 2 || !(run.closed || k + 1 < n) {
                        OffsetJoint::Open
                    } else if geom2::is_smooth(&a.0, a.1, &b.0, b.1) {
                        OffsetJoint::Smooth
                    } else {
                        OffsetJoint::Corner
                    }
                })
                .collect();
            for &d in ds {
                // Left of the travel is left of a line's own direction unless
                // travelled backwards; for an arc it is inside unless so.
                let sides = links
                    .iter()
                    .map(|(c, rev)| {
                        let left = (d > 0.0) != *rev;
                        // A line or free curve: its left or right. A
                        // circle: outside or inside.
                        let round =
                            matches!(c, SketchEntity::Arc { .. } | SketchEntity::Circle { .. });
                        if left != round {
                            1
                        } else {
                            -1
                        }
                    })
                    .collect();
                match geom2::offset_chain_rounded(links, run.closed, d, self.round) {
                    Ok((curves, round)) => out.push(Offset {
                        ids: run.ids.clone(),
                        reversed: links.iter().map(|l| l.1).collect(),
                        // Beside an arc a copy ends square to its original.
                        joints: (joints.iter().zip(&round))
                            .map(|(j, r)| r.map_or(*j, |_| OffsetJoint::Open))
                            .collect(),
                        sides,
                        curves,
                        round,
                        distance: len,
                    }),
                    Err(e) => {
                        let key = match e {
                            geom2::ChainError::Free(key) => key,
                            _ => "err_offset_chain",
                        };
                        if self.propagation != 0 {
                            return Err(key);
                        }
                        refused = Some(key);
                    }
                }
            }
        }
        match refused {
            Some(key) if out.is_empty() => Err(key),
            _ => Ok(out),
        }
    }

    /// Remembers the sketch's elements for propagation.
    fn snapshot(&mut self, cx: &Cx) {
        self.all = cx
            .active_sketch
            .and_then(|id| cx.doc.sketch(id))
            .map(|s| {
                s.elements
                    .iter()
                    .map(|e| (e.id, e.curve.clone(), e.role))
                    .collect()
            })
            .unwrap_or_default();
    }

    /// The curves of the elements in the box, as they are now (an edge of
    /// the solid: its projection).
    fn take_curves(&mut self, cx: &Cx) {
        self.curves = self
            .elems
            .ids
            .iter()
            .filter_map(|id| {
                let curve = if is_solid_edge(*id) {
                    self.solid_edges
                        .iter()
                        .find(|e| e.id == *id)
                        .map(|e| e.curve.clone())
                } else {
                    curve_of(cx, *id)
                };
                curve.map(|c| (*id, c))
            })
            .collect();
    }

    /// Offset: a clicked edge of the solid enters the box (or leaves it when
    /// it is there). The first one gathers the edges lying in the sketch
    /// plane, which propagation follows. An edge that gives no curve here
    /// (a tilted circle) is not taken.
    fn pick_solid_edge(&mut self, cx: &Cx, item: &SelItem) {
        let Some(sketch) = cx.active_sketch else {
            return;
        };
        let Some(source) = crate::transformation::reference_of(item) else {
            return;
        };
        let existing = |source: &Reference| {
            let s = cx.doc.sketch(sketch)?;
            let link = s
                .links
                .iter()
                .find(|l| l.kind == LinkKind::Projection && l.source == *source)?;
            let e = s.element(link.element)?;
            Some((e.id, e.curve.clone()))
        };
        if !self.solid_edges_gathered {
            self.solid_edges_gathered = true;
            for (curve, source) in projection::snap_candidates(&cx.doc, &cx.build, sketch).edges {
                self.add_solid_edge(source, curve, &existing);
            }
        }
        self.refused = None;
        let i = match self.solid_edges.iter().position(|e| e.source == source) {
            Some(i) => i,
            None => {
                match projection::make(&cx.doc, &cx.build, sketch, LinkKind::Projection, &source) {
                    Ok(
                        curve @ (SketchEntity::Line { .. }
                        | SketchEntity::Arc { .. }
                        | SketchEntity::Circle { .. }
                        | SketchEntity::Spline { .. }
                        | SketchEntity::Ellipse { .. }),
                    ) => self.add_solid_edge(source, curve, &existing),
                    // The reason the edge was not taken is the prompt.
                    Ok(SketchEntity::Point { .. }) => {
                        self.refused = Some("err_offset_edge");
                        return;
                    }
                    Err(e) => {
                        self.refused = Some(e);
                        return;
                    }
                }
            }
        };
        let edge = &mut self.solid_edges[i];
        match self.elems.ids.iter().position(|e| *e == edge.id) {
            Some(k) => {
                self.elems.ids.remove(k);
                edge.item = None;
            }
            None => {
                self.elems.ids.push(edge.id);
                edge.item = Some((item.clone(), crate::measure::pick_of(cx, item)));
            }
        }
    }

    fn add_solid_edge(
        &mut self,
        source: Reference,
        curve: SketchEntity,
        existing: &dyn Fn(&Reference) -> Option<(ElementId, SketchEntity)>,
    ) -> usize {
        let id = ElementId(SOLID_EDGE_IDS + self.solid_edges.len() as u32);
        let (existing, curve) = match existing(&source) {
            Some((e, stored)) => (Some(e), stored),
            None => (None, curve),
        };
        self.solid_edges.push(SolidEdge {
            id,
            source,
            curve,
            existing,
            item: None,
        });
        self.solid_edges.len() - 1
    }

    /// The new curves a full run would make: (original, curve) per instance.
    /// The kind of caps in use: only copies on both sides have them.
    fn caps(&self) -> usize {
        if self.both_sides {
            self.caps
        } else {
            0
        }
    }

    fn preview_curves(&self) -> Vec<SketchEntity> {
        if self.kind == Kind::Offset {
            return (1..=self.count())
                .flat_map(|k| self.plan_at(self.length * k as f64).unwrap_or_default())
                .flat_map(|o| {
                    let arcs = round_corners::curves(&o);
                    o.curves.into_iter().chain(arcs)
                })
                .chain((1..=self.count()).flat_map(|k| {
                    let plan = self.plan_at(self.length * k as f64).unwrap_or_default();
                    end_caps::curves(&plan, self.caps())
                }))
                .collect();
        }
        let mut out = Vec::new();
        for k in 1..=self.count() {
            let Some((f, flips)) = self.map(k) else {
                return Vec::new();
            };
            for (_, c) in &self.curves {
                out.push(geom2::map_curve(c, &f, flips));
            }
        }
        out
    }

    fn take_point(&mut self, p: DVec2) {
        match self.kind {
            Kind::Translate => match self.base.take() {
                None => self.base = Some(p),
                Some(from) => {
                    let d = p - from;
                    if d.length() > geom2::EPS {
                        self.length = d.length();
                        self.angle = d.to_angle();
                    }
                }
            },
            // Rotate: the centre, a reference point, then the angle
            // point; the angle is the turn from the reference to it about the
            // centre. A further click starts a new centre. Scale likewise: the
            // factor is how much farther from the centre the last point is
            // than the reference.
            Kind::Rotate | Kind::Scale if self.centre_given => match self.base.take() {
                Some(reference) => {
                    let (a, b) = (reference - self.centre, p - self.centre);
                    if a.length() <= geom2::EPS || b.length() <= geom2::EPS {
                        // On the centre: neither says anything.
                    } else if self.kind == Kind::Scale {
                        self.factor = b.length() / a.length();
                    } else {
                        self.angle = a.perp_dot(b).atan2(a.dot(b));
                    }
                    self.centre_given = false;
                }
                None if p.distance(self.centre) > geom2::EPS => self.base = Some(p),
                None => {}
            },
            Kind::Rotate | Kind::Scale => {
                self.centre = p;
                self.center = None;
                self.centre_given = true;
                self.base = None;
            }
            Kind::Offset => {
                self.cursor = p;
                // How far: from the nearest element the offset goes along.
                let nearest = self
                    .runs()
                    .iter()
                    .flat_map(|r| r.links.iter().map(|l| geom2::distance(&l.0, p)))
                    .min_by(f64::total_cmp);
                if let Some(d) = nearest {
                    if d > geom2::EPS && !self.length_typed {
                        self.length = d;
                    }
                    // The clicked side is the natural one.
                    self.reversed = false;
                }
            }
            Kind::Mirror | Kind::Symmetry => {}
        }
    }

    fn set_center(&mut self, cx: &Cx, at: Ref) {
        if let Some(p) = self
            .sketch
            .and_then(|s| cx.doc.sketch(s))
            .and_then(|s| s.point(&at))
        {
            self.center = Some(at);
            self.centre = p;
            self.centre_given = true;
            self.base = None;
        }
    }

    fn set_axis(&mut self, cx: &Cx, at: Ref) {
        let line = match at.geom {
            Geom::HAxis => Some((DVec2::ZERO, DVec2::X)),
            Geom::VAxis => Some((DVec2::ZERO, DVec2::Y)),
            Geom::Element(id) if at.part == Part::Curve => match curve_of(cx, id) {
                Some(SketchEntity::Line { a, b }) => (b - a).try_normalize().map(|d| (a, d)),
                _ => None,
            },
            _ => None,
        };
        if line.is_some() {
            self.axis = Some(at);
            self.axis_line = line;
        }
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self.elems.ids.is_empty() {
            return Err("err_modify_elements");
        }
        match self.kind {
            Kind::Mirror | Kind::Symmetry if self.axis.is_none() => Err("err_modify_axis"),
            Kind::Translate if self.length <= geom2::EPS => Err("err_modify_value"),
            Kind::Rotate if self.angle.abs() <= 1.0e-12 => Err("err_modify_value"),
            Kind::Scale if !(self.factor > 0.0 && self.factor.is_finite()) => {
                Err("err_modify_value")
            }
            Kind::Offset if self.length <= geom2::EPS => Err("err_modify_value"),
            Kind::Offset => match self.plan() {
                Ok(plan) if plan.is_empty() => Err("err_modify_value"),
                Ok(_) => Ok(()),
                Err(e) => Err(e),
            },
            _ => Ok(()),
        }
    }
}

impl Command for Transform {
    /// The elements box is shown as the selection: Cancel takes it back.
    fn holds_pick(&self) -> bool {
        !self.elems.ids.is_empty()
    }

    fn id(&self) -> &'static str {
        match self.kind {
            Kind::Mirror => "mirror",
            Kind::Symmetry => "symmetry",
            Kind::Translate => "translate",
            Kind::Rotate => "rotate",
            Kind::Scale => "scale",
            Kind::Offset => "offset",
        }
    }

    fn prompt(&self) -> &'static str {
        if let Some(refused) = self.refused {
            return refused;
        }
        match (self.kind, self.elems.ids.is_empty()) {
            (Kind::Offset, true) => "prompt_offset_elements",
            (_, true) => "prompt_modify_elements",
            (Kind::Mirror | Kind::Symmetry, false) if self.axis.is_none() => "prompt_mirror_axis",
            (Kind::Translate, false) => "prompt_translate",
            (Kind::Rotate, false) if self.centre_given && self.base.is_some() => {
                "prompt_rotate_angle"
            }
            (Kind::Rotate, false) if self.centre_given => "prompt_rotate_reference",
            (Kind::Scale, false) if self.centre_given && self.base.is_some() => {
                "prompt_scale_point"
            }
            (Kind::Scale, false) if self.centre_given => "prompt_scale_from",
            (Kind::Rotate | Kind::Scale, false) if self.center.is_none() => "prompt_center",
            (Kind::Offset, false) => "prompt_offset",
            _ => "prompt_modify_ok",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(if self.kind == Kind::Offset {
                SelFilter::SketchGeometryOrEdge
            } else {
                SelFilter::SketchGeometry
            }),
            point: matches!(
                self.kind,
                Kind::Translate | Kind::Rotate | Kind::Scale | Kind::Offset
            ),
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.sketch = cx.active_sketch;
        self.snapshot(cx);
        // Selection -> command: the selected elements fill the first box, a
        // selected point or line the next. The session offers the same items
        // again; `pick` skips those.
        for item in cx.selection.clone() {
            match &item {
                SelItem::Element { id, sketch } if Some(*sketch) == self.sketch => {
                    self.preloaded += 1;
                    if self.elems.ids.contains(id) {
                        continue;
                    }
                    self.elems.pick(&item);
                }
                SelItem::Point { at, sketch } if Some(*sketch) == self.sketch => {
                    self.preloaded += 1;
                    match self.kind {
                        Kind::Mirror | Kind::Symmetry if at.geom != Geom::Origin => {
                            self.set_axis(cx, *at)
                        }
                        Kind::Rotate | Kind::Scale => self.set_center(cx, *at),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        self.take_curves(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let current = self.current();
        let mut out = Vec::new();
        for (i, &slot) in self.slots().iter().enumerate() {
            let field = match slot {
                ELEMENTS => {
                    let mut field = self.elems.slot(ELEMENTS, current == i);
                    // An edge of the solid shows as itself.
                    if let (Some(first), FieldValue::Slot { filled, .. }) =
                        (self.elems.ids.first(), &mut field.value)
                    {
                        if is_solid_edge(*first) {
                            *filled = self
                                .solid_edges
                                .iter()
                                .find(|e| e.id == *first)
                                .and_then(|e| e.item.as_ref().and_then(|i| i.1));
                        }
                    }
                    field
                }
                AXIS => Field {
                    key: AXIS,
                    value: FieldValue::Slot {
                        filled: self.axis.map(Pick::Sketch),
                        active: current == i,
                    },
                },
                _ => Field {
                    key: CENTER,
                    value: FieldValue::Slot {
                        filled: self.center.map(Pick::Sketch),
                        active: current == i,
                    },
                },
            };
            out.push(field);
        }
        out.push(self.elems.count(COUNT));
        let length = |key, v| Field {
            key,
            value: FieldValue::Length(v),
        };
        match self.kind {
            Kind::Translate => {
                out.push(length(LENGTH, self.length));
                out.push(Field {
                    key: ANGLE,
                    value: FieldValue::Angle(self.angle),
                });
            }
            Kind::Rotate => {
                out.push(length(CX, self.centre.x));
                out.push(length(CY, self.centre.y));
                out.push(Field {
                    key: ANGLE,
                    value: FieldValue::Angle(self.angle),
                });
            }
            Kind::Scale => {
                out.push(length(CX, self.centre.x));
                out.push(length(CY, self.centre.y));
                out.push(Field {
                    key: FACTOR,
                    value: FieldValue::Number(self.factor),
                });
            }
            Kind::Offset => {
                out.push(length(DISTANCE, self.length));
                out.push(Field {
                    key: REVERSED,
                    value: FieldValue::Bool(self.reversed),
                });
                out.push(Field {
                    key: PROPAGATION,
                    value: FieldValue::Choice {
                        options: &PROPAGATIONS,
                        selected: self.propagation,
                    },
                });
                out.push(Field {
                    key: ROUND,
                    value: FieldValue::Bool(self.round),
                });
                out.push(Field {
                    key: BOTH_SIDES,
                    value: FieldValue::Bool(self.both_sides),
                });
                if self.both_sides {
                    out.push(Field {
                        key: CAPS,
                        value: FieldValue::Choice {
                            options: &end_caps::CAPS,
                            selected: self.caps,
                        },
                    });
                }
                out.push(Field {
                    key: INSTANCES,
                    value: FieldValue::Integer {
                        value: self.instances.round() as i64,
                        min: 1,
                        max: 500,
                    },
                });
            }
            Kind::Mirror | Kind::Symmetry => {}
        }
        if matches!(self.kind, Kind::Translate | Kind::Rotate | Kind::Scale) {
            out.push(Field {
                key: DUPLICATE,
                value: FieldValue::Bool(self.duplicate),
            });
        }
        match self.kind {
            Kind::Translate => {
                out.push(Field {
                    key: KEEP_INTERNAL,
                    value: FieldValue::Bool(self.keep_internal),
                });
                out.push(Field {
                    key: KEEP_EXTERNAL,
                    value: FieldValue::Bool(self.keep_external),
                });
            }
            Kind::Rotate | Kind::Scale => out.push(Field {
                key: CONSERVATION,
                value: FieldValue::Bool(self.keep_external),
            }),
            _ => {}
        }
        if matches!(self.kind, Kind::Translate | Kind::Rotate) {
            out.push(Field {
                key: INSTANCES,
                value: FieldValue::Integer {
                    value: self.instances.round() as i64,
                    min: 1,
                    max: 500,
                },
            });
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let Some(i) = self.slots().iter().position(|k| *k == key) {
            if let FieldValue::Slot { filled, .. } = value {
                self.active = Some(i);
                if filled.is_none() {
                    match key {
                        ELEMENTS => {
                            self.elems.ids.clear();
                            self.curves.clear();
                        }
                        AXIS => {
                            self.axis = None;
                            self.axis_line = None;
                        }
                        _ => self.center = None,
                    }
                }
            }
            return;
        }
        match (key, value) {
            (LENGTH | DISTANCE, FieldValue::Length(v)) if v.is_finite() => {
                self.length = v;
                self.length_typed = true;
            }
            (ANGLE, FieldValue::Angle(v)) if v.is_finite() => self.angle = v,
            (FACTOR, FieldValue::Number(v)) if v.is_finite() => self.factor = v,
            (INSTANCES, FieldValue::Integer { value, .. }) => self.instances = value as f64,
            (DUPLICATE, FieldValue::Bool(v)) => self.duplicate = v,
            (REVERSED, FieldValue::Bool(v)) => self.reversed = v,
            (BOTH_SIDES, FieldValue::Bool(v)) => self.both_sides = v,
            (ROUND, FieldValue::Bool(v)) => self.round = v,
            (CAPS, FieldValue::Choice { selected, .. }) if selected < end_caps::CAPS.len() => {
                self.caps = selected
            }
            (KEEP_INTERNAL, FieldValue::Bool(v)) => self.keep_internal = v,
            (KEEP_EXTERNAL | CONSERVATION, FieldValue::Bool(v)) => self.keep_external = v,
            (PROPAGATION, FieldValue::Choice { selected, .. }) if selected < PROPAGATIONS.len() => {
                self.propagation = selected
            }
            (CX, FieldValue::Length(v)) if v.is_finite() => {
                self.centre.x = v;
                self.center = None;
                self.centre_given = true;
            }
            (CY, FieldValue::Length(v)) if v.is_finite() => {
                self.centre.y = v;
                self.center = None;
                self.centre_given = true;
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.sketch = cx.active_sketch;
        if self.preloaded > 0 {
            self.preloaded -= 1;
            return Flow::Continue;
        }
        let slot = self.slots()[self.current()];
        match (slot, item) {
            (
                ELEMENTS,
                SelItem::Sub {
                    name: SubName::Edge(_),
                    ..
                },
            ) if self.kind == Kind::Offset => {
                self.pick_solid_edge(cx, item);
                self.snapshot(cx);
                self.take_curves(cx);
                self.active = None;
            }
            (ELEMENTS, SelItem::Element { id, .. }) => {
                if self.elems.pick(item) {
                    self.take_curves(cx);
                    self.snapshot(cx);
                    // Ones that are not in the box any more are not selected.
                    cx.selection.retain(|s| match s {
                        SelItem::Element { id: e, .. } => self.elems.ids.contains(e),
                        _ => true,
                    });
                    if self.elems.ids.contains(id) && !cx.selection.contains(item) {
                        cx.selection.push(item.clone());
                    }
                }
                self.active = None;
            }
            (AXIS, SelItem::Element { id, .. }) => {
                self.set_axis(cx, Ref::curve(*id));
                self.active = None;
            }
            (AXIS, SelItem::Point { at, .. }) if at.geom != Geom::Origin => {
                self.set_axis(cx, *at);
                self.active = None;
            }
            // With the centre in its box the next points are the reference
            // and the value, unless its box was chosen.
            (CENTER, SelItem::Point { at, .. })
                if self.center.is_none() || self.active.is_some() || !self.centre_given =>
            {
                self.set_center(cx, *at);
                self.active = None;
            }
            // A point of the sketch is also an indicated point.
            (_, SelItem::Point { at, .. }) => {
                if let Some(p) = cx
                    .active_sketch
                    .and_then(|s| cx.doc.sketch(s))
                    .and_then(|s| s.point(at))
                {
                    self.take_point(p);
                }
            }
            _ => {}
        }
        Flow::Continue
    }

    fn point(&mut self, _cx: &mut Cx, p: DVec2) -> Flow {
        self.cursor = p;
        self.take_point(p);
        Flow::Continue
    }

    fn hover(&mut self, p: DVec2) {
        self.cursor = p;
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        self.preview_curves()
    }

    /// The edges of the solid in the box, drawn highlighted.
    fn held(&self) -> Vec<SelItem> {
        self.elems
            .ids
            .iter()
            .filter_map(|id| self.solid_edges.iter().find(|e| e.id == *id))
            .filter_map(|e| e.item.as_ref().map(|i| i.0.clone()))
            .collect()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.validate()?;
        if !self.duplicate && !matches!(self.kind, Kind::Mirror | Kind::Offset) {
            let sketch = cx.active_sketch.and_then(|s| cx.doc.sketch(s));
            let held = |id: &ElementId| sketch.is_some_and(|s| s.is_linked(*id));
            if self.elems.ids.iter().any(held) {
                return Err("err_linked_move");
            }
        }
        let Some(sketch_id) = cx.active_sketch else {
            return Ok(Flow::Finish);
        };
        // Elements that were deleted since they were picked are dropped.
        if let Some(s) = cx.doc.sketch(sketch_id) {
            self.elems
                .ids
                .retain(|id| is_solid_edge(*id) || s.element(*id).is_some());
        }
        if self.elems.ids.is_empty() {
            return Err("err_modify_elements");
        }
        let ids = self.elems.ids.clone();
        cx.doc.checkpoint();
        let Some(s) = cx.doc.sketch_mut(sketch_id) else {
            return Ok(Flow::Finish);
        };
        match self.kind {
            Kind::Mirror => self.mirror_copies(s, &ids),
            Kind::Offset => self.offset_copies(s, &ids),
            _ if self.duplicate => self.duplicates(s, &ids),
            _ => self.moves(s, &ids),
        }
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}

impl Transform {
    fn new_element(s: &mut Sketch, from: ElementId, curve: SketchEntity) -> ElementId {
        let role = derived_role(s, from);
        let id = s.add(curve);
        s.set_role(id, role);
        id
    }

    /// Mirror: copies tied to their originals point by point.
    fn mirror_copies(&self, s: &mut Sketch, ids: &[ElementId]) {
        let (Some(axis), Some((f, flips))) = (self.axis, self.map(1)) else {
            return;
        };
        for &id in ids {
            // The mirror line itself stays what it is.
            if axis.element() == Some(id) {
                continue;
            }
            let Some(old) = s.element(id).map(|e| e.curve.clone()) else {
                continue;
            };
            let new = Self::new_element(s, id, geom2::map_curve(&old, &f, flips));
            // One Symmetry per element, as Mirror makes.
            let whole = match old {
                SketchEntity::Point { .. } => Ref::start,
                _ => Ref::curve,
            };
            let kind = on_current_branch(
                s,
                ConstraintKind::Symmetric {
                    a: whole(id),
                    b: whole(new),
                    axis,
                    ccw: true,
                },
            );
            s.constrain(kind);
        }
    }

    /// Offset: the copies of each chain meet where the originals did (a
    /// coincidence at every joint), and one offset constraint keeps every
    /// copy at the distance from its original: lines parallel, arcs and
    /// circles concentric with the radius larger or smaller by it.
    fn offset_copies(&self, s: &mut Sketch, ids: &[ElementId]) {
        // Offset Instance(s): instance k is the offset of instance k - 1 by
        // the same distance, tied to it by its own offset constraint, so each
        // stays parallel to the one before.
        let mut previous: Option<Vec<Vec<ElementId>>> = None;
        // The projections OK makes of the edges of the solid, by dialog id:
        // made once, for the first instance.
        let mut projected: HashMap<ElementId, ElementId> = HashMap::new();
        for k in 1..=self.count() {
            let Ok(plan) = self.plan_at(self.length * k as f64) else {
                return;
            };
            let made =
                self.offset_instance(s, ids, plan.clone(), previous.as_deref(), &mut projected);
            end_caps::add(s, &plan, &made, self.caps());
            previous = Some(made);
        }
    }

    /// One instance of the offset: the copies of every offset of `plan`, in
    /// order. With `previous`, each copy is tied to the matching copy of the
    /// instance before instead of to its original, at the tool's distance.
    fn offset_instance(
        &self,
        s: &mut Sketch,
        ids: &[ElementId],
        plan: Vec<Offset>,
        previous: Option<&[Vec<ElementId>]>,
        projected: &mut HashMap<ElementId, ElementId>,
    ) -> Vec<Vec<ElementId>> {
        let mut made = Vec::new();
        for (index, mut offset) in plan.into_iter().enumerate() {
            // Only what the user picked, or a chain through it.
            if !offset.ids.iter().any(|id| ids.contains(id)) {
                made.push(Vec::new());
                continue;
            }
            // Edges of the solid become construction elements linked to
            // them (or the sketch's projection of them); their copies are
            // ordinary elements.
            let mut from_solid = vec![false; offset.ids.len()];
            for (k, id) in offset.ids.iter_mut().enumerate() {
                if !is_solid_edge(*id) {
                    continue;
                }
                let Some(edge) = self.solid_edges.iter().find(|e| e.id == *id) else {
                    continue;
                };
                from_solid[k] = true;
                *id = *projected.entry(*id).or_insert_with(|| {
                    edge.existing
                        .filter(|e| s.element(*e).is_some())
                        .unwrap_or_else(|| {
                            s.add_linked(
                                edge.curve.clone(),
                                ElementRole::Construction,
                                LinkKind::Projection,
                                edge.source.clone(),
                            )
                        })
                });
            }
            if offset.ids.iter().any(|id| s.element(*id).is_none()) {
                made.push(Vec::new());
                continue;
            }
            let news: Vec<ElementId> = offset
                .ids
                .iter()
                .zip(&offset.curves)
                .zip(&from_solid)
                .map(|((id, curve), solid)| {
                    if *solid {
                        s.add(curve.clone())
                    } else {
                        Self::new_element(s, *id, curve.clone())
                    }
                })
                .collect();
            // The joints of the chain: (first, last) end of copy `i` as
            // travelled.
            let n = news.len();
            let ends = |i: usize| {
                if offset.reversed[i] {
                    (Ref::end(news[i]), Ref::start(news[i]))
                } else {
                    (Ref::start(news[i]), Ref::end(news[i]))
                }
            };
            for k in 0..n {
                if offset.joints[k] != OffsetJoint::Open {
                    s.constrain(ConstraintKind::Coincident {
                        a: ends(k).1,
                        b: ends((k + 1) % n).0,
                    });
                }
            }
            for (k, arc, from_next) in round_corners::arcs(&offset) {
                let arc = if from_solid[k] {
                    s.add(arc)
                } else {
                    Self::new_element(s, offset.ids[k], arc)
                };
                let (here, next) = (ends(k).1, ends((k + 1) % n).0);
                round_corners::join(s, arc, Ref::curve(news[k]), here, next, from_next);
            }
            // The source of each copy: its original, or the copy of the
            // instance before.
            let before = previous.and_then(|p| p.get(index)).filter(|b| b.len() == n);
            let links = (0..n)
                .map(|k| OffsetLink {
                    source: Ref::curve(before.map_or(offset.ids[k], |b| b[k])),
                    copy: Ref::curve(news[k]),
                    reversed: offset.reversed[k],
                    side: offset.sides[k],
                    next: offset.joints[k],
                })
                .collect();
            s.constrain(ConstraintKind::Offset {
                links,
                value: if before.is_some() {
                    self.length
                } else {
                    offset.distance
                },
            });
            made.push(news);
        }
        made
    }

    /// Duplicate mode: `count` copies of the elements, each with the
    /// constraints that held among the originals.
    fn duplicates(&self, s: &mut Sketch, ids: &[ElementId]) {
        for k in 1..=self.count() {
            let Some((f, flips)) = self.map(k) else {
                return;
            };
            let mut map: HashMap<ElementId, ElementId> = HashMap::new();
            for &id in ids {
                let Some(old) = s.element(id).map(|e| e.curve.clone()) else {
                    continue;
                };
                let new = Self::new_element(s, id, geom2::map_curve(&old, &f, flips));
                map.insert(id, new);
            }
            copy_constraints(s, ids, &map, self.keep_internal, self.keep_external);
        }
    }

    /// Without Duplicate (and for Symmetry): the elements move; constraints
    /// that tied them to what stays are removed.
    fn moves(&self, s: &mut Sketch, ids: &[ElementId]) {
        let Some((f, flips)) = self.map(1) else {
            return;
        };
        let mut moved = Vec::new();
        for &id in ids {
            // The mirror line does not mirror itself.
            if self.axis.and_then(|a| a.element()) == Some(id) {
                continue;
            }
            let Some(old) = s.element(id).map(|e| e.curve.clone()) else {
                continue;
            };
            let new = geom2::map_curve(&old, &f, flips);
            if let Some(e) = s.elements.iter_mut().find(|e| e.id == id) {
                e.curve = new;
            }
            moved.push(id);
        }
        // Symmetry keeps the ties to its axis and to fixed elements that still
        // hold after the move: an end on the axis stays there. Every
        // other outside tie is dropped.
        let axis = self.axis.and_then(|a| a.element());
        let fixed: Vec<ElementId> = s
            .constraints
            .iter()
            .filter_map(|c| match &c.kind {
                ConstraintKind::Fix { geom, .. } => geom.element(),
                _ => None,
            })
            .collect();
        let anchored = |kind: &ConstraintKind| {
            self.kind == Kind::Symmetry
                && kind.refs().iter().all(|r| match r.element() {
                    Some(id) => moved.contains(&id) || Some(id) == axis || fixed.contains(&id),
                    // The origin and the H and V axes do not move.
                    None => true,
                })
        };
        let ties: Vec<ConstraintId> = s
            .constraints
            .iter()
            .filter(|c| {
                let touches = c
                    .kind
                    .refs()
                    .iter()
                    .any(|r| r.element().is_some_and(|id| moved.contains(&id)));
                let inner = inside(&c.kind, &|id| moved.contains(&id));
                if !touches {
                    false
                } else if inner {
                    !(self.keep_internal && holds(s, &c.kind))
                } else if self.keep_external && !matches!(c.kind, ConstraintKind::Fix { .. }) {
                    // Kept: a dimension is measured again below, a
                    // geometric constraint stays while it is met.
                    c.kind.value().is_none() && !satisfied(s, c.id)
                } else {
                    !(anchored(&c.kind) && satisfied(s, c.id))
                }
            })
            .map(|c| c.id)
            .collect();
        for id in ties {
            s.unconstrain(id);
        }
        let kept: Vec<ConstraintId> = s
            .constraints
            .iter()
            .filter(|c| {
                inside(&c.kind, &|id| moved.contains(&id))
                    || (self.keep_external
                        && c.kind.value().is_some()
                        && c.kind
                            .refs()
                            .iter()
                            .any(|r| r.element().is_some_and(|id| moved.contains(&id))))
            })
            .map(|c| c.id)
            .collect();
        for id in kept {
            let Some(kind) = s.constraint(id).map(|c| c.kind.clone()) else {
                continue;
            };
            let kind = refreshed(s, kind);
            if let Some(c) = s.constraints.iter_mut().find(|c| c.id == id) {
                c.kind = kind;
            }
        }
    }
}
