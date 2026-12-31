// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Stiffener feature (docs/design/stiffener.md): the
//! profile of a sketch, thickened and extruded until it meets the material
//! of the body, added to it.
//!
//! The profile is cut into chains of lines and arcs joined end to end. The
//! free ends of an open chain are prolonged along their end tangents past
//! the body. Each chain becomes a prism that reaches past the body:
//!
//! - **From Top:** the chain thickened in the sketch plane (its offsets to
//!   both sides, closed by square ends), extruded along the sketch normal
//!   from the sketch plane to beyond the body, on the side the material is.
//! - **From Side:** the region between the chain and its offset far to the
//!   side the material is, extruded along the sketch normal over the
//!   thickness.
//!
//! The faces beyond the material (the far cap or offset, the ends of the
//! prolonged chain) are flagged far, and `kangal_kernel::stiffener::fill` keeps
//! the air of the prisms that the body closes off around the original
//! profile. That fill, named, is the tool added to the body.
//!
//! Names: every face swept by an element (or by its prolongation) is `Side`
//! of the element; From Top the face of its second thickness side is
//! `OtherSide`, the top on the sketch plane `StartCap`; From Side the flat
//! faces are `StartCap` (against the sketch normal) and `EndCap` (along
//! it). Caps carry the smallest element id of their chain.

pub mod mould;

use crate::body::{self, Body, Failure};
use crate::build::{Build, SKETCH_TOL};
use crate::doc::{Document, FeatureId, HeldAt, Stiffener, StiffenerMode};
use crate::geom2;
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use glam::{DVec2, DVec3};
use kangal_kernel::boolean::Operation;
use kangal_kernel::geom::Plane;
use kangal_kernel::prism::{self, FaceTag};
use kangal_kernel::profile::{self, Curve2, Loop};
use kangal_kernel::solid_distance::SolidDistance;
use kangal_kernel::stiffener::{self as kernel, FillError, FillFace};
use kangal_kernel::tol;

/// The element of the faces that lie beyond the material (never in a
/// result).
const FAR: ElementId = ElementId(u32::MAX);

/// The body with the stiffener of `feature` applied to `input`.
pub fn stiffener(
    doc: &Document,
    built: &Build,
    data: &Stiffener,
    feature: FeatureId,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    let body = input.ok_or("err_stiffener_no_body")?;
    let tool = tool(doc, built, data, feature, Some(body))?;
    let whole = body::combine(doc, Operation::Unite, body, &tool)?.ok_or("err_bool_result")?;
    match data.mould.is_round() {
        true => mould::rounded(doc, built, data, feature, whole),
        false => Ok(whole),
    }
}

/// The material the stiffener of `feature` adds to `input`, with the name
/// of every face (the faces where it meets the body carry the body's names).
pub fn tool(
    doc: &Document,
    built: &Build,
    data: &Stiffener,
    feature: FeatureId,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    let body = input.ok_or("err_stiffener_no_body")?;
    fill(doc, OpenProfile::of(doc, built, data)?, data, feature, body)
}

/// The curves a stiffener is made from, on their plane.
pub(crate) struct OpenProfile {
    pub plane: Plane,
    pub curves: Vec<Curve2>,
    /// The element behind each curve.
    pub ids: Vec<ElementId>,
}

impl OpenProfile {
    fn of(doc: &Document, built: &Build, data: &Stiffener) -> Result<OpenProfile, Failure> {
        let sketch = doc.sketch(data.sketch).ok_or("err_stiffener_no_profile")?;
        let plane =
            crate::build::profile_plane(doc, built, data.sketch).map_err(|_| "err_upstream")?;
        let elements = sketch.profile_elements();
        Ok(OpenProfile {
            plane,
            curves: elements.iter().map(|e| e.curve.clone()).collect(),
            ids: elements.iter().map(|e| e.id).collect(),
        })
    }

