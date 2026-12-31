// SPDX-License-Identifier: AGPL-3.0-or-later
//! How open sections warp when a beam twists, and what the lack of symmetry of a
//! section does when a beam gives way sideways.
//!
//! A twist that changes along the beam moves the points of a section along it by
//! `W φ'`. In thin walls without shear `W` grows along the middle line of a wall
//! by its distance from the shear centre (Vlasov). Only sections whose walls do
//! not all meet in one line warp: those of the families `I` and `U` here. In
//! angles, tees and closed profiles it is small and left out.

use crate::profile::Profile;

pub(crate) struct Warping {
    /// `∫ W² dA`.
    pub constant: f64,
    /// `W` at the points of the outline.
    pub at: Vec<Vec<f64>>,
    /// The largest shear stress of a torque carried by warping alone, over that
    /// torque.
    pub shear: f64,
}

/// `outline`: in the axes in which the profile draws it.
pub(crate) fn warping(profile: &Profile, outline: &[Vec<[f64; 2]>]) -> Warping {
    let of = |w: &dyn Fn(f64, f64) -> f64| -> Vec<Vec<f64>> {
        let line = |line: &Vec<[f64; 2]>| line.iter().map(|p| w(p[0], p[1])).collect();
        outline.iter().map(line).collect()
    };
    match *profile {
        Profile::I {
            height,
            width: b,
            flange: f,
            ..
        } => {
            let between = height - f;
            let low = (0.5 * height - f) * (1.0 - 1e-9);
            Warping {
                constant: f * b.powi(3) * between * between / 24.0,
                at: of(&|y, z| {
                    if z.abs() < low {
                        0.0
                    } else {
                        0.5 * between * y * z.signum()
                    }
                }),
                // Each flange bends in its plane.
                shear: 1.5 / (between * b * f),
            }
        }
        Profile::U {
            height,
            width,
            web: w,
            flange: f,
            ..
        } => {
            // Middle lines: a web `h` high, flanges `b` wide, the shear centre
            // `e` behind the web.
            let (h, b) = (height - f, width - 0.5 * w);
            let e = 3.0 * b * b * f / (h * w + 6.0 * b * f);
            let low = (0.5 * height - f) * (1.0 - 1e-9);
            let constant =
                e * e * h.powi(3) * w / 12.0 + f * h * h * ((b - e).powi(3) + e.powi(3)) / 6.0;
            // `∫ W dA` from the tip of a flange: to where `W` is zero, to the web,
            // and to the middle of the web.
            let most = 0.25 * f * h * (b - e).powi(2);
            let corner = 0.25 * f * h * (b * b - 2.0 * e * b);
            let middle = corner - 0.125 * w * e * h * h;
            let stress = [most / f, corner / f.min(w), middle / w];
            Warping {
                constant,
                at: of(&|y, z| {
                    if z.abs() < low {
                        -e * z
                    } else {
                        0.5 * h * z.signum() * (y - 0.5 * w - e)
                    }
                }),
                shear: kangal_field::largest(stress.map(f64::abs)) / constant,
            }
        }
        _ => Warping {
            constant: 0.0,
            at: of(&|_, _| 0.0),
            shear: 0.0,
        },
    }
}

/// `∫ p (p² + q²) dA / ∫ p² dA` for `p` along each principal axis, zero across an
/// axis of symmetry. `outline`: from the centroid, the first line outside, the
/// others holes in it.
pub(crate) fn lopsided(outline: &[Vec<[f64; 2]>], angle: f64, second: [f64; 2]) -> [f64; 2] {
    let (s, c) = angle.sin_cos();
    let mut sum = [0.0; 2];
    for (n, line) in outline.iter().enumerate() {
        let sign = if n == 0 { 1.0 } else { -1.0 };
        for (k, a) in line.iter().enumerate() {
            let b = line[(k + 1) % line.len()];
            let area = 0.5 * sign * (a[0] * b[1] - b[0] * a[1]);
            // Over the triangle with the centroid, exact for cubes.
            for (u, v, by) in [
                (1.0 / 3.0, 1.0 / 3.0, -27.0 / 48.0),
                (0.6, 0.2, 25.0 / 48.0),
                (0.2, 0.6, 25.0 / 48.0),
                (0.2, 0.2, 25.0 / 48.0),
            ] {
                let [y, z] = [0, 1].map(|i| u * a[i] + v * b[i]);
                let own = [c * y + s * z, c * z - s * y];
                for (sum, p) in sum.iter_mut().zip(own) {
                    *sum += by * area * p * (y * y + z * z);
                }
            }
        }
    }
    [0, 1].map(|k| sum[k] / second[k])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, part: f64) {
        assert!((a / b - 1.0).abs() < part, "{a} for {b}");
    }

    /// The constant of a channel as it stands in books:
    /// `t b³ h² / 12 (3 b t + 2 h w) / (6 b t + h w)`.
    #[test]
    fn a_channel_warps_as_in_books() {
        let u = Profile::U {
            height: 104.0,
            width: 51.5,
            web: 3.0,
            flange: 4.0,
            round: 0.0,
        };
        let (h, b, t, w) = (100.0, 50.0, 4.0, 3.0);
        let want =
            t * 125_000.0 * h * h / 12.0 * (3.0 * b * t + 2.0 * h * w) / (6.0 * b * t + h * w);
        let s = u.section().unwrap();
        close(s.warping, want, 1e-12);
        // As far to one side as to the other: `∫ W dA = 0`, by symmetry, and the
        // corner has the value of the web.
        let most = s.warp[0].iter().fold(0.0f64, |m, w| m.max(*w));
        let least = s.warp[0].iter().fold(0.0f64, |m, w| m.min(*w));
        close(most, -least, 1e-12);
    }

    /// A rolled beam: the flanges bend in their planes.
    #[test]
    fn a_beam_warps_with_its_flanges() {
        let i = Profile::I {
            height: 200.0,
            width: 100.0,
            web: 5.6,
            flange: 8.5,
            round: 12.0,
        };
        let s = i.section().unwrap();
        close(s.warping, s.second[0] * 0.25 * 191.5f64.powi(2), 0.01);
        assert!(s.lopsided.iter().all(|v| v.abs() < 1e-6));
    }

    /// A tee is lopsided about its flange only: against the sum over its walls.
    #[test]
    fn a_tee_is_lopsided() {
        let t = Profile::T {
            height: 100.0,
            width: 80.0,
            web: 0.1,
            flange: 0.1,
            round: 0.0,
        };
        let s = t.section().unwrap();
        assert!(s.lopsided[0].abs() < 1e-6);
        // Thin walls: flange at `a` above the centroid, web from `a - 100` to `a`.
        let a: f64 = 100.0 * 50.0 / 180.0;
        let web = |z: f64| z.powi(4) / 4.0;
        let sum = 80.0 * a.powi(3) + a * 80f64.powi(3) / 12.0 + web(a) - web(a - 100.0);
        close(s.lopsided[1], 0.1 * sum / s.second[1], 0.01);
    }
}
