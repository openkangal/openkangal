// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mirror, Rectangular Pattern, Circular Pattern (with crowns) and User
//! Pattern (docs/design/features.md §13).
//!
//! A pattern copies its **object** at its **instances**: the current solid
//! of its body (no feature listed), or the tools of the listed features
//! (Pad, Pocket, Shaft, Groove, Hole) as the update built them
//! (`Build::tools`), each united or subtracted like its original. Instance 1
//! is the original, which stays; every other instance is a rigid motion (a
//! mirror for Mirror) of it, made with `Solid::transformed` and the kernel
//! booleans. The faces of copy `n` are named after the faces they copy
//! (`FaceName::copied`), so later features find them again after a rebuild.
//! With Keep specifications a pad or pocket is not copied: its tool is built
//! again with the profile moved to the instance and its limits resolved
//! there (`extrude::tool_moved`).

use crate::body::{self, Body, Failure};
use crate::build::Build;
use crate::doc::{
    row_offset, CircPattern, Document, FeatureId, FeatureKind, Mirror, OnMiss, PatternDirection,
    RectPattern, Reference, UserPattern, MAX_INSTANCES,
};
use crate::effect::{self, Copies};
use crate::naming::FaceName;
use crate::sketch::{Sketch, SketchEntity};
use crate::transformation::{self, Geometry};
use glam::DVec2;
use glam::DVec3;
use kangal_kernel::boolean::Operation;
use kangal_kernel::brep::Solid;
use kangal_kernel::transform::Transform;
use std::f64::consts::TAU;
use std::sync::Arc;

mod along;
mod batches;
mod changes;
mod fill;
mod grow;
mod misses;
mod places;
mod table;
pub use along::is_curve;
pub use batches::set_batching;
use grow::CopyTools;
pub use places::{sizes as grown_sizes, table_note};

/// One copy: its instance number and the motion from the original.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CopyAt {
    pub number: u32,
    pub transform: Transform,
}

/// What a pattern copies: the current solid, or the pieces of the features
/// it lists.
#[derive(Clone, Debug)]
pub enum Object {
    Solid,
    Features(Vec<Piece>),
}

/// Where a pattern put a copy of what it copies: the source feature of a
/// tool piece (`None`: the whole current solid), the instance number and
/// the motion from the source's own result. The update moves the threads
/// carried by the source along (thread_tap.md, "Patterns"). `direct` is
/// false for a piece of a listed pattern's copy: the faces of such a copy
/// are not named after the source's faces alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub source: Option<FeatureId>,
    pub number: u32,
    pub transform: Transform,
    pub direct: bool,
}

/// One thing a pattern applies at every copy, in tree order: a tool united
/// or subtracted, or a dress-up re-applied where its edges lie
/// (features.md §13, "Dress-ups and patterns as objects"). A listed pattern
/// gives the pieces of all its instances.
#[derive(Clone, Debug)]
pub struct Piece {
    /// The feature that made it (a Pad, Pocket, Shaft, Groove, Hole,
    /// Chamfer or Edge Fillet).
    pub source: FeatureId,
    /// Where it lies from the source's own result: the identity for a
    /// listed feature, an instance's motion for a piece of a listed
    /// pattern.
    pub at: Transform,
    pub what: What,
}

#[derive(Clone, Debug)]
pub enum What {
    /// The tool, already at `at` (named as the listed pattern's copy there),
    /// and whether it adds material.
    Tool { tool: Arc<Body>, adds: bool },
    /// A dress-up: re-applied at each copy to the edges found at its
    /// selected edges moved by `at` and the copy's motion.
    DressUp(Arc<crate::dress_up::Recipe>),
}

impl Piece {
    fn tool(&self) -> Option<&Arc<Body>> {
        match &self.what {
            What::Tool { tool, .. } => Some(tool),
            What::DressUp(_) => None,
        }
    }
}

/// The body a pattern works on: the body of `feature`, or for a pattern
/// being created (`None`), the In Work Object's body.
fn body_of(doc: &Document, feature: Option<FeatureId>) -> Option<FeatureId> {
    match feature {
        Some(id) => doc.body_of(id),
        None => doc.in_work_body(),
    }
}

/// Does the kind make a tool a pattern can re-apply, and does that tool add
/// material? Every feature the update applies through a tool of its own
/// (`build/apply.rs`), so also those that make their solid of surfaces, of
/// other bodies or of a file.
pub fn tool_sign(kind: &FeatureKind) -> Option<bool> {
    match kind {
        FeatureKind::MouldHoles(x) => Some(x.adds()),
        FeatureKind::Pad(_)
        | FeatureKind::Shaft(_)
        | FeatureKind::Stiffener(_)
        | FeatureKind::Rib(_)
        | FeatureKind::MultiSections(_)
        | FeatureKind::ThickSurface(_)
        | FeatureKind::Layup(_)
        | FeatureKind::CloseSurface(_)
        | FeatureKind::SolidCombine(_)
        | FeatureKind::SolidConversion(_)
        | FeatureKind::BladedWheel(_)
        | FeatureKind::Volute(_)
        | FeatureKind::Lens(_)
        | FeatureKind::StandardPart(_)
        | FeatureKind::Frame(_)
        | FeatureKind::CableBundle(_)
        | FeatureKind::PipeRun(_)
        | FeatureKind::Hose(_)
        | FeatureKind::Piece(_)
        | FeatureKind::MouldHalves(_)
        | FeatureKind::DatumSolid(_) => Some(true),
        FeatureKind::Pocket(_)
        | FeatureKind::Groove(_)
        | FeatureKind::Hole(_)
        | FeatureKind::Slot(_)
        | FeatureKind::RemovedMultiSections(_) => Some(false),
        _ => None,
    }
}

/// Can a pattern copy features of this kind: a feature with a tool, a
/// dress-up, or another pattern (not a transformation of the body or a
/// boolean)?
pub fn copyable(kind: &FeatureKind) -> bool {
    tool_sign(kind).is_some()
        || kind.is_dress_up()
        || kind.is_pattern()
        || changes::by_change(kind)
        || crate::sheet_metal::is_copied(kind)
}