    /// The curves a rib is made along; points say nothing.
    fn lines(self) -> Result<(Vec<Curve2>, Vec<ElementId>), Failure> {
        let mut out = (Vec::new(), Vec::new());
        for (curve, id) in self.curves.into_iter().zip(self.ids) {
            match curve {
                Curve2::Point { .. } => {}
                Curve2::Line { .. } | Curve2::Arc { .. } => {
                    out.0.push(curve);
                    out.1.push(id);
                }
                _ => return Err("err_stiffener_profile".into()),
            }
        }
        match out.0.is_empty() {
            true => Err("err_stiffener_empty".into()),
            false => Ok(out),
        }
    }
}

/// Which way a rib from the top goes from the sketch plane.
fn down(plane: &Plane, body: &Body, data: &Stiffener) -> DVec3 {
    let middle = kangal_kernel::measure::solid_properties(&body.solid)
        .map(|p| p.centroid)
        .filter(|c| c.is_finite())
        .or_else(|| body::room(&body.solid).map(|(lo, hi)| (lo + hi) / 2.0))
        .unwrap_or(plane.origin);
    let n = plane.normal();
    let there = (middle - plane.origin).dot(n) >= 0.0;
    if there != data.reverse_depth {
        n
    } else {
        -n
    }
}

/// Points of the middle line of the thickened chains, on the sketch plane.
fn middle(plane: &Plane, chains: &[Chain], shift: f64) -> Vec<DVec3> {
    let links = chains.iter().flat_map(|c| &c.links);
    let of = |link: &(Curve2, bool)| -> Vec<DVec3> {
        let at = |p: DVec2| plane.point(p + travel_dir(link, p).perp() * shift, 0.0);
        samples(link).into_iter().map(at).collect()
    };
    links.flat_map(of).collect()
}

/// The material a stiffener of `profile` adds to `body`.
pub(crate) fn fill(
    doc: &Document,
    profile: OpenProfile,
    data: &Stiffener,
    feature: FeatureId,
    body: &Body,
) -> Result<Body, Failure> {
    let plane = profile.plane;
    let (first, second) = data.sides();
    let usable = |t: f64| t.is_finite() && t >= 0.0;
    if !(data.thickness1.is_finite() && data.thickness1 > tol::LINEAR)
        || !usable(first)
        || !usable(second)
        || first + second <= tol::LINEAR
    {
        return Err("err_stiffener_thickness".into());
    }
    data.mould.check(data.mode)?;
    let (curves, ids) = profile.lines()?;
    let chains = chains(&curves, &ids)?;
    let (lo, hi) = body::room(&body.solid).ok_or("err_stiffener_no_material")?;
    let amid = (lo + hi) / 2.0;
    let centroid = kangal_kernel::measure::solid_properties(&body.solid)
        .map(|p| p.centroid)
        .filter(|c| c.is_finite())
        .unwrap_or(amid);
    // How far the tool must reach to pass the body from anywhere on the
    // profile.
    let farthest = curves
        .iter()
        .flat_map(|c| c.polyline())
        .map(|p| plane.point(p, 0.0).distance(amid))
        .fold(0.0, f64::max);
    let reach = 1.1 * ((hi - lo).length() + farthest) + 1.0;
    let space = Space {
        plane,
        reach,
        centroid,
        lo,
        hi,
        feature,
    };
    // How far below the sketch plane a leaning rib has its thickness.
    let lean = data.mould.lean;
    let mut held = 0.0;
    if lean > 0.0 && data.mould.held == HeldAt::Foot {
        let skin = SolidDistance::new(&body.solid).map_err(|_| "err_bool_input")?;
        let from = middle(&plane, &chains, 0.5 * (first - second));
        let foot = mould::highest(&skin, &from, down(&plane, body, data));
        held = foot.ok_or("err_stiffener_no_material")?.0;
        if first + second - 2.0 * held * lean.tan() <= tol::LINEAR {
            return Err("err_stiffener_lean_thin".into());
        }
    }
    let mut tool: Option<Body> = None;
    let mut anchors = Vec::new();
    for chain in &chains {
        let (part, points) = match data.mode {
            StiffenerMode::FromTop => from_top(&space, chain, data, (first, second))?,
            StiffenerMode::FromSide => from_side(&space, chain, data, (first, second))?,
        };
        anchors.extend(points);
        let part = match lean > 0.0 {
            true => mould::leaning(part, &plane, down(&plane, body, data), held, lean)?,
            false => part,
        };
        tool = Some(match tool {
            None => part,
            Some(acc) => {
                body::combine(doc, Operation::Unite, &acc, &part)?.ok_or("err_bool_result")?
            }
        });
    }
    let tool = tool.ok_or("err_stiffener_empty")?;
    let far: Vec<bool> = tool.faces.iter().map(|n| n.element == FAR).collect();
    let filled = kernel::fill(&tool.solid, &far, &anchors, &body.solid).map_err(|e| match e {
        FillError::NoMaterial => "err_stiffener_no_material".into(),
        // Where the profile belongs depends on the mode: From Top extrudes
        // from the sketch plane, From Side fills from the profile.
        FillError::StartsInMaterial => match data.mode {
            StiffenerMode::FromTop => "err_stiffener_in_material".into(),
            StiffenerMode::FromSide => "err_stiffener_in_material_side".into(),
        },
        FillError::Through => "err_stiffener_through".into(),
        FillError::Boolean(e) => body::failure(doc, &e, &tool, body),
        FillError::BadInput(_) | FillError::InvalidInput(_) => "err_bool_input".into(),
        FillError::InvalidResult(_) => "err_bool_result".into(),
    })?;
    let mut faces: Vec<FaceName> = filled
        .faces
        .iter()
        .map(|f| match *f {
            FillFace::Tool(i) => tool.faces[i],
            FillFace::Body(i) => body.faces[i],
        })
        .collect();
    body::number_pieces(&filled.solid, &mut faces);
    Ok(Body::new(filled.solid, faces))
}

