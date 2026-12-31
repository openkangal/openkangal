// SPDX-License-Identifier: AGPL-3.0-or-later
//! From values to the numbers fitted.

/// What was computed: a value for each point, and its slopes where they are
/// known.
#[derive(Clone, Copy)]
pub(crate) struct Column<'a> {
    pub values: &'a [f64],
    /// As many as values, or none at all.
    pub slopes: &'a [Option<Vec<f64>>],
}

impl<'a> Column<'a> {
    /// The points with slopes: their value and these.
    fn sloped(self) -> impl Iterator<Item = (f64, &'a [f64])> + 'a {
        let both = self.values.iter().zip(self.slopes);
        both.filter_map(|(v, s)| Some((*v, s.as_deref()?)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Scale {
    logarithm: bool,
    middle: f64,
    size: f64,
}

impl Scale {
    pub fn of(values: &[f64], logarithm: bool) -> Scale {
        let own = |v: f64| if logarithm { v.ln() } else { v };
        let n = values.len() as f64;
        let middle = values.iter().map(|v| own(*v)).sum::<f64>() / n;
        let square = values
            .iter()
            .map(|v| (own(*v) - middle).powi(2))
            .sum::<f64>()
            / n;
        let size = if square > 0.0 { square.sqrt() } else { 1.0 };
        Scale {
            logarithm,
            middle,
            size,
        }
    }

    /// The numbers to fit: the values, then the slopes along the variables
    /// `along`, point by point.
    pub fn numbers(&self, of: Column, along: &[usize]) -> Vec<f64> {
        let mut out: Vec<f64> = of.values.iter().map(|v| self.inwards(*v)).collect();
        for (v, slopes) in of.sloped() {
            out.extend(along.iter().map(|d| slopes[*d] * self.slope(v)));
        }
        out
    }

    /// The change of the number fitted for 1 more of the value.
    fn slope(&self, v: f64) -> f64 {
        match self.logarithm {
            true => 1.0 / (v * self.size),
            false => 1.0 / self.size,
        }
    }

    /// What the change of scale adds to how unlikely the numbers are: minus
    /// the logarithm of its slope at each of them. Slopes go along so many
    /// variables.
    pub fn unlikely(&self, of: Column, along: usize) -> f64 {
        let bent = |v: f64| if self.logarithm { v.ln() } else { 0.0 };
        let each = |v: f64| self.size.ln() + bent(v);
        let values: f64 = of.values.iter().map(|v| bent(*v)).sum();
        let slopes = of.sloped().map(|(v, _)| along as f64 * each(v));
        of.values.len() as f64 * self.size.ln() + values + slopes.sum::<f64>()
    }

    pub fn inwards(&self, v: f64) -> f64 {
        let own = if self.logarithm {
            v.max(1e-300).ln()
        } else {
            v
        };
        (own - self.middle) / self.size
    }

    pub fn outwards(&self, v: f64) -> f64 {
        let own = v * self.size + self.middle;
        if self.logarithm {
            own.exp()
        } else {
            own
        }
    }
}
