// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curved cracks at a round hole (NASA TM-85793, equations 53 to 94). The
//! formulas are for two alike on both sides; one alone is worked out of them
//! with the factor of R. C. Shah (ASTM STP 590, 1976, page 429).

use super::ellipse::{secant, Ratios};
use super::embedded::{middle_change, middle_series};
use crate::crack::{Crack, Wall};
use crate::stress::Split;
use std::f64::consts::{FRAC_PI_2, PI};

/// Half an ellipse in the bore, half way through the wall. Bending as of a
/// crack inside the wall: by its most stressed point.
pub(super) fn surface(crack: &Crack, wall: &Wall, s: Split, angle: f64) -> f64 {
    let r = Ratios::new(crack, wall, angle);
    let l = nearness(crack, wall, (0.9 * angle).cos());
    let g2 = concentration(l) / (1.0 + 0.08 * l * l);
    let g3 = 1.0 + 0.1 * (1.0 - r.cos).powi(2) * (1.0 - r.at).powi(10);
    let all = r.series(middle_series(&r)) * middle_change(&r) * g2 * g3 * r.turn();
    let stress = s.membrane + s.bending.abs() * r.at;
    stress * all * sides(crack, wall, r.at) * r.root(crack.depth)
}

/// A quarter of an ellipse where the bore meets the face.
pub(super) fn corner(crack: &Crack, wall: &Wall, s: Split, angle: f64) -> f64 {
    let r = Ratios::new(crack, wall, angle);
    let square = r.at.powi(2);
    let rise = (1.0 + 0.1 * (1.0 - r.cos).powi(2)) * (0.85 + 0.15 * r.at.powf(0.25));
    let (m, g1, g3, g4) = if r.is_flat() {
        let m = [
            1.13 - 0.09 * r.ac,
            -0.54 + 0.89 / (0.2 + r.ac),
            0.5 - 1.0 / (0.65 + r.ac) + 14.0 * (1.0 - r.ac).powi(24),
        ];
        let g4 = 1.0 - 0.7 * (1.0 - r.at) * (r.ac - 0.2) * (1.0 - r.ac);
        (m, 0.1 + 0.35 * square, 1.0 + 0.04 * r.ac, g4)
    } else {
        let fourth = r.ca.powi(4);
        let m = [
            r.ca.sqrt() * (1.0 + 0.04 * r.ca),
            0.2 * fourth,
            -0.11 * fourth,
        ];
        (m, 0.1 + 0.35 * r.ca * square, 1.13 - 0.09 * r.ca, 1.0)
    };
    let g1 = 1.0 + g1 * (1.0 - r.sin).powi(2);
    let shared = r.series(m) * g1 * g3 * rise * g4 * r.turn();
    let pulled = 0.85;
    let bent = 0.85 - 0.25 * r.at.powf(0.25);
    let g2 = |share: f64| {
        let l = nearness(crack, wall, (share * angle).cos());
        concentration(l) / (1.0 + 0.13 * l * l)
    };
    let stress = s.membrane * g2(pulled) + s.bending * bending(&r) * g2(bent);
    stress * shared * sides(crack, wall, r.at) * r.root(crack.depth)
}

/// `lambda`: 1 at the bore, 0 far away.
fn nearness(crack: &Crack, wall: &Wall, cos: f64) -> f64 {
    1.0 / (1.0 + crack.length / wall.hole * cos)
}

/// What the stress beside the hole adds.
fn concentration(l: f64) -> f64 {
    1.0 + l * (0.358 + l * (1.425 + l * (-1.578 + l * 2.156)))
}

/// The factor on the bending stress.
fn bending(r: &Ratios) -> f64 {
    let (at, square, cube) = (r.at, r.at.powi(2), r.at.powi(3));
    let (g1, g2, p) = if r.is_flat() {
        let x = r.ac;
        let by = |c: [f64; 3]| c[0] + x * (c[1] + x * c[2]);
        (
            [
                by([-0.43, -0.74, -0.84]),
                by([1.25, -1.19, 4.39]),
                by([-1.94, 4.22, -5.51]),
            ],
            [
                by([-1.5, -0.04, -1.73]),
                by([1.71, -3.17, 6.84]),
                by([-1.28, 2.71, -5.22]),
            ],
            0.1 + 1.3 * at + 1.1 * x - 0.7 * x * at,
        )
    } else {
        let x = r.ca;
        (
            [-2.07 + 0.06 * x, 4.35 + 0.16 * x, -2.93 - 0.3 * x],
            [-3.64 + 0.37 * x, 5.87 - 0.49 * x, -4.32 + 0.53 * x],
            0.2 + x + 0.6 * at,
        )
    };
    let h = |g: [f64; 3]| 1.0 + g[0] * at + g[1] * square + g[2] * cube;
    r.between(h(g1), h(g2), p)
}

/// The width of the wall, and one crack in place of two.
fn sides(crack: &Crack, wall: &Wall, at: f64) -> f64 {
    let (r, c, b) = (wall.hole, crack.length, wall.width / 2.0);
    let count = if crack.both_sides { 2.0 } else { 1.0 };
    let hole = secant(FRAC_PI_2 * r / b);
    let ligament = PI * (2.0 * r + count * c) / (4.0 * (b - c) + 2.0 * count * c);
    let width = (hole * secant(ligament * at.sqrt())).sqrt();
    if crack.both_sides {
        return width;
    }
    let area = crack.depth * c / (wall.reach(crack.shape) * r);
    width * ((4.0 / PI + area / 2.0) / (4.0 / PI + area)).sqrt()
}
