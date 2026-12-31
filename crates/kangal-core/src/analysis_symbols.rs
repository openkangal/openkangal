// SPDX-License-Identifier: AGPL-3.0-or-later
//! The symbols of restraints and loads on the analysed part
//! (docs/design/analysis-document.md, "Symbols"): glyphs spread over their
//! faces. The core gives them as segments in model coordinates; a front
//! end draws them over the part and hands clicks on them back as the item
//! they stand for.

use crate::analysis::{self, Load, Motion, PointHold, Restraint, Support, Supported};
use crate::analysis_axes::{directions_on, in_part};
use crate::analysis_source::Source;
use crate::analysis_state::{corner_of, current, edge_of, face_of};
use crate::build::Shape;
use crate::command::{Symbol, SymbolKind};
use crate::doc::FeatureId;
use crate::session::Session;
use glam::DVec3;

/// What stands on the faces.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glyph {
    Restraint(Restraint),
    Load(Load),
}

impl Glyph {
    #[doc(hidden)]
    pub fn kind(self) -> SymbolKind {
        match self {
            Glyph::Restraint(_) => SymbolKind::Restraint,
            Glyph::Load(_) => SymbolKind::Load,
        }
    }
}

/// The length of an arrow, as a part of the diagonal of the part.
const LENGTH: f64 = 0.09;
/// The most glyphs on one face.
const MOST: usize = 16;

/// The segments of `glyph` on the faces `supports` of `solid`.
#[doc(hidden)]
pub fn glyphs(solid: &Shape, supports: &[Support], glyph: Glyph) -> Vec<[DVec3; 2]> {
    let bounds = solid.mesh.bounds().unwrap_or_default();
    glyphs_within(solid, supports, glyph, bounds)
}

/// The segments of `glyph` on `supports`, on whichever solids of `source`
/// they are; one that stands on no face is drawn on the solid of `whole`,
/// or on all of several.
#[doc(hidden)]
pub fn glyphs_on(
    source: &Source,
    whole: Option<FeatureId>,
    supports: &[Support],
    glyph: Glyph,
) -> Vec<[DVec3; 2]> {
    let several = source.solids().count() > 1;
    let boxes = source.solids().filter_map(|s| s.mesh.bounds());
    let all = boxes.reduce(|(l, h), (lo, hi)| (l.min(lo), h.max(hi)));
    let Some(first) = source.solid(whole).or_else(|| source.solid(None)) else {
        return Vec::new();
    };
    let own = first.mesh.bounds().unwrap_or_default();
    let mut on: Vec<&Shape> = (supports.iter())
        .filter_map(|s| source.solid(Some(s.shown())))
        .collect();
    on.sort_by_key(|s| s.feature);
    on.dedup_by_key(|s| s.feature);
    if on.is_empty() {
        on.push(first);
    }
    let bounds = match several && (supports.is_empty() || on.len() > 1) {
        true => all.unwrap_or(own),
        false => on[0].mesh.bounds().unwrap_or(own),
    };
    if matches!(
        glyph,
        Glyph::Load(Load::Remote { .. } | Load::Rotation { .. })
            | Glyph::Restraint(Restraint::Point(_))
    ) {
        // One point or line for all of its faces.
        on.truncate(1);
    }
    (on.into_iter())
        .flat_map(|solid| glyphs_within(solid, supports, glyph, bounds))
        .collect()
}

