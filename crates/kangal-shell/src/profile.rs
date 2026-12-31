// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sections of beams: from the sizes of a profile to what a beam needs.
//!
//! The section lies in the axes `y` (its width) and `z` (its height). Area and
//! second moments are those of the outline with its rounds. The resistance to
//! twist and the shear areas of open profiles are engineering formulas for
//! thin walls (their sources in docs/design/shells-and-beams.md); how they warp
//! is in `warp.rs`.

use crate::bend::Bend;
use crate::warp::{lopsided, warping};
use crate::ShellError;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// The families and their sizes. `round`: the radius in the inner corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Profile {
    I {
        height: f64,
        width: f64,
        web: f64,
        flange: f64,
        round: f64,
    },
    /// The flanges point along `y`.
    U {
        height: f64,
        width: f64,
        web: f64,
        flange: f64,
        round: f64,
    },
    /// The flange is above.
    T {
        height: f64,
        width: f64,
        web: f64,
        flange: f64,
        round: f64,
    },
    /// Legs along `z` and `y` from a corner.
    L {
        height: f64,
        width: f64,
        wall: f64,
        round: f64,
    },
    /// Hollow, with `round` the outer corners.
    Box {
        height: f64,
        width: f64,
        wall: f64,
        round: f64,
    },
    Tube {
        diameter: f64,
        wall: f64,
    },
    Bar {
        height: f64,
        width: f64,
    },
    Rod {
        diameter: f64,
    },
}

/// What a section is to a beam. Points are given from the centroid.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub area: f64,
    /// From `y` to the first principal axis, radians.
    pub angle: f64,
    /// `∫ v² dA` for the distance `v` along each principal axis.
    pub second: [f64; 2],
    /// Along each principal axis.
    pub shear_area: [f64; 2],
    /// `T = G twist` per turn and length.
    pub twist: f64,
    /// The largest shear stress of a torque is the torque over this.
    pub twist_modulus: f64,
    /// Where a force does not twist it.
    pub shear_centre: [f64; 2],
    /// The outline, for stresses and for display: outer, then inner.
    pub outline: Vec<Vec<[f64; 2]>>,
    /// The warping constant; zero for sections that do not warp when they twist.
    pub warping: f64,
    /// How far each point of the outline goes along the beam for a rate of twist
    /// of 1.
    pub warp: Vec<Vec<f64>>,
    /// The largest shear stress of a torque that warping alone carries, over it.
    pub warp_shear: f64,
    /// `∫ p r² dA / ∫ p² dA` for `p` along each principal axis: how one-sided the
    /// section is.
    pub lopsided: [f64; 2],
    /// In a bar that is bent ([`Section::bent`]).
    pub bend: Option<Bend>,
}

/// Straight pieces in a quarter of a circle.
const QUARTER: usize = 12;

/// A whole circle about the origin. Its points lie a little outside, so that
/// the pieces have the area of the circle.
fn circle(radius: f64) -> Vec<[f64; 2]> {
    let step = TAU / (4 * QUARTER) as f64;
    let radius = radius * (step / step.sin()).sqrt();
    (0..4 * QUARTER)
        .map(|n| {
            let a = step * n as f64;
            [radius * a.cos(), radius * a.sin()]
        })
        .collect()
}

/// A corner rounded about `at` by a quarter of a circle, or the point `at`
/// itself without a radius. The ends lie on the circle, where the straight sides
/// go on; the points between a little outside, for the area of the quarter.
fn corner(at: [f64; 2], radius: f64, from: f64, by: f64) -> Vec<[f64; 2]> {
    if radius == 0.0 {
        return vec![at];
    }
    let step = by / QUARTER as f64;
    // `(n - 2) q² + 2 q = n step / sin(step)` for their distance `q`.
    let (between, whole) = ((QUARTER - 2) as f64, QUARTER as f64 * step / step.sin());
    let outside = ((1.0 + between * whole).sqrt() - 1.0) / between;
    (0..=QUARTER)
        .map(|n| {
            let a = from + step * n as f64;
            let end = n == 0 || n == QUARTER;
            let r = radius * if end { 1.0 } else { outside };
            [at[0] + r * a.cos(), at[1] + r * a.sin()]
        })
        .collect()
}

