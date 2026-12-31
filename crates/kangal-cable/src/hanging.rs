// SPDX-License-Identifier: AGPL-3.0-or-later
//! A line without stiffness that hangs between two points.

/// How it hangs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hanging {
    /// The level pull over the weight of a length; also the least radius, at
    /// the lowest point.
    pub radius: f64,
    span: f64,
}

impl Hanging {
    /// Over `span` level and `height` up or down with the length `length`.
    /// `None`: it is too short, or the points are above each other.
    pub fn of(span: f64, height: f64, length: f64) -> Option<Hanging> {
        let level = length * length - height * height;
        if !(span > 0.0 && level > span * span) {
            return None;
        }
        // sinh(z) / z grows with z = span / 2a.
        let wanted = level.sqrt() / span;
        let (mut low, mut high) = (0.0_f64, 60.0_f64);
        for _ in 0..200 {
            let z = 0.5 * (low + high);
            if z.sinh() < wanted * z {
                low = z;
            } else {
                high = z;
            }
        }
        let radius = 0.5 * span / (0.5 * (low + high));
        Some(Hanging { radius, span })
    }

    /// How far it hangs through between ends of one height.
    pub fn sag(&self) -> f64 {
        self.radius * ((0.5 * self.span / self.radius).cosh() - 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_of_1000_by_hand() {
        for (length, radius, sag) in [(1010.0, 2044.2962, 61.4512), (1100.0, 654.9639, 200.3008)] {
            let h = Hanging::of(1000.0, 0.0, length).unwrap();
            assert!((h.radius - radius).abs() < 1e-3, "{h:?}");
            assert!((h.sag() - sag).abs() < 1e-4, "{h:?}");
        }
        assert_eq!(Hanging::of(1000.0, 0.0, 999.0), None);
    }
}
