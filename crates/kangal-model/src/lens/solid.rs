// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solid of one piece of glass (docs/design/optics.md, "Lens Row"): its
//! two faces, a flat ring from the smaller of them out to the rim, and the
//! rim, all turned about the axis. Spheres and planes are exact; an aspheric
//! face is a cubic spline through close points, off by less than light sees.

use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::bspline::BsplineCurve2;
use kangal_kernel::geom::Plane;
use kangal_kernel::prism::FaceTag;
use kangal_kernel::profile::{Loop, LoopKind, Region, Seg};
use kangal_kernel::revolve::revolve;
use kangal_optics::lens::rows::Element;
use kangal_optics::surface::Profile;
use std::f64::consts::TAU;
use std::sync::Arc;

/// The faces, by the number in their name.
pub const FRONT: u32 = 1;
const FRONT_RING: u32 = 2;
pub const RIM: u32 = 3;
const BACK_RING: u32 = 4;
pub const BACK: u32 = 5;
/// The line on the axis, which makes no face.
const AXIS: u32 = 6;

/// Radii closer than this are the same, mm.
const SAME: f64 = 1e-6;
/// The least thickness at the rim, mm.
pub const LEAST_RIM: f64 = 0.01;
/// Spans of the spline of an aspheric face.
const SPANS: usize = 48;

/// Why a row makes no solid: a text key.
pub type Refused = &'static str;

/// How far the glass goes from the axis.
pub fn rim_of(e: &Element, margin: f64) -> f64 {
    e.clear[0].max(e.clear[1]) + margin.max(0.0)
}

/// The face from the axis out to `r`, standing at `at`: the edge and its end.
fn face(p: &Profile, r: f64, at: f64) -> Result<(Seg, DVec2), Refused> {
    const DEEP: &str = "err_lens_deep";
    let (z, slope) = p.height_and_slope(r).ok_or(DEEP)?;
    let end = DVec2::new(r, at + z);
    let seg = if !p.terms.iter().all(|a| *a == 0.0) || (p.conic != 0.0 && p.curvature != 0.0) {
        let radius = |k: usize| r * k as f64 / SPANS as f64;
        let params: Vec<f64> = (0..=SPANS).map(radius).collect();
        let mut points = Vec::with_capacity(params.len());
        for &x in &params {
            points.push(DVec2::new(x, at + p.height(x).ok_or(DEEP)?));
        }
        let ends = [DVec2::X, DVec2::new(1.0, slope)];
        let curve = BsplineCurve2::interpolate_clamped(&points, &params, ends);
        Seg::Spline {
            curve: Arc::new(curve.map_err(|_| "err_lens_value")?),
            reversed: false,
        }
    } else if p.curvature == 0.0 {
        Seg::Line
    } else {
        let radius = 1.0 / p.curvature;
        Seg::Arc {
            center: DVec2::new(0.0, at + radius),
            radius: radius.abs(),
            // Out from the axis: to the right along the underside of a circle
            // that lies above.
            ccw: radius > 0.0,
        }
    };
    Ok((seg, end))
}

fn turned_round(seg: Seg) -> Seg {
    match seg {
        Seg::Line => Seg::Line,
        Seg::Arc {
            center,
            radius,
            ccw,
        } => Seg::Arc {
            center,
            radius,
            ccw: !ccw,
        },
        Seg::Spline { curve, reversed } => Seg::Spline {
            curve,
            reversed: !reversed,
        },
    }
}

/// Is there glass between the two faces wherever both are, and at the rim?
fn is_thick(e: &Element) -> bool {
    let shared = e.clear[0].min(e.clear[1]);
    let inside = (0..=SPANS).all(|k| {
        let r = shared * k as f64 / SPANS as f64;
        match (e.front.height(r), e.back.height(r)) {
            (Some(front), Some(back)) => e.thick + back - front > 0.0,
            _ => true,
        }
    });
    inside && e.at_rim().is_none_or(|t| t >= LEAST_RIM)
}

