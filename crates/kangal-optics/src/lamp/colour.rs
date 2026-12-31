// SPDX-License-Identifier: AGPL-3.0-or-later
//! Light as the eye sees it: the three functions of the CIE of 1931 and what
//! follows from them.
//!
//! The functions are the sums of bell curves of C. Wyman, P.-P. Sloan and P.
//! Shirley, Simple Analytic Approximations to the CIE XYZ Color Matching
//! Functions, Journal of Computer Graphics Techniques 2 (2013), no. 2,
//! within one percent of the tables. The colour temperature is that of the
//! nearest glowing body in the chart of 1960 (CIE 15).

/// Lumens in a watt at 555 nm: the definition of the candela, rounded.
pub const LUMENS: f64 = 683.0;

/// A bell with one width below its peak and another above.
fn bell(nm: f64, [peak, below, above]: [f64; 3]) -> f64 {
    let wide = if nm < peak { below } else { above };
    (-0.5 * ((nm - peak) / wide).powi(2)).exp()
}

/// x, y and z for light of `nm`; y is how bright the eye finds it.
pub fn eye(nm: f64) -> [f64; 3] {
    let b = |p: [f64; 3]| bell(nm, p);
    [
        1.056 * b([599.8, 37.9, 31.0]) + 0.362 * b([442.0, 16.0, 26.7])
            - 0.065 * b([501.1, 20.4, 26.2]),
        0.821 * b([568.8, 46.9, 40.5]) + 0.286 * b([530.9, 16.3, 31.1]),
        1.217 * b([437.0, 11.8, 36.0]) + 0.681 * b([459.0, 26.0, 13.8]),
    ]
}

/// A colour by its three values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Colouring {
    pub xyz: [f64; 3],
}

impl Colouring {
    pub fn add(&mut self, xyz: [f64; 3], weight: f64) {
        for (sum, v) in self.xyz.iter_mut().zip(xyz) {
            *sum += weight * v;
        }
    }

    /// The two coordinates of the colour chart; `None` without light.
    pub fn chart(&self) -> Option<[f64; 2]> {
        let [x, y, z] = self.xyz;
        let sum = x + y + z;
        (sum > 0.0).then(|| [x / sum, y / sum])
    }

    /// The coordinates u and v of the chart of 1960, in which the nearest
    /// glowing body is sought.
    pub fn even_chart(&self) -> Option<[f64; 2]> {
        let [x, y, z] = self.xyz;
        let sum = x + 15.0 * y + 3.0 * z;
        (sum > 0.0).then(|| [4.0 * x / sum, 6.0 * y / sum])
    }

    /// The temperature of the glowing body that looks most like it, K, and how
    /// far it lies from it in that chart; `None` for colours that look like
    /// none between 1000 and 20 000 K.
    pub fn like_glow(&self) -> Option<[f64; 2]> {
        let [u, v] = self.even_chart()?;
        let off = |turned: f64| {
            let own = super::Spectrum::Glow(1.0 / turned).colouring().even_chart();
            own.map_or(f64::INFINITY, |[a, b]| (a - u).hypot(b - v))
        };
        // The golden section over one by the temperature, along which the
        // colours of glowing bodies lie about evenly.
        const PART: f64 = 0.618_033_988_749_894_9;
        let (mut low, mut high) = (1.0 / 20_000.0, 1.0 / 1000.0);
        let mut a = high - PART * (high - low);
        let mut b = low + PART * (high - low);
        let (mut at_a, mut at_b) = (off(a), off(b));
        for _ in 0..36 {
            if at_a < at_b {
                (high, b, at_b) = (b, a, at_a);
                a = high - PART * (high - low);
                at_a = off(a);
            } else {
                (low, a, at_a) = (a, b, at_b);
                b = low + PART * (high - low);
                at_b = off(b);
            }
        }
        let best = 1.0 / (0.5 * (low + high));
        let far = at_a.min(at_b);
        (far < 0.05 && (1001.0..19_990.0).contains(&best)).then_some([best, far])
    }

    /// The first of [`Colouring::like_glow`].
    pub fn kelvin(&self) -> Option<f64> {
        self.like_glow().map(|g| g[0])
    }

    /// How a screen shows it, as sRGB (IEC 61966-2-1) at full brightness.
    pub fn on_screen(&self) -> [u8; 3] {
        let [x, y, z] = self.xyz;
        let mix = [
            3.2406 * x - 1.5372 * y - 0.4986 * z,
            -0.9689 * x + 1.8758 * y + 0.0415 * z,
            0.0557 * x - 0.2040 * y + 1.0570 * z,
        ];
        let most = mix.iter().copied().fold(0.0, kangal_field::larger);
        if most <= 0.0 {
            return [0; 3];
        }
        mix.map(|v| {
            let v = (v / most).clamp(0.0, 1.0);
            let bent = if v <= 0.003_130_8 {
                12.92 * v
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            };
            (255.0 * bent).round() as u8
        })
    }
}