/// [`glyphs`] in the size that suits a model in the box from `lo` to `hi`.
fn glyphs_within(
    solid: &Shape,
    supports: &[Support],
    glyph: Glyph,
    (lo, hi): (DVec3, DVec3),
) -> Vec<[DVec3; 2]> {
    let length = LENGTH * lo.distance(hi);
    let mut out = Vec::new();
    if length <= 0.0 {
        return out;
    }
    if let Glyph::Load(Load::Acceleration(pull)) = glyph {
        let middle = (lo + hi) / 2.0;
        return arrow(middle, DVec3::ZERO, DVec3::from(pull), 2.0 * length);
    }
    if let Glyph::Load(Load::Rotation {
        speed,
        spin_up,
        point,
        direction,
    }) = glyph
    {
        let turns = if speed == 0.0 { spin_up } else { speed };
        let (p, d) = turning_line(solid, supports, point.into(), direction.into());
        return turn(p, d * turns, (lo + hi) / 2.0, 1.5 * length);
    }
    if let Glyph::Restraint(Restraint::Point(own)) = glyph {
        return from_point(solid, supports, own, length);
    }
    if let Glyph::Restraint(r) = glyph {
        for p in supports.iter().flat_map(|s| on_edge(solid, s)) {
            // It has no face: the sign turns to the outside.
            let n = (p - (lo + hi) / 2.0).normalize_or(DVec3::Z);
            out.extend(hold(r, p, n, 0.45 * length));
        }
    }
    if let Glyph::Load(load) = glyph {
        for p in supports.iter().flat_map(|s| on_edge(solid, s)) {
            match load {
                Load::DistributedForce(v) => {
                    out.extend(arrow(p, DVec3::ZERO, DVec3::from(v), length));
                }
                Load::Remote { at: Some(at), .. } => out.push([p, at.into()]),
                _ => {}
            }
        }
    }
    let whole = supports.iter().filter(|s| s.edge.is_none());
    for f in whole.filter_map(|s| face_of(solid, s)) {
        for (p, n) in spread(solid, f, 1.3 * length) {
            match glyph {
                Glyph::Restraint(r) => out.extend(hold(r, p, n, 0.45 * length)),
                Glyph::Load(Load::Pressure(v) | Load::NormalForce(v)) => {
                    out.extend(arrow(p, n, -n * v, length))
                }
                Glyph::Load(Load::DistributedForce(v)) => {
                    out.extend(arrow(p, n, DVec3::from(v), length));
                }
                // Lines to the point it acts at; its arrows come below.
                Glyph::Load(Load::Remote { at: Some(at), .. }) => out.push([p, at.into()]),
                Glyph::Load(Load::Remote { .. }) => {}
                // Only where the pin presses.
                Glyph::Load(Load::Bearing(v)) if n.dot(DVec3::from(v)) < 0.0 => {
                    out.extend(arrow(p, n, -n, length));
                }
                Glyph::Load(Load::Liquid { level, up, .. }) => {
                    let up = DVec3::from(up).normalize_or_zero();
                    let deep = level - p.dot(up);
                    if deep > 0.0 {
                        out.extend(arrow(p, n, -n, length));
                    }
                }
                Glyph::Load(
                    Load::HeatFlow(q) | Load::HeatFlux(q) | Load::Current { amps: q, .. },
                ) => {
                    out.extend(arrow(p, n, -n * q, length));
                }
                // It takes heat away or brings it: a line without a point.
                Glyph::Load(
                    Load::FixedTemperature(_)
                    | Load::Convection { .. }
                    | Load::StillAir { .. }
                    | Load::Radiation { .. }
                    | Load::FrictionHeat(_)
                    | Load::Voltage(_),
                ) => out.push([p, p + n * (0.6 * length)]),
                // Fluid goes in through the hole beside the face, or out.
                Glyph::Load(Load::Inlet { amount, .. }) => {
                    out.extend(arrow(p, n, -n * amount.value(), length));
                }
                Glyph::Load(Load::OpenEnd { .. }) => {
                    out.extend(arrow(p, n, n, length));
                }
                Glyph::Load(Load::MovingWall { slides, .. }) => {
                    let along = DVec3::from(slides).reject_from(n);
                    out.extend(arrow(p, DVec3::ZERO, along, length));
                }
                Glyph::Load(Load::Form(l)) if l.of.id == analysis::PRESSURE_ALONG.id => {
                    let along = ["x", "y", "z"].map(|id| l.settings.get(id));
                    let along = DVec3::from(along) * l.settings.get("pressure").signum();
                    out.extend(arrow(p, n, along, length));
                }
                Glyph::Load(Load::Form(l)) => match l.of.symbol {
                    analysis::Symbol::None => {}
                    analysis::Symbol::Into => out.extend(arrow(p, n, -n, length)),
                    analysis::Symbol::OutOf => out.extend(arrow(p, n, n, length)),
                    analysis::Symbol::Line => out.push([p, p + n * (0.6 * length)]),
                },
                Glyph::Load(_) => {}
            }
        }
    }
    if let Glyph::Load(Load::MovingHeat(m)) = glyph {
        // The edges of a way are marked themselves.
        let (from, to) = (DVec3::from(m.from), DVec3::from(m.to));
        if from != to && supports.iter().all(|s| s.edge.is_none()) {
            out.extend(arrow(to, DVec3::ZERO, to - from, from.distance(to)));
        }
    }
    if let Glyph::Load(Load::Remote {
        force,
        moment,
        at,
        axes,
        ..
    }) = glyph
    {
        let own = directions_on(solid, axes, supports).unwrap_or(DVec3::AXES);
        let middle = || {
            let whole = supports.iter().filter(|s| s.edge.is_none());
            let faces = whole.filter_map(|s| face_of(solid, s));
            let on_edges: Vec<DVec3> = supports.iter().flat_map(|s| on_edge(solid, s)).collect();
            let count = on_edges.len() as f64;
            (middle_of(solid, &faces.collect::<Vec<_>>()))
                .or((count > 0.0).then(|| on_edges.iter().sum::<DVec3>() / count))
        };
        if let Some(at) = at.map(DVec3::from).or_else(middle) {
            out.extend(arrow(at, DVec3::ZERO, in_part(own, force), 1.5 * length));
            out.extend(turn(at, in_part(own, moment), at, 1.5 * length));
        }
    }
    out
}