/// Why `object` cannot be an object of the pattern `feature` (`None` for a
/// pattern being created).
pub fn object_check(
    doc: &Document,
    feature: Option<FeatureId>,
    object: FeatureId,
) -> Result<(), &'static str> {
    let f = doc.feature(object).ok_or("err_ref_missing")?;
    if body_of(doc, feature) != doc.body_of(object) {
        return Err("err_pattern_other_body");
    }
    if let FeatureKind::ThreadTap(t) = &f.kind {
        // A thread changes no solid: it stands for the feature that made
        // its face, which the pattern copies with the thread on it
        // (thread_tap.md, "Patterns").
        if let Some(me) = feature {
            if object == me || doc.is_downstream(object, me) {
                return Err("err_ref_later");
            }
        }
        let support = thread_support(t).ok_or("err_pattern_object_thread")?;
        return object_check(doc, feature, support);
    }
    if !copyable(&f.kind) {
        return Err("err_pattern_object_kind");
    }
    if f.kind.is_pattern() && crate::sheet_metal::is_step(doc, &f.kind) {
        return Err("err_sm_pattern_of_step");
    }
    if let Some(me) = feature {
        if object == me || doc.is_downstream(object, me) {
            return Err("err_ref_later");
        }
    }
    Ok(())
}

/// The feature whose face a thread is on, when that face is one of its
/// own (not a face of a pattern's copy): a pattern listing the thread
/// copies that feature, and a pattern copying that feature carries the
/// thread.
pub fn thread_support(t: &crate::doc::ThreadTap) -> Option<FeatureId> {
    match &t.lateral {
        Some(Reference::Sub(crate::naming::SubName::Face(face))) if face.instance.is_none() => {
            Some(face.feature)
        }
        _ => None,
    }
}

/// Did `feature` update with a result (a pattern or dress-up whose copy of
/// a dress-up was left out still did)?
fn made(built: &Build, feature: FeatureId) -> bool {
    built.members.iter().any(|m| m.0 == feature)
}

/// The object of a pattern, checked: the pieces of the listed features in
/// tree order, the features' tools as the update built them. A piece met
/// twice (a hole listed with the pattern of that hole) is applied once.
pub fn object(
    doc: &Document,
    built: &Build,
    feature: Option<FeatureId>,
    objects: &[FeatureId],
) -> Result<Object, Failure> {
    if objects.is_empty() {
        return Ok(Object::Solid);
    }
    let mut ordered = Vec::with_capacity(objects.len());
    for &id in objects {
        // A listed thread is checked, then copied with its feature.
        object_check(doc, feature, id).map_err(|key| named(doc, key, id))?;
        match doc.feature(id).map(|f| &f.kind) {
            Some(FeatureKind::ThreadTap(t)) => ordered.extend(thread_support(t)),
            _ => ordered.push(id),
        }
    }
    ordered.sort_by_key(|&id| doc.index(id).unwrap_or(usize::MAX));
    ordered.dedup();
    // A list: its first feature in the tree makes the shape the others
    // dress, so it cannot be a dress-up.
    if let [first, _, ..] = ordered[..] {
        if doc.feature(first).is_some_and(|f| f.kind.is_dress_up()) {
            return Err(named(doc, "err_pattern_list_dress_up_first", first));
        }
    }
    let mut pieces: Vec<Piece> = Vec::new();
    for id in ordered {
        object_check(doc, feature, id).map_err(|key| named(doc, key, id))?;
        for piece in pieces_of(doc, built, id)? {
            let seen = pieces.iter().any(|p| same_piece(p, &piece));
            if !seen {
                pieces.push(piece);
            }
        }
    }
    Ok(Object::Features(pieces))
}

/// Is it one piece met twice? What a feature took and what it added are two.
fn same_piece(a: &Piece, b: &Piece) -> bool {
    let adds = |p: &Piece| match &p.what {
        What::Tool { adds, .. } => Some(*adds),
        What::DressUp(_) => None,
    };
    a.source == b.source && adds(a) == adds(b) && coincident(&a.at, &[b.at])
}

/// The pieces of one listed feature (checked by [`object_check`]).
fn pieces_of(doc: &Document, built: &Build, id: FeatureId) -> Result<Vec<Piece>, Failure> {
    let f = doc.feature(id).ok_or("err_ref_missing")?;
    let failed = || named(doc, "err_pattern_object_failed", id);
    // Cutouts and stamps are copied as records of the sheet, by themselves.
    if crate::sheet_metal::is_copied(&f.kind) {
        return Err(named(doc, "err_sm_pattern_mixed", id));
    }
    if let Some(adds) = tool_sign(&f.kind) {
        // A feature whose tool was made but that the body could not take
        // failed: its copies are not made either.
        if built.failed(id) {
            return Err(failed());
        }
        let tool = built.tool(id).ok_or_else(failed)?;
        return Ok(vec![Piece {
            source: id,
            at: Transform::identity(),
            what: What::Tool { tool, adds },
        }]);
    }
    if !made(built, id) {
        return Err(failed());
    }
    if changes::by_change(&f.kind) {
        return changes::pieces(doc, built, id)?.ok_or_else(failed);
    }
    if f.kind.is_dress_up() {
        let input = built.input(doc, Some(id));
        let recipe = crate::dress_up::recipe(doc, built, &f.kind, id, input.as_deref())
            .map_err(|_| failed())?;
        return Ok(vec![Piece {
            source: id,
            at: Transform::identity(),
            what: What::DressUp(Arc::new(recipe)),
        }]);
    }
    // A pattern: its own pieces (instance 1), then those of every copy.
    // On a texture there is no body before it: its copies need none.
    let texture = doc.on_texture(id);
    let input = built.input(doc, Some(id));
    let nothing = Body::new(Solid::default(), Vec::new());
    let input = match input.as_deref() {
        Some(input) => input,
        None if texture => &nothing,
        None => return Err(failed()),
    };
    let inner = match object(doc, built, Some(id), f.kind.pattern_objects())? {
        Object::Solid => return Err(named(doc, "err_pattern_object_solid", id)),
        Object::Features(pieces) => pieces,
    };
    let centre = position_of(input, &Object::Features(inner.clone()), &f.kind);
    let before = (!texture).then_some(input);
    let copies =
        copies(doc, built, before, Some(id), &f.kind, centre).map_err(|key| named(doc, key, id))?;
    let inner = Object::Features(inner);
    let (copies, tools, _) = settled(doc, built, &f.kind, &inner, id, copies, input)?;
    let Object::Features(inner) = inner else {
        return Err(failed());
    };
    let mut out = inner.clone();
    for c in &copies {
        for (k, p) in inner.iter().enumerate() {
            let what = match &p.what {
                What::Tool { tool, adds } => What::Tool {
                    tool: Arc::new(tools.at(doc, built, (k, p), tool, id, c, input)?),
                    adds: *adds,
                },
                what @ What::DressUp(_) => what.clone(),
            };
            out.push(Piece {
                source: p.source,
                at: p.at.then(&c.transform),
                what,
            });
        }
    }
    Ok(out)
}

