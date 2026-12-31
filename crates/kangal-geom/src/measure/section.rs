// SPDX-License-Identifier: AGPL-3.0-or-later
//! The second moments of area of a flat face (docs/design/measure.md, "Area
//! moments"): what its outline resists bending and twisting with.
//!
//! In the plane of the face, with `x` and `y` from a point near it, Green's
//! theorem turns the integrals over the area into integrals along the edges:
//!
//! | Quantity | Along the edges |
//! |---|---|
//! | `∫ dA` | `½ ∮ (x dy − y dx)` |
//! | `∫ x dA`, `∫ y dA` | `½ ∮ x² dy`, `−½ ∮ y² dx` |
//! | `∫ x² dA`, `∫ y² dA` | `⅓ ∮ x³ dy`, `−⅓ ∮ y³ dx` |
//! | `∫ xy dA` | `½ ∮ x² y dy` |
//!
//! The edges are integrated by the Gauss-Legendre pieces of the module above:
//! to rounding error along lines and circles, along other curves until two
//! refinements agree.

use super::{gauss_pieces, NUMERIC_TOLERANCE};
use crate::brep::{CoEdge, Edge, FaceId, Solid};
use crate::curve::Curve;
use crate::geom::Plane;
use glam::DVec3;
use std::f64::consts::PI;

/// The second moments of area of a flat face about its centre of area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaMoments {
    pub area: f64,
    pub centroid: DVec3,
    /// The two main moments, the larger first: `∫ d² dA`, `d` the distance
    /// from the axis of the same index.
    pub main: [f64; 2],
    /// Unit vectors in the plane of the face, the axes the main moments are
    /// taken about, through the centre of area. A face whose moments are the
    /// same about every axis gets those of its plane.
    pub axes: [DVec3; 2],
    /// `∫ r² dA` about the centre of area: the sum of the two.
    pub polar: f64,
    /// Computed to rounding error.
    pub exact: bool,
}

/// The integrals along the edges, in the order of the table.
type Sums = [f64; 6];

fn along(e: &Edge, plane: &Plane, pieces: usize) -> Sums {
    gauss_pieces(e.t0, e.t1, pieces, |t| {
        let (p, d) = match &e.curve {
            Curve::Intersection(m) => m.eval_d1(t),
            c => (c.eval(t), c.d1(t)),
        };
        let q = p - plane.origin;
        let (x, y) = (q.dot(plane.x), q.dot(plane.y));
        let (dx, dy) = (d.dot(plane.x), d.dot(plane.y));
        [
            0.5 * (x * dy - y * dx),
            0.5 * x * x * dy,
            -0.5 * y * y * dx,
            x * x * x / 3.0 * dy,
            -y * y * y / 3.0 * dx,
            0.5 * x * x * y * dy,
        ]
    })
}

/// The sums along one edge and whether they are exact. `size` is a length no
/// coordinate of the face exceeds by much: what a sum may be off by is told
/// by it.
fn edge_sums(e: &Edge, plane: &Plane, size: f64) -> (Sums, bool) {
    match &e.curve {
        Curve::Line(_) => return (along(e, plane, 1), true),
        // Trigonometric polynomials of degree 4 at most: pieces of a
        // sixteenth of a turn integrate them to rounding.
        Curve::Circle(_) => {
            let pieces = ((e.t1 - e.t0).abs() / (PI / 8.0)).ceil().max(1.0);
            return (along(e, plane, pieces as usize), true);
        }
        _ => {}
    }
    let mut pieces = 16;
    let mut last = along(e, plane, pieces);
    let scale = [2, 3, 3, 4, 4, 4].map(|power| size.powi(power));
    loop {
        pieces *= 2;
        let now = along(e, plane, pieces);
        let agree = (0..6).all(|k| (now[k] - last[k]).abs() <= NUMERIC_TOLERANCE * 0.1 * scale[k]);
        if agree || pieces >= 1 << 12 {
            return (now, false);
        }
        last = now;
    }
}

