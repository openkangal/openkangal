// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part of a skin with any outline, as a sheet: a narrow strip stands on the
//! outline, square to the skin, and cuts it. Sides on the edge of the skin need
//! no cut.

use crate::area::{Area, Side, MEET};
use crate::border::{cut, on_row};
use crate::error::LayupError;
use crate::skin::Skin;
use glam::DVec3;
use kangal_kernel::body::{extract_faces, surface_patch};
use kangal_kernel::boolean::cells::{imprinted, inner_point};
use kangal_kernel::boolean::split::SplitError;
use kangal_kernel::brep::Solid;
use kangal_kernel::bspline::{BsplineCurve, BsplineSurface};
use kangal_kernel::sew::{join, JoinOptions};
use kangal_kernel::surface::Surface;
use std::sync::Arc;

/// How near the edge of the skin a side lies on it, mm.
const ON_EDGE: f64 = 0.02;

fn failed(e: impl std::fmt::Display) -> LayupError {
    LayupError::Body(format!(
        "the outline of a ply does not cut the surface: {e}"
    ))
}

/// Half the height of the strip: small, so that it meets no other part of a
/// bent skin.
fn height(area: &Area) -> f64 {
    let length: f64 = (area.loops.iter())
        .flat_map(|l| &l.sides)
        .map(Side::length)
        .sum();
    (0.01 * length).clamp(0.05, 1.0)
}

/// The rows of sides that lie within the skin, and whether each closes.
fn inner_rows(area: &Area, edge: Option<&Area>, skin: &Skin) -> Vec<(Vec<Side>, bool)> {
    let on_edge = |s: &Side| {
        let near = |p: &DVec3| {
            let normal = skin.at(*p, None).normal;
            edge.and_then(|e| e.nearest(*p, normal))
                .is_some_and(|n| n.distance <= ON_EDGE)
        };
        s.points.iter().all(near)
    };
    let mut out = Vec::new();
    for l in &area.loops {
        let free: Vec<bool> = l.sides.iter().map(|s| !on_edge(s)).collect();
        let Some(first) = free.iter().position(|f| !f) else {
            out.push((l.sides.clone(), true));
            continue;
        };
        let n = l.sides.len();
        let mut row = Vec::new();
        for k in (1..=n).map(|k| (first + k) % n) {
            match free[k] {
                true => row.push(l.sides[k].clone()),
                false if !row.is_empty() => out.push((std::mem::take(&mut row), false)),
                false => {}
            }
        }
    }
    out
}

/// A row that ends on the edge of the skin goes on beyond it, or the strip
/// would end where it has to cut.
fn prolonged(mut row: Vec<Side>, by: f64) -> Vec<Side> {
    let beyond = |s: &Side| {
        let n = s.points.len();
        let along = (s.points[n - 1] - s.points[n - 2]).normalize_or_zero();
        Side {
            points: vec![s.end(), s.end() + along * by],
        }
    };
    let (before, after) = (beyond(&row[0].reversed()), beyond(&row[row.len() - 1]));
    row.insert(0, before.reversed());
    row.push(after);
    row
}

/// The strip on one side; its normal looks out of the area.
fn strip(skin: &Skin, side: &Side, high: f64) -> Result<Solid, LayupError> {
    let mut points = side.points.clone();
    points.dedup_by(|a, b| a.distance(*b) <= MEET);
    let mut at = vec![0.0];
    for w in points.windows(2) {
        at.push(at[at.len() - 1] + w[0].distance(w[1]));
    }
    let normals: Vec<DVec3> = points.iter().map(|p| skin.at(*p, None).normal).collect();
    let row = |by: f64| {
        let own = points.iter().zip(&normals).map(|(p, n)| *p + *n * by);
        BsplineCurve::interpolate_at(&own.collect::<Vec<_>>(), &at, 3, false).map_err(failed)
    };
    let (low, up) = (row(-high)?, row(high)?);
    let both = low.points().iter().zip(up.points());
    let surface = BsplineSurface::new(
        [low.degree(), 1],
        [low.knots().to_vec(), vec![0.0, 0.0, 1.0, 1.0]],
        [low.points().len(), 2],
        both.flat_map(|(a, b)| [*a, *b]).collect(),
        None,
    )
    .map_err(failed)?;
    let range = [0.0, at[at.len() - 1]];
    surface_patch(&Surface::Bspline(Arc::new(surface)), range, [0.0, 1.0]).map_err(failed)
}

/// Halves of a side that comes back to its start: a strip has two ends.
fn halves(side: Side) -> Vec<Side> {
    let middle = side.points.len() / 2;
    if side.start().distance(side.end()) > MEET || middle == 0 {
        return vec![side];
    }
    let points = [&side.points[..=middle], &side.points[middle..]];
    points.map(|p| Side { points: p.to_vec() }).to_vec()
}

