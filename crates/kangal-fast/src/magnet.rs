// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flux linkage and force of a magnet over current and place, both from one
//! energy (Haus and Melcher 1989, 11.7): two tables read side by side would
//! make energy in every cycle (docs/design/fast-models.md, "Magnets").

use crate::largest;
use crate::spline::Spline;

/// The co-energy, J, over current, A, and place, mm.
pub struct Magnet {
    currents: Vec<f64>,
    /// For each current, over the places.
    energy: Vec<Spline>,
}

impl Magnet {
    /// `linkage[i][x]`, Wb, at each current (rising from 0) and place; `rest`
    /// is the force at current 0 at each place, N, of a magnet or a rest flux.
    /// None: fewer than four of either, or not rising from 0.
    pub fn new(
        currents: &[f64],
        places: &[f64],
        linkage: &[Vec<f64>],
        rest: Option<&[f64]>,
    ) -> Option<Magnet> {
        let fits = linkage.len() == currents.len();
        if currents.first() != Some(&0.0) || !fits {
            return None;
        }
        let rest = match rest {
            Some(force) => Spline::new(places, force)?.areas(),
            None => vec![0.0; places.len()],
        };
        let mut over = vec![vec![0.0; places.len()]; currents.len()];
        for (n, rest) in rest.iter().enumerate() {
            let own: Option<Vec<f64>> = linkage.iter().map(|l| l.get(n).copied()).collect();
            let areas = Spline::new(currents, &own?)?.areas();
            for (row, area) in over.iter_mut().zip(areas) {
                row[n] = area + rest / 1000.0;
            }
        }
        let energy: Option<Vec<Spline>> = over.iter().map(|w| Spline::new(places, w)).collect();
        Some(Magnet {
            currents: currents.to_vec(),
            energy: energy?,
        })
    }

    /// The flux linkage, Wb, and the force towards larger places, N.
    pub fn at(&self, current: f64, place: f64) -> Option<[f64; 2]> {
        let all: Vec<[f64; 2]> = self.energy.iter().map(|w| w.at(place)).collect();
        let over = |n: usize| {
            let own: Vec<f64> = all.iter().map(|v| v[n]).collect();
            Some(Spline::new(&self.currents, &own)?.at(current))
        };
        Some([over(0)?[1], 1000.0 * over(1)?[0]])
    }

    /// The largest difference to forces the field itself gave, as a part of
    /// the largest of them: rows of current, place and force.
    pub fn miss(&self, forces: &[[f64; 3]]) -> Option<f64> {
        let whole = largest(forces.iter().map(|f| f[2]));
        let off: Option<Vec<f64>> = (forces.iter())
            .map(|[i, x, f]| Some(self.at(*i, *x)?[1] - f))
            .collect();
        Some(largest(off?) / whole.max(f64::MIN_POSITIVE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `L = 0.2 / (1 + x / 2)` H: the force is `-i² 0.05 / (1 + x / 2)²`, in
    /// J/mm.
    #[test]
    fn the_force_of_a_plunger_follows_from_its_flux() {
        let currents: Vec<f64> = (0..6).map(f64::from).collect();
        let force = |i: f64, x: f64| -1000.0 * 0.5 * i * i * 0.1 / (1.0 + x / 2.0).powi(2);
        for (count, allowed) in [(9, 1e-3), (17, 1e-4), (33, 2e-5)] {
            let places: Vec<f64> = (0..count)
                .map(|n| 4.0 * f64::from(n) / f64::from(count - 1))
                .collect();
            let row = |i: &f64| places.iter().map(|x| i * 0.2 / (1.0 + x / 2.0)).collect();
            let linkage: Vec<Vec<f64>> = currents.iter().map(row).collect();
            let own = Magnet::new(&currents, &places, &linkage, None).unwrap();
            let [flux, found] = own.at(3.0, 1.1).unwrap();
            assert!((force(3.0, 1.1) + 187.304_89).abs() < 1e-5);
            assert!((found / force(3.0, 1.1) - 1.0).abs() < allowed, "{found}");
            assert!((flux / (0.6 / 1.55) - 1.0).abs() < 1e-3);
            let known = [[3.0, 1.1, force(3.0, 1.1)]];
            assert!(own.miss(&known).unwrap() < allowed);
        }
        assert!(Magnet::new(&[1.0, 2.0], &[0.0], &[], None).is_none());
    }
}
