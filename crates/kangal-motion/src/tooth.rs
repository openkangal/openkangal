// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far the teeth of two straight wheels give way, from their shape
//! (docs/design/motion.md, "Teeth"): each tooth is a short beam that ends in
//! its wheel, whose rim gives way under it (P. Sainsot, P. Velex and
//! O. Duverger 2004; the formula and its table as in J. Flek, "Determination
//! of Gear Mesh Stiffness"), and both flatten where they touch.

use crate::MotionError;
use std::f64::consts::PI;

/// Places and weights on both sides of the middle (Gauss and Legendre, 12).
const GAUSS: [[f64; 2]; 6] = [
    [0.125_233_408_511_468_9, 0.249_147_045_813_402_8],
    [0.367_831_498_998_180_2, 0.233_492_536_538_354_8],
    [0.587_317_954_286_617_5, 0.203_167_426_723_065_9],
    [0.769_902_674_194_304_7, 0.160_078_328_543_346_2],
    [0.904_117_256_370_474_9, 0.106_939_325_995_318_4],
    [0.981_560_634_246_719_3, 0.047_175_336_386_511_8],
];
/// Pieces of the tooth on each side of the base circle.
const PIECES: usize = 8;
/// The rim under a tooth: L, M, P and Q by `[A, B, C, D, E, F]`.
const RIM: [[f64; 6]; 4] = [
    [-5.574e-5, -1.9986e-3, -2.3015e-4, 4.7702e-3, 0.0271, 6.8045],
    [60.111e-5, 28.100e-3, -83.431e-4, -9.9256e-3, 0.1624, 0.9086],
    [-50.952e-5, 185.50e-3, 0.0538e-4, 53.3e-3, 0.2895, 0.9236],
    [
        -6.2042e-5, 9.0889e-3, -4.0964e-4, 7.8297e-3, -0.1472, 0.6904,
    ],
];
/// The tip and the root of a tooth, in modules from the pitch circle.
const TIP: f64 = 1.0;
const ROOT: f64 = 1.25;

/// A wheel with straight outer teeth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToothedWheel {
    pub teeth: u32,
    /// The radius of its bore, mm.
    pub bore: f64,
    pub young: f64,
    pub poisson: f64,
}

/// Two of them that meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToothPair {
    pub wheels: [ToothedWheel; 2],
    pub module: f64,
    /// Radians.
    pub pressure: f64,
    /// The width both have.
    pub width: f64,
}

/// How far a tooth gives way along the line of action under 1 N.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Gives {
    bent: f64,
    sheared: f64,
    pushed: f64,
    rim: f64,
}

struct Circles {
    pitch: f64,
    base: f64,
    tip: f64,
    root: f64,
    /// Half the angle of the tooth at its base circle.
    half: f64,
}

fn involute(a: f64) -> f64 {
    a.tan() - a
}

impl Circles {
    /// Half the angle of the tooth at `r`; below the base circle it stays.
    fn half_at(&self, r: f64) -> f64 {
        match r > self.base {
            true => self.half - involute((self.base / r).acos()),
            false => self.half,
        }
    }

    /// How the way along the middle of the tooth goes with the radius.
    fn along(&self, r: f64) -> f64 {
        let h = self.half_at(r);
        let turns = match r > self.base {
            true => -(r * r - self.base * self.base).sqrt() / (self.base * r),
            false => 0.0,
        };
        h.cos() - r * h.sin() * turns
    }
}

impl ToothPair {
    fn circles(&self, i: usize) -> Circles {
        let z = f64::from(self.wheels[i].teeth);
        let pitch = 0.5 * self.module * z;
        Circles {
            pitch,
            base: pitch * self.pressure.cos(),
            tip: pitch + TIP * self.module,
            root: pitch - ROOT * self.module,
            half: 0.5 * PI / z + involute(self.pressure),
        }
    }

    fn check(&self) -> Result<(), MotionError> {
        let sound = |v: f64| v > 0.0 && v.is_finite();
        let own = |i: usize| {
            let w = &self.wheels[i];
            let c = self.circles(i);
            let metal = sound(w.young) && (0.0..0.5).contains(&w.poisson);
            w.teeth >= 5 && metal && sound(w.bore) && w.bore < c.root
        };
        let angle = self.pressure > 0.0 && self.pressure < 0.25 * PI;
        match angle && sound(self.module) && sound(self.width) && own(0) && own(1) {
            true => Ok(()),
            false => Err(MotionError::BadValue(
                "the shape of the teeth, or a bore that reaches their root,".into(),
            )),
        }
    }