struct Sums {
    area: f64,
    first: [f64; 2],
    /// `∫ y², ∫ z², ∫ y z`.
    second: [f64; 3],
}

/// Integrals over the inside of a line of points, positive anticlockwise.
fn sums(points: &[[f64; 2]]) -> Sums {
    let mut s = Sums {
        area: 0.0,
        first: [0.0; 2],
        second: [0.0; 3],
    };
    for (n, a) in points.iter().enumerate() {
        let b = points[(n + 1) % points.len()];
        let cross = a[0] * b[1] - b[0] * a[1];
        s.area += cross / 2.0;
        for k in 0..2 {
            s.first[k] += cross * (a[k] + b[k]) / 6.0;
            s.second[k] += cross * (a[k] * a[k] + a[k] * b[k] + b[k] * b[k]) / 12.0;
        }
        s.second[2] +=
            cross * (a[0] * b[1] + 2.0 * a[0] * a[1] + 2.0 * b[0] * b[1] + b[0] * a[1]) / 24.0;
    }
    s
}

/// The bulge where a web meets a flange with rounds.
fn bulge(web: f64, flange: f64, round: f64) -> f64 {
    let (w, r) = (web / flange, round / flange);
    let part = -0.042 + 0.2204 * w + 0.1355 * r - 0.0865 * r * w - 0.0725 * w * w;
    let across = ((flange + round).powi(2) + (round + 0.25 * web) * web) / (2.0 * round + flange);
    part * across.powi(4)
}

/// Twist of thin strips `(length, thickness)`.
fn strips(all: &[(f64, f64)]) -> f64 {
    all.iter().map(|(b, t)| b * t.powi(3) / 3.0).sum()
}

/// What the outline does not say.
struct Rest {
    shear_area: [f64; 2],
    twist: f64,
    twist_modulus: f64,
    /// From the origin of the outline; `None`: the centroid.
    shear_centre: Option<[f64; 2]>,
}

impl Profile {
    fn sizes(&self) -> ([f64; 4], f64) {
        use Profile::*;
        match *self {
            I {
                height,
                width,
                web,
                flange,
                round,
            }
            | U {
                height,
                width,
                web,
                flange,
                round,
            }
            | T {
                height,
                width,
                web,
                flange,
                round,
            } => ([height, width, web, flange], round),
            L {
                height,
                width,
                wall,
                round,
            }
            | Box {
                height,
                width,
                wall,
                round,
            } => ([height, width, wall, wall], round),
            Tube { diameter, wall } => ([diameter, diameter, wall, wall], 0.0),
            Bar { height, width } => ([height, width, width, height], 0.0),
            Rod { diameter } => ([diameter; 4], 0.0),
        }
    }

    /// Whether the sizes make a section.
    fn check(&self) -> Result<(), ShellError> {
        use Profile::*;
        let ([h, b, w, f], r) = self.sizes();
        let positive = [h, b, w, f].iter().all(|v| *v > 0.0 && v.is_finite());
        let fits = r >= 0.0
            && match self {
                I { .. } => 2.0 * (f + r) < h && w + 2.0 * r < b,
                U { .. } => 2.0 * (f + r) < h && w + r < b,
                T { .. } => f + r < h && w + 2.0 * r < b,
                L { .. } => w + r < h && w + r < b,
                Box { .. } => 2.0 * w.max(r) < h.min(b),
                Tube { .. } => 2.0 * w < h,
                Bar { .. } | Rod { .. } => true,
            };
        if positive && fits {
            Ok(())
        } else {
            Err(ShellError::Section)
        }
    }