/// What every chain is built in.
struct Space {
    plane: Plane,
    /// A length that passes the body from anywhere on the profile.
    reach: f64,
    /// The body's centre of gravity: the material's side.
    centroid: DVec3,
    lo: DVec3,
    hi: DVec3,
    feature: FeatureId,
}

impl Space {
    fn name(&self, role: Role, element: ElementId) -> FaceName {
        FaceName {
            feature: self.feature,
            role,
            element,
            piece: 0,
            instance: None,
            seen: None,
        }
    }

    fn far(&self) -> FaceName {
        self.name(Role::EndCap, FAR)
    }
}

/// Lines and arcs joined end to end, in the order they are travelled.
struct Chain {
    /// Each curve and whether it is travelled from its end to its start.
    links: Vec<(Curve2, bool)>,
    elements: Vec<ElementId>,
    closed: bool,
    /// Whether the start and the end of an open chain are free (no other
    /// element of the profile there): they are prolonged.
    free: [bool; 2],
}

impl Chain {
    /// The smallest element: names the chain's caps.
    fn cap(&self) -> ElementId {
        *self.elements.iter().min().expect("a chain has links")
    }
}

/// The profile's curves cut into chains; a curve that two chains would
/// share (a branch point reached from both sides) makes the profile
/// unusable.
fn chains(curves: &[Curve2], ids: &[ElementId]) -> Result<Vec<Chain>, Failure> {
    let mut used = vec![false; curves.len()];
    let mut out = Vec::new();
    for i in 0..curves.len() {
        if used[i] {
            continue;
        }
        let found = geom2::chain_from(curves, i, false);
        for &(k, _) in &found.order {
            if used[k] {
                return Err("err_stiffener_profile".into());
            }
            used[k] = true;
        }
        let links: Vec<(Curve2, bool)> = found
            .order
            .iter()
            .map(|&(k, rev)| (curves[k].clone(), rev))
            .collect();
        let elements = found.order.iter().map(|&(k, _)| ids[k]).collect();
        let mut free = [false; 2];
        if !found.closed {
            let (first, _) = found.order[0];
            let (last, _) = found.order[found.order.len() - 1];
            let start = travel_ends(&links[0]).0;
            let end = travel_ends(&links[links.len() - 1]).1;
            let alone = |p: DVec2, own: usize| {
                curves
                    .iter()
                    .enumerate()
                    .all(|(j, c)| j == own || geom2::distance(c, p) > 10.0 * SKETCH_TOL)
            };
            free = [alone(start, first), alone(end, last)];
        }
        out.push(Chain {
            links,
            elements,
            closed: found.closed,
            free,
        });
    }
    Ok(out)
}