/// The strips on a row of sides, as one sheet. `closes`: the row comes back to
/// its start.
fn standing(skin: &Skin, row: Vec<Side>, closes: bool, high: f64) -> Result<Solid, LayupError> {
    let row = match closes {
        true => row,
        false => prolonged(row, high),
    };
    let strips = (row.into_iter().flat_map(halves))
        .map(|s| strip(skin, &s, high))
        .collect::<Result<Vec<_>, _>>()?;
    let parts: Vec<&Solid> = strips.iter().collect();
    match &parts[..] {
        [one] => Ok((*one).clone()),
        _ => Ok(join(&parts, &JoinOptions::default()).map_err(failed)?.body),
    }
}

/// A sheet with an edge along every row; one that does not meet it leaves it as
/// it is: another area has cut this side off already.
fn parted(sheet: Solid, fence: &Solid) -> Result<Solid, LayupError> {
    match imprinted(&sheet, fence) {
        Ok(own) => Ok(own),
        Err(SplitError::NoIntersection) => Ok(sheet),
        Err(e) => Err(failed(e)),
    }
}

/// What of `sheet`, a part of the skin with its normals, lies in the area.
///
/// The area says which pieces those are, by a point well inside each. The strip
/// cannot: it is lower than a curved skin rises, and round a closed contour the
/// skin far from it lies in front of one side and behind the next, so that the
/// whole skin was once taken for a pad in its middle.
pub(crate) fn within(skin: &Skin, sheet: &Solid, area: &Area) -> Result<Solid, LayupError> {
    let edge = Area::whole(skin, 0.5 * ON_EDGE).ok();
    let high = height(area);
    let mut cut = sheet.clone();
    for (row, closes) in inner_rows(area, edge.as_ref(), skin) {
        cut = parted(cut, &standing(skin, row, closes, high)?)?;
    }
    let mut own = Vec::new();
    for f in 0..cut.faces.len() {
        let p = inner_point(&cut, f).ok_or_else(|| failed("a piece of it cannot be read"))?;
        let spot = skin.at(p, None);
        if area.contains(spot.point, spot.normal) {
            own.push(f);
        }
    }
    if own.is_empty() {
        return Err(LayupError::NoArea);
    }
    Ok(extract_faces(&cut, &own).map_err(failed)?.sheet)
}

/// The skin cut along the contours of all areas, both sides of every cut kept.
/// Contours of several areas run along each other: each line is cut once.
pub(crate) fn cells(skin: &Skin, areas: &[&Area]) -> Result<Solid, LayupError> {
    let edge = Area::whole(skin, 0.5 * ON_EDGE).ok();
    let sides = || {
        areas
            .iter()
            .flat_map(|a| a.loops.iter().flat_map(|l| &l.sides))
    };
    let corners: Vec<DVec3> = sides().flat_map(|s| [s.start(), s.end()]).collect();
    let mut cut_already: Vec<Side> = Vec::new();
    let mut out = skin.sheet().clone();
    for area in areas {
        let high = height(area);
        for (row, closes) in inner_rows(area, edge.as_ref(), skin) {
            for (row, closes) in fresh(row, closes, &corners, &cut_already) {
                let fence = standing(skin, row.clone(), closes, high)?;
                out = parted(out, &fence)?;
                cut_already.extend(row);
            }
        }
    }
    Ok(out)
}

/// What of a row is not cut yet, in rows without a gap.
fn fresh(
    row: Vec<Side>,
    closes: bool,
    corners: &[DVec3],
    known: &[Side],
) -> Vec<(Vec<Side>, bool)> {
    let is_known = |s: &Side| {
        let on = |p: DVec3| known.iter().any(|k| on_row(&k.points, p).0 <= ON_EDGE);
        let middles = s.points.windows(2).map(|w| w[0].lerp(w[1], 0.5));
        s.points.iter().copied().chain(middles).all(on)
    };
    if known.is_empty() {
        return vec![(row, closes)];
    }
    let mut pieces: Vec<Side> = row.iter().flat_map(|s| cut(s, corners, ON_EDGE)).collect();
    let is_free: Vec<bool> = pieces.iter().map(|s| !is_known(s)).collect();
    let Some(gap) = is_free.iter().position(|f| !f) else {
        // Whole, and in the sides it was drawn with.
        return vec![(row, closes)];
    };
    // A ring is read from where it is known, so that no row is parted at its
    // start.
    let (mut free, mut out) = (is_free, Vec::new());
    if closes {
        pieces.rotate_left(gap);
        free.rotate_left(gap);
    }
    let mut own = Vec::new();
    for (piece, free) in pieces.into_iter().zip(free) {
        match free {
            true => own.push(piece),
            false if !own.is_empty() => out.push((std::mem::take(&mut own), false)),
            false => {}
        }
    }
    if !own.is_empty() {
        out.push((own, false));
    }
    out
}