/// The copies that are made, with the tools they are made with, and what is to
/// be said of the others.
fn settled(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    object: &Object,
    feature: FeatureId,
    mut copies: Vec<CopyAt>,
    input: &Body,
) -> Result<(Vec<CopyAt>, CopyTools, Option<Failure>), Failure> {
    let keep = keeps_specs(kind);
    let (tools, refused) =
        grow::prepare(doc, built, kind, object, keep, feature, &mut copies, input)?;
    let rule = kind.copy_rules().map_or(OnMiss::Count, |r| r.on_miss);
    let all = &mut copies;
    let missed = misses::settle(rule, doc, built, object, &tools, feature, all, input)?;
    let rows = places::table_note(doc, kind);
    Ok((copies, tools, refused.or(rows).or(missed)))
}

/// A failure that names the feature it is about.
fn named(doc: &Document, key: &'static str, id: FeatureId) -> Failure {
    let name = doc
        .feature(id)
        .map_or_else(|| format!("#{}", id.0), |f| f.name.clone());
    Failure {
        key,
        detail: Some(body::Detail(vec![body::Word::Feature { id, name }])),
    }
}

/// What a reference gives at the pattern's place in the update.
fn geometry(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: Option<FeatureId>,
    reference: &Reference,
) -> Result<Geometry, &'static str> {
    transformation::resolve(doc, built, input, feature, reference)
}

/// Is `t` (nearly) one of `seen`? Coincident copies are not made.
fn coincident(t: &Transform, seen: &[Transform]) -> bool {
    seen.iter().any(|s| {
        (s.translation - t.translation).length() < 1e-9 * (1.0 + t.translation.length())
            && (0..3).all(|c| (s.rot.col(c) - t.rot.col(c)).length() < 1e-9)
    })
}

/// Keeps the copies that are neither removed nor coincident with the
/// original or an earlier copy.
fn keep(all: Vec<CopyAt>, skipped: &[u32]) -> Vec<CopyAt> {
    let mut seen = vec![Transform::identity()];
    let mut out = Vec::new();
    for c in all {
        if skipped.contains(&c.number) || coincident(&c.transform, &seen) {
            continue;
        }
        seen.push(c.transform);
        out.push(c);
    }
    out
}

/// The number of the instance in cell `cell` (0-based, in grid order) of a
/// pattern whose original is in cell `original`: the original is 1, the
/// other cells 2, 3, .. in grid order. With the original in the first cell
/// (the default position) this is `1 + cell`.
fn number_of(cell: u32, original: u32) -> u32 {
    if cell < original {
        cell + 2
    } else {
        cell + 1
    }
}

/// The copies of a rectangular pattern, numbered along the first direction
/// first ([`number_of`] the cell `i + j N1`). The original lies in row
/// `first.row` of the first direction and `second.row` of the second
///  (Position of Object in Pattern): the others are laid on both
/// sides of it. A direction along a curve starts at the place of it next to
/// `centre`, the object's position.
pub fn rect_copies(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: Option<FeatureId>,
    p: &RectPattern,
    centre: Option<DVec3>,
) -> Result<Vec<CopyAt>, &'static str> {
    let course = |d: &PatternDirection, missing| {
        along::Course::new(doc, built, input, feature, d, centre, missing)
    };
    let mut first = course(&p.first, "err_pattern_no_direction")?;
    let mut second = course(&p.second, "err_pattern_no_second_direction")?;
    let (n1, n2) = (first.count, second.count);
    if u64::from(n1) * u64::from(n2) > u64::from(MAX_INSTANCES) {
        return Err("err_pattern_too_many");
    }
    let (r1, r2) = (p.first.row, p.second.row);
    row_offset(0, n1, r1)?;
    row_offset(0, n2, r2)?;
    let original = (r1 - 1) + (r2 - 1) * n1;
    if p.rotation != 0.0 && (n1 > 1 || n2 > 1) {
        // The plane of the directions, whether or not both make copies.
        let along = |d: &PatternDirection| {
            let r = d.reference.as_ref()?;
            geometry(doc, built, input, feature, r).ok()?.direction()
        };
        let normal = along(&p.first)
            .zip(along(&p.second))
            .and_then(|(a, b)| a.cross(b).try_normalize())
            .ok_or("err_pattern_rotation")?;
        let turn = glam::DQuat::from_axis_angle(normal, p.rotation);
        first.direction = turn * first.direction;
        second.direction = turn * second.direction;
    }
    if p.stagger.is_some() && n2 > 1 && n1 <= 1 {
        return Err("err_pattern_stagger");
    }
    let mut all = Vec::new();
    for j in 0..n2 {
        for i in 0..n1 {
            let cell = i + j * n1;
            if cell == original {
                continue;
            }
            all.push(CopyAt {
                number: number_of(cell, original),
                transform: first
                    .motion(p.first.offset(i, n1, first.spacing)? + p.stagger_of(j, first.spacing))?
                    .then(&second.motion(p.second.offset(j, n2, second.spacing)?)?),
            });
        }
    }
    Ok(keep(all, &p.skipped))
}

