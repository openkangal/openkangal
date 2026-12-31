// SPDX-License-Identifier: AGPL-3.0-or-later
//! The body of all plies: in steps, each ply area as high as the laminate is
//! there (docs/design/composites.md, "On surfaces").
//!
//! Wherever other plies lie, their common area becomes a slab from the skin to
//! the height of the laminate there, and the slabs are united. So plies may lie
//! within each other, run out one after another, or cross. An area bounded by
//! lines of the parameters of its surface, or by any contour on a plane, is made
//! as such; any other one is cut out of the skin ([`fence`]). A free-form skin is
//! parted once instead, and nothing united ([`crate::layered`]).

use crate::area::Area;
use crate::curves::curve;
use crate::error::LayupError;
use crate::fence;
use crate::layered::{is_free_form, Layered};
use crate::sample::Laid;
use crate::skin::Skin;
use crate::slant;
use glam::{DVec2, DVec3};
use kangal_kernel::body::{extract_faces, planar_sheet, surface_patch};
use kangal_kernel::boolean::{unite, BooleanResult};
use kangal_kernel::brep::Solid;
use kangal_kernel::curve::Curve;
use kangal_kernel::geom::Plane;
use kangal_kernel::profile::{find_loops, regions, Curve2};
use kangal_kernel::surface::Surface;
use kangal_kernel::surface_solid::{thicken, ThickenError};
use kangal_kernel::uv::points_uv;
use kangal_kernel::{check_solid, tol};

/// The shape of an area as a sheet that faces along the draping direction.
pub fn sheet(skin: &Skin, area: &Area) -> Result<Solid, LayupError> {
    if area.is_whole() {
        return Ok(skin.sheet().clone());
    }
    let own = match skin.single() {
        Some((Surface::Plane(plane), turned)) => Some((on_plane(plane, area)?, turned)),
        Some((other, turned)) => patch(other, area).map(|own| (own, turned)),
        None => None,
    };
    let Some((mut sheet, turned)) = own else {
        return fence::within(skin, skin.sheet(), area);
    };
    if turned {
        sheet.invert_faces();
    }
    Ok(sheet)
}

fn on_plane(plane: &Plane, area: &Area) -> Result<Solid, LayupError> {
    let mut flat = Vec::new();
    for side in area.loops.iter().flat_map(|l| &l.sides) {
        // Straight pieces between the points when the side is bent: exact to
        // the tolerance it was read with.
        let straight = matches!(curve(side)?.0, Curve::Line(_));
        let points: Vec<DVec3> = if straight {
            vec![side.start(), side.end()]
        } else {
            side.points.clone()
        };
        flat.extend(points.windows(2).map(|w| Curve2::Line {
            a: plane.project(w[0]),
            b: plane.project(w[1]),
        }));
    }
    let bad = |e: String| LayupError::Body(format!("the contour of a ply: {e}"));
    let regions = regions(&find_loops(&flat, tol::LINEAR));
    planar_sheet(plane, &regions).map_err(|e| bad(e.to_string()))
}

/// An area bounded by lines of the parameters; `None`: it is not.
fn patch(surface: &Surface, area: &Area) -> Option<Solid> {
    let [outer] = &area.loops[..] else {
        return None;
    };
    let points: Vec<DVec3> = outer.points().collect();
    let uv = points_uv(surface, false, &points).ok()?;
    let low = uv.iter().fold(DVec2::INFINITY, |m, p| m.min(p.uv));
    let high = uv.iter().fold(DVec2::NEG_INFINITY, |m, p| m.max(p.uv));
    let size = high - low;
    let on_edge = |p: DVec2| {
        let (a, b) = ((p - low).abs() / size, (high - p).abs() / size);
        a.min(b).min_element() <= 1e-6
    };
    let corner = |c: DVec2| {
        uv.iter()
            .any(|p| ((p.uv - c) / size).abs().max_element() <= 1e-6)
    };
    let corners = [
        low,
        high,
        DVec2::new(low.x, high.y),
        DVec2::new(high.x, low.y),
    ];
    if !uv.iter().all(|p| on_edge(p.uv)) || !corners.into_iter().all(corner) {
        return None;
    }
    surface_patch(surface, [low.x, high.x], [low.y, high.y]).ok()
}