/// The area moments of face `f`, a flat one; `holes`: what its holes take
/// away is left out (`false`: the outline alone, filled). `None` for a face
/// that is not flat or has no area.
pub fn area_moments(solid: &Solid, f: FaceId, holes: bool) -> Option<AreaMoments> {
    let face = solid.faces.get(f)?;
    let mut plane = face.plane()?;
    let edge = |ce: &CoEdge| solid.edges.get(ce.edge);
    let points = || {
        let edges = face.loops.iter().flatten().filter_map(edge);
        edges.flat_map(|e| [0.0, 0.25, 0.5, 0.75].map(|s| e.eval(e.t0 + (e.t1 - e.t0) * s)))
    };
    let count = points().count();
    if count == 0 {
        return None;
    }
    plane.origin = points().sum::<DVec3>() / count as f64;
    let size = points()
        .map(|p| p.distance(plane.origin))
        .fold(0.0, f64::max);
    let mut exact = true;
    let mut loops: Vec<Sums> = Vec::with_capacity(face.loops.len());
    for l in &face.loops {
        let mut sum = [0.0; 6];
        for ce in l {
            let (part, closed_form) = edge_sums(edge(ce)?, &plane, size);
            exact &= closed_form;
            let sign = if ce.reversed { -1.0 } else { 1.0 };
            for k in 0..6 {
                sum[k] += sign * part[k];
            }
        }
        loops.push(sum);
    }
    // The outline is the loop round the largest area; the holes run the other
    // way round, so that adding takes them away.
    let outline = (loops.iter()).max_by(|a, b| a[0].abs().total_cmp(&b[0].abs()))?;
    let turn = outline[0].signum();
    let taken: Vec<&Sums> = match holes {
        true => loops.iter().collect(),
        false => vec![outline],
    };
    let [area, sx, sy, sxx, syy, sxy] =
        std::array::from_fn(|k| turn * taken.iter().map(|l| l[k]).sum::<f64>());
    if area <= 1e-12 * size * size {
        return None;
    }
    let (cx, cy) = (sx / area, sy / area);
    let (xx, yy, xy) = (
        sxx - area * cx * cx,
        syy - area * cy * cy,
        sxy - area * cx * cy,
    );
    let polar = xx + yy;
    let half = 0.5 * (xx - yy);
    let spread = half.hypot(xy);
    let [cos, sin] = if spread <= 1e-12 * polar {
        [1.0, 0.0]
    } else {
        // The area reaches farthest along half the angle of (half, xy); the
        // larger moment is about the axis square to it.
        let turn = 0.5 * f64::atan2(xy, half) + 0.5 * PI;
        [turn.cos(), turn.sin()]
    };
    let first = upright(plane.x * cos + plane.y * sin);
    Some(AreaMoments {
        area,
        centroid: plane.origin + plane.x * cx + plane.y * cy,
        main: [0.5 * polar + spread, 0.5 * polar - spread],
        axes: [first, upright(plane.normal().cross(first))],
        polar,
        exact,
    })
}

