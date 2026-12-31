// SPDX-License-Identifier: AGPL-3.0-or-later
//! The creep rate of a material over the temperatures a body has.

use kangal_analysis::fatigue::creep::{CreepLaws, Norton};
use kangal_matdata::Material as Data;

/// K between two temperatures the law is read at.
const APART: f64 = 10.0;

/// What a material says of its creep rate.
#[derive(Default)]
pub(in crate::forms) struct Laws {
    /// `None`: nothing.
    pub(in crate::forms) laws: Option<CreepLaws>,
    pub(in crate::forms) notes: Vec<String>,
}

impl Laws {
    /// From the coldest to the hottest temperature, K. Where the material
    /// does not say it, the nearest one it says goes on.
    pub(in crate::forms) fn of(data: &Data, [cold, hot]: [f64; 2]) -> Laws {
        let steps = ((hot - cold) / APART).ceil().clamp(0.0, 200.0);
        let at = |i: u32| match steps > 0.0 {
            true => cold + (hot - cold) * f64::from(i) / steps,
            false => cold,
        };
        let mut laws = Vec::new();
        let mut why = String::new();
        let mut hottest_known = true;
        for i in 0..=steps as u32 {
            match Norton::of(data, at(i)) {
                Ok(law) => {
                    laws.push((at(i), law));
                    hottest_known = true;
                }
                Err(e) => {
                    why = e.to_string();
                    hottest_known = false;
                }
            }
        }
        if laws.is_empty() {
            return Laws {
                laws: None,
                notes: vec![format!("its creep strain is not known: {why}")],
            };
        }
        let mut notes = Vec::new();
        if !hottest_known {
            // Colder than the tests is on the safe side.
            notes.push(format!(
                "it gets hotter than its creep rate is known: the strain is too small there ({why})"
            ));
        }
        Laws {
            laws: Some(CreepLaws(laws)),
            notes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_matdata::builtin;

    #[test]
    fn a_law_is_read_where_the_material_gives_it() {
        let alloy = builtin::find("Alloy 800H").unwrap();
        let known = Laws::of(&alloy, [850.0, 1000.0]);
        assert!(known.notes.is_empty());
        assert_eq!(known.laws.unwrap().0.len(), 16);
        // Hotter than its tests at 760 °C.
        let hot = Laws::of(&alloy, [1000.0, 1100.0]);
        assert!(hot.laws.is_some() && hot.notes.len() == 1);
        let steel = builtin::find("Steel S355").unwrap();
        let none = Laws::of(&steel, [800.0, 800.0]);
        assert!(none.laws.is_none() && none.notes.len() == 1);
    }
}
