// SPDX-License-Identifier: AGPL-3.0-or-later
//! The gases of a flame: their atoms, heat capacity, enthalpy and entropy.

mod data;

/// J/(mol K), the value the data were made with.
pub const R: f64 = 8.314_510;

/// The highest temperature the data hold for, K.
pub const HOTTEST: f64 = 6000.0;
/// Where the two ranges of the data meet, K.
pub const MEET: f64 = 1000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Gas {
    Hydrogen,
    HydrogenAtom,
    Oxygen,
    OxygenAtom,
    Hydroxyl,
    Steam,
    Hydroperoxyl,
    HydrogenPeroxide,
    CarbonMonoxide,
    CarbonDioxide,
    Methane,
    Propane,
    /// The vapour of kerosene as one substance, C12H23.
    Kerosene,
    Nitrogen,
    NitrogenAtom,
    NitricOxide,
    NitrogenDioxide,
    Argon,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    Carbon,
    Hydrogen,
    Oxygen,
    Nitrogen,
    Argon,
}

impl Element {
    pub const ALL: [Element; 5] = [
        Element::Carbon,
        Element::Hydrogen,
        Element::Oxygen,
        Element::Nitrogen,
        Element::Argon,
    ];

    /// kg/mol
    pub fn mass(self) -> f64 {
        [12.011, 1.00794, 15.9994, 14.00674, 39.948][self as usize] * 1e-3
    }
}

/// What is known of a gas. Heat capacity over R is a polynomial of the temperature,
/// one below 1000 K and one above; the sixth number belongs to the enthalpy, the
/// seventh to the entropy.
struct Heats {
    name: &'static str,
    /// By [`Element::ALL`].
    atoms: [u8; 5],
    /// K
    lowest: f64,
    /// Enthalpy at 298.15 K over R, K.
    #[cfg_attr(not(test), allow(dead_code))]
    formed: f64,
    cold: [f64; 7],
    hot: [f64; 7],
}

impl Gas {
    pub const COUNT: usize = 18;

    pub const ALL: [Gas; Gas::COUNT] = [
        Gas::Hydrogen,
        Gas::HydrogenAtom,
        Gas::Oxygen,
        Gas::OxygenAtom,
        Gas::Hydroxyl,
        Gas::Steam,
        Gas::Hydroperoxyl,
        Gas::HydrogenPeroxide,
        Gas::CarbonMonoxide,
        Gas::CarbonDioxide,
        Gas::Methane,
        Gas::Propane,
        Gas::Kerosene,
        Gas::Nitrogen,
        Gas::NitrogenAtom,
        Gas::NitricOxide,
        Gas::NitrogenDioxide,
        Gas::Argon,
    ];

    fn heats(self) -> &'static Heats {
        &data::HEATS[self as usize]
    }

    fn numbers(self, temperature: f64) -> &'static [f64; 7] {
        let own = self.heats();
        if temperature < MEET {
            &own.cold
        } else {
            &own.hot
        }
    }

    /// The numbers of its heat below and above [`MEET`]: the heat capacity over R is
    /// a₀ + a₁T + … + a₄T⁴, the sixth over T belongs to its enthalpy, the last to its
    /// entropy.
    pub(crate) fn both(self) -> [&'static [f64; 7]; 2] {
        [&self.heats().cold, &self.heats().hot]
    }

    /// The formula.
    pub fn name(self) -> &'static str {
        self.heats().name
    }

    pub fn atoms(self, of: Element) -> f64 {
        f64::from(self.heats().atoms[of as usize])
    }

    /// kg/mol
    pub fn mass(self) -> f64 {
        Element::ALL.iter().map(|e| self.atoms(*e) * e.mass()).sum()
    }

    /// The lowest temperature its data hold for, K.
    pub fn lowest(self) -> f64 {
        self.heats().lowest
    }

    /// At constant pressure, J/(mol K).
    pub fn heat_capacity(self, t: f64) -> f64 {
        let a = self.numbers(t);
        R * (a[0] + t * (a[1] + t * (a[2] + t * (a[3] + t * a[4]))))
    }

    /// With the heat that made it from its elements at 298.15 K, J/mol.
    pub fn enthalpy(self, t: f64) -> f64 {
        let a = self.numbers(t);
        let warm =
            t * (a[0] + t * (a[1] / 2.0 + t * (a[2] / 3.0 + t * (a[3] / 4.0 + t * a[4] / 5.0))));
        R * (a[5] + warm)
    }

    /// At 1 bar, J/(mol K).
    pub fn entropy(self, t: f64) -> f64 {
        let a = self.numbers(t);
        let warm = t * (a[1] + t * (a[2] / 2.0 + t * (a[3] / 3.0 + t * a[4] / 4.0)));
        R * (a[6] + a[0] * t.ln() + warm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wrong digit in any number breaks one of these.
    #[test]
    fn both_ranges_meet_and_the_heat_of_formation_comes_out() {
        for g in Gas::ALL {
            let (below, above) = (MEET - 1e-9, MEET);
            let step = |of: fn(Gas, f64) -> f64| (of(g, above) - of(g, below)) / R;
            assert!(step(Gas::heat_capacity).abs() < 5e-6, "{}", g.name());
            assert!(step(Gas::enthalpy).abs() < 0.01, "{}", g.name());
            assert!(step(Gas::entropy).abs() < 1e-5, "{}", g.name());
            let formed = g.enthalpy(298.15) / R;
            assert!((formed - g.heats().formed).abs() < 0.01, "{}", g.name());
        }
    }

    /// Entropies at 298.15 K and 1 bar, J/(mol K): J. D. Cox, D. D. Wagman and V. A.
    /// Medvedev, CODATA Key Values for Thermodynamics, 1989.
    #[test]
    fn entropies_are_those_of_the_key_values() {
        for (g, known) in [
            (Gas::Hydrogen, 130.680),
            (Gas::Oxygen, 205.152),
            (Gas::Nitrogen, 191.609),
            (Gas::Steam, 188.835),
            (Gas::CarbonMonoxide, 197.660),
            (Gas::CarbonDioxide, 213.785),
            (Gas::Argon, 154.846),
            (Gas::OxygenAtom, 161.059),
        ] {
            assert!((g.entropy(298.15) - known).abs() < 0.02, "{}", g.name());
        }
    }

    #[test]
    fn masses_follow_the_atoms() {
        assert!((Gas::Steam.mass() - 18.015_28e-3).abs() < 1e-9);
        assert!((Gas::Kerosene.mass() - 167.314_62e-3).abs() < 1e-7);
    }
}
