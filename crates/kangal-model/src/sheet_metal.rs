// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheet metal in the core (docs/design/sheetmetal-core.md): the Wall and
//! Wall On Edge features, built by replaying the kernel's sheet calls
//! (`kangal_kernel::sheet`) from their stored inputs, the faces of the result
//! named from the kernel's records, and the flat pattern the Fold/Unfold
//! view shows.
//!
//! A body's sheet is the kernel's [`SheetPart`]: walls and the bends that
//! join them. Every sheet feature of a body is replayed from the body's
//! first Wall up to it ([`sheet_at`]), so the records a later feature
//! needs (the walls an edge belongs to) never have to be kept between
//! features; the update's cache still runs a feature only when it or what
//! it reads changed.
//!
//! Faces are named by the record surface they lie on, tried in the order
//! the walls and bends were made (the earliest wins where faces of several
//! records are coplanar and the union merged them):
//! - a Wall's faces as a pad's: `StartCap` (the face at the bottom of the
//!   thickness along the sketch normal), `EndCap` (the top), `Side` by the
//!   sketch element of the edge;
//! - the wall a Wall On Edge makes on its `n`-th edge (n from 0):
//!   `StartCap`, `EndCap` and `Side` with element `10n + 1`, the sides
//!   `10n + 1` to `10n + 3` from the bend's start round to the bend's end;
//! - its bend: role `Bend`, element `10n + 1` (inner face), `10n + 2`
//!   (outer face), `10n + 3` and `10n + 4` (the flat ends), and the faces
//!   of the corner relief notches it cut, `10n + 5 + 2·end + piece`
//!   (docs/design/sheetmetal-corners.md).
//!
//! A side is named by its edge's `src` in the kernel's loop, not by its
//! place: corners cut and notched later shift the places, never the
//! sources.

use crate::body::{face_center, number_pieces, Body, Detail, Failure, Word};
use crate::build::{Build, Form, Shape, ShapeData};
use crate::doc::{Document, FeatureId, FeatureKind, SheetMetalParameters, SmWall, SmWallOnEdge};
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::sketch::ElementId;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::profile::{LoopKind, Seg};
use kangal_kernel::sheet::{
    self as ks, BendSide, FlatRecord, SheetError, SheetFace, SheetPart, WallOnEdgeSpec,
};
use kangal_kernel::surface::Surface;

mod bend_from_flat;
mod bend_k;
mod close;
mod copies;
mod corners;
mod cut_file;
mod cutout;
mod data;
mod drilled;
mod flange;
mod flat_drawing;
mod from_solid;
mod further;
mod limits;
mod names;
mod outline;
mod rolled;
mod rolled_data;
mod stamp_data;
mod stamps;
mod steps;
mod walls;

use bend_from_flat::bend_lines;
pub use bend_k::{bend_factors, bend_k, flange_k, flat_bend_k, formula_k, wall_k, SmBendK, SmKBy};
pub use copies::{cut_centre, is_copied, is_cut_pattern, is_sheet_body, is_step};
pub use cut_file::{cut_piece, CutAsk, CutPiece, FoldLines, Forms, Lay};
pub use cutout::flat_home;
use cutout::{cut, cut_name, cut_side, wall_loops, CutNames};
pub use data::{SmBendFromFlat, SmCutout, SmFlange, SmFlangeShape};
use flange::flange;
pub use flat_drawing::{
    flat_drawing, flat_source, good_side, not_in_flat, sheet_bodies, turned_for, FlatDrawing,
};
pub use from_solid::solid_links;
pub use further::{follows_a_wall, is_open_line};
use further::{further_wall, line_walls};
pub use limits::{SmBendLine, SmBendRelief, SmLimitWay, SmLimits};
use names::{BendBy, Names, Origin};
pub use rolled_data::{SmFromSolid, SmRollSize, SmRolled, SmTransition};
pub use stamp_data::{SmMark, SmMarkText, SmStamp};
pub use steps::{SmCornerShape, SmCorners, SmFlatHome, SmOutline};
pub use walls::{
    SmAngleBy, SmBendPlace, SmClose, SmCloseForm, SmEnds, SmHemForm, SmLineAngle, SmUpTo,
};

