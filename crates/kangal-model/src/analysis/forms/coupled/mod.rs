// SPDX-License-Identifier: AGPL-3.0-or-later
//! Kinds of study with several fields in one element
//! (docs/design/coupled-fields.md): ceramics that strain under a voltage, wet
//! ground that settles, plastics that swell with moisture.

mod moisture;
mod piezo;
mod settling;

pub use moisture::MOISTURE;
pub use piezo::PIEZO;
pub use settling::SETTLING;

use super::{always, FieldForm, Setting, Settings, Takes};
use crate::analysis::{Load, Restraint};
use crate::material::Material;
use crate::units::Quantity as Q;

const fn count(id: &'static str, key: &'static str, [usual, least, most]: [u32; 3]) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

/// `of`, asked for only with these other settings.
const fn asked(of: Setting, when: fn(&Settings) -> bool) -> Setting {
    Setting { when, ..of }
}

/// Loads of a structure these kinds take.
fn pushes(l: &Load) -> bool {
    matches!(
        l,
        Load::Pressure(_) | Load::DistributedForce(_) | Load::NormalForce(_)
    )
}

fn holds(r: &Restraint) -> bool {
    matches!(
        r,
        Restraint::Clamp | Restraint::SurfaceSlider | Restraint::Directions { .. }
    )
}

fn is_elastic(m: &Material) -> bool {
    m.young_modulus > 0.0
}

const fn field(id: &'static str, name: &'static str, quantity: Q, is_size: bool) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity,
        is_size,
        is_directed: false,
        small_is_bad: false,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Filled, StudyForm};
    use super::*;

    #[test]
    fn settings_are_asked_for_when_they_count() {
        let asked = |f: &Filled<StudyForm>| -> Vec<&str> {
            let own = f.of.settings.iter().filter(|s| (s.when)(&f.settings));
            own.map(|s| s.id).collect()
        };
        let piezo = Filled::usual(&PIEZO);
        assert_eq!(asked(&piezo), ["seeks", "against"]);
        let own = piezo.with("seeks", 1.0).unwrap();
        assert_eq!(asked(&own), ["seeks", "modes"]);
        let swings = piezo.with("seeks", 2.0).unwrap();
        assert_eq!(asked(&swings), ["seeks", "from", "to", "frequencies"]);
    }

    #[test]
    fn they_take_their_own_loads_and_what_pushes_on_faces() {
        for form in [&PIEZO, &SETTLING, &MOISTURE] {
            let takes = form.kind.loads.unwrap();
            assert!(takes(&Load::Pressure(1.0)), "{}", form.id);
            assert!(!takes(&Load::Acceleration([0.0, 0.0, -9.81])));
            for own in form.loads.iter() {
                assert!(takes(&Load::Form(Filled::usual(*own))), "{}", own.id);
            }
            assert!((form.kind.restraints)(&Restraint::Clamp));
        }
    }
}