    pub fn section(&self) -> Result<Section, ShellError> {
        self.check()?;
        let (outline, rest) = self.shape();
        let mut all = sums(&outline[0]);
        for hole in &outline[1..] {
            let s = sums(hole);
            all.area -= s.area;
            (0..2).for_each(|k| all.first[k] -= s.first[k]);
            (0..3).for_each(|k| all.second[k] -= s.second[k]);
        }
        let c = all.first.map(|v| v / all.area);
        let yy = all.second[0] - all.area * c[0] * c[0];
        let zz = all.second[1] - all.area * c[1] * c[1];
        let yz = all.second[2] - all.area * c[0] * c[1];
        // Symmetric ones keep their axes.
        let angle = if yz.abs() < 1e-9 * (yy + zz) {
            0.0
        } else {
            0.5 * (2.0 * yz).atan2(yy - zz)
        };
        let (s, k) = angle.sin_cos();
        let moved = |p: [f64; 2]| [p[0] - c[0], p[1] - c[1]];
        let second = [
            k * k * yy + s * s * zz + 2.0 * s * k * yz,
            s * s * yy + k * k * zz - 2.0 * s * k * yz,
        ];
        let warping = warping(self, &outline);
        let outline: Vec<Vec<[f64; 2]>> = outline
            .into_iter()
            .map(|line| line.into_iter().map(moved).collect())
            .collect();
        Ok(Section {
            area: all.area,
            angle,
            second,
            shear_area: rest.shear_area,
            twist: rest.twist,
            twist_modulus: rest.twist_modulus,
            shear_centre: rest.shear_centre.map_or([0.0; 2], moved),
            lopsided: lopsided(&outline, angle, second),
            outline,
            warping: warping.constant,
            warp: warping.at,
            warp_shear: warping.shear,
            bend: None,
        })
    }