/// Is it a feature of a body's sheet (Wall, Wall On Edge, Cutout, Flange,
/// Hem, Tear Drop, Bend From Flat, Sheet Corners, Close Corner, Wall Outline,
/// Stamp, Sheet Mark, Rolled Wall, Transition, Sheet from Solid)? Patterns and
/// mirrors can be steps of a sheet too: [`is_step`].
pub fn is_sheet(kind: &FeatureKind) -> bool {
    matches!(
        kind,
        FeatureKind::SmWall(_)
            | FeatureKind::SmWallOnEdge(_)
            | FeatureKind::SmCutout(_)
            | FeatureKind::SmFlange(_)
            | FeatureKind::SmBendFromFlat(_)
            | FeatureKind::SmCorners(_)
            | FeatureKind::SmClose(_)
            | FeatureKind::SmStamp(_)
            | FeatureKind::SmMark(_)
            | FeatureKind::SmOutline(_)
            | FeatureKind::SmRolled(_)
            | FeatureKind::SmTransition(_)
            | FeatureKind::SmFromSolid(_)
    )
}

/// How far apart the element numbers of the walls (and bends) of one Wall
/// On Edge's edges are.
const PER_EDGE: u32 = 10;

/// A body's sheet after one of its sheet features: the kernel's records,
/// who made each wall and bend, and the folded solid with its faces named.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub part: SheetPart,
    names: Names,
    pub body: Body,
    /// What the last step left out, if anything.
    pub note: Option<Failure>,
}

impl Sheet {
    /// The first bend its last feature made.
    pub fn new_bend(&self) -> Option<&ks::BendRecord> {
        let bends = &self.names.bends;
        let id = bends.last()?.feature;
        let i = bends.iter().position(|b| b.feature == id)?;
        self.part.bends.get(i)
    }
}

/// The part's sheet metal parameters, checked: a missing or unusable set
/// is said as the failure of the sheet feature that needs it.
pub fn parameters(doc: &Document) -> Result<&SheetMetalParameters, Failure> {
    let (_, p) = doc.sheet_parameters().ok_or("err_sm_no_parameters")?;
    if !(p.thickness.is_finite() && p.thickness > kangal_kernel::tol::LINEAR) {
        return Err("err_sm_thickness".into());
    }
    if !(p.bend_radius.is_finite() && p.bend_radius > kangal_kernel::tol::LINEAR) {
        return Err("err_sm_bend_radius".into());
    }
    if p.bend_radius < p.min_bend_radius - kangal_kernel::tol::LINEAR {
        return Err("err_sm_radius_below_min".into());
    }
    if let crate::doc::SmKFactor::Value(k) = p.k_factor {
        if !(0.0..=crate::workshop::FACTOR_MOST).contains(&k) {
            return Err("err_sm_k_factor".into());
        }
    }
    bend_k::check(p)?;
    Ok(p)
}

/// A kernel refusal in words: the kernel's reasons are developer English,
/// shown as they are after the feature's own message.
fn kernel_failure(e: SheetError) -> Failure {
    match e {
        SheetError::NoProfile => "err_open_profile".into(),
        SheetError::SeveralDomains(_) => "err_sm_wall_domains".into(),
        e => Failure {
            key: "err_sm_kernel",
            detail: Some(Detail(vec![Word::Raw(e.to_string())])),
        },
    }
}

/// The body with the sheet feature `feature` applied: the body's sheet
/// replayed up to it ([`sheet_at`]).
pub fn apply(
    doc: &Document,
    built: &Build,
    feature: FeatureId,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    let sheet = sheet_at(doc, built, feature)?;
    *note = sheet.note;
    Ok(sheet.body)
}

/// What a dialog's values make (the preview, and what OK checks): the body
/// with the sheet feature `kind` written where OK writes it (in place of
/// `editing`, or added at the end of the body in work), in a copy of the
/// document.
pub fn preview(
    doc: &Document,
    built: &Build,
    editing: Option<FeatureId>,
    kind: FeatureKind,
) -> Result<Body, Failure> {
    preview_sheet(doc, built, editing, kind).map(|s| s.body)
}

/// [`preview`], and what the step leaves out.
pub fn preview_noted(
    doc: &Document,
    built: &Build,
    editing: Option<FeatureId>,
    kind: FeatureKind,
) -> Result<(Body, Option<Failure>), Failure> {
    preview_sheet(doc, built, editing, kind).map(|s| (s.body, s.note))
}

/// [`preview`] with the records of the sheet, which say where its new walls
/// stand.
pub fn preview_sheet(
    doc: &Document,
    built: &Build,
    editing: Option<FeatureId>,
    kind: FeatureKind,
) -> Result<Sheet, Failure> {
    let mut doc = doc.clone();
    let id = match editing {
        Some(id) => {
            doc.feature_mut(id).ok_or("err_sm_no_body")?.kind = kind;
            id
        }
        None => doc.add("Wall", kind),
    };
    sheet_at(&doc, built, id)
}