/// The start and end of a link as travelled.
fn travel_ends((curve, rev): &(Curve2, bool)) -> (DVec2, DVec2) {
    let (a, b) = match *curve {
        Curve2::Line { a, b } => (a, b),
        Curve2::Arc { start, end, .. } => (start, end),
        _ => unreachable!("chains hold lines and arcs"),
    };
    if *rev {
        (b, a)
    } else {
        (a, b)
    }
}

/// The unit direction of travel of a link at the point `p` of it.
fn travel_dir((curve, rev): &(Curve2, bool), p: DVec2) -> DVec2 {
    let sign = if *rev { -1.0 } else { 1.0 };
    let d = match *curve {
        Curve2::Line { a, b } => b - a,
        Curve2::Arc { center, .. } => (p - center).perp(),
        _ => DVec2::X,
    };
    d.normalize_or_zero() * sign
}

/// Points spread along the inside of a link (its ends excluded).
fn samples(link: &(Curve2, bool)) -> Vec<DVec2> {
    let span = geom2::param_span(&link.0);
    (0..8)
        .map(|k| geom2::point_at(&link.0, span * (f64::from(k) + 0.5) / 8.0))
        .collect()
}

/// The chain's links with its free ends prolonged by `length` along their
/// end tangents; each prolongation is named after the element it
/// continues. Also whether each end was prolonged.
fn prolonged(chain: &Chain, length: f64) -> (Vec<(Curve2, bool)>, Vec<ElementId>, [bool; 2]) {
    let mut links = chain.links.clone();
    let mut elements = chain.elements.clone();
    if chain.closed {
        return (links, elements, [false; 2]);
    }
    let first = &chain.links[0];
    let last = &chain.links[chain.links.len() - 1];
    if chain.free[1] {
        let end = travel_ends(last).1;
        let d = travel_dir(last, end);
        links.push((
            Curve2::Line {
                a: end,
                b: end + d * length,
            },
            false,
        ));
        elements.push(*chain.elements.last().expect("links"));
    }
    if chain.free[0] {
        let start = travel_ends(first).0;
        let d = travel_dir(first, start);
        links.insert(
            0,
            (
                Curve2::Line {
                    a: start - d * length,
                    b: start,
                },
                false,
            ),
        );
        elements.insert(0, chain.elements[0]);
    }
    (links, elements, chain.free)
}

/// Offsets of a chain's links by `d` to the left of travel (each curve keeps
/// its own orientation), or why not.
fn offset(links: &[(Curve2, bool)], closed: bool, d: f64) -> Option<Vec<Curve2>> {
    if d.abs() <= tol::LINEAR {
        return Some(links.iter().map(|(c, _)| c.clone()).collect());
    }
    geom2::offset_chain(links, closed, d).ok()
}

/// The single region the curves bound, when they make simple loops that
/// use every curve: `loops` of them (1 for a strip, 2 for a ring).
fn region_of(curves: &[Curve2], loops: usize) -> Option<profile::Region> {
    let found = profile::find_loops(curves, SKETCH_TOL);
    let used: usize = found.iter().map(|l| l.src.len()).sum();
    if found.len() != loops || used != curves.len() || !simple(&found) {
        return None;
    }
    let mut regions = profile::regions(&found);
    (regions.len() == 1).then(|| regions.remove(0))
}