/// Lines from the faces to the point that holds them, and at the point a
/// stroke for each direction it holds, a ring for each turn.
fn from_point(solid: &Shape, supports: &[Support], own: PointHold, length: f64) -> Vec<[DVec3; 2]> {
    let faces: Vec<usize> = supports.iter().filter_map(|s| face_of(solid, s)).collect();
    let Some(at) = own.at.map(DVec3::from).or_else(|| middle_of(solid, &faces)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for f in &faces {
        let spots = spread(solid, *f, 1.3 * length).into_iter();
        out.extend(spots.map(|(p, _)| [p, at]));
    }
    let axes = directions_on(solid, own.axes, supports).unwrap_or(DVec3::AXES);
    for (k, motion) in own.motions.iter().enumerate() {
        if matches!(motion, Motion::Free) {
            continue;
        }
        let d = axes[k % 3];
        if k < 3 {
            out.push([at - d * (0.5 * length), at + d * (0.5 * length)]);
        } else {
            let (u, v) = (axes[(k + 1) % 3], axes[(k + 2) % 3]);
            let on = |i: usize| {
                let (s, c) = (i as f64 * std::f64::consts::TAU / 12.0).sin_cos();
                at + (u * c + v * s) * (0.35 * length)
            };
            out.extend((0..12).map(|i| [on(i), on(i + 1)]));
        }
    }
    out
}

/// Where the signs of a restraint or load on an edge or a corner stand.
fn on_edge(solid: &Shape, support: &Support) -> Vec<DVec3> {
    if let Some(corner) = corner_of(solid, support) {
        return vec![solid.solid.vertices[corner]];
    }
    let Some(edge) = edge_of(solid, support) else {
        return Vec::new();
    };
    let e = &solid.solid.edges[edge];
    let at = |part: f64| e.eval(e.t0 + (e.t1 - e.t0) * part);
    [0.1, 0.3, 0.5, 0.7, 0.9].map(at).to_vec()
}

/// The middle of the area of `faces`.
fn middle_of(solid: &Shape, faces: &[usize]) -> Option<DVec3> {
    let (sum, area) = weighted_middle(solid, faces);
    (area > 0.0).then(|| sum / area)
}

/// The middles of the triangles of `faces`, each times its area, added up;
/// and the area.
#[doc(hidden)]
pub fn weighted_middle(solid: &Shape, faces: &[usize]) -> (DVec3, f64) {
    let (mut sum, mut area) = (DVec3::ZERO, 0.0);
    let tris = solid.mesh.tris.iter();
    for t in tris.filter(|t| faces.contains(&(t.face as usize))) {
        let [a, b, c] = t.p;
        let own = (b - a).cross(c - a).length() / 2.0;
        sum += (a + b + c) / 3.0 * own;
        area += own;
    }
    (sum, area)
}

/// The axis of a face that has one: a point of it and its direction.
pub fn axis_of(solid: &Shape, face: usize) -> Option<(DVec3, DVec3)> {
    use kangal_kernel::surface::Surface;
    match &solid.solid.faces.get(face)?.surface {
        Surface::Cylinder(c) => Some((c.frame.origin, c.frame.z)),
        Surface::Cone(c) => Some((c.frame.origin, c.frame.z)),
        _ => None,
    }
}

/// The line a rotation is about: the axis of its face, else the line given.
pub fn turning_line(
    solid: &Shape,
    supports: &[Support],
    point: DVec3,
    direction: DVec3,
) -> (DVec3, DVec3) {
    let face = supports.iter().find_map(|s| face_of(solid, s));
    let axis = face.and_then(|f| axis_of(solid, f));
    let (point, direction) = axis.unwrap_or((point, direction));
    (point, direction.normalize_or_zero())
}

/// Three quarters of a circle about the line through `p` along `d`, with an
/// arrow the way it turns, beside `near`. Nothing for no turn.
fn turn(p: DVec3, d: DVec3, near: DVec3, size: f64) -> Vec<[DVec3; 2]> {
    let Some(d) = d.try_normalize() else {
        return Vec::new();
    };
    let middle = p + d * (near - p).dot(d);
    let (u, r) = (d.any_orthonormal_vector(), size / 2.0);
    let v = d.cross(u);
    let at = |i: usize| {
        let (s, c) = (i as f64 * std::f64::consts::TAU / 16.0).sin_cos();
        middle + (u * c + v * s) * r
    };
    let mut out: Vec<_> = (0..12).map(|i| [at(i), at(i + 1)]).collect();
    out.push([middle - d * size, middle + d * size]);
    let (end, back) = (at(12), (at(10) - at(12)).normalize_or_zero() * 0.6 * r);
    let side = (end - middle).normalize_or_zero() * 0.3 * r;
    out.extend([[end, end + back + side], [end, end + back - side]]);
    out
}

/// Points of face `f` about `spacing` apart, with the normals there: the
/// one nearest to its middle first, then each that is far enough from
/// those taken. A small face still has one.
fn spread(solid: &Shape, f: usize, spacing: f64) -> Vec<(DVec3, DVec3)> {
    let mut points: Vec<(DVec3, DVec3)> = Vec::new();
    let (mut middle, mut area) = (DVec3::ZERO, 0.0);
    for t in solid.mesh.tris.iter().filter(|t| t.face as usize == f) {
        let [a, b, c] = t.p;
        let own = (b - a).cross(c - a).length() / 2.0;
        middle += (a + b + c) / 3.0 * own;
        area += own;
        // A long triangle is cut up: its middle alone would leave its ends
        // bare.
        let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
        let cuts = ((2.0 * longest / spacing).ceil() as usize).clamp(1, 12);
        let at = |i: f64, j: f64| {
            let n = cuts as f64;
            a + (b - a) * (i / n) + (c - a) * (j / n)
        };
        for i in 0..cuts {
            for j in 0..cuts - i {
                let (i, j) = (i as f64 + 1.0 / 3.0, j as f64 + 1.0 / 3.0);
                points.push((at(i, j), t.normal));
            }
        }
    }
    if area > 0.0 {
        middle /= area;
    }
    let far = |p: &(DVec3, DVec3)| p.0.distance_squared(middle);
    points.sort_by(|a, b| far(a).total_cmp(&far(b)));
    let mut out: Vec<(DVec3, DVec3)> = Vec::new();
    for p in points {
        if out.len() == MOST {
            break;
        }
        if out.iter().all(|q| q.0.distance(p.0) >= spacing) {
            out.push(p);
        }
    }
    out
}

/// An arrow of `length` along `d`, outside the part whose normal at `p` is
/// `n`: it ends on the face when it pushes, and starts there when it pulls.
/// Nothing for a load of zero.
fn arrow(p: DVec3, n: DVec3, d: DVec3, length: f64) -> Vec<[DVec3; 2]> {
    let Some(d) = d.try_normalize() else {
        return Vec::new();
    };
    let to = if d.dot(n) > 1e-9 { p + d * length } else { p };
    let side = d.any_orthonormal_vector() * 0.14 * length;
    let other = d.cross(side);
    let neck = to - d * 0.3 * length;
    let mut out = vec![[to - d * length, to]];
    out.extend([side, -side, other, -other].map(|s| [to, neck + s]));
    out
}

/// A plate on the face with strokes behind it; for a slider the strokes
/// stand off the plate: it slides.
fn hold(r: Restraint, p: DVec3, n: DVec3, size: f64) -> Vec<[DVec3; 2]> {
    let u = n.any_orthonormal_vector();
    let v = n.cross(u);
    let (a, b) = (u * size / 2.0, v * size / 2.0);
    let corners = [p - a - b, p + a - b, p + a + b, p - a + b];
    let mut out: Vec<[DVec3; 2]> = (0..4).map(|i| [corners[i], corners[(i + 1) % 4]]).collect();
    match r {
        Restraint::Clamp => {
            out.push([corners[0], corners[2]]);
            out.push([corners[1], corners[3]]);
            out.extend(corners.map(|c| [c, c + (n + u * 0.5) * size * 0.45]));
        }
        // An arrow each way along what is held is more than a plate can
        // show: a cross on it.
        Restraint::Directions { .. } => {
            out.push([corners[0], corners[2]]);
            out.push([corners[1], corners[3]]);
        }
        Restraint::Elastic { .. }
        | Restraint::Resting {
            across: Some(_), ..
        }
        | Restraint::ShaftBearing { .. } => {
            // A spring.
            let at = |i: f64, s: f64| p + n * size * 0.2 * i + u * size * 0.25 * s;
            let points = [
                at(0.0, 0.0),
                at(1.0, 1.0),
                at(2.0, -1.0),
                at(3.0, 1.0),
                at(4.0, -1.0),
                at(5.0, 0.0),
            ];
            out.extend(points.windows(2).map(|w| [w[0], w[1]]));
        }
        // A cross without the ground a clamp stands on: the rest of the body
        // goes on behind it.
        Restraint::AsInStudy => {
            out.push([corners[0], corners[2]]);
            out.push([corners[1], corners[3]]);
        }
        // The latter has its own sign.
        Restraint::Wheel | Restraint::Point(_) => {}
        Restraint::SurfaceSlider | Restraint::Resting { across: None, .. } => {
            let lift = n * size * 0.3;
            out.extend((0..4).map(|i| [corners[i] + lift, corners[(i + 1) % 4] + lift]));
        }
    }
    out
}

impl Session {
    /// The restraints and loads of the current study on the part, and what
    /// the running command is making or changing in place of the kept one.
    /// None in another document, and none while a result is shown.
    pub fn analysis_symbols(&self) -> Vec<Symbol> {
        let Some(a) = self.cx.doc.analysis() else {
            return Vec::new();
        };
        if self.active_id() == Some("ana_results") {
            return Vec::new();
        }
        let Some(study) = current(a, &self.cx.analysis) else {
            return Vec::new();
        };
        let source = self.cx.analysis.source.as_ref();
        let draft = self.overlay().symbols;
        let mut out = Vec::new();
        if let Some(source) = source {
            let whole = a.mesh_of(study).body;
            let mut add = |i: Supported, glyph: Glyph| {
                let item = Some(analysis::item(i.id));
                if !draft.iter().any(|s| s.item == item) {
                    let supports = a.with_groups(i.supports, i.groups);
                    out.push(Symbol {
                        item,
                        kind: glyph.kind(),
                        lines: glyphs_on(source, whole, &supports, glyph),
                    });
                }
            };
            for r in &study.restraints {
                add(r.supported(), Glyph::Restraint(r.what));
            }
            for l in &study.loads {
                add(l.supported(), Glyph::Load(l.what));
            }
        }
        out.extend(draft);
        out
    }
}