/// The sheet of `feature`'s body after `feature` (a Wall or a Wall On Edge):
/// the body's sheet features replayed in order from its Wall. A sheet starts
/// with the body's first solid feature, a Wall, a Rolled Wall or a Transition,
/// or with a Sheet from Solid after any others; a Wall On Edge needs the sheet
/// features before it to follow each other with no other solid feature between
/// (it cannot carry a pocket through a later wall).
pub fn sheet_at(doc: &Document, built: &Build, feature: FeatureId) -> Result<Sheet, Failure> {
    let params = parameters(doc)?;
    let body = doc.body_of(feature).ok_or("err_sm_no_body")?;
    let mut sheet: Option<Sheet> = None;
    // A solid feature that is no sheet feature since the last one (or
    // before the first).
    let mut other = false;
    for id in doc.members(body) {
        let Some(f) = doc.feature(id) else { continue };
        if f.deactivated {
            continue;
        }
        match &f.kind {
            FeatureKind::SmWall(w) => {
                sheet = Some(match &sheet {
                    Some(_) => {
                        let before = following(&sheet, other)?;
                        further_wall(doc, built, params, before, id, w)?
                    }
                    None if other => return Err("err_sm_wall_not_first".into()),
                    None => wall(doc, built, params, id, w)?,
                });
            }
            FeatureKind::SmRolled(_) | FeatureKind::SmTransition(_) if sheet.is_some() => {
                return Err("err_sm_rolled_first".into());
            }
            FeatureKind::SmRolled(_) | FeatureKind::SmTransition(_) if other => {
                return Err("err_sm_wall_not_first".into());
            }
            FeatureKind::SmRolled(x) => {
                sheet = Some(rolled::rolled(doc, built, params, id, x)?);
            }
            FeatureKind::SmTransition(x) => {
                sheet = Some(rolled::transition(doc, built, params, id, x)?);
            }
            // It reads the whole body, a sheet that other tools changed too.
            FeatureKind::SmFromSolid(x) => {
                sheet = Some(from_solid::from_solid(doc, built, params, id, x)?);
                other = false;
            }
            FeatureKind::SmWallOnEdge(x) => {
                let before = following(&sheet, other)?;
                sheet = Some(on_edge(doc, built, params, before, id, x)?);
            }
            FeatureKind::SmCutout(x) => {
                sheet = Some(cut(doc, built, following(&sheet, other)?, id, x)?);
            }
            FeatureKind::SmFlange(x) => {
                let before = following(&sheet, other)?;
                sheet = Some(flange(doc, built, params, before, id, x)?);
            }
            FeatureKind::SmBendFromFlat(x) => {
                sheet = Some(bend_lines(
                    doc,
                    built,
                    params,
                    following(&sheet, other)?,
                    id,
                    x,
                )?);
            }
            FeatureKind::SmCorners(x) => {
                sheet = Some(corners::corners(following(&sheet, other)?, id, x)?);
            }
            FeatureKind::SmClose(x) => {
                sheet = Some(close::close(following(&sheet, other)?, id, x)?);
            }
            FeatureKind::SmStamp(x) => {
                let before = following(&sheet, other)?;
                sheet = Some(stamps::stamps(doc, built, params, before, id, x)?);
            }
            FeatureKind::SmMark(x) => {
                let before = following(&sheet, other)?;
                sheet = Some(stamps::marks(doc, built, before, id, x)?);
            }
            FeatureKind::SmOutline(x) => {
                let before = following(&sheet, other)?;
                sheet = Some(outline::outline(doc, built, before, id, x)?);
            }
            FeatureKind::Mirror(m) if copies::is_half(&f.kind) => {
                let before = following(&sheet, other)?;
                sheet = Some(copies::mirrored(doc, built, before, id, m)?);
            }
            kind if is_cut_pattern(doc, kind) => {
                let before = following(&sheet, other)?;
                sheet = Some(copies::copied(doc, built, before, id, kind)?);
            }
            kind if kind.is_solid_feature() => other = true,
            _ => {}
        }
        if id == feature {
            return sheet.ok_or_else(|| "err_sm_no_wall".into());
        }
    }
    Err("err_sm_no_body".into())
}

/// The sheet a later feature works on: there is one, and no solid feature
/// that is not sheet metal came after it.
fn following(sheet: &Option<Sheet>, other: bool) -> Result<&Sheet, Failure> {
    let Some(before) = sheet.as_ref() else {
        return Err("err_sm_no_wall".into());
    };
    if other {
        return Err("err_sm_after_other".into());
    }
    if before.part.formed.is_some() {
        return Err("err_sm_formed".into());
    }
    Ok(before)
}

/// The sheet after a feature: the new records and solid with their names.
fn sheet_of(part: SheetPart, names: Names, last: FeatureId, solid: Solid) -> Sheet {
    let body = named(&part, &names, last, solid);
    Sheet {
        part,
        names,
        body,
        note: None,
    }
}