    fn shape(&self) -> (Vec<Vec<[f64; 2]>>, Rest) {
        use Profile::*;
        // A round in an inner corner turns against the outline.
        let inner = |y: f64, z: f64, r: f64, from: f64| corner([y, z], r, from, -FRAC_PI_2);
        match *self {
            I {
                height: h,
                width: b,
                web: w,
                flange: f,
                round: r,
            } => {
                let (y, z, e) = (0.5 * w + r, 0.5 * h - f - r, 0.5 * b);
                let (top, low) = (0.5 * h, 0.5 * h - f);
                let mut line = vec![[-e, -top], [e, -top], [e, -low]];
                line.extend(inner(y, -z, r, -FRAC_PI_2));
                line.extend(inner(y, z, r, PI));
                line.extend([[e, low], [e, top], [-e, top], [-e, low]]);
                line.extend(inner(-y, z, r, FRAC_PI_2));
                line.extend(inner(-y, -z, r, 0.0));
                line.push([-e, -low]);
                let twist = strips(&[(b, f), (b, f), (h - 2.0 * f, w)]) + 2.0 * bulge(w, f, r)
                    - 0.42 * f.powi(4);
                (
                    vec![line],
                    Rest {
                        shear_area: [5.0 / 3.0 * b * f, (h - f) * w],
                        twist,
                        twist_modulus: twist / f.max(w),
                        shear_centre: None,
                    },
                )
            }
            U {
                height: h,
                width: b,
                web: w,
                flange: f,
                round: r,
            } => {
                let (y, z) = (w + r, 0.5 * h - f - r);
                let (top, low) = (0.5 * h, 0.5 * h - f);
                let mut line = vec![[0.0, -top], [b, -top], [b, -low]];
                line.extend(inner(y, -z, r, -FRAC_PI_2));
                line.extend(inner(y, z, r, PI));
                line.extend([[b, low], [b, top], [0.0, top]]);
                let twist = strips(&[(b, f), (b, f), (h - 2.0 * f, w)]) - 0.42 * f.powi(4);
                // Of the middle lines of the walls, behind the web.
                let (own, between) = (b - 0.5 * w, h - f);
                let behind = 3.0 * own * own * f / (between * w + 6.0 * own * f);
                (
                    vec![line],
                    Rest {
                        shear_area: [5.0 / 3.0 * b * f, (h - f) * w],
                        twist,
                        twist_modulus: twist / f.max(w),
                        shear_centre: Some([0.5 * w - behind, 0.0]),
                    },
                )
            }
            T {
                height: h,
                width: b,
                web: w,
                flange: f,
                round: r,
            } => {
                let (y, e, low) = (0.5 * w + r, 0.5 * b, h - f);
                let mut line = vec![[-0.5 * w, 0.0], [0.5 * w, 0.0]];
                line.extend(inner(y, low - r, r, PI));
                line.extend([[e, low], [e, h], [-e, h], [-e, low]]);
                line.extend(inner(-y, low - r, r, FRAC_PI_2));
                let twist =
                    strips(&[(b, f), (h - f, w)]) + bulge(w, f, r) - 0.21 * (f.powi(4) + w.powi(4));
                (
                    vec![line],
                    Rest {
                        shear_area: [5.0 / 6.0 * b * f, 5.0 / 6.0 * h * w],
                        twist,
                        twist_modulus: twist / f.max(w),
                        shear_centre: Some([0.0, h - 0.5 * f]),
                    },
                )
            }
            L {
                height: h,
                width: b,
                wall: w,
                round: r,
            } => {
                let mut line = vec![[0.0, 0.0], [b, 0.0], [b, w]];
                line.extend(inner(w + r, w + r, r, -FRAC_PI_2));
                line.extend([[w, h], [0.0, h]]);
                let twist = strips(&[(b, w), (h - w, w)]) - 0.21 * w.powi(4);
                // The principal axes lie across the legs: each gets a half.
                let half = 5.0 / 12.0 * w * (h + b - w);
                (
                    vec![line],
                    Rest {
                        shear_area: [half; 2],
                        twist,
                        twist_modulus: twist / w,
                        shear_centre: Some([0.5 * w; 2]),
                    },
                )
            }
            Box {
                height: h,
                width: b,
                wall: w,
                round: r,
            } => {
                let ring = |h: f64, b: f64, r: f64| -> Vec<[f64; 2]> {
                    let (y, z) = (0.5 * b - r, 0.5 * h - r);
                    let at = [([y, -z], -FRAC_PI_2), ([y, z], 0.0)];
                    let more = [([-y, z], FRAC_PI_2), ([-y, -z], PI)];
                    let turns = at.into_iter().chain(more);
                    turns
                        .flat_map(|(at, from)| corner(at, r, from, FRAC_PI_2))
                        .collect()
                };
                let hollow = (r - w).max(0.0);
                // The line in the middle of the wall.
                let m = (r - 0.5 * w).max(0.0);
                let (hm, bm) = (h - w, b - w);
                let inside = hm * bm - (4.0 - PI) * m * m;
                let around = 2.0 * (hm + bm) - (8.0 - TAU) * m;
                (
                    vec![ring(h, b, r), ring(h - 2.0 * w, b - 2.0 * w, hollow)],
                    Rest {
                        shear_area: [2.0 * bm * w, 2.0 * hm * w],
                        twist: 4.0 * inside * inside * w / around + around * w.powi(3) / 3.0,
                        twist_modulus: 2.0 * inside * w,
                        shear_centre: None,
                    },
                )
            }
            Tube {
                diameter: d,
                wall: w,
            } => {
                let inner = d - 2.0 * w;
                let twist = PI / 32.0 * (d.powi(4) - inner.powi(4));
                let area = 0.25 * PI * (d * d - inner * inner);
                // From an even course in a thin wall (1/2) to the full rod (0.9).
                let shear = area * (0.5 + 0.4 * (1.0 - inner / d).powi(2));
                (
                    vec![circle(0.5 * d), circle(0.5 * inner)],
                    Rest {
                        shear_area: [shear; 2],
                        twist,
                        twist_modulus: 2.0 * twist / d,
                        shear_centre: None,
                    },
                )
            }
            Bar {
                height: h,
                width: b,
            } => {
                let (y, z) = (0.5 * b, 0.5 * h);
                let (long, thin) = (h.max(b), h.min(b));
                let q = thin / long;
                let area = 5.0 / 6.0 * h * b;
                (
                    vec![vec![[-y, -z], [y, -z], [y, z], [-y, z]]],
                    Rest {
                        shear_area: [area; 2],
                        twist: long
                            * thin.powi(3)
                            * (1.0 / 3.0 - 0.21 * q * (1.0 - q.powi(4) / 12.0)),
                        twist_modulus: long * thin * thin / (3.0 + 1.8 * q),
                        shear_centre: None,
                    },
                )
            }
            Rod { diameter: d } => (
                vec![circle(0.5 * d)],
                Rest {
                    shear_area: [0.9 * 0.25 * PI * d * d; 2],
                    twist: PI / 32.0 * d.powi(4),
                    twist_modulus: PI / 16.0 * d.powi(3),
                    shear_centre: None,
                },
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, part: f64) {
        assert!((a / b - 1.0).abs() < part, "{a} for {b}");
    }

    /// The table values of a common rolled beam, 200 mm high (EN 10365, to be
    /// checked): 28.5 cm², 1943 and 142.4 cm⁴, twist 6.98 cm⁴.
    #[test]
    fn a_rolled_beam_has_its_table_values() {
        let s = Profile::I {
            height: 200.0,
            width: 100.0,
            web: 5.6,
            flange: 8.5,
            round: 12.0,
        };
        let s = s.section().unwrap();
        // Exact: the rounds have their area and end on the straight sides.
        let rounds = (4.0 - PI) * 144.0;
        close(s.area, 2.0 * 850.0 + 183.0 * 5.6 + rounds, 1e-12);
        close(s.area, 2848.0, 0.002);
        close(s.second[1], 1943e4, 0.002);
        close(s.second[0], 142.4e4, 0.002);
        close(s.twist, 6.98e4, 0.02);
        assert_eq!(s.angle, 0.0);
    }

    #[test]
    fn round_ones_are_exact() {
        let s = Profile::Tube {
            diameter: 60.0,
            wall: 5.0,
        }
        .section()
        .unwrap();
        close(s.area, PI * 55.0 * 5.0, 1e-12);
        close(
            s.second[0],
            PI / 64.0 * (60f64.powi(4) - 50f64.powi(4)),
            1e-3,
        );
        close(s.second[0] + s.second[1], s.twist, 1e-3);
    }

    /// Equal legs: the strong axis lies at 45 degrees.
    #[test]
    fn an_angle_turns_its_axes() {
        let s = Profile::L {
            height: 50.0,
            width: 50.0,
            wall: 5.0,
            round: 0.0,
        };
        let s = s.section().unwrap();
        close(s.area, 475.0, 1e-12);
        close(s.angle.abs(), 0.25 * PI, 1e-9);
        let [a, b] = s.second;
        close(a.max(b) / a.min(b), 3.9, 0.05);
        // The sum stays: both legs about the centroid.
        let c: f64 = (50.0 * 5.0 * 25.0 + 45.0 * 5.0 * 2.5) / 475.0;
        let one = 5.0 * 50f64.powi(3) / 12.0
            + 250.0 * (25.0 - c).powi(2)
            + 45.0 * 125.0 / 12.0
            + 225.0 * (2.5 - c).powi(2);
        close(a + b, 2.0 * one, 1e-9);
    }

    #[test]
    fn a_square_bar_and_a_box_in_twist() {
        let bar = Profile::Bar {
            height: 10.0,
            width: 10.0,
        }
        .section()
        .unwrap();
        close(bar.twist, 0.1406e4, 0.002);
        let thin = Profile::Box {
            height: 100.0,
            width: 50.0,
            wall: 1.0,
            round: 0.0,
        };
        close(
            thin.section().unwrap().twist,
            4.0 * (99.0f64 * 49.0).powi(2) / 296.0,
            1e-3,
        );
        let not = Profile::Box {
            height: 10.0,
            width: 10.0,
            wall: 5.0,
            round: 0.0,
        };
        assert!(not.section().is_err());
    }
}