/// The copies of a circular pattern: copy [`number_of`] the cell `k + c n`
/// turned by `k` angular spacings about the axis on circle `c` (Crown
/// Definition: moved `c` radial steps outward along the direction from the
/// axis to the object's position `centre`), both counted from the
/// original's place, all of it again in every row along the axis (`axial`)
/// (Position of Object in Pattern: `row` and
/// `crown.row`; the default, 1, is the first). Without radial alignment an instance keeps
/// the original's orientation: its position moves, it does not turn.
pub fn circ_copies(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: Option<FeatureId>,
    p: &CircPattern,
    centre: Option<DVec3>,
) -> Result<Vec<CopyAt>, &'static str> {
    let (n, step) = p.layout()?;
    let (circles, radial_step) = p.crown.layout()?;
    let rows = p.axial.layout()?;
    if p.count()? <= 1 {
        return Ok(Vec::new());
    }
    let reference = p.axis.as_ref().ok_or("err_pattern_no_axis")?;
    let (origin, dir) = geometry(doc, built, input, feature, reference)?
        .axis()
        .ok_or("err_ref_not_axis")?;
    let dir = dir.normalize();
    let aligned = p.crown.radial_alignment;
    // The object's position and the radial direction through it.
    let (p0, radial) = match centre {
        Some(c) => {
            let d = c - origin;
            (c, (d - dir * dir.dot(d)).try_normalize())
        }
        None => (origin, None),
    };
    let outward = if rows > 1 { p.axial.outward } else { 0.0 };
    if (circles > 1 || outward != 0.0) && radial.is_none() {
        return Err("err_pattern_crown_on_axis");
    }
    let radial = radial.unwrap_or(DVec3::ZERO);
    let sign = if p.reversed { -1.0 } else { 1.0 };
    let (row, ring) = (p.row, p.crown.row);
    row_offset(0, n, row)?;
    row_offset(0, circles, ring)?;
    let original = (row - 1) + (ring - 1) * n;
    let mut all = Vec::new();
    let places = (0..rows).flat_map(|a| (0..circles).map(move |c| (a, c)));
    for (a, c) in places {
        let circle = row_offset(c, circles, ring)? * radial_step;
        let along = f64::from(a);
        let offset = radial * (circle + along * outward) + dir * (along * p.axial.spacing);
        let turned = p.axial.turned(a) * step;
        for k in 0..n {
            let cell = k + (c + a * circles) * n;
            if cell == original {
                continue;
            }
            // Whole turns are taken out, so that a copy at 360 degrees is
            // seen to coincide with the original.
            let angle = (p.offset(k, n, step)? + turned).rem_euclid(TAU) * sign;
            let turn = Transform::rotation(origin, dir, angle).ok_or("err_ref_not_axis")?;
            let transform = if aligned {
                Transform::translation(offset).then(&turn)
            } else {
                Transform::translation(turn.point(p0 + offset) - p0)
            };
            all.push(CopyAt {
                number: number_of(cell, original),
                transform,
            });
        }
    }
    Ok(keep(all, &p.skipped))
}

/// The point elements of a sketch that place a user pattern's instances,
/// in element order (construction points too).
pub fn user_points(sketch: &Sketch) -> Vec<DVec2> {
    sketch
        .elements
        .iter()
        .filter_map(|e| match e.curve {
            SketchEntity::Point { p } => Some(p),
            _ => None,
        })
        .collect()
}

/// Where the anchor of a user pattern is: the given point, or the object's
/// position `centre` (its centre of gravity, see `position_of`) projected
/// onto the positions' sketch plane.
fn user_anchor(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: Option<FeatureId>,
    p: &UserPattern,
    plane: &kangal_kernel::geom::Plane,
    centre: Option<DVec3>,
) -> Result<DVec3, &'static str> {
    match &p.anchor {
        Some(r) => match geometry(doc, built, input, feature, r)? {
            Geometry::Point(a) => Ok(a),
            _ => Err("err_pattern_anchor_not_point"),
        },
        None => {
            let c = centre.ok_or("err_pattern_no_body")?;
            let n = plane.normal();
            Ok(c - n * n.dot(c - plane.origin))
        }
    }
}

/// The copies of a user pattern: copy `1 + k` moved from the anchor to the
/// `k`-th point of the positions' sketch (no turn).
pub fn user_copies(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: Option<FeatureId>,
    p: &UserPattern,
    centre: Option<DVec3>,
) -> Result<Vec<CopyAt>, &'static str> {
    if let Some(own) = &p.places {
        return places::copies(doc, built, input, feature, p, own, centre);
    }
    let positions = p.positions.ok_or("err_pattern_no_positions")?;
    if let Some(me) = feature {
        if doc.is_downstream(positions, me) {
            return Err("err_ref_later");
        }
    }
    if let Some(points) = feature_points(doc, built, positions) {
        return point_copies(doc, built, input, feature, p, centre, &points?);
    }
    let sketch = doc.sketch(positions).ok_or("err_ref_missing")?;
    let points = user_points(sketch);
    if points.len() + 1 > MAX_INSTANCES as usize {
        return Err("err_pattern_too_many");
    }
    let plane = crate::build::profile_plane(doc, built, positions)?;
    let anchor = user_anchor(doc, built, input, feature, p, &plane, centre)?;
    let all = points
        .iter()
        .enumerate()
        .map(|(k, q)| CopyAt {
            number: 2 + k as u32,
            transform: Transform::translation(plane.point(*q, 0.0) - anchor),
        })
        .collect();
    Ok(keep(all, &p.skipped))
}

/// The plane the points of an Artisan feature lie in: through the first,
/// square to the widest triangle they make; square to Z when they are on
/// a line (or fewer than three).
fn points_plane(points: &[DVec3]) -> (DVec3, DVec3) {
    let Some(&o) = points.first() else {
        return (DVec3::ZERO, DVec3::Z);
    };
    let far = points
        .iter()
        .copied()
        .max_by(|a, b| (*a - o).length().total_cmp(&(*b - o).length()))
        .unwrap_or(o);
    let normal = points
        .iter()
        .map(|q| (far - o).cross(*q - o))
        .max_by(|a, b| a.length().total_cmp(&b.length()))
        .and_then(|n| n.try_normalize())
        .filter(|_| (far - o).length() > 1e-9)
        .unwrap_or(DVec3::Z);
    // One sense for the same points, whatever their order.
    let normal = if normal.dot(DVec3::Z) < 0.0
        || (normal.z == 0.0 && (normal.y < 0.0 || (normal.y == 0.0 && normal.x < 0.0)))
    {
        -normal
    } else {
        normal
    };
    (o, normal)
}