/// A wall and its bend on each of `edges` (named in the body before the
/// feature), as `spec` says for each in the sheet as it is by then.
fn on_edges(
    before: &Sheet,
    id: FeatureId,
    edges: &[crate::naming::Meet],
    spec: impl Fn(&SheetPart, ks::EdgeRef) -> Result<WallOnEdgeSpec, Failure>,
) -> Result<Sheet, Failure> {
    let segments = edges
        .iter()
        .map(|meet| edge_segment(&before.body, meet))
        .collect::<Result<Vec<_>, _>>()?;
    let mut part = before.part.clone();
    let mut names = before.names.clone();
    let mut solid = None;
    for (n, &(a, b)) in segments.iter().enumerate() {
        if segments[..n].iter().any(|&(p, q)| {
            p.distance(a) + q.distance(b) < TOL || p.distance(b) + q.distance(a) < TOL
        }) {
            return Err("err_sm_edge_twice".into());
        }
        let edge = find_edge(&part, a, b).ok_or("err_sm_not_wall_edge")?;
        let made = ks::wall_on_edge(&part, &spec(&part, edge)?).map_err(kernel_failure)?;
        let base = PER_EDGE * n as u32;
        names.walls.push(Origin::OnEdge { feature: id, base });
        names.bends.push(BendBy::new(id, base));
        part = made.part;
        solid = Some(made.solid);
    }
    let solid = solid.ok_or("err_sm_wall_on_edge_no_edges")?;
    Ok(sheet_of(part, names, id, solid))
}

/// A Wall: the plate of its sketch's profile, or the walls of an open line.
fn wall(
    doc: &Document,
    built: &Build,
    params: &SheetMetalParameters,
    id: FeatureId,
    w: &SmWall,
) -> Result<Sheet, Failure> {
    let sketch = w.sketch.ok_or("err_sm_wall_no_sketch")?;
    if let Some(sheet) = line_walls(doc, built, params, id, w)? {
        return Ok(sheet);
    }
    let profile = crate::extrude::profile(doc, built, sketch)?;
    let region = match profile.regions.as_slice() {
        [] => return Err("err_open_profile".into()),
        [one] => one.clone(),
        _ => return Err("err_sm_wall_domains".into()),
    };
    let elements = profile.elements.clone();
    let cap = region
        .outer
        .src
        .iter()
        .filter_map(|&i| elements.get(i).copied())
        .min()
        .unwrap_or(ElementId(0));
    let plate =
        ks::plate(&profile.plane, region, &params.sheet(), w.side()).map_err(kernel_failure)?;
    let names = Names {
        walls: vec![Origin::Sketch {
            feature: id,
            cap,
            elements,
        }],
        ..Names::default()
    };
    Ok(sheet_of(plate.part, names, id, plate.solid))
}

/// The straight segment a named edge of the sheet's body runs along: the
/// two farthest ends of its pieces.
fn edge_segment(body: &Body, meet: &crate::naming::Meet) -> Result<(DVec3, DVec3), Failure> {
    let pieces = body.resolve_edge_pieces(meet).map_err(Failure::from)?;
    let ends: Vec<DVec3> = pieces
        .iter()
        .flat_map(|&e| {
            let e = &body.solid.edges[e];
            [e.eval(e.t0), e.eval(e.t1)]
        })
        .collect();
    let mut best = (ends[0], ends[0], 0.0);
    for (i, &a) in ends.iter().enumerate() {
        for &b in &ends[i + 1..] {
            let d = a.distance(b);
            if d > best.2 {
                best = (a, b, d);
            }
        }
    }
    Ok((best.0, best.1))
}

/// The edge of `part` that the segment `a`-`b` (an edge of the body before
/// the feature) runs along. A wall made on an earlier edge of the same
/// feature may have cut the edge back at a corner: then the edge through
/// the segment's middle.
fn find_edge(part: &SheetPart, a: DVec3, b: DVec3) -> Option<ks::EdgeRef> {
    part.edge_at(a, b).or_else(|| {
        let m = (a + b) / 2.0;
        let d = (b - a) * 1e-3;
        part.edge_at(m - d, m + d)
    })
}

