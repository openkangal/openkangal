// SPDX-License-Identifier: AGPL-3.0-or-later
//! The units of a package: powers of the base units, with a factor and an
//! offset to them.

/// What the powers of [`Unit`] are of, by the names of the standard.
pub const BASE: [&str; 8] = ["kg", "m", "s", "A", "K", "mol", "cd", "rad"];

#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub name: String,
    /// Absent: the package only names it.
    pub base: Option<Base>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Base {
    pub powers: [i32; 8],
    /// `in base units = factor * value + offset`.
    pub factor: f64,
    pub offset: f64,
}

impl Default for Base {
    fn default() -> Base {
        Base {
            powers: [0; 8],
            factor: 1.0,
            offset: 0.0,
        }
    }
}

impl Base {
    pub fn to_base(&self, v: f64) -> f64 {
        self.factor * v + self.offset
    }

    pub fn from_base(&self, v: f64) -> f64 {
        (v - self.offset) / self.factor
    }

    /// Can a value in this unit go where one in `other` is asked for?
    pub fn is_like(&self, other: &Base) -> bool {
        self.powers == other.powers
    }
}

/// `v` in `from` as `to` has it. None: they do not measure the same, or it is
/// not known what one of them measures.
pub fn converted(v: f64, from: &Unit, to: &Unit) -> Option<f64> {
    if from.name == to.name && from.base == to.base {
        return Some(v);
    }
    let (from, to) = (from.base?, to.base?);
    from.is_like(&to).then(|| to.from_base(from.to_base(v)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(name: &str, powers: [i32; 8], factor: f64, offset: f64) -> Unit {
        let base = Some(Base {
            powers,
            factor,
            offset,
        });
        Unit {
            name: name.into(),
            base,
        }
    }

    #[test]
    fn values_go_from_unit_to_unit_only_of_one_sort() {
        let warm = [0, 0, 0, 0, 1, 0, 0, 0];
        let celsius = unit("degC", warm, 1.0, 273.15);
        let kelvin = unit("K", warm, 1.0, 0.0);
        let fahrenheit = unit("degF", warm, 5.0 / 9.0, 273.15 - 32.0 * 5.0 / 9.0);
        let near = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-9;
        assert!(near(converted(20.0, &celsius, &kelvin), 293.15));
        assert!(near(converted(100.0, &celsius, &fahrenheit), 212.0));
        let metre = unit("m", [0, 1, 0, 0, 0, 0, 0, 0], 1.0, 0.0);
        assert_eq!(converted(1.0, &metre, &kelvin), None);
        let unknown = Unit {
            name: "furlong".into(),
            base: None,
        };
        assert_eq!(converted(1.0, &unknown, &metre), None);
        assert_eq!(converted(1.0, &unknown, &unknown), Some(1.0));
    }
}
