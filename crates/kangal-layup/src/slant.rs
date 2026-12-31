// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cores whose edges are slanted, on a flat skin (docs/design/composites.md,
//! "Slanted cores").
//!
//! The other plies make their body as if the core were not there. The core
//! stands on it as a block with slanted sides; the plies over the core keep
//! their height square to the slant, so the block begins a little before the
//! edge of the core.

use crate::area::Area;
use crate::error::LayupError;
use crate::sample::Laid;
use crate::solid::{finished, stepped, united, Body};
use glam::DVec3;
use kangal_kernel::body::planar_sheet;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Plane;
use kangal_kernel::profile::{find_loops, regions, Curve2};
use kangal_kernel::sew::{join, JoinOptions};
use kangal_kernel::surface::Surface;
use kangal_kernel::surface_solid::close;
use kangal_kernel::tol;

/// Corners a core may have.
const MOST: usize = 48;

const FLAT: LayupError = LayupError::Value(
    "the solid of a core with slanted edges is made on a flat surface only: switch Make the \
     solid off, or give the cores upright edges",
);
const SHAPE: LayupError = LayupError::Value(
    "the solid of a core with slanted edges needs a contour of straight sides without a corner \
     that points inwards",
);
const NARROW: LayupError =
    LayupError::Value("a core is too narrow for the slant of its edges: they would meet");
const PARTLY: LayupError = LayupError::Value(
    "a ply ends on or beside a core with slanted edges: the other plies have to reach over it \
     on all sides or keep off it",
);

/// The plies that are cores with slanted edges.
pub(crate) fn slanted(laid: &Laid) -> Vec<usize> {
    let own = |n: &usize| laid.slant > 0.0 && laid.is_slanted(&laid.plies[*n]);
    (0..laid.plies.len()).filter(own).collect()
}

/// The corners of a contour in its way round, straight sides between them.
fn corners(area: &Area, up: DVec3) -> Result<Vec<DVec3>, LayupError> {
    let [outer] = &area.loops[..] else {
        return Err(SHAPE);
    };
    let points: Vec<DVec3> = outer.points().collect();
    let n = points.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (a, p, b) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
        let turn = (p - a)
            .normalize_or_zero()
            .cross((b - p).normalize_or_zero())
            .dot(up);
        if turn < -1e-6 {
            return Err(SHAPE);
        }
        if turn > 1e-6 {
            out.push(p);
        }
    }
    match (3..=MOST).contains(&out.len()) {
        true => Ok(out),
        false => Err(SHAPE),
    }
}

/// The same with every side moved outwards by `by`, or inwards below 0.
fn moved(corners: &[DVec3], up: DVec3, by: f64) -> Result<Vec<DVec3>, LayupError> {
    let n = corners.len();
    let out = |i: usize| (corners[(i + 1) % n] - corners[i]).cross(up).normalize();
    let corner = |i: usize| {
        let (a, b) = (out((i + n - 1) % n), out(i));
        corners[i] + (a + b) * (by / (1.0 + a.dot(b)))
    };
    let own: Vec<DVec3> = (0..n).map(corner).collect();
    let runs_on = |i: usize| {
        let (now, before) = (own[(i + 1) % n] - own[i], corners[(i + 1) % n] - corners[i]);
        now.dot(before) > tol::LINEAR * before.length()
    };
    match (0..n).all(runs_on) {
        true => Ok(own),
        false => Err(NARROW),
    }
}

/// A flat face through corners, seen from the side they run round to the left.
fn face(corners: &[DVec3]) -> Result<Solid, LayupError> {
    let x = (corners[1] - corners[0]).normalize();
    let last = corners[corners.len() - 1];
    let y = (last - corners[0]).reject_from_normalized(x).normalize();
    let plane = Plane {
        origin: corners[0],
        x,
        y,
    };
    let n = corners.len();
    let lines: Vec<Curve2> = (0..n)
        .map(|i| Curve2::Line {
            a: plane.project(corners[i]),
            b: plane.project(corners[(i + 1) % n]),
        })
        .collect();
    planar_sheet(&plane, &regions(&find_loops(&lines, tol::LINEAR)))
        .map_err(|e| LayupError::Body(e.to_string()))
}

/// The block between two contours with as many corners.
fn block(low: &[DVec3], high: &[DVec3]) -> Result<Solid, LayupError> {
    let failed = |e: String| LayupError::Body(e);
    let n = low.len();
    let mut faces = vec![face(high)?];
    for i in 0..n {
        let k = (i + 1) % n;
        faces.push(face(&[low[i], low[k], high[k], high[i]])?);
    }
    let parts: Vec<&Solid> = faces.iter().collect();
    let skin = join(&parts, &JoinOptions::default()).map_err(|e| failed(e.to_string()))?;
    let own = close(&skin.body).map_err(|e| failed(e.to_string()))?;
    Ok(own.solid)
}

/// The body of plies among which `cores` have slanted edges.
pub(crate) fn solid(laid: &Laid, cores: &[usize]) -> Result<Body, LayupError> {
    let Some((Surface::Plane(_), _)) = laid.skin.single() else {
        return Err(FLAT);
    };
    let others: Vec<usize> = (0..laid.plies.len())
        .filter(|n| !cores.contains(n))
        .collect();
    let plies: Vec<_> = others.iter().map(|n| laid.plies[*n].clone()).collect();
    let mut whole = match plies.is_empty() {
        true => None,
        false => Some(stepped(&Laid {
            plies: &plies,
            cloths: &[],
            ..*laid
        })?),
    };
    let steep = laid.slant.to_radians();
    let mut seen: Vec<&Area> = Vec::new();
    for core in cores {
        let own = &laid.plies[*core];
        let start = own.area.loops.first().ok_or(LayupError::NoArea)?;
        let first = start.points().next().ok_or(LayupError::NoArea)?;
        let up = laid.skin.at(first, None).normal;
        let edge = corners(&own.area, up)?;
        // Heights of the plies under and over it, which reach over it whole.
        let meets = |other: &Area, points: &[DVec3]| {
            let on = points.iter().filter(|p| other.contains(**p, up)).count();
            let back = other.loops.iter().flat_map(|l| l.points());
            let within = back.into_iter().any(|p| own.area.contains(p, up));
            match (on == points.len(), on == 0 && !within) {
                (true, _) => Ok(true),
                (_, true) => Ok(false),
                _ => Err(PARTLY),
            }
        };
        let (mut all, mut over) = (0.0, 0.0);
        for n in &others {
            if meets(&laid.plies[*n].area, &edge)? {
                let height = laid.height(&laid.plies[*n])?;
                all += height;
                over += if n > core { height } else { 0.0 };
            }
        }
        for other in &seen {
            if meets(other, &edge)? {
                return Err(PARTLY);
            }
        }
        seen.push(&own.area);
        let low = moved(&edge, up, over * (0.5 * steep).tan())?;
        for n in &others {
            // Also where the slant of the plies over it begins.
            if meets(&laid.plies[*n].area, &edge)? {
                meets(&laid.plies[*n].area, &low)?;
            }
        }
        let height = laid.height(own)?;
        let high = moved(&low, up, -height / steep.tan())?;
        let at =
            |row: &[DVec3], z: f64| -> Vec<DVec3> { row.iter().map(|p| *p + up * z).collect() };
        let made = block(&at(&low, all), &at(&high, all + height))?;
        whole = Some(united(whole, made)?);
    }
    finished(laid.skin, whole)
}