/// A Wall On Edge on the sheet `before`: a wall and its bend on each of
/// its edges, in list order (Multi Edge Input). The edges are
/// named in the body before the feature, so all are found there first.
fn on_edge(
    doc: &Document,
    built: &Build,
    params: &SheetMetalParameters,
    before: &Sheet,
    id: FeatureId,
    x: &SmWallOnEdge,
) -> Result<Sheet, Failure> {
    if x.edges.is_empty() {
        return Err("err_sm_wall_on_edge_no_edges".into());
    }
    if !(x.angle.is_finite() && x.angle > 0.0 && x.angle < std::f64::consts::PI) {
        return Err("err_sm_angle".into());
    }
    if !(x.clearance.is_finite() && x.clearance >= 0.0) {
        return Err("err_sm_clearance".into());
    }
    if let Some(r) = x.radius {
        if r < params.min_bend_radius - kangal_kernel::tol::LINEAR {
            return Err("err_sm_radius_below_min".into());
        }
    }
    let side = if x.reverse {
        BendSide::Negative
    } else {
        BendSide::Positive
    };
    let plane = |r: &Option<crate::doc::Reference>| -> Result<_, Failure> {
        let r = r.as_ref().ok_or("err_sm_no_face")?;
        reference_plane(doc, built, before, id, r)
    };
    let up_to = match &x.up_to {
        Some(u) => Some(until(doc, built, before, id, u)?),
        None => None,
    };
    let by = match &x.angle_by {
        Some(by) => Some((plane(&by.face)?.normal(), by.square)),
        None => None,
    };
    let ends = x.ends.unwrap_or_default();
    let radius = x.radius.unwrap_or(params.bend_radius);
    let note = std::cell::RefCell::new(None);
    let mut sheet = on_edges(before, id, &x.edges, |part, edge| {
        let turn = match by {
            Some((normal, square)) => {
                ks::turn_to(part, edge, side, normal, square).map_err(kernel_failure)?
            }
            None => x.turn(),
        };
        let k = bend_k(params, x.k_factor, radius, turn)?;
        note.replace(k.note());
        let limits = x.limits.unwrap_or_default();
        let mut spec = WallOnEdgeSpec::new(edge, x.height, turn, side)
            .with_k_factor(k.kernel())
            .with_height_type(x.height_type.kernel())
            .with_clearance(x.clearance)
            .inverted(x.invert)
            .with_start(x.place.kernel())
            .with_ends([ends.start, ends.end])
            .up_to(up_to)
            .with_limits(limits.kernel(params, part.edge_length(edge))?);
        if let Some(r) = x.radius {
            spec = spec.with_radius(r);
        }
        Ok(spec)
    })?;
    sheet.note = note.into_inner();
    Ok(sheet)
}

/// The plane a feature of the sheet names: a plane or a flat face of the body
/// before it.
fn reference_plane(
    doc: &Document,
    built: &Build,
    before: &Sheet,
    id: FeatureId,
    r: &crate::doc::Reference,
) -> Result<kangal_kernel::geom::Plane, Failure> {
    use crate::transformation::{resolve, Geometry};
    match resolve(doc, built, Some(&before.body), Some(id), r)? {
        Geometry::Plane(plane) => Ok(plane),
        _ => Err("err_ref_not_plane".into()),
    }
}

/// Where a wall that goes up to a face stops.
fn until(
    doc: &Document,
    built: &Build,
    before: &Sheet,
    id: FeatureId,
    u: &SmUpTo,
) -> Result<ks::Until, Failure> {
    let face = u.face.as_ref().ok_or("err_sm_no_face")?;
    let plane = reference_plane(doc, built, before, id, face)?;
    Ok(ks::Until {
        point: plane.origin,
        normal: plane.normal(),
        offset: u.offset,
    })
}

const TOL: f64 = 1e-6;

fn parallel(a: DVec3, b: DVec3) -> bool {
    a.cross(b).length() < 1e-7
}

/// The name of planar face `f` of `solid`: the record that holds a point inside
/// the face. Coplanar walls (two caps on one plane, two sides in line, bend
/// ends in one plane) each get their own record, not the first one whose
/// infinite plane matches.
fn plane_name(part: &SheetPart, names: &Names, solid: &Solid, f: usize) -> Option<FaceName> {
    Some(match part.planar_face_record(solid, f)? {
        SheetFace::Cap { wall, top } => {
            names
                .walls
                .get(wall)?
                .cap(if top { Role::EndCap } else { Role::StartCap })
        }
        SheetFace::Side { wall, ring, edge } => names.side(part, wall, ring, edge)?,
        SheetFace::BendEnd { bend, end } => names.bend(bend, 3 + end as u32)?,
        SheetFace::Cut {
            wall,
            cut,
            ring,
            edge,
        } => cut_name(part, &names.cuts, wall, cut, ring, edge)?,
    })
}