/// Can feature `id` give a user pattern its positions (features.md §13)?
/// What publishes points does: a sketch (its point elements; the dialog
/// edits it), a reference point, an Artisan graph with a point output
/// (artisan-core.md §6). The positions box and the build ask this one
/// place, so a feature the box takes is one the pattern reads. Cheap: no
/// graph is evaluated.
pub fn gives_positions(doc: &Document, id: FeatureId) -> bool {
    match doc.feature(id).map(|f| &f.kind) {
        Some(FeatureKind::Sketch(_) | FeatureKind::RefPoint(_)) => true,
        Some(FeatureKind::Artisan(a)) => a
            .graph
            .graph
            .outputs
            .iter()
            .any(|o| o.kind == kangal_artisan::OutputKind::Point),
        _ => false,
    }
}

/// The points a feature other than a sketch gives a user pattern's
/// positions, in the model: an Artisan graph's published points (evaluated
/// now), a reference point. `None` for a sketch (read in its plane,
/// [`user_copies`]) and for features that give no points.
pub fn feature_points(
    doc: &Document,
    built: &Build,
    id: FeatureId,
) -> Option<Result<Vec<DVec3>, &'static str>> {
    match &doc.feature(id)?.kind {
        FeatureKind::Artisan(_) => Some(
            crate::artisan::points_of(doc, Some(built), id)?.map_err(|_| "err_artisan_positions"),
        ),
        FeatureKind::RefPoint(_) => {
            Some(match crate::reference::feature_geometry(doc, built, id) {
                Ok(crate::reference::Resolved::Point(q)) => Ok(vec![q]),
                Ok(_) => Err("err_upstream"),
                Err(e) => Err(e),
            })
        }
        _ => None,
    }
}

/// The copies of a user pattern placed on points in the model (an Artisan
/// feature's published points, a reference point: [`feature_points`]):
/// copy `2 + k` moves the anchor to the `k`-th point. Without an anchor it
/// is the object's position brought into the points' plane, as onto a
/// positions sketch. A point at the anchor itself makes no copy: the
/// original is there.
fn point_copies(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: Option<FeatureId>,
    p: &UserPattern,
    centre: Option<DVec3>,
    points: &[DVec3],
) -> Result<Vec<CopyAt>, &'static str> {
    if points.len() + 1 > MAX_INSTANCES as usize {
        return Err("err_pattern_too_many");
    }
    let (origin, normal) = points_plane(points);
    let anchor = match &p.anchor {
        Some(_) => user_anchor(
            doc,
            built,
            input,
            feature,
            p,
            &kangal_kernel::geom::Plane::XY,
            centre,
        )?,
        None => {
            let c = centre.ok_or("err_pattern_no_body")?;
            c - normal * normal.dot(c - origin)
        }
    };
    let all = points
        .iter()
        .enumerate()
        .filter(|(_, q)| (**q - anchor).length() > 1e-6)
        .map(|(k, q)| CopyAt {
            number: 2 + k as u32,
            transform: Transform::translation(*q - anchor),
        })
        .collect();
    Ok(keep(all, &p.skipped))
}

/// The instances a user pattern makes, the original and removed ones
/// included: one more than its positions' points, less a point of an
/// Artisan feature where the original lies (it makes no copy). From the
/// built part; `None` when it is not known.
pub fn user_instance_count(doc: &Document, built: &Build, id: FeatureId) -> Option<u32> {
    let f = doc.feature(id)?;
    let FeatureKind::UserPattern(p) = &f.kind else {
        return None;
    };
    if p.places.is_none() {
        let numbers = doc.user_positions_numbers(p.positions?)?;
        if doc.sketch(p.positions?).is_some() {
            return Some(numbers);
        }
    }
    let input = built.input(doc, Some(id));
    let points = instance_points(doc, built, &f.kind, Some(id), input.as_deref());
    (!points.is_empty()).then_some(points.len() as u32)
}

/// Where each instance of a pattern is shown for removing it (the dialog,
/// features.md §13): the object's position moved by each copy, with its
/// number, and whether it is removed. The original (1) is first.
pub fn instance_points(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    editing: Option<FeatureId>,
    input: Option<&Body>,
) -> Vec<(u32, DVec3, bool)> {
    let Some(input) = input else {
        return Vec::new();
    };
    let centre = match crate::sheet_metal::is_cut_pattern(doc, kind) {
        true => crate::sheet_metal::cut_centre(doc, built, kind, editing),
        false => match object(doc, built, editing, kind.pattern_objects()) {
            Ok(object) => position_of(input, &object, kind),
            Err(_) => None,
        },
    };
    let Some(centre) = centre else {
        return Vec::new();
    };
    // Every copy, the removed ones too.
    let mut all_kind = kind.clone();
    match &mut all_kind {
        FeatureKind::RectPattern(p) => p.skipped.clear(),
        FeatureKind::CircPattern(p) => p.skipped.clear(),
        FeatureKind::UserPattern(p) => p.skipped.clear(),
        _ => {}
    }
    let Ok(all) = copies(doc, built, Some(input), editing, &all_kind, Some(centre)) else {
        return Vec::new();
    };
    let skipped = kind.pattern_skipped();
    std::iter::once((1, centre, false))
        .chain(all.iter().map(|c| {
            (
                c.number,
                c.transform.point(centre),
                skipped.contains(&c.number),
            )
        }))
        .collect()
}

