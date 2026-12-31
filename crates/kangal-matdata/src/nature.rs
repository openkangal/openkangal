// SPDX-License-Identifier: AGPL-3.0-or-later
//! What follows from the values of a material for the rule it is judged by
//! (docs/design/material-data.md, "Brittle or ductile").

use crate::material::{Family, Material};
use crate::ROOM_TEMPERATURE;

/// One that bears so many times more pressed than drawn breaks by the pull.
/// Ductile metals bear about the same both ways, grey iron three to four
/// times, ceramics ten times as much.
const PRESSED_OVER_DRAWN: f64 = 1.5;

impl Material {
    /// Does it break without yielding, by the largest pull? Its values say
    /// so: no yield strength, and it bears much more pressed than drawn, as
    /// cast iron with flakes, ceramics, concrete. Without a strength in
    /// compression nothing is known: `false`.
    pub fn is_brittle(&self) -> bool {
        if self.yield_strength.is_some() || self.compressive_strength.is_none() {
            return false;
        }
        let pressed = self.compressive_strength_at(ROOM_TEMPERATURE);
        let drawn = self.tensile_strength_at(ROOM_TEMPERATURE);
        match (pressed, drawn) {
            (Ok(pressed), Ok(drawn)) => pressed >= PRESSED_OVER_DRAWN * drawn,
            // Ceramics often come without a strength in tension; of a metal it
            // is only a value nobody gave.
            _ => self.tensile_strength.is_none() && self.family == Family::Other,
        }
    }

    /// Alloys of aluminium, copper and magnesium go on losing strength with
    /// every repeat: their S-N curves have no endurance limit.
    pub fn has_no_endurance_limit(&self) -> bool {
        let group = self.group.to_lowercase();
        let metals = [
            "aluminium",
            "aluminum",
            "copper",
            "brass",
            "bronze",
            "magnesium",
        ];
        metals.iter().any(|m| group.contains(m))
    }

    /// Is it a steel by its group? Rules for the surface were measured on
    /// steels.
    pub fn is_steel(&self) -> bool {
        self.group.to_lowercase().contains("steel")
    }

    /// Is it one of the steels the rules for steel joints were made for, by
    /// its group?
    pub fn is_structural_steel(&self) -> bool {
        self.group.to_lowercase().contains("structural steel")
    }

    pub fn is_stainless_steel(&self) -> bool {
        self.group.to_lowercase().contains("stainless")
    }
}

#[cfg(test)]
mod tests {
    use crate::{builtin, Unit, Value};

    #[test]
    fn the_library_knows_its_brittle_materials() {
        for m in builtin::materials() {
            let grey = m.name.contains("EN-GJL");
            if grey || m.group == "Concrete" {
                assert!(m.is_brittle(), "{}", m.name);
            }
            if m.is_steel() || m.has_no_endurance_limit() {
                assert!(!m.is_brittle(), "{}", m.name);
            }
        }
        assert!(builtin::find("Alumina 99.5 %").unwrap().is_brittle());
    }

    #[test]
    fn the_library_knows_its_steels_apart() {
        let kinds = |name: &str| {
            let m = builtin::find(name).unwrap();
            [
                m.is_steel(),
                m.is_structural_steel(),
                m.is_stainless_steel(),
            ]
        };
        assert_eq!(kinds("Steel S690"), [true, true, false]);
        assert_eq!(kinds("Stainless steel 304"), [true, false, true]);
        assert_eq!(kinds("Steel C45"), [true, false, false]);
    }

    #[test]
    fn one_that_yields_is_not_brittle_whatever_else_it_bears() {
        let mut m = builtin::find("Alumina 99.5 %").unwrap();
        m.yield_strength = Some(Value::constant(300.0, Unit::MPa));
        assert!(!m.is_brittle());
        m.yield_strength = None;
        m.compressive_strength = None;
        assert!(!m.is_brittle());
    }
}
