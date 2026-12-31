// SPDX-License-Identifier: AGPL-3.0-or-later
//! One patch with few control points between two, three or four curves or four
//! points: something to shape by its net (docs/design/freeform-core.md §13).

use super::{grid_sheet, SurfError};
use crate::brep::Solid;
use crate::bspline::{coons, rebuild_surface, BsplineCurve, BsplineSurface};
use glam::DVec3;

/// Ends this near are one corner: the mean of the two.
const CORNER: f64 = 0.1;

/// Why there is no patch.
#[derive(Clone, Debug, PartialEq)]
pub enum LightError {
    /// Neither two, three or four curves nor four points.
    Count,
    /// The ends of two curves do not meet; how far they are apart.
    Apart(f64),
    /// The curves close already with fewer than four sides.
    Closed,
    /// So many points do not carry the degree.
    Net,
    Surface(SurfError),
}

/// A patch, and how far its net of the wanted size lies from the exact blend of
/// the borders.
pub struct LightPatch {
    pub sheet: Solid,
    pub surface: BsplineSurface,
    pub deviation: f64,
}

/// A straight side.
pub fn side_between(a: DVec3, b: DVec3) -> Option<BsplineCurve> {
    if a.distance(b) <= CORNER {
        return None;
    }
    BsplineCurve::new(1, vec![0.0, 0.0, 1.0, 1.0], vec![a, b], None).ok()
}

/// `c` from `a` to `b`: its first and last control point moved there.
fn ending_at(c: &BsplineCurve, a: DVec3, b: DVec3) -> Option<BsplineCurve> {
    let c = c.to_clamped();
    let mut points = c.points().to_vec();
    let last = points.len() - 1;
    points[0] = a;
    points[last] = b;
    let weights = c.weights().map(<[f64]>::to_vec);
    BsplineCurve::new(c.degree(), c.knots().to_vec(), points, weights).ok()
}

/// The curves one after another, each begun where the one before ends; the
/// first gap that no order closes when there is none.
fn in_order(curves: &[BsplineCurve]) -> Result<Vec<BsplineCurve>, f64> {
    let mut least = f64::INFINITY;
    for first in 0..curves.len() {
        for turned in [false, true] {
            let mut left: Vec<&BsplineCurve> = curves.iter().collect();
            let c = left.remove(first);
            let mut run = vec![if turned { c.reversed() } else { c.clone() }];
            while !left.is_empty() {
                let end = run[run.len() - 1].end();
                let next = (left.iter().enumerate())
                    .flat_map(|(k, c)| [(k, false, c.start()), (k, true, c.end())])
                    .map(|(k, back, p)| (k, back, p.distance(end)))
                    .min_by(|a, b| a.2.total_cmp(&b.2));
                let Some((k, back, gap)) = next else { break };
                if gap > CORNER {
                    least = least.min(gap);
                    break;
                }
                let c = left.remove(k);
                run.push(if back { c.reversed() } else { c.clone() });
            }
            if left.is_empty() {
                return Ok(run);
            }
        }
    }
    Err(least)
}

/// The four sides of the patch, end to end.
fn four(curves: &[BsplineCurve]) -> Result<[BsplineCurve; 4], LightError> {
    let straight = |a, b| side_between(a, b).ok_or(LightError::Closed);
    let mut run = match curves.len() {
        2 => {
            let (a, b) = (&curves[0], &curves[1]);
            // The two run side by side: turned so that the ways across are
            // short.
            let along = a.end().distance(b.start()) + b.end().distance(a.start());
            let against = a.end().distance(b.end()) + b.start().distance(a.start());
            let b = if along <= against {
                b.clone()
            } else {
                b.reversed()
            };
            let over = straight(a.end(), b.start())?;
            let back = straight(b.end(), a.start())?;
            vec![a.clone(), over, b, back]
        }
        3 => {
            let mut run = in_order(curves).map_err(LightError::Apart)?;
            run.push(straight(run[2].end(), run[0].start())?);
            run
        }
        4 => in_order(curves).map_err(LightError::Apart)?,
        _ => return Err(LightError::Count),
    };
    let gap = run[3].end().distance(run[0].start());
    if gap > CORNER {
        return Err(LightError::Apart(gap));
    }
    let corners: Vec<DVec3> = (0..4)
        .map(|k| 0.5 * (run[(k + 3) % 4].end() + run[k].start()))
        .collect();
    for (k, c) in run.iter_mut().enumerate() {
        *c = ending_at(c, corners[k], corners[(k + 1) % 4])
            .ok_or(LightError::Surface(SurfError::Degenerate))?;
    }
    <[BsplineCurve; 4]>::try_from(run).map_err(|_| LightError::Count)
}