/// Do the loops neither cross themselves nor one another?
fn simple(loops: &[Loop]) -> bool {
    let rings: Vec<Vec<DVec2>> = loops.iter().map(Loop::outline).collect();
    let mut segs: Vec<(usize, usize, DVec2, DVec2)> = Vec::new();
    for (r, ring) in rings.iter().enumerate() {
        for i in 0..ring.len() {
            segs.push((r, i, ring[i], ring[(i + 1) % ring.len()]));
        }
    }
    let cross = |o: DVec2, a: DVec2, b: DVec2| (a - o).perp_dot(b - o);
    for (x, &(ra, ia, a0, a1)) in segs.iter().enumerate() {
        for &(rb, ib, b0, b1) in &segs[x + 1..] {
            if ra == rb {
                let n = rings[ra].len();
                if (ia + 1) % n == ib || (ib + 1) % n == ia {
                    continue;
                }
            }
            let scale = (a1 - a0).length().max((b1 - b0).length()).max(1.0);
            let e = 1e-9 * scale * scale;
            let (d1, d2) = (cross(b0, b1, a0), cross(b0, b1, a1));
            let (d3, d4) = (cross(a0, a1, b0), cross(a0, a1, b1));
            if d1 * d2 < -e && d3 * d4 < -e {
                return false;
            }
            // Touching ends of segments that are not neighbours.
            let near = 1e-7 * scale;
            if a0.distance(b0) < near
                || a0.distance(b1) < near
                || a1.distance(b0) < near
                || a1.distance(b1) < near
            {
                return false;
            }
        }
    }
    true
}

/// The prism of `region` from `h0` to `h1`, its side faces named by
/// `names` (one per curve given to `region_of`) and its caps by `caps`
/// (at `h0`, at `h1`).
fn named_prism(
    plane: &Plane,
    region: profile::Region,
    h0: f64,
    h1: f64,
    names: &[FaceName],
    caps: [FaceName; 2],
) -> Body {
    let (solid, tags) = prism::prism(plane, &[region], h0, h1);
    let faces = tags
        .iter()
        .map(|t| match t {
            FaceTag::Side { curve } => names[*curve],
            FaceTag::StartCap { .. } => caps[0],
            FaceTag::EndCap { .. } => caps[1],
        })
        .collect();
    Body::new(solid, faces)
}

/// From Top: the chain thickened in the sketch plane (`first` to the left
/// of travel, `second` to the right) and extruded along the sketch normal
/// to beyond the body, on the material's side. The anchors are points of
/// the original profile's middle line on the sketch plane.
fn from_top(
    space: &Space,
    chain: &Chain,
    data: &Stiffener,
    (first, second): (f64, f64),
) -> Result<(Body, Vec<DVec3>), Failure> {
    let plane = &space.plane;
    let n = plane.normal();
    let along = (space.centroid - plane.origin).dot(n);
    let mut sign = if along < 0.0 { -1.0 } else { 1.0 };
    if data.reverse_depth {
        sign = -sign;
    }
    let depth = corners(space.lo, space.hi)
        .map(|c| (c - plane.origin).dot(n * sign))
        .fold(f64::MIN, f64::max);
    if depth <= tol::LINEAR {
        return Err("err_stiffener_no_material".into());
    }
    let depth = depth + 0.1 * depth + 1.0;
    let (links, elements, ends) = prolonged(chain, space.reach);
    let self_crossing = || Failure::from("err_stiffener_self");
    let left = offset(&links, chain.closed, first).ok_or_else(self_crossing)?;
    let right = offset(&links, chain.closed, -second).ok_or_else(self_crossing)?;
    let mut curves = Vec::new();
    let mut names = Vec::new();
    for (i, c) in left.iter().enumerate() {
        curves.push(c.clone());
        names.push(space.name(Role::Side, elements[i]));
    }
    for (i, c) in right.iter().enumerate() {
        curves.push(c.clone());
        names.push(space.name(Role::OtherSide, elements[i]));
    }
    if !chain.closed {
        let last = links.len() - 1;
        let l_end = travel_ends(&(left[last].clone(), links[last].1)).1;
        let r_end = travel_ends(&(right[last].clone(), links[last].1)).1;
        let l_start = travel_ends(&(left[0].clone(), links[0].1)).0;
        let r_start = travel_ends(&(right[0].clone(), links[0].1)).0;
        let end_name = |prolonged: bool, element: ElementId| {
            if prolonged {
                space.far()
            } else {
                space.name(Role::EndCap, element)
            }
        };
        curves.push(Curve2::Line { a: l_end, b: r_end });
        names.push(end_name(ends[1], elements[last]));
        curves.push(Curve2::Line {
            a: r_start,
            b: l_start,
        });
        names.push(end_name(ends[0], elements[0]));
    }
    let loops = if chain.closed { 2 } else { 1 };
    let region = region_of(&curves, loops).ok_or_else(self_crossing)?;
    let top = space.name(Role::StartCap, chain.cap());
    let (h0, h1, caps) = if sign > 0.0 {
        (0.0, depth, [top, space.far()])
    } else {
        (-depth, 0.0, [space.far(), top])
    };
    let tool = named_prism(plane, region, h0, h1, &names, caps);
    // The middle line of the thickened original profile.
    let anchors = middle(plane, std::slice::from_ref(chain), (first - second) / 2.0);
    Ok((tool, anchors))
}

