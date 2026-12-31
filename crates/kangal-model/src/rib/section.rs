// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outline of a tube or bar that no sketch holds (docs/design/tubes.md
//! §1): round, rectangular or a size of the standard library.

use crate::body::Failure;
use crate::doc::BarSection;
use crate::sketch::ElementId;
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Plane;
use kangal_kernel::profile::{find_loops, regions, Curve2, Region};
use kangal_kernel::tol;

pub use kangal_standard::{section as stock_section, sections as stock_sections};

/// The number the inner outline's elements begin with.
const INNER: u32 = 101;

/// The section's regions about the path at the origin, and the element that
/// names the face of every curve in them.
pub fn outline(section: &BarSection) -> Result<(Vec<Region>, Vec<ElementId>), Failure> {
    let size = || Failure::from("err_tube_size");
    let long = |v: f64| v.is_finite() && v > tol::LINEAR;
    let mut curves = Vec::new();
    let mut ids = Vec::new();
    let mut add = |all: Vec<Curve2>, first: u32| {
        for (n, c) in (first..).zip(all) {
            curves.push(c);
            ids.push(ElementId(n));
        }
    };
    match section {
        BarSection::Round { outer, inner } => {
            if !(long(*outer) && inner.is_finite() && *inner >= 0.0) {
                return Err(size());
            }
            if outer - inner <= tol::LINEAR {
                return Err("err_tube_wall".into());
            }
            let circle = |d: f64| Curve2::Circle {
                center: DVec2::ZERO,
                radius: d / 2.0,
            };
            add(vec![circle(*outer)], 1);
            if *inner > 0.0 {
                add(vec![circle(*inner)], INNER);
            }
        }
        BarSection::Rectangle {
            width,
            height,
            wall,
            radius,
        } => {
            let half = width.min(*height) / 2.0;
            if !(long(*width) && long(*height) && wall.is_finite() && *wall >= 0.0) {
                return Err(size());
            }
            if *wall >= half - tol::LINEAR {
                return Err("err_tube_wall".into());
            }
            if !(radius.is_finite() && (0.0..=half).contains(radius)) {
                return Err("err_tube_radius".into());
            }
            add(rectangle(*width, *height, *radius), 1);
            if *wall > 0.0 {
                let inner = (radius - wall).max(0.0);
                let [w, h] = [width, height].map(|v| v - 2.0 * wall);
                add(rectangle(w, h, inner), INNER);
            }
        }
        BarSection::Stock { family, size } => {
            let region = kangal_standard::section(family, size).ok_or("err_tube_stock")?;
            let loops = std::iter::once(&region.outer).chain(&region.holes);
            let most = loops.flat_map(|l| &l.src).max().copied().unwrap_or(0);
            let ids = (0..=most).map(|i| ElementId(i as u32 + 1)).collect();
            return Ok((vec![region], ids));
        }
    }
    Ok((regions(&find_loops(&curves, 1e-9)), ids))
}

/// The lines and the arcs of a rectangle about the origin with its corners
/// rounded by `r`.
fn rectangle(w: f64, h: f64, r: f64) -> Vec<Curve2> {
    let p = DVec2::new;
    let (x, y) = (w / 2.0, h / 2.0);
    let corners = [p(-x, -y), p(x, -y), p(x, y), p(-x, y)];
    let mut out = Vec::new();
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let way = (b - a).normalize();
        let (from, to) = (a + way * r, b - way * r);
        if from.distance(to) > tol::LINEAR {
            out.push(Curve2::Line { a: from, b: to });
        }
        if r > tol::LINEAR {
            out.push(Curve2::Arc {
                center: to + way.perp() * r,
                start: to,
                end: b + way.perp() * r,
            });
        }
    }
    out
}

/// The plane of the section at `at`, square to the unit `way`: its y points up,
/// on a vertical path along y; turned by `turn` about `way`.
pub fn plane(at: DVec3, way: DVec3, turn: f64) -> Plane {
    let side = DVec3::Z.cross(way);
    let x = match side.length() > 1e-6 {
        true => side.normalize(),
        false => DVec3::X,
    };
    let y = way.cross(x);
    let (sin, cos) = turn.sin_cos();
    Plane {
        origin: at,
        x: x * cos + y * sin,
        y: y * cos - x * sin,
    }
}

/// The area of `regions`.
pub fn area(regions: &[Region]) -> f64 {
    let of = |r: &Region| {
        let holes: f64 = r.holes.iter().map(|h| h.exact_area().abs()).sum();
        r.outer.exact_area().abs() - holes
    };
    regions.iter().map(of).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9 * b.abs().max(1.0), "{a} {b}");
    }

    #[test]
    fn sections_have_their_areas() {
        let of = |s: BarSection| area(&outline(&s).unwrap().0);
        let round = |outer, inner| BarSection::Round { outer, inner };
        near(of(round(10.0, 8.0)), 9.0 * PI);
        near(of(round(10.0, 0.0)), 25.0 * PI);
        let sharp = BarSection::Rectangle {
            width: 40.0,
            height: 40.0,
            wall: 3.0,
            radius: 0.0,
        };
        near(of(sharp), 444.0);
        let rounded = BarSection::Rectangle {
            width: 60.0,
            height: 40.0,
            wall: 3.0,
            radius: 5.0,
        };
        // Each rounded corner takes (4 - pi) r^2 / 4.
        let corners = (4.0 - PI) * (25.0 - 4.0);
        near(of(rounded), 2400.0 - 54.0 * 34.0 - corners);
        assert_eq!(
            outline(&round(10.0, 10.0)).unwrap_err().key,
            "err_tube_wall"
        );
    }

    #[test]
    fn a_section_stands_upright() {
        let flat = plane(DVec3::ZERO, DVec3::X, 0.0);
        assert!((flat.y - DVec3::Z).length() < 1e-12);
        assert!((flat.normal() - DVec3::X).length() < 1e-12);
        let up = plane(DVec3::ZERO, DVec3::Z, 0.0);
        assert!((up.y - DVec3::Y).length() < 1e-12);
    }
}
