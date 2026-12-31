// SPDX-License-Identifier: AGPL-3.0-or-later
//! Open voltages of published electrodes against lithium, over the share of
//! their places that lithium fills.

/// A graphite with some silicon oxide, and an oxide of 80 % nickel, 10 %
/// manganese and 10 % cobalt: C.-H. Chen et al., J. Electrochem. Soc. 167
/// (2020) 080534, equations 8 and 9 (measured at 25 °C).
pub fn graphite_silicon(x: f64) -> f64 {
    1.9793 * (-39.3631 * x).exp() + 0.2482
        - 0.0909 * (29.8538 * (x - 0.1234)).tanh()
        - 0.04478 * (14.9159 * (x - 0.2769)).tanh()
        - 0.0205 * (30.4444 * (x - 0.6103)).tanh()
}

pub fn nickel_rich(y: f64) -> f64 {
    -0.8090 * y + 4.4875
        - 0.0428 * (18.5138 * (y - 0.5542)).tanh()
        - 17.7326 * (15.7890 * (y - 0.3117)).tanh()
        + 17.5842 * (15.9308 * (y - 0.3120)).tanh()
}

/// The shares filled in the full cell of that work, negative and positive,
/// and those at 2.5 V, by the lithium that goes from one to the other.
pub(crate) const FULL: [f64; 2] = [0.9014, 0.27];
/// Lithium places of the positive over those of the negative electrode there.
pub(crate) const PLACES: f64 = (0.665 * 75.6 * 63104.0) / (0.75 * 85.2 * 33133.0);

/// The open voltage of that cell over its charge between 4.2 V and 2.5 V.
pub fn nickel_rich_cell() -> crate::Curve {
    const POINTS: usize = 100;
    let at = |gone: f64| nickel_rich(FULL[1] + gone / PLACES) - graphite_silicon(FULL[0] - gone);
    let (mut low, mut high) = (0.5, FULL[0]);
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        if at(middle) > 2.5 {
            low = middle;
        } else {
            high = middle;
        }
    }
    let point = |k: usize| {
        // Closer together at the empty end, where the voltage falls fast.
        let charge = (k as f64 / POINTS as f64).powf(1.5);
        [charge, at(low * (1.0 - charge))]
    };
    let mut points: Vec<[f64; 2]> = (0..=POINTS).map(point).collect();
    // A wiggle of the fit must not make the voltage fall with rising charge.
    for k in 1..points.len() {
        points[k][1] = points[k][1].max(points[k - 1][1]);
    }
    crate::Curve::new(points).expect("the charges rise")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cell_goes_from_4_2_to_2_5_volts() {
        let c = nickel_rich_cell();
        assert!((c.at(1.0) - 4.2).abs() < 0.03, "{}", c.at(1.0));
        assert!((c.at(0.0) - 2.5).abs() < 1e-6);
        assert!((3.6..3.8).contains(&c.at(0.5)), "{}", c.at(0.5));
    }
}