/// The glass with its axis on Z, the light going up; and the number of every
/// face.
pub fn solid(e: &Element, margin: f64) -> Result<(Solid, Vec<u32>), Refused> {
    let numbers = [e.thick, e.clear[0], e.clear[1], margin];
    let sound = numbers.iter().all(|v| v.is_finite());
    if !sound || e.thick <= 0.0 || e.clear.iter().any(|r| *r <= SAME) {
        return Err("err_lens_value");
    }
    if !is_thick(e) {
        return Err("err_lens_rim");
    }
    let rim = rim_of(e, margin);
    let (front, front_end) = face(&e.front, e.clear[0], e.place)?;
    let (back, back_end) = face(&e.back, e.clear[1], e.place + e.thick)?;
    // The corners and the edge that leaves each.
    let mut corners = vec![(DVec2::new(0.0, e.place), front, FRONT)];
    if rim - e.clear[0] > SAME {
        corners.push((front_end, Seg::Line, FRONT_RING));
        corners.push((DVec2::new(rim, front_end.y), Seg::Line, RIM));
    } else {
        corners.push((front_end, Seg::Line, RIM));
    }
    if rim - e.clear[1] > SAME {
        corners.push((DVec2::new(rim, back_end.y), Seg::Line, BACK_RING));
    }
    corners.push((back_end, turned_round(back), BACK));
    let top = DVec2::new(0.0, e.place + e.thick);
    corners.push((top, Seg::Line, AXIS));
    let numbers: Vec<u32> = corners.iter().map(|c| c.2).collect();
    let outer = Loop {
        points: corners.iter().map(|c| c.0).collect(),
        kind: LoopKind::Chain,
        src: (0..corners.len()).collect(),
        segs: corners.into_iter().map(|c| c.1).collect(),
    };
    let region = Region {
        outer,
        holes: Vec::new(),
    };
    let half_plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let (solid, tags) = revolve(&half_plane, &[region], DVec2::ZERO, DVec2::Y, TAU)
        .map_err(|_| "err_lens_value")?;
    let faces = tags
        .iter()
        .map(|t| match t {
            FaceTag::Side { curve } => numbers.get(*curve).copied().unwrap_or(AXIS),
            // A full turn has no ends.
            FaceTag::StartCap { .. } | FaceTag::EndCap { .. } => AXIS,
        })
        .collect();
    Ok((solid, faces))
}

/// Do two pieces next to each other keep apart, or meet along a whole face?
pub fn keep_apart(front: &Element, back: &Element) -> bool {
    let gap = back.place - front.place - front.thick;
    if gap.abs() < SAME {
        // Cemented: the same face is the back of one and the front of the
        // other.
        return front.back == back.front;
    }
    let shared = front.clear[1].min(back.clear[0]);
    (0..=SPANS).all(|k| {
        let r = shared * k as f64 / SPANS as f64;
        match (front.back.height(r), back.front.height(r)) {
            (Some(a), Some(b)) => gap + b - a >= -SAME,
            _ => true,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::check_solid;
    use kangal_optics::lens::rows::{LensRow, Row};
    use std::f64::consts::PI;

    fn volume(s: &Solid) -> f64 {
        crate::measure::solid_properties(s).unwrap().volume
    }

    /// A cap of a sphere: `pi h^2 (3 R - h) / 3`.
    fn cap(radius: f64, wide: f64) -> f64 {
        let h = radius - (radius * radius - wide * wide).sqrt();
        PI * h * h * (3.0 * radius - h) / 3.0
    }

    #[test]
    fn a_lens_bent_to_both_sides_has_the_volume_of_a_disc_and_two_caps() {
        let row = LensRow {
            rows: vec![
                Row::new(50.0, 6.0, "N-BK7", 20.0),
                Row::new(-40.0, 0.0, "", 20.0),
            ],
            stop: 0,
        };
        let e = &row.elements()[0];
        let (s, faces) = solid(e, 0.0).unwrap();
        assert_eq!(check_solid(&s), Ok(()));
        assert_eq!(faces.len(), 3);
        let wanted = PI * 100.0 * e.at_rim().unwrap() + cap(50.0, 10.0) + cap(40.0, 10.0);
        assert!((volume(&s) / wanted - 1.0).abs() < 1e-6);
    }

    #[test]
    fn every_piece_of_the_built_in_rows_is_sound_and_keeps_apart() {
        for row in [
            LensRow::single(),
            LensRow::cemented_pair(),
            LensRow::three_lenses(),
        ] {
            let all = row.elements();
            for e in &all {
                let (s, faces) = solid(e, 1.0).unwrap();
                assert_eq!(check_solid(&s), Ok(()));
                assert!(faces.contains(&FRONT) && faces.contains(&BACK) && faces.contains(&RIM));
            }
            assert!(all.windows(2).all(|w| keep_apart(&w[0], &w[1])));
        }
    }

    /// A paraboloid bowl under a disc: `pi r^4 / (4 R)`.
    #[test]
    fn an_aspheric_face_is_close_to_its_formula() {
        let mut front = Row::new(50.0, 8.0, "N-BK7", 30.0);
        front.conic = -1.0;
        let row = LensRow {
            rows: vec![front, Row::new(0.0, 0.0, "", 30.0)],
            stop: 0,
        };
        let e = &row.elements()[0];
        let (s, _) = solid(e, 0.0).unwrap();
        assert_eq!(check_solid(&s), Ok(()));
        let wanted = PI * 225.0 * 8.0 - PI * 15.0f64.powi(4) / (4.0 * 50.0);
        assert!((volume(&s) / wanted - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_row_that_makes_no_glass_says_why() {
        let thin = |thick, wide| {
            let row = LensRow {
                rows: vec![
                    Row::new(30.0, thick, "F2", wide),
                    Row::new(-30.0, 0.0, "", wide),
                ],
                stop: 0,
            };
            solid(&row.elements()[0], 0.0).err()
        };
        assert_eq!(thin(3.0, 20.0), Some("err_lens_rim"));
        assert_eq!(thin(-1.0, 20.0), Some("err_lens_value"));
        assert_eq!(thin(80.0, 61.0), Some("err_lens_deep"));
        assert_eq!(thin(5.0, 10.0), None);
    }
}