/// From Side: the region between the chain and its offset far to the
/// material's side (for a closed chain whose inside is that side, the
/// inside), extruded along the sketch normal from `-second` to `first`. The
/// anchors are points of the original profile at mid-thickness.
fn from_side(
    space: &Space,
    chain: &Chain,
    data: &Stiffener,
    (first, second): (f64, f64),
) -> Result<(Body, Vec<DVec3>), Failure> {
    let plane = &space.plane;
    // The side of the profile the material is on: where the body's centre
    // of gravity is, seen from the nearest point of the profile.
    let c = plane.project(space.centroid);
    let (q, link) = chain
        .links
        .iter()
        .map(|l| (geom2::nearest_point(&l.0, c), l))
        .min_by(|a, b| a.0.distance(c).total_cmp(&b.0.distance(c)))
        .expect("a chain has links");
    let left = travel_dir(link, q).perp();
    let mut sign = if (c - q).dot(left) < 0.0 { -1.0 } else { 1.0 };
    if data.reverse_depth {
        sign = -sign;
    }
    let (links, elements, ends) = prolonged(chain, space.reach);
    let inward = chain.closed && {
        let ring: Vec<DVec2> = chain
            .links
            .iter()
            .flat_map(|l| {
                let mut pts = l.0.polyline();
                if l.1 {
                    pts.reverse();
                }
                pts.pop();
                pts
            })
            .collect();
        sign * profile::area(&ring) > 0.0
    };
    let mut region = None;
    let mut names = Vec::new();
    let mut width = space.reach;
    for _ in 0..6 {
        let mut curves: Vec<Curve2> = links.iter().map(|(c, _)| c.clone()).collect();
        names = elements
            .iter()
            .map(|&e| space.name(Role::Side, e))
            .collect();
        if !inward {
            let Some(far) = offset(&links, chain.closed, sign * width) else {
                width /= 2.0;
                continue;
            };
            if !chain.closed {
                let last = links.len() - 1;
                let end = travel_ends(&links[last]).1;
                let start = travel_ends(&links[0]).0;
                let far_end = travel_ends(&(far[last].clone(), links[last].1)).1;
                let far_start = travel_ends(&(far[0].clone(), links[0].1)).0;
                let end_name = |prolonged: bool, element: ElementId| {
                    if prolonged {
                        space.far()
                    } else {
                        space.name(Role::Side, element)
                    }
                };
                curves.push(Curve2::Line { a: end, b: far_end });
                names.push(end_name(ends[1], elements[last]));
                curves.push(Curve2::Line {
                    a: far_start,
                    b: start,
                });
                names.push(end_name(ends[0], elements[0]));
            }
            names.extend(far.iter().map(|_| space.far()));
            curves.extend(far);
        }
        let loops = if chain.closed && !inward { 2 } else { 1 };
        if let Some(found) = region_of(&curves, loops) {
            region = Some(found);
            break;
        }
        if inward {
            break;
        }
        width /= 2.0;
    }
    let region = region.ok_or("err_stiffener_side")?;
    let caps = [
        space.name(Role::StartCap, chain.cap()),
        space.name(Role::EndCap, chain.cap()),
    ];
    let tool = named_prism(plane, region, -second, first, &names, caps);
    let middle = (first - second) / 2.0;
    let anchors = chain
        .links
        .iter()
        .flat_map(|link| {
            samples(link)
                .into_iter()
                .map(move |p| plane.point(p, middle))
        })
        .collect();
    Ok((tool, anchors))
}

/// The eight corners of a box.
fn corners(lo: DVec3, hi: DVec3) -> impl Iterator<Item = DVec3> {
    (0..8).map(move |k| {
        DVec3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        )
    })
}