/// The patch between `curves` with `count` control points of `degree` each way.
/// Sides that are missing are straight.
pub fn light_patch(
    curves: &[BsplineCurve],
    count: [usize; 2],
    degree: [usize; 2],
) -> Result<LightPatch, LightError> {
    if (0..2).any(|d| degree[d] == 0 || count[d] <= degree[d]) {
        return Err(LightError::Net);
    }
    let [low, right, high, left] = four(curves)?;
    let exact = coons(&low, &high.reversed(), &left.reversed(), &right)
        .map_err(|e| LightError::Surface(SurfError::Skin(e)))?;
    let fit = rebuild_surface(&exact, count, degree, true).map_err(|_| LightError::Net)?;
    let sheet =
        grid_sheet(&[vec![fit.result.clone()]], false, false).map_err(LightError::Surface)?;
    Ok(LightPatch {
        sheet,
        surface: fit.result,
        deviation: fit.deviation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::sheet_properties;
    use glam::DVec2;

    const CORNERS: [DVec3; 4] = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(100.0, 0.0, 10.0),
        DVec3::new(100.0, 80.0, 0.0),
        DVec3::new(0.0, 80.0, 20.0),
    ];

    fn sides() -> Vec<BsplineCurve> {
        (0..4)
            .map(|k| side_between(CORNERS[k], CORNERS[(k + 1) % 4]).unwrap())
            .collect()
    }

    #[test]
    fn four_points_make_the_twisted_patch() {
        let made = light_patch(&sides(), [4, 5], [3, 3]).unwrap();
        assert_eq!(
            (made.surface.count(), made.surface.degree()),
            ([4, 5], [3, 3])
        );
        assert!(made.deviation < 1e-9);
        let middle = made.surface.eval(DVec2::new(0.5, 0.5));
        assert!(middle.distance(DVec3::new(50.0, 40.0, 7.5)) < 1e-9);
        let area = sheet_properties(&made.sheet).unwrap().area;
        assert!((area - 8101.457390).abs() < 1e-3, "{area}");
    }

    #[test]
    fn missing_sides_are_straight_whatever_the_order() {
        let s = sides();
        let opposite = [s[0].clone(), s[2].clone()];
        let three = [s[2].clone(), s[0].reversed(), s[1].clone()];
        for curves in [&opposite[..], &three[..]] {
            let made = light_patch(curves, [4, 4], [3, 3]).unwrap();
            let middle = made.surface.eval(DVec2::new(0.5, 0.5));
            assert!(middle.distance(DVec3::new(50.0, 40.0, 7.5)) < 1e-9);
        }
    }

    #[test]
    fn what_is_no_patch_is_refused() {
        let s = sides();
        let triangle = [
            s[0].clone(),
            s[1].clone(),
            side_between(CORNERS[2], CORNERS[0]).unwrap(),
        ];
        let made = light_patch(&triangle, [4, 4], [3, 3]);
        assert_eq!(made.err(), Some(LightError::Closed));
        assert_eq!(light_patch(&s, [3, 4], [3, 3]).err(), Some(LightError::Net));
        assert_eq!(
            light_patch(&s[..1], [4, 4], [3, 3]).err(),
            Some(LightError::Count)
        );
        let mut off = s;
        off[2] = side_between(CORNERS[2] + DVec3::Z, CORNERS[3]).unwrap();
        match light_patch(&off, [4, 4], [3, 3]).err() {
            Some(LightError::Apart(gap)) => assert!((gap - 1.0).abs() < 1e-9, "{gap}"),
            other => panic!("{other:?}"),
        }
    }
}
