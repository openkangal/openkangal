// SPDX-License-Identifier: AGPL-3.0-or-later
//! One piece of the shaft in one plane: a beam that bends, gives way in shear
//! and whose sections have an inertia against turning. Unknowns: the
//! displacement and the slope at both ends.

use crate::ShaftPiece;

pub(crate) type Four = [[f64; 4]; 4];

pub(crate) struct Beam {
    pub stiffness: Four,
    /// The part of it that goes with the second moment of the section.
    pub bending: Four,
    /// With the inertia of the sections against tilting.
    pub mass: Four,
    /// Per speed of turning: twice the inertia against tilting.
    pub gyroscopic: Four,
}

/// Gauss-Legendre with four points on `[0, 1]`: exact up to degree 7, the
/// products here have 6.
pub(crate) const GAUSS: [[f64; 2]; 4] = [
    [0.069_431_844_202_973_71, 0.173_927_422_568_726_93],
    [0.330_009_478_207_571_87, 0.326_072_577_431_273_07],
    [0.669_990_521_792_428_1, 0.326_072_577_431_273_07],
    [0.930_568_155_797_026_2, 0.173_927_422_568_726_93],
];

/// Displacement, its derivative, the turning of the section and its
/// derivative at the part `x` of a beam: the exact static shapes, `s` the
/// bending over the shear stiffness, `12 E I / (k G A l²)`.
pub(crate) fn shapes(x: f64, l: f64, s: f64) -> [[f64; 4]; 4] {
    let c = 1.0 / (1.0 + s);
    let (x2, x3) = (x * x, x * x * x);
    [
        [
            c * (1.0 + s * (1.0 - x) - 3.0 * x2 + 2.0 * x3),
            l * c * (x - 2.0 * x2 + x3 + 0.5 * s * (x - x2)),
            c * (3.0 * x2 - 2.0 * x3 + s * x),
            l * c * (x3 - x2 - 0.5 * s * (x - x2)),
        ],
        [
            c / l * (6.0 * x2 - 6.0 * x - s),
            c * (1.0 - 4.0 * x + 3.0 * x2 + s * (0.5 - x)),
            c / l * (6.0 * x - 6.0 * x2 + s),
            c * (3.0 * x2 - 2.0 * x - s * (0.5 - x)),
        ],
        [
            6.0 * c / l * (x2 - x),
            c * (1.0 - 4.0 * x + 3.0 * x2 + s * (1.0 - x)),
            6.0 * c / l * (x - x2),
            c * (3.0 * x2 - 2.0 * x + s * x),
        ],
        [
            6.0 * c / (l * l) * (2.0 * x - 1.0),
            c / l * (6.0 * x - 4.0 - s),
            6.0 * c / (l * l) * (1.0 - 2.0 * x),
            c / l * (6.0 * x - 2.0 + s),
        ],
    ]
}

impl Beam {
    pub fn new(p: &ShaftPiece, length: f64, without_shear: bool) -> Beam {
        let (area, second) = (p.area(), p.second_moment());
        let bending = p.young * second;
        let shear = p.shear_part() * p.young / (2.0 * (1.0 + p.poisson)) * area;
        let slack = if without_shear {
            0.0
        } else {
            12.0 * bending / (shear * length * length)
        };
        let zero = [[0.0; 4]; 4];
        let mut out = Beam {
            stiffness: zero,
            bending: zero,
            mass: zero,
            gyroscopic: zero,
        };
        for [x, weight] in GAUSS {
            let w = weight * length;
            let [way, slope, turn, bend] = shapes(x, length, slack);
            for i in 0..4 {
                for j in 0..4 {
                    let sheared = if without_shear {
                        0.0
                    } else {
                        shear * (slope[i] - turn[i]) * (slope[j] - turn[j])
                    };
                    let tilting = w * p.density * second * turn[i] * turn[j];
                    let bent = w * bending * bend[i] * bend[j];
                    out.bending[i][j] += bent;
                    out.stiffness[i][j] += bent + w * sheared;
                    out.mass[i][j] += w * p.density * area * way[i] * way[j] + tilting;
                    out.gyroscopic[i][j] += 2.0 * tilting;
                }
            }
        }
        out
    }
}