/// Points just inside the contours of an area.
fn inner_points(skin: &Skin, area: &Area) -> Vec<DVec3> {
    let mut out = Vec::new();
    for side in area.loops.iter().flat_map(|l| &l.sides) {
        let inset = (1e-3 * side.length()).clamp(10.0 * tol::LINEAR, 0.01);
        for w in side.points.windows(2) {
            let spot = skin.at(0.5 * (w[0] + w[1]), None);
            let left = spot.normal.cross(w[1] - w[0]).normalize_or_zero();
            out.push(skin.at(spot.point + left * inset, Some(spot.face)).point);
        }
    }
    out
}

/// The body of the plies.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    /// Passes the check of the kernel.
    pub solid: Solid,
    /// The faces that do not lie on the skin nor stand on it.
    pub top: Vec<usize>,
    /// The faces on the skin.
    pub bottom: Vec<usize>,
}

impl Body {
    /// The upper side alone, a sheet for each connected piece.
    pub fn top_surface(&self) -> Result<Solid, LayupError> {
        let own = extract_faces(&self.solid, &self.top);
        own.map(|e| e.sheet)
            .map_err(|e| LayupError::Body(e.to_string()))
    }
}

/// Where the same plies lie: the distinct areas over it, and the height there.
pub(crate) struct Region {
    pub over: Vec<usize>,
    pub height: f64,
    /// A place in it.
    pub at: DVec3,
}

/// Every combination of areas that is met beside their contours.
pub(crate) fn regions_of(laid: &Laid, areas: &[&Area]) -> Result<Vec<Region>, LayupError> {
    let mut out: Vec<Region> = Vec::new();
    for area in areas {
        for p in inner_points(laid.skin, area) {
            let spot = laid.skin.at(p, None);
            let over = (0..areas.len()).filter(|n| areas[*n].contains(p, spot.normal));
            let over: Vec<usize> = over.collect();
            if over.is_empty() {
                continue;
            }
            let height = laid.sample(p)?.thickness();
            match out.iter_mut().find(|r| r.over == over) {
                Some(known) => known.height = known.height.min(height),
                None => out.push(Region {
                    over,
                    height,
                    at: spot.point,
                }),
            }
        }
    }
    Ok(out)
}

/// The common part of the areas over a region.
pub(crate) fn common(laid: &Laid, areas: &[&Area], over: &[usize]) -> Result<Solid, LayupError> {
    let lies_in = |a: usize, b: usize| {
        let inner = inner_points(laid.skin, areas[a]);
        let mut spots = inner.into_iter().map(|p| laid.skin.at(p, None));
        spots.all(|s| areas[b].contains(s.point, s.normal))
    };
    let within = |a: usize| over.iter().filter(|b| a == **b || lies_in(a, **b)).count();
    let least = over.iter().copied().max_by_key(|a| within(*a));
    let base = least.ok_or(LayupError::NoArea)?;
    let mut out = sheet(laid.skin, areas[base])?;
    for other in over.iter().filter(|b| **b != base && !lies_in(base, **b)) {
        out = fence::within(laid.skin, &out, areas[*other])?;
    }
    Ok(out)
}

/// All plies as one solid with steps where they end, and slants where cores do.
pub fn solid(laid: &Laid) -> Result<Body, LayupError> {
    match &slant::slanted(laid)[..] {
        [] => finished(laid.skin, Some(stepped(laid)?)),
        cores => slant::solid(laid, cores),
    }
}

/// `own` on what is there already.
pub(crate) fn united(below: Option<Solid>, own: Solid) -> Result<Solid, LayupError> {
    let failed = |e: String| LayupError::Body(e);
    let Some(below) = below else {
        return Ok(own);
    };
    match unite(&below, &own).map_err(|e| failed(e.to_string()))? {
        BooleanResult::Solid { solid, .. } => Ok(solid),
        BooleanResult::Empty => Err(failed("the plies have no volume".into())),
    }
}