/// `d` or its opposite: the one whose largest component is positive. What
/// rounding left of a component that is none is taken off.
fn upright(d: DVec3) -> DVec3 {
    let d = DVec3::from_array(d.to_array().map(|x| if x.abs() < 1e-14 { 0.0 } else { x }));
    let big = d
        .to_array()
        .into_iter()
        .fold(0.0f64, |b, x| if x.abs() > b.abs() + 1e-12 { x } else { b });
    if big < 0.0 {
        -d
    } else {
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::subtract;
    use crate::geom::Frame;
    use crate::primitive::{make_box, make_cylinder};
    use crate::surface::Surface;

    fn at(x: f64, y: f64, z: f64) -> Frame {
        Frame {
            origin: DVec3::new(x, y, z),
            ..Frame::WORLD
        }
    }

    /// The flat face of `s` at height `z`.
    fn flat(s: &Solid, z: f64) -> FaceId {
        (0..s.faces.len())
            .find(|&f| {
                matches!(s.faces[f].surface, Surface::Plane(p)
                    if p.normal().z.abs() > 0.5 && (p.origin.z - z).abs() < 1e-9)
            })
            .unwrap()
    }

    fn close(got: f64, want: f64) {
        assert!((got - want).abs() <= 1e-10 * want.abs(), "{got} {want}");
    }

    #[test]
    fn a_rectangle_has_b_h_cubed_over_twelve() {
        // 20 along x, 40 along y, far from the origin.
        let b = make_box(&at(300.0, -70.0, 0.0), 20.0, 40.0, 5.0).unwrap();
        let m = area_moments(&b, flat(&b, 5.0), true).unwrap();
        close(m.area, 800.0);
        close(m.main[0], 20.0 * 40f64.powi(3) / 12.0);
        close(m.main[1], 40.0 * 20f64.powi(3) / 12.0);
        close(m.polar, m.main[0] + m.main[1]);
        assert!(m.axes[0].distance(DVec3::X) < 1e-9, "{:?}", m.axes);
        assert!(m.axes[1].distance(DVec3::Y) < 1e-9, "{:?}", m.axes);
        assert!(m.centroid.distance(DVec3::new(310.0, -50.0, 5.0)) < 1e-9);
        assert!(m.exact);
    }

    #[test]
    fn a_ring_and_its_outline() {
        let tube = subtract(
            &make_cylinder(&at(5.0, 5.0, 0.0), 20.0, 10.0).unwrap(),
            &make_cylinder(&at(5.0, 5.0, -1.0), 16.0, 12.0).unwrap(),
        )
        .unwrap();
        let tube = tube.solid().unwrap();
        let top = flat(tube, 10.0);
        let ring = area_moments(tube, top, true).unwrap();
        let want = PI / 4.0 * (20f64.powi(4) - 16f64.powi(4));
        close(ring.main[0], want);
        close(ring.main[1], want);
        close(ring.polar, 2.0 * want);
        let disc = area_moments(tube, top, false).unwrap();
        close(disc.main[0], PI / 4.0 * 20f64.powi(4));
    }

    #[test]
    fn a_turned_rectangle_has_turned_axes() {
        let (s, c) = 25f64.to_radians().sin_cos();
        let frame = Frame {
            origin: DVec3::new(3.0, 4.0, 0.0),
            x: DVec3::new(c, s, 0.0),
            y: DVec3::new(-s, c, 0.0),
            z: DVec3::Z,
        };
        let b = make_box(&frame, 60.0, 10.0, 5.0).unwrap();
        let m = area_moments(&b, flat(&b, 5.0), true).unwrap();
        close(m.main[0], 10.0 * 60f64.powi(3) / 12.0);
        close(m.main[1], 60.0 * 10f64.powi(3) / 12.0);
        // Bent about its short side it resists most.
        assert!(m.axes[0].cross(frame.y).length() < 1e-9, "{:?}", m.axes);
    }

    #[test]
    fn a_round_face_is_no_section() {
        let c = make_cylinder(&Frame::WORLD, 5.0, 10.0).unwrap();
        let side = (0..c.faces.len())
            .find(|&f| matches!(c.faces[f].surface, Surface::Cylinder(_)))
            .unwrap();
        assert_eq!(area_moments(&c, side, true), None);
    }

    /// Faces whose moments were worked out from their parts: area, centre, the
    /// two main moments and the way of the axis of the larger one.
    #[test]
    fn an_angle_a_drilled_plate_and_a_quarter_disc() {
        use crate::boolean::intersect;
        use crate::profile::{Loop, Region};
        use glam::DVec2;
        let outline = [
            [0.0, 0.0],
            [50.0, 0.0],
            [50.0, 8.0],
            [8.0, 8.0],
            [8.0, 80.0],
            [0.0, 80.0],
        ];
        let region = Region {
            outer: Loop::polygon(outline.map(DVec2::from).to_vec(), (0..6).collect()),
            holes: Vec::new(),
        };
        let plane = Plane {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
        };
        let (angle, _) = crate::prism::prism(&plane, &[region], 0.0, 5.0);
        let plate = subtract(
            &make_box(&Frame::WORLD, 100.0, 60.0, 5.0).unwrap(),
            &make_cylinder(&at(70.0, 40.0, -1.0), 12.0, 7.0).unwrap(),
        )
        .unwrap();
        let quarter = intersect(
            &make_box(&Frame::WORLD, 40.0, 40.0, 5.0).unwrap(),
            &make_cylinder(&at(0.0, 0.0, -1.0), 30.0, 7.0).unwrap(),
        )
        .unwrap();
        let (plate, quarter) = (plate.solid().unwrap(), quarter.solid().unwrap());
        for (solid, holes, area, centre, main, way, polar) in [
            (
                &angle,
                true,
                976.0,
                [12.606557, 27.606557],
                [705084.728, 114095.774],
                21.074538,
                819180.503,
            ),
            (
                plate,
                true,
                5547.610658,
                [48.369066, 29.184533],
                [4791134.990, 1731652.878],
                88.166170,
                6522787.867,
            ),
            (
                plate,
                false,
                6000.0,
                [50.0, 30.0],
                [5e6, 1.8e6],
                90.0,
                6.8e6,
            ),
            (
                quarter,
                true,
                706.858347,
                [12.732395, 12.732395],
                [57793.12809, 31110.01004],
                45.0,
                88903.13812,
            ),
        ] {
            let m = area_moments(solid, flat(solid, 5.0), holes).unwrap();
            // As many digits as the numbers have.
            let near = |got: f64, want: f64| {
                assert!(
                    (got - want).abs() <= 3e-9 * want.abs() + 6e-7,
                    "{got} {want}"
                );
            };
            near(m.area, area);
            near(m.centroid.x, centre[0]);
            near(m.centroid.y, centre[1]);
            assert!((m.main[0] - main[0]).abs() < 6e-4 && (m.main[1] - main[1]).abs() < 6e-4);
            assert!((m.polar - polar).abs() < 1e-3, "{}", m.polar);
            let is = m.axes[0].y.atan2(m.axes[0].x).to_degrees();
            assert!(
                (is - way)
                    .rem_euclid(180.0)
                    .min((way - is).rem_euclid(180.0))
                    < 1e-6
            );
        }
    }
}