/// The name of a cylindrical face of axis `axis` through `origin`, of
/// radius `radius`.
///
/// `mid` is a point of the face (the mean of its edges' middles): of
/// coaxial bends of one radius (two flanges bent on one line), the one
/// whose length holds it names the face.
fn cylinder_name(
    part: &SheetPart,
    names: &Names,
    origin: DVec3,
    axis: DVec3,
    radius: f64,
    mid: Option<DVec3>,
) -> Option<FaceName> {
    let on_axis =
        |o: DVec3, dir: DVec3| parallel(axis, dir) && (origin - o).cross(dir).length() < TOL;
    for (k, bend) in part.bends.iter().enumerate() {
        let within = mid.is_none_or(|q| {
            let along = (q - bend.axis_origin).dot(bend.axis_dir);
            (-TOL..=bend.length() + TOL).contains(&along)
        });
        if within && on_axis(bend.axis_origin, bend.axis_dir) {
            if (radius - bend.radius).abs() < TOL {
                return names.bend(k, 1);
            }
            if (radius - bend.radius - bend.thickness).abs() < TOL {
                return names.bend(k, 2);
            }
        }
    }
    for (w, wall) in part.walls.iter().enumerate() {
        let plane = &wall.plane;
        for (cut, ring, l) in wall_loops(wall) {
            let arcs: Vec<(usize, DVec2, f64)> = match l.kind {
                LoopKind::Chain => l
                    .segs
                    .iter()
                    .enumerate()
                    .filter_map(|(i, s)| match s {
                        Seg::Arc { center, radius, .. } => Some((i, *center, *radius)),
                        _ => None,
                    })
                    .collect(),
                _ => {
                    let n = l.points.len().max(1) as f64;
                    let c = l.points.iter().fold(DVec2::ZERO, |a, &p| a + p) / n;
                    vec![(0, c, l.points.first().map_or(0.0, |p| p.distance(c)))]
                }
            };
            for (i, c, r) in arcs {
                let tol = if l.kind == LoopKind::Chain {
                    TOL
                } else {
                    1e-3 * r.max(1.0)
                };
                if on_axis(plane.point(c, 0.0), plane.normal()) && (radius - r).abs() < tol {
                    return match cut {
                        Some(c) => cut_name(part, &names.cuts, w, c, ring, i),
                        None => names.side(part, w, ring, i),
                    };
                }
            }
        }
    }
    None
}

/// A point of face `f`: its centre, or on a cylinder (a rounded corner,
/// a relief notch) the mean of its edges' middles taken out to the
/// surface, so it lies on the face and not on its chord. Round a whole hole
/// the middles can cancel out on the axis: then the direction of an edge's
/// start, any direction being on the face.
fn on_face(solid: &Solid, f: usize) -> DVec3 {
    if let (Surface::Cylinder(c), Some(m)) = (&solid.faces[f].surface, face_middle(solid, f)) {
        let z = c.frame.z;
        let d = m - c.frame.origin;
        let radial = d - z * d.dot(z);
        let u = if radial.length() > 1e-6 * c.radius {
            radial.normalize()
        } else {
            let e = &solid.edges[solid.faces[f].loops[0][0].edge];
            let out = e.eval(e.t0) - c.frame.origin;
            (out - z * out.dot(z)).normalize_or(c.frame.x)
        };
        return c.frame.origin + z * d.dot(z) + u * c.radius;
    }
    match solid.faces[f].surface {
        Surface::Plane(_) => face_center(solid, f),
        _ => ks::inside(solid, f).unwrap_or_else(|| face_center(solid, f)),
    }
}

/// The mean of the middles of face `f`'s edges: a point among the face's
/// own (on a bend face, between its ends along the axis).
fn face_middle(solid: &Solid, f: usize) -> Option<DVec3> {
    let mids: Vec<DVec3> = solid.faces[f]
        .loops
        .iter()
        .flatten()
        .map(|ce| {
            let e = &solid.edges[ce.edge];
            e.eval(0.5 * (e.t0 + e.t1))
        })
        .collect();
    (!mids.is_empty()).then(|| mids.iter().sum::<DVec3>() / mids.len() as f64)
}

/// The body of a folded sheet solid, its faces named from the records.
/// `last` names what no record holds.
fn named(part: &SheetPart, names: &Names, last: FeatureId, solid: Solid) -> Body {
    let fallback = FaceName::new(last, Role::Side, ElementId(0), 0);
    if let Some(formed) = &part.formed {
        // It is the only step of its sheet: every face is its own.
        let one = |n: &usize| FaceName::new(last, Role::Side, ElementId(*n as u32), 0);
        let mut faces: Vec<FaceName> = formed.faces.iter().map(one).collect();
        faces.resize(solid.faces.len(), fallback);
        number_pieces(&solid, &mut faces);
        return Body::new(solid, faces);
    }
    let own = stamps::face_names(part, names, &solid);
    let faces: Vec<FaceName> = solid
        .faces
        .iter()
        .enumerate()
        .map(|(k, f)| {
            if let Some(name) = own.get(&k) {
                return *name;
            }
            match &f.surface {
                Surface::Plane(_) => plane_name(part, names, &solid, k),
                Surface::Cylinder(c) => cylinder_name(
                    part,
                    names,
                    c.frame.origin,
                    c.frame.z,
                    c.radius,
                    face_middle(&solid, k),
                ),
                _ => None,
            }
            .or_else(|| cut_side(part, &names.cuts, part.cut_face_record(&solid, k)?))
            .unwrap_or(fallback)
        })
        .collect();
    names.body(solid, faces)
}