/// The body with its upper and its lower side told apart.
pub(crate) fn finished(skin: &Skin, whole: Option<Solid>) -> Result<Body, LayupError> {
    let solid = whole.ok_or(LayupError::NoArea)?;
    check_solid(&solid).map_err(|d| LayupError::Body(format!("{} defects", d.len())))?;
    let top = top_faces(skin, &solid);
    let bottom = bottom_faces(skin, &solid);
    Ok(Body { solid, top, bottom })
}

/// The areas of the plies, each once.
pub(crate) fn distinct<'a>(laid: &Laid<'a>) -> Vec<&'a Area> {
    let mut areas: Vec<&Area> = Vec::new();
    for ply in laid.plies {
        if !areas.contains(&&ply.area) {
            areas.push(&ply.area);
        }
    }
    areas
}

/// The plies on a free-form skin as one body with steps. `None` where the skin
/// is not parted, or has sharp edges: then slabs are united.
fn in_steps(laid: &Laid, areas: &[&Area]) -> Result<Option<Solid>, LayupError> {
    if areas.len() < 2 || !is_free_form(laid.skin) {
        return Ok(None);
    }
    let Ok(own) = Layered::new(laid, areas) else {
        return Ok(None);
    };
    match own.solid() {
        Ok(solid) => Ok(Some(solid)),
        // A union would meet the same bend, after a long time.
        Err(e @ ThickenError::TooThick { .. }) => Err(LayupError::Body(e.to_string())),
        Err(_) => Ok(None),
    }
}

/// The body of all plies, as high everywhere as the laminate is there.
pub(crate) fn stepped(laid: &Laid) -> Result<Solid, LayupError> {
    let areas = distinct(laid);
    if let Some(own) = in_steps(laid, &areas)? {
        return Ok(own);
    }
    let mut regions = regions_of(laid, &areas)?;
    // The lowest first: the later ones stand on it.
    regions.sort_by(|a, b| a.height.total_cmp(&b.height));
    let mut whole: Option<Solid> = None;
    for region in regions {
        let own = common(laid, &areas, &region.over)?;
        let slab = thicken(&own, region.height, 0.0);
        let slab = slab.map_err(|e| LayupError::Body(e.to_string()))?;
        whole = Some(united(whole, slab.solid)?);
    }
    whole.ok_or(LayupError::NoArea)
}

fn top_faces(skin: &Skin, solid: &Solid) -> Vec<usize> {
    let upper = |f: &usize| {
        let face = &solid.faces[*f];
        rim(solid, *f).into_iter().all(|p| {
            let spot = skin.at(p, None);
            let normal = face.normal(face.surface.project(p));
            normal.dot(spot.normal) > 0.5 && p.distance(spot.point) > 10.0 * tol::LINEAR
        })
    };
    (0..solid.faces.len()).filter(upper).collect()
}

fn bottom_faces(skin: &Skin, solid: &Solid) -> Vec<usize> {
    let lower = |f: &usize| {
        let on = |p: DVec3| p.distance(skin.at(p, None).point) <= 10.0 * tol::LINEAR;
        rim(solid, *f).into_iter().all(on)
    };
    (0..solid.faces.len()).filter(lower).collect()
}

/// How a face lies to the skin under it: 1 along its normal, -1 against it, the
/// least of the middles of its edges.
pub(crate) fn facing(skin: &Skin, solid: &Solid, face: usize) -> f64 {
    let own = &solid.faces[face];
    let along = rim(solid, face).into_iter().map(|p| {
        let normal = own.normal(own.surface.project(p)).normalize_or_zero();
        normal.dot(skin.at(p, None).normal)
    });
    let sides = along.fold([f64::INFINITY, f64::NEG_INFINITY], |m, a| {
        [m[0].min(a), m[1].max(a)]
    });
    match sides[0].abs() < sides[1].abs() {
        true => sides[0],
        false => sides[1],
    }
}

/// The middles of the outer edges of a face.
fn rim(solid: &Solid, face: usize) -> Vec<DVec3> {
    let own = solid.faces[face].loops[0].iter();
    let edges = own.map(|c| &solid.edges[c.edge]);
    edges.map(|e| e.eval(0.5 * (e.t0 + e.t1))).collect()
}
