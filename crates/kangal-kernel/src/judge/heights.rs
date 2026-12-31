// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines of equal height (docs/design/judge-skins.md, "Heights"): a skin or a
//! net of triangles cut by planes that lie evenly above each other.

use super::cuts::{chained, cut};
use super::sided;
use crate::brep::Solid;
use crate::geom::Tri;
use glam::DVec3;

/// More lines than this say nothing any more, and take long.
pub const MOST_LINES: usize = 500;
/// Pieces a line of an exact skin is drawn with, over all faces it runs on.
const FINE: usize = 240;
/// A corner this little below a plane counts as in it, so as above it, mm: what
/// rounding does to a border at height 0 must not decide whether it has a line.
const NOISE: f64 = 1e-9;
/// A run smaller than this is a tip that touches a plane and no line, mm.
const TIP: f64 = 1e-3;

/// All pieces at one height.
#[derive(Clone, Debug, PartialEq)]
pub struct HeightLine {
    /// So many steps above the zero.
    pub number: i64,
    pub runs: Vec<Vec<DVec3>>,
}

/// More than [`MOST_LINES`] would be needed, or the step is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooMany;

/// The lines `step` apart along the unit `up`, height 0 at `zero`. `solid` is
/// what the triangles `tris` are of; one without faces is a mere net, such as a
/// scan, and its triangles are cut themselves.
pub fn height_lines(
    solid: &Solid,
    tris: &[Tri],
    (zero, up): (DVec3, DVec3),
    step: f64,
) -> Result<Vec<HeightLine>, TooMany> {
    let heights = tris.iter().flat_map(|t| t.p).map(|p| (p - zero).dot(up));
    let (low, high) = heights.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), h| {
        (a.min(h), b.max(h))
    });
    if low > high {
        return Ok(Vec::new());
    }
    if !(step > 0.0 && (high - low) / step <= MOST_LINES as f64) {
        return Err(TooMany);
    }
    let numbers = (low / step).floor() as i64..=(high / step).ceil() as i64;
    let line = |number: i64| {
        let at = zero + up * (number as f64 * step - NOISE);
        let mut runs = if solid.faces.is_empty() {
            cut_net(tris, at, up)
        } else {
            let runs = cut(solid, tris, at, up, FINE);
            let places = runs.into_iter();
            places
                .map(|r| r.into_iter().map(|p| p.at).collect())
                .collect()
        };
        runs.retain(|r: &Vec<DVec3>| r.iter().any(|p| p.distance(r[0]) > TIP));
        HeightLine { number, runs }
    };
    Ok(numbers.map(line).filter(|l| !l.runs.is_empty()).collect())
}

/// The cut of the triangles themselves. A corner in the plane counts as above
/// it, so no piece comes twice.
fn cut_net(tris: &[Tri], o: DVec3, m: DVec3) -> Vec<Vec<DVec3>> {
    let mut pieces = Vec::new();
    for tri in tris {
        let v = tri.p.map(|p| sided((p - o).dot(m)));
        let mut met = [None; 3];
        for (k, met) in met.iter_mut().enumerate() {
            let j = (k + 1) % 3;
            if (v[k] > 0.0) != (v[j] > 0.0) {
                *met = Some(tri.p[k].lerp(tri.p[j], v[k] / (v[k] - v[j])));
            }
        }
        let mut met = met.into_iter().flatten();
        if let (Some(a), Some(b)) = (met.next(), met.next()) {
            pieces.push([a, b]);
        }
    }
    chained(&pieces)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Frame;
    use crate::primitive::make_sphere;
    use crate::tess::tessellate;

    /// Radius 50, heights 10 to 40: circles of `√(2500 − h²)`.
    #[test]
    fn a_ball_has_circles_of_known_radius() {
        let ball = make_sphere(&Frame::WORLD, 50.0).unwrap();
        let tris = tessellate(&ball).tris;
        // The net alone, without its skin, is right within its fineness.
        for (solid, off) in [(&ball, 1e-6), (&Solid::default(), 0.3)] {
            let all = height_lines(solid, &tris, (DVec3::ZERO, DVec3::Z), 10.0).unwrap();
            for (number, radius) in [(1, 48.990), (2, 45.826), (3, 40.0), (4, 30.0), (-3, 40.0)] {
                let line = all.iter().find(|l| l.number == number).unwrap();
                for p in line.runs.iter().flatten() {
                    assert!((p.z - 10.0 * number as f64).abs() < 1e-6, "{p}");
                    let own = p.truncate().length();
                    assert!((own - radius).abs() < off + 5e-4, "{number}: {own}");
                }
                let long = line.runs.iter().flat_map(|r| r.windows(2));
                let long: f64 = long.map(|w| w[0].distance(w[1])).sum();
                let round = std::f64::consts::TAU * radius;
                assert!((long / round - 1.0).abs() < 0.01, "{number}: {long}");
            }
        }
    }

    /// A corner exactly in a plane: the ridge of a roof comes once, or not at
    /// all, and never twice.
    #[test]
    fn a_corner_in_the_plane_gives_no_piece_twice() {
        let p = [
            DVec3::ZERO,
            DVec3::new(10.0, 0.0, 10.0),
            DVec3::new(0.0, 10.0, 10.0),
            DVec3::new(10.0, 10.0, 20.0),
        ];
        let tri = |p: [DVec3; 3]| Tri {
            p,
            normal: DVec3::Z,
            face: 0,
        };
        let net = [tri([p[0], p[1], p[2]]), tri([p[1], p[3], p[2]])];
        let zero = (DVec3::ZERO, DVec3::Z);
        let all = height_lines(&Solid::default(), &net, zero, 10.0).unwrap();
        let middle: Vec<_> = all.iter().filter(|l| l.number == 1).collect();
        assert_eq!(middle.len(), 1);
        assert_eq!(middle[0].runs.len(), 1);
        assert_eq!(middle[0].runs[0].len(), 2);
        let fine = height_lines(&Solid::default(), &net, zero, 0.01);
        assert_eq!(fine, Err(TooMany));
    }
}