impl Sheet {
    /// The name of the folded face through the sheet point `q`: a side of
    /// a wall or a flat end of a bend (the faces of the flat pattern's
    /// rim).
    fn rim_name(&self, q: DVec3) -> Option<FaceName> {
        let part = &self.part;
        let t = part.params.thickness;
        for (w, wall) in part.walls.iter().enumerate() {
            let plane = &wall.plane;
            let h = (q - plane.origin).dot(plane.normal());
            if !(part.offset - TOL..=part.offset + t + TOL).contains(&h) {
                continue;
            }
            let q2 = plane.project(q);
            for (cut, ring, l) in wall_loops(wall) {
                let m = l.points.len();
                // A round hole or cutout: its one face.
                if let LoopKind::Circle { center, radius } = l.kind {
                    if (q2.distance(center) - radius).abs() < 1e-5 {
                        return match cut {
                            Some(c) => cut_name(part, &self.names.cuts, w, c, ring, 0),
                            None => self.names.side(part, w, ring, 0),
                        };
                    }
                    continue;
                }
                for i in 0..m {
                    let (a, b) = (l.points[i], l.points[(i + 1) % m]);
                    let on = match l.segs.get(i) {
                        Some(Seg::Arc { center, radius, .. }) => {
                            (q2.distance(*center) - radius).abs() < 1e-5
                                && q2.distance(a).min(q2.distance(b)) <= 2.0 * radius
                        }
                        _ => {
                            let len = a.distance(b);
                            let e = (b - a) / len;
                            let along = (q2 - a).dot(e);
                            (q2 - a).perp_dot(e).abs() < 1e-5
                                && (-1e-5..=len + 1e-5).contains(&along)
                        }
                    };
                    if on {
                        return match cut {
                            Some(c) => cut_name(part, &self.names.cuts, w, c, ring, i),
                            None => self.names.side(part, w, ring, i),
                        };
                    }
                }
            }
        }
        for (k, bend) in part.bends.iter().enumerate() {
            let along = (q - bend.axis_origin).dot(bend.axis_dir);
            // Bends side by side end in one plane: the one whose sheet
            // holds the point.
            let r = (q - bend.axis_origin).cross(bend.axis_dir).length();
            if !(bend.radius - 1e-5..=bend.radius + bend.thickness + 1e-5).contains(&r) {
                continue;
            }
            let end = if along.abs() < 1e-5 {
                3
            } else if (along - bend.length()).abs() < 1e-5 {
                4
            } else {
                continue;
            };
            return self.names.bend(k, end);
        }
        cut_side(part, &self.names.cuts, part.cut_at(q)?)
    }

    /// The flat pattern as a body: each face named as the folded face it
    /// comes from. A top or bottom face lies on one record (the flat solid
    /// is made of one slab per wall and per bend strip): a wall's cap, or
    /// the inner or outer face of a bend; a face of the rim is a wall's
    /// side or a bend's end.
    pub fn flat_body(&self) -> Result<(ks::FlatPattern, Body), Failure> {
        let flat = self.part.flat_pattern().map_err(kernel_failure)?;
        let solid = flat.solid.clone();
        let first = &self.names.walls[0];
        let normal = flat.plane.normal();
        let fallback = FaceName::new(first.feature(), Role::Side, ElementId(0), 0);
        let faces: Vec<FaceName> = (0..solid.faces.len())
            .map(|f| {
                if let Surface::Plane(p) = &solid.faces[f].surface {
                    if parallel(p.normal(), normal) {
                        let h = (p.origin - flat.plane.origin).dot(normal);
                        let bottom = (h - self.part.offset).abs() < TOL;
                        return match flat.face_record(f) {
                            Some(FlatRecord::Wall(w)) => {
                                self.names.walls.get(w).map(|o| {
                                    o.cap(if bottom { Role::StartCap } else { Role::EndCap })
                                })
                            }
                            Some(FlatRecord::Bend(k)) => {
                                // Inner or outer: how far the face's folded
                                // place lies from the bend's axis.
                                let inner = flat
                                    .to_folded(face_center(&solid, f))
                                    .map(|q| {
                                        let b = &self.part.bends[k];
                                        let r = (q - b.axis_origin).cross(b.axis_dir).length();
                                        (r - b.radius).abs() < (r - b.radius - b.thickness).abs()
                                    })
                                    .unwrap_or(bottom);
                                self.names.bend(k, if inner { 1 } else { 2 })
                            }
                            None => None,
                        }
                        .unwrap_or_else(|| {
                            first.cap(if bottom { Role::StartCap } else { Role::EndCap })
                        });
                    }
                }
                flat.to_folded(on_face(&solid, f))
                    .and_then(|q| self.rim_name(q))
                    .unwrap_or(fallback)
            })
            .collect();
        Ok((flat, self.names.body(solid, faces)))
    }
}