/// Whether the instances of a rectangular pattern overlap each other: the
/// box of the object's tools, moved by every copy, meets another copy's box
/// (or the original's) by more than a hair. A cheap warning for spacings
/// smaller than the feature (the instances fuse into one block). `false` for
/// the whole solid as object, for other kinds, and when nothing is known.
pub fn instances_overlap(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    editing: Option<FeatureId>,
    input: Option<&Body>,
) -> bool {
    let FeatureKind::RectPattern(_) = kind else {
        return false;
    };
    let Some(input) = input else {
        return false;
    };
    let Ok(Object::Features(pieces)) = object(doc, built, editing, kind.pattern_objects()) else {
        return false;
    };
    let Some((lo, hi)) = pieces
        .iter()
        .filter_map(|p| body::bounds(&p.tool()?.solid))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    else {
        return false;
    };
    let middle = (lo + hi) / 2.0;
    let Ok(all) = copies(doc, built, Some(input), editing, kind, Some(middle)) else {
        return false;
    };
    let size = hi - lo;
    let offsets: Vec<DVec3> = std::iter::once(DVec3::ZERO)
        .chain(all.iter().map(|c| c.transform.point(middle) - middle))
        .collect();
    let slack = 1e-6 * (1.0 + size.max_element());
    offsets.iter().enumerate().any(|(i, a)| {
        offsets[i + 1..].iter().any(|b| {
            let d = (*b - *a).abs();
            d.x < size.x - slack && d.y < size.y - slack && d.z < size.z - slack
        })
    })
}

/// The object's position: the centre of its box (the body's solid, or the
/// tools of the features it lists and the edges of its dress-ups).
pub fn centre_of(input: &Body, object: &Object) -> Option<DVec3> {
    let boxes: Vec<(DVec3, DVec3)> = match object {
        Object::Solid => body::bounds(&input.solid).into_iter().collect(),
        Object::Features(pieces) => pieces
            .iter()
            .flat_map(|p| match &p.what {
                What::Tool { tool, .. } => body::bounds(&tool.solid).into_iter().collect(),
                What::DressUp(recipe) => recipe
                    .points(&p.at)
                    .into_iter()
                    .map(|q| (q, q))
                    .collect::<Vec<_>>(),
            })
            .collect(),
    };
    let (lo, hi) = boxes
        .into_iter()
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
    Some((lo + hi) / 2.0)
}

/// The object's centre of gravity: of the body's solid, or of the tools of
/// the features it lists, weighted by their volumes. `None` when it has no
/// solid with a volume (dress-ups only).
pub fn centroid_of(input: &Body, object: &Object) -> Option<DVec3> {
    let solids: Vec<&Solid> = match object {
        Object::Solid => vec![&input.solid],
        Object::Features(pieces) => pieces
            .iter()
            .filter_map(|p| match &p.what {
                What::Tool { tool, .. } => Some(&tool.solid),
                What::DressUp(_) => None,
            })
            .collect(),
    };
    let (sum, volume) = solids
        .into_iter()
        .filter_map(kangal_kernel::measure::solid_properties)
        .filter(|m| m.volume.abs() > 1e-12)
        .fold((DVec3::ZERO, 0.0), |(s, v), m| {
            (s + m.centroid * m.volume, v + m.volume)
        });
    (volume.abs() > 1e-12).then(|| sum / volume)
}

/// The object's position for a pattern kind: a user pattern without an anchor
/// puts the object's centre of gravity on each position (the box centre when
/// the object has no volume); the other kinds use the box centre.
pub fn position_of(input: &Body, object: &Object, kind: &FeatureKind) -> Option<DVec3> {
    match kind {
        FeatureKind::UserPattern(p) if p.anchor.is_none() => {
            centroid_of(input, object).or_else(|| centre_of(input, object))
        }
        _ => centre_of(input, object),
    }
}

/// The copy of a mirror: instance 2, the image in the mirroring plane.
pub fn mirror_copies(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: Option<FeatureId>,
    m: &Mirror,
) -> Result<Vec<CopyAt>, &'static str> {
    match geometry(doc, built, input, feature, &m.element)? {
        Geometry::Plane(plane) => Ok(vec![CopyAt {
            number: 2,
            transform: Transform::mirror(&plane),
        }]),
        _ => Err("err_ref_not_plane"),
    }
}

/// The copies of any pattern kind; `centre` is the object's position.
pub fn copies(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: Option<FeatureId>,
    kind: &FeatureKind,
    centre: Option<DVec3>,
) -> Result<Vec<CopyAt>, &'static str> {
    match kind {
        FeatureKind::RectPattern(p) => rect_copies(doc, built, input, feature, p, centre),
        FeatureKind::CircPattern(p) => circ_copies(doc, built, input, feature, p, centre),
        FeatureKind::UserPattern(p) => user_copies(doc, built, input, feature, p, centre),
        FeatureKind::Mirror(m) => mirror_copies(doc, built, input, feature, m),
        _ => Err("err_bool_input"),
    }
}

/// The tools a pattern or mirror acting on a Generative Texture result applies
/// (texture_ops.rs): the tools of its listed features moved to every copy but
/// the original (which its own feature applied), named as the copies of `me`.
/// Its objects are Pads, Pockets, Shafts, Grooves and Holes on the same texture
/// (in the same geometrical set); the whole result is not patterned (it has no
/// B-rep to copy and nothing to copy it into), nor are specifications kept.
pub fn texture_tools(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    me: FeatureId,
    editing: Option<FeatureId>,
) -> Result<Vec<crate::texture_ops::Tool>, Failure> {
    let objects = kind.pattern_objects();
    if objects.is_empty() {
        return Err("err_tex_pattern_whole".into());
    }
    if keeps_specs(kind) {
        return Err("err_tex_keep_specs".into());
    }
    if kind.copy_rules().is_some_and(|r| !r.sizes.is_empty()) {
        return Err("err_tex_pattern_sizes".into());
    }
    let set = match editing {
        Some(id) if doc.feature(id).is_some() => doc.container_of(id),
        _ => doc.in_work_container(),
    };
    for &id in objects {
        let ok = doc.on_texture(id)
            && doc.container_of(id) == set
            && doc
                .feature(id)
                .is_some_and(|f| tool_sign(&f.kind).is_some() || f.kind.is_pattern());
        if !ok {
            return Err(named(doc, "err_tex_pattern_object", id));
        }
    }
    let object = object(doc, built, editing, objects)?;
    let Object::Features(pieces) = &object else {
        return Err("err_tex_pattern_whole".into());
    };
    let empty = Body::new(Solid::default(), Vec::new());
    let centre = position_of(&empty, &object, kind);
    let copies = copies(doc, built, None, editing, kind, centre)?;
    let mut out = Vec::new();
    for c in &copies {
        for p in pieces {
            if let What::Tool { tool, adds } = &p.what {
                out.push((Arc::new(copy_of(tool, me, c.number, &c.transform)), *adds));
            }
        }
    }
    Ok(out)
}

