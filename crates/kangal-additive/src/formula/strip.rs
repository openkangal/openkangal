// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two metals printed one on the other that cool together
//! (docs/design/melting-and-sintering.md, "Two metals"): force and moment of
//! a free strip are nothing (Timoshenko 1925). Elastic, stress along the strip.

/// One of the two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ply {
    /// MPa
    pub young: f64,
    /// What it grows by when both get as warm as they get, as a strain.
    pub grows: f64,
    /// mm
    pub thick: f64,
}

/// The lower one, then the upper one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip(pub [Ply; 2]);

/// What the strip does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bowed {
    /// 1/mm; above zero the lower side becomes the longer one.
    pub curve: f64,
    /// The strain of the lower side.
    pub strain: f64,
    /// MPa: the lower one below and at the joint, the upper one at the joint
    /// and on top.
    pub stress: [f64; 4],
}

impl Bowed {
    /// How far the middle of a strip of `length` mm stands off its ends, mm.
    pub fn rise(&self, length: f64) -> f64 {
        self.curve.abs() * length * length / 8.0
    }
}

impl Strip {
    pub fn bowed(&self) -> Option<Bowed> {
        let [below, above] = self.0;
        let joint = below.thick;
        let top = joint + above.thick;
        let sound = |p: &Ply| p.young > 0.0 && p.thick > 0.0 && p.grows.is_finite();
        if !self.0.iter().all(sound) {
            return None;
        }
        // Sums of 1, z and z² over the height, times the stiffness.
        let mut held = [0.0; 3];
        let mut pull = [0.0; 2];
        for (p, [lo, hi]) in [(below, [0.0, joint]), (above, [joint, top])] {
            let sum = |k: i32| p.young * (hi.powi(k) - lo.powi(k)) / f64::from(k);
            let own = [1, 2, 3].map(sum);
            held.iter_mut().zip(own).for_each(|(h, o)| *h += o);
            pull.iter_mut()
                .zip(own)
                .for_each(|(h, o)| *h += o * p.grows);
        }
        let whole = held[0] * held[2] - held[1] * held[1];
        let strain = (pull[0] * held[2] - pull[1] * held[1]) / whole;
        let tilt = (pull[1] * held[0] - pull[0] * held[1]) / whole;
        let stress = |p: Ply, z: f64| p.young * (strain + tilt * z - p.grows);
        Some(Bowed {
            curve: -tilt,
            strain,
            stress: [
                stress(below, 0.0),
                stress(below, joint),
                stress(above, joint),
                stress(above, top),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cooled_strip_of_two_metals_bows() {
        let ply = |young, alpha: f64, thick| Ply {
            young,
            grows: alpha * -100.0,
            thick,
        };
        let own = Strip([ply(200_000.0, 12e-6, 2.0), ply(110_000.0, 17e-6, 1.0)]);
        let own = own.bowed().unwrap();
        assert!((own.curve / 1.922_236_785e-4 - 1.0).abs() < 1e-8);
        assert!((own.rise(100.0) - 0.240_280).abs() < 1e-6);
        for (got, want) in own.stress.iter().zip([29.3141, -47.5754, 28.8336, 7.6889]) {
            assert!((got - want).abs() < 1e-4, "{got} for {want}");
        }
    }

    #[test]
    fn two_that_grow_alike_stay_straight() {
        let ply = |young| Ply {
            young,
            grows: -1e-3,
            thick: 1.0,
        };
        let own = Strip([ply(2e5), ply(7e4)]).bowed().unwrap();
        assert!(own.curve.abs() < 1e-15 && (own.strain + 1e-3).abs() < 1e-12);
        assert!(own.stress.iter().all(|s| s.abs() < 1e-8));
    }
}
