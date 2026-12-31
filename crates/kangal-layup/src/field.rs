// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fields of a part that are kept free of the ends of plies and of seams: a
//! joint, a flange, the land around a bolt.

use crate::area::{Area, Side};
use crate::border::on_row;
use crate::curves::contours;
use crate::error::LayupError;
use crate::net::Net;
use crate::skin::Skin;
use glam::DVec3;
use kangal_kernel::wireframe::Piece;

/// The pieces into which a line is cut to see how much of it lies in a field,
/// as a part of its length.
const FINE: f64 = 0.02;

/// Every closed contour among the curves as a field of its own.
pub fn fields(skin: &Skin, curves: &[Piece], close: f64) -> Result<Vec<Area>, LayupError> {
    let each = contours(skin, curves, close)?.into_iter();
    each.map(|l| Area::new(skin, vec![l])).collect()
}

/// Of `side`, the length that lies in the field widened by `margin`.
fn length_in(skin: &Skin, side: &Side, field: &Area, margin: f64) -> f64 {
    let step = FINE * side.length();
    let mut out = 0.0;
    for w in side.points.windows(2) {
        let long = w[0].distance(w[1]);
        let n = (long / step).ceil().max(1.0) as usize;
        for k in 0..n {
            let at = w[0].lerp(w[1], (k as f64 + 0.5) / n as f64);
            let spot = skin.at(at, None);
            let near = field.nearest(spot.point, spot.normal);
            if near.is_some_and(|x| x.inside || x.distance < margin) {
                out += long / n as f64;
            }
        }
    }
    out
}

/// How much of the ends of a ply lies in a field widened by `margin`, mm: of
/// its contour without what runs along the edge of the `whole` part.
pub fn ends_in(
    skin: &Skin,
    whole: &Area,
    ply: &Area,
    field: &Area,
    margin: f64,
    close: f64,
) -> f64 {
    let on_edge = |s: &Side| {
        let p: DVec3 = s.points[0].lerp(s.points[1], 0.5);
        let edges = whole.loops.iter().flat_map(|l| &l.sides);
        (edges.map(|e| on_row(&e.points, p).0)).any(|d| d <= 2.0 * close)
    };
    let sides = ply.loops.iter().flat_map(|l| &l.sides);
    let ends = sides.filter(|s| !on_edge(s));
    ends.map(|s| length_in(skin, s, field, margin)).sum()
}

impl Net {
    /// From where to where the area reaches across the warp in the cloth laid
    /// flat, as far as the cloth goes; `None`: it lies beside it.
    pub fn across(&self, area: &Area) -> Option<[f64; 2]> {
        let points = area.loops.iter().flat_map(|l| l.points());
        let flat = points.filter_map(|p| Some(self.flat(p)?.1.y));
        let first = [f64::INFINITY, f64::NEG_INFINITY];
        let [low, high] = flat.fold(first, |[a, b], y| [a.min(y), b.max(y)]);
        (high >= low).then_some([low, high])
    }
}