/// Does the pattern keep the specifications of its objects?
fn keeps_specs(kind: &FeatureKind) -> bool {
    match kind {
        FeatureKind::RectPattern(p) => p.keep_specs,
        FeatureKind::CircPattern(p) => p.keep_specs,
        FeatureKind::UserPattern(p) => p.keep_specs,
        _ => false,
    }
}

/// The faces of `body` named as those of copy `number` of `pattern`.
fn renamed(body: Body, pattern: FeatureId, number: u32) -> Body {
    Body {
        faces: body
            .faces
            .iter()
            .map(|f| f.copied(pattern, number))
            .collect(),
        merged: copied_merged(&body, pattern, number),
        lone: Vec::new(),
        solid: body.solid,
    }
}

/// The names merged into faces of `body` ([`Body::merged`]), as those of
/// copy `number` of `pattern`.
fn copied_merged(body: &Body, pattern: FeatureId, number: u32) -> Vec<(usize, FaceName)> {
    body.merged
        .iter()
        .map(|(f, name)| (*f, name.copied(pattern, number)))
        .collect()
}

/// Keep specifications: the tool of `piece` built again at copy `c`, its
/// limits resolved there against `input` (the body at the pattern's
/// place). A pad or pocket is rebuilt (its profile moved by the piece's
/// place and the copy's motion); a feature without limits (a shaft, a rib, a
/// thick surface) is copied; a hole is drilled again.
fn kept_tool(
    doc: &Document,
    built: &Build,
    piece: &Piece,
    pattern: FeatureId,
    c: &CopyAt,
    input: &Body,
) -> Result<Body, Failure> {
    let object = piece.source;
    let kind = doc
        .feature(object)
        .map(|f| &f.kind)
        .ok_or("err_ref_missing")?;
    match (kind, &piece.what) {
        (FeatureKind::Pad(ext) | FeatureKind::Pocket(ext), What::Tool { .. }) => {
            let k = if matches!(kind, FeatureKind::Pad(_)) {
                crate::extrude::Kind::Pad
            } else {
                crate::extrude::Kind::Pocket
            };
            let motion = piece.at.then(&c.transform);
            let rebuilt =
                crate::extrude::tool_moved(doc, built, ext, k, object, Some(input), &motion)
                    .map_err(|f| at_instance(f, c.number))?;
            Ok(renamed(rebuilt, pattern, c.number))
        }
        (FeatureKind::Hole(hole), What::Tool { .. }) => {
            let motion = piece.at.then(&c.transform);
            let rebuilt = crate::hole::tool_moved(doc, built, hole, object, Some(input), &motion)
                .map_err(|f| at_instance(f, c.number))?;
            Ok(renamed(rebuilt, pattern, c.number))
        }
        (
            FeatureKind::Shaft(_)
            | FeatureKind::Groove(_)
            | FeatureKind::Stiffener(_)
            | FeatureKind::Rib(_)
            | FeatureKind::Slot(_)
            | FeatureKind::MultiSections(_)
            | FeatureKind::RemovedMultiSections(_)
            | FeatureKind::ThickSurface(_)
            | FeatureKind::Layup(_)
            | FeatureKind::CloseSurface(_)
            | FeatureKind::SolidCombine(_)
            | FeatureKind::SolidConversion(_)
            | FeatureKind::BladedWheel(_)
            | FeatureKind::Volute(_)
            | FeatureKind::MouldHoles(_)
            | FeatureKind::Lens(_)
            | FeatureKind::StandardPart(_)
            | FeatureKind::Frame(_)
            | FeatureKind::CableBundle(_)
            | FeatureKind::PipeRun(_)
            | FeatureKind::Hose(_)
            | FeatureKind::Piece(_)
            | FeatureKind::MouldHalves(_)
            | FeatureKind::DatumSolid(_),
            What::Tool { tool, .. },
        ) => Ok(copy_of(tool, pattern, c.number, &c.transform)),
        _ => Err(named(doc, "err_pattern_keep_specs_kind", object)),
    }
}

/// `f` with the instance it is about: its number after the reason's words.
fn at_instance(f: Failure, number: u32) -> Failure {
    let mut words = f.detail.map(|d| d.0).unwrap_or_default();
    if !words.is_empty() {
        words.push(body::Word::Sep("; "));
    }
    words.push(body::Word::Raw(format!("#{number}")));
    Failure {
        key: f.key,
        detail: Some(body::Detail(words)),
    }
}

/// `body` moved by `t`, its faces named as those of copy `number` of
/// `pattern`.
fn copy_of(body: &Body, pattern: FeatureId, number: u32, t: &Transform) -> Body {
    Body {
        solid: body.solid.transformed(t),
        faces: body
            .faces
            .iter()
            .map(|f| f.copied(pattern, number))
            .collect(),
        merged: copied_merged(body, pattern, number),
        lone: Vec::new(),
    }
}

/// The body after the pattern `kind` (`feature`; `FeatureId(0)` for a
/// pattern being created, with `editing` its place) on `input`.
pub fn result(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    feature: FeatureId,
    editing: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    noted(doc, built, kind, feature, editing, input).map(|(body, _)| body)
}