    /// Of a tooth of wheel `i` that is touched at the radius `at`.
    fn gives(&self, i: usize, at: f64) -> Gives {
        let (w, c) = (&self.wheels[i], self.circles(i));
        let shear = 0.5 * w.young / (1.0 + w.poisson);
        let half = c.half_at(at);
        let lean = (c.base / at).min(1.0).acos() - half;
        let (x, y) = (at * half.sin(), at * half.cos());
        let (sin, cos) = lean.sin_cos();
        let mut out = Gives::default();
        let middle = c.base.clamp(c.root, at);
        for (from, to) in [(c.root, middle), (middle, at)] {
            let size = 0.5 * (to - from) / PIECES as f64;
            for k in 0..PIECES {
                let mid = from + size * (2 * k + 1) as f64;
                for [place, weight] in GAUSS {
                    for r in [mid - size * place, mid + size * place] {
                        let h = c.half_at(r);
                        let part = weight * size * c.along(r);
                        let (thick, up) = (r * h.sin(), r * h.cos());
                        let arm = cos * (y - up) - sin * x;
                        let area = 2.0 * thick * self.width;
                        let bends = 2.0 / 3.0 * self.width * thick.powi(3);
                        out.bent += part * arm * arm / (w.young * bends);
                        out.sheared += part * 1.2 * cos * cos / (shear * area);
                        out.pushed += part * sin * sin / (w.young * area);
                    }
                }
            }
        }
        let foot = c.half_at(c.root);
        let ring = c.root / w.bore;
        let [l, m, p, q] = RIM.map(|[a, b, c, d, e, f]| {
            a / (foot * foot) + b * ring * ring + c * ring / foot + d / foot + e * ring + f
        });
        let up = (y - x * lean.tan() - c.root) / (2.0 * c.root * foot);
        let sinks = l * up * up + m * up + p * (1.0 + q * lean.tan().powi(2));
        out.rim = cos * cos / (w.young * self.width) * sinks;
        out
    }

    /// Where a pair of teeth begins and ends to touch, from the base point of
    /// the first wheel along the line of action, the way between two pairs
    /// and how far the line reaches to the base point of the second.
    fn way(&self) -> [f64; 4] {
        let (a, b) = (self.circles(0), self.circles(1));
        let reach = (a.pitch + b.pitch) * self.pressure.sin();
        let end = |c: &Circles| (c.tip * c.tip - c.base * c.base).sqrt();
        let next = 2.0 * PI * a.base / f64::from(self.wheels[0].teeth);
        [(reach - end(&b)).max(0.0), end(&a).min(reach), next, reach]
    }

    /// How many pairs touch on average.
    pub fn contact_ratio(&self) -> f64 {
        let [from, to, next, _] = self.way();
        (to - from) / next
    }

    /// Of one pair of teeth at `s`, N/mm; 0 where it does not touch.
    fn one(&self, s: f64) -> f64 {
        let [from, to, _, reach] = self.way();
        if s < from || s > to {
            return 0.0;
        }
        let flat = |w: &ToothedWheel| 2.0 * (1.0 - w.poisson * w.poisson) / (PI * w.young);
        let mut soft = (flat(&self.wheels[0]) + flat(&self.wheels[1])) / self.width;
        for (i, s) in [s, reach - s].into_iter().enumerate() {
            let g = self.gives(i, self.circles(i).base.hypot(s));
            soft += g.bent + g.sheared + g.pushed + g.rim;
        }
        1.0 / soft
    }

    /// The stiffness along the line of action, N/mm, in the middle of each of
    /// `parts` equal parts of a pitch.
    pub fn stiffness(&self, parts: usize) -> Result<Vec<f64>, MotionError> {
        self.check()?;
        let [from, to, next, _] = self.way();
        let pairs = ((to - from) / next).ceil() as usize + 1;
        let at = |k: usize| {
            let q = (k as f64 + 0.5) / parts as f64;
            let own = (0..pairs).map(|n| self.one(from + (q + n as f64) * next));
            own.sum()
        };
        Ok((0..parts).map(at).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> ToothPair {
        let wheel = |teeth, bore| ToothedWheel {
            teeth,
            bore,
            young: 210_000.0,
            poisson: 0.3,
        };
        ToothPair {
            wheels: [wheel(20, 8.0), wheel(40, 12.0)],
            module: 2.0,
            pressure: 20f64.to_radians(),
            width: 20.0,
        }
    }

    #[track_caller]
    fn near(got: f64, want: f64) {
        assert!((got / want - 1.0).abs() < 1e-4, "{got} for {want}");
    }

    /// Worked out apart from this program by the same formulas.
    #[test]
    fn a_pair_gives_way_as_its_parts_do() {
        let p = pair();
        near(p.contact_ratio(), 1.635_186);
        let reach = p.circles(0).pitch * p.pressure.sin();
        near(p.one(reach), 222_732.0);
        let first = p.gives(0, 20.0);
        near(first.bent, 2.1230e-7);
        near(first.sheared, 5.1282e-7);
        near(first.rim, 1.40738e-6);
        let second = p.gives(1, 40.0);
        near(second.bent, 1.1478e-7);
        near(second.sheared, 4.5750e-7);
        near(second.rim, 1.48139e-6);
        let [from, to, ..] = p.way();
        near(p.one(from + 1e-9), 155_655.0);
        near(p.one(to - 1e-9), 144_285.0);
        let k = p.stiffness(400).unwrap();
        near(k.iter().sum::<f64>() / 400.0, 321_745.0);
        near(k.iter().copied().fold(f64::INFINITY, f64::min), 217_870.0);
        near(k.iter().copied().fold(0.0, kangal_field::larger), 384_951.0);
    }

    #[test]
    fn a_bore_beyond_the_root_is_refused() {
        let mut p = pair();
        p.wheels[0].bore = 18.0;
        assert!(p.stiffness(4).is_err());
    }
}