/// The last sheet feature of `body` that the update made.
fn last_sheet(doc: &Document, built: &Build, body: FeatureId) -> Option<FeatureId> {
    doc.members(body).into_iter().rev().find(|&id| {
        doc.feature(id).is_some_and(|f| is_step(doc, &f.kind))
            && built.members.iter().any(|m| m.0 == id)
    })
}

/// The sheet of `body` as the update left it: after its last sheet
/// feature that was made, with the round holes that later features drilled
/// square through its walls. `None` for a body without one.
pub fn body_sheet(doc: &Document, built: &Build, body: FeatureId) -> Option<Sheet> {
    let last = last_sheet(doc, built, body)?;
    let mut sheet = sheet_at(doc, built, last).ok()?;
    drilled::take_in(doc, built, body, &mut sheet);
    Some(sheet)
}

/// The edge of `body`'s folded result that edge `name` of its flat view
/// (Fold/Unfold) stands for: the flat edge's ends and middle taken back to
/// the folded sheet, and the folded edge through them (a pick
/// in the flat view feeds a folded feature). Refused with
/// `err_sm_pick_folded` when the edge has no folded counterpart (an edge
/// inside a bend zone).
pub fn folded_edge(
    doc: &Document,
    built: &Build,
    body: FeatureId,
    name: &SubName,
) -> Result<SubName, Failure> {
    let refuse = || Failure::from("err_sm_pick_folded");
    let shape = built.shape(body).ok_or_else(refuse)?;
    let Ok(SubRef::Edge(k)) = shape.resolve(name) else {
        return Err(refuse());
    };
    let sheet = body_sheet(doc, built, body).ok_or_else(refuse)?;
    let flat = sheet.part.flat_pattern().map_err(|_| refuse())?;
    let e = shape.solid.edges.get(k).ok_or_else(refuse)?;
    let back = |t: f64| flat.to_folded(e.eval(t));
    let (Some(a), Some(m), Some(b)) = (back(e.t0), back(0.5 * (e.t0 + e.t1)), back(e.t1)) else {
        return Err(refuse());
    };
    let folded = built.body(body).ok_or_else(refuse)?;
    let size = a.distance(b).max(1.0);
    let tol = 1e-6 * size.max(sheet.part.params.thickness) + 1e-6;
    let near = |p: DVec3, q: DVec3| p.distance(q) <= tol;
    let found = folded.solid.edges.iter().position(|f| {
        let (p, q) = (f.eval(f.t0), f.eval(f.t1));
        ((near(p, a) && near(q, b)) || (near(p, b) && near(q, a)))
            && near(f.eval(0.5 * (f.t0 + f.t1)), m)
    });
    found.map(|i| folded.edge_name(i)).ok_or_else(refuse)
}

/// The Fold/Unfold view's flat state (sheetmetal-core.md §4): every body
/// with a sheet is drawn, and picked, as its flat pattern. Of the features
/// after the body's last sheet feature it shows the holes drilled square
/// through a wall ([`drilled`]). A
/// sheet whose walls overlap when flat stays folded.
pub fn unfold_shapes(doc: &Document, built: &mut Build) {
    for body in doc.bodies() {
        let Some(sheet) = body_sheet(doc, built, body) else {
            continue;
        };
        let Ok((_, flat)) = sheet.flat_body() else {
            continue;
        };
        let Some(shape) = built.shapes.iter_mut().find(|s| s.feature == body) else {
            continue;
        };
        let mesh = kangal_kernel::tess::tessellate(&flat.solid);
        let form = Form::new(mesh, &flat.solid.vertices);
        built.unfolded.push(body);
        *shape = Shape::new(ShapeData {
            feature: body,
            solid: flat.solid,
            mesh: form.mesh(),
            faces: flat.faces,
            merged: Vec::new(),
            lone: Vec::new(),
            moved: None,
            index: form.index(),
            from: None,
        });
    }
}