/// [`result`], and why a copy of a dress-up was left out when one was (the
/// first such reason: the pattern is made without it), or how many copies
/// changed nothing.
pub fn noted(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    feature: FeatureId,
    editing: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<(Body, Option<Failure>), Failure> {
    patterned(doc, built, kind, feature, editing, input).map(|(body, note, _)| (body, note))
}

/// What a pattern made: the body, why a copy of a dress-up was left out or
/// how many copies changed nothing, where each copy of the object went.
type Made = (Body, Option<Failure>, Vec<Placement>);

/// [`noted`], with the placements of the copies.
fn patterned(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    feature: FeatureId,
    editing: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Made, Failure> {
    if crate::sheet_metal::is_step(doc, kind) {
        for id in kind.pattern_objects() {
            object_check(doc, editing, *id).map_err(|key| named(doc, key, *id))?;
        }
        let (body, note) = crate::sheet_metal::preview_noted(doc, built, editing, kind.clone())?;
        return Ok((body, note, Vec::new()));
    }
    let input = input.ok_or("err_pattern_no_body")?;
    let object = object(doc, built, editing, kind.pattern_objects())?;
    let keep_specs = keeps_specs(kind);
    if keep_specs && matches!(object, Object::Solid) {
        return Err("err_pattern_keep_specs_solid".into());
    }
    // A User Pattern keeps specifications of one feature only.
    if keep_specs && matches!(kind, FeatureKind::UserPattern(_)) && kind.pattern_objects().len() > 1
    {
        return Err("err_pattern_keep_specs_list".into());
    }
    let centre = position_of(input, &object, kind);
    let copies = copies(doc, built, Some(input), editing, kind, centre)?;
    let (copies, tools, told) = settled(doc, built, kind, &object, feature, copies, input)?;
    let placed = placements(&object, &copies);
    // Disjoint instances in a few booleans; anything that does not go
    // through cleanly there is done one instance at a time below, so its
    // result, or its failure, is exactly the sequential one.
    if batches::on() {
        if let Some((out, note)) =
            batches::batched(doc, built, &object, &tools, feature, &copies, input)
        {
            return Ok((out, told.or(note), placed));
        }
    }
    sequential(doc, built, &object, &tools, feature, &copies, input)
        .map(|(body, note)| (body, told.or(note), placed))
}

/// Where every copy put the object: the whole solid, or each tool piece
/// (a dress-up carries no thread).
fn placements(object: &Object, copies: &[CopyAt]) -> Vec<Placement> {
    let mut out = Vec::new();
    // What a feature took and what it added go to one place.
    let once = |p: &Piece, adds: bool| {
        let taken = |q: &Piece| matches!(q.what, What::Tool { adds: false, .. });
        let Object::Features(pieces) = object else {
            return true;
        };
        !adds
            || !pieces
                .iter()
                .any(|q| q.source == p.source && taken(q) && coincident(&q.at, &[p.at]))
    };
    for c in copies {
        match object {
            Object::Solid => out.push(Placement {
                source: None,
                number: c.number,
                transform: c.transform,
                direct: true,
            }),
            Object::Features(pieces) => {
                let own =
                    |p: &&Piece| matches!(&p.what, What::Tool { adds, .. } if once(*p, *adds));
                for p in pieces.iter().filter(own) {
                    out.push(Placement {
                        source: Some(p.source),
                        number: c.number,
                        transform: p.at.then(&c.transform),
                        direct: coincident(&p.at, &[Transform::identity()]),
                    });
                }
            }
        }
    }
    out
}

/// The pattern applied one instance (and one object) at a time. A copy of
/// a dress-up that cannot be made is left out, the first reason kept.
fn sequential(
    doc: &Document,
    built: &Build,
    object: &Object,
    tools: &CopyTools,
    feature: FeatureId,
    copies: &[CopyAt],
    input: &Body,
) -> Result<(Body, Option<Failure>), Failure> {
    let mut out = input.clone();
    let mut note = None;
    let mut worked = Copies::default();
    let mut meet = |op, out: &Body, copy: &Body, c: &CopyAt, empty: &'static str| {
        let (body, effect) = effect::combine(doc, op, out, copy)?.ok_or(empty)?;
        worked.met(out, copy, &effect, std::iter::once((c.number, &copy.solid)));
        Ok::<Body, Failure>(body)
    };
    let mut dressed = Vec::new();
    for (k, c) in copies.iter().enumerate() {
        crate::progress::part(k, copies.len());
        match object {
            Object::Solid => {
                let copy = copy_of(input, feature, c.number, &c.transform);
                out = meet(Operation::Unite, &out, &copy, c, "err_bool_result")?;
            }
            Object::Features(pieces) => {
                for (index, piece) in pieces.iter().enumerate() {
                    let (tool, adds) = match &piece.what {
                        What::Tool { tool, adds } => (tool, *adds),
                        What::DressUp(recipe) => {
                            let motion = piece.at.then(&c.transform);
                            match crate::dress_up::reapply(
                                doc, recipe, &motion, &out, feature, c.number,
                            ) {
                                Ok(body) => {
                                    out = body;
                                    dressed.push(c.number);
                                }
                                Err(f) => {
                                    note.get_or_insert_with(|| left_out(doc, recipe.feature, c, f));
                                }
                            }
                            continue;
                        }
                    };
                    let copy = tools.at(doc, built, (index, piece), tool, feature, c, input)?;
                    let (op, empty) = if adds {
                        (Operation::Unite, "err_bool_result")
                    } else {
                        (Operation::Subtract, "err_pattern_empty")
                    };
                    out = meet(op, &out, &copy, c, empty)?;
                }
            }
        }
    }
    dressed.into_iter().for_each(|number| worked.mark(number));
    let note = note.or_else(|| worked.note(copies.len()));
    Ok((out, note))
}

/// Why the copy `c` of the dress-up `dress_up` was left out: the dress-up
/// and the instance number, then the reason in its own words.
fn left_out(doc: &Document, dress_up: FeatureId, c: &CopyAt, why: Failure) -> Failure {
    let mut words = named(doc, why.key, dress_up).detail.unwrap_or_default().0;
    words.push(body::Word::Raw(format!(" #{}", c.number)));
    words.push(body::Word::Sep(": "));
    words.push(body::Word::Key(why.key));
    if let Some(detail) = why.detail {
        words.push(body::Word::Raw(" (".into()));
        words.extend(detail.0);
        words.push(body::Word::Raw(")".into()));
    }
    Failure {
        key: "err_pattern_dress_up_left_out",
        detail: Some(body::Detail(words)),
    }
}

/// The update of a pattern feature (`build::apply`), with why a copy of a
/// dress-up was left out ([`noted`]) and where the copies went.
pub fn apply(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    feature: FeatureId,
    input: Option<&Body>,
) -> Result<Made, Failure> {
    patterned(doc, built, kind, feature, Some(feature), input)
}
