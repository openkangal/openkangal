// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the pictures of a study in which metals yield can show
//! (docs/design/nonlinear-case.md): creep and contact only where the
//! solution has them. The rows of a dialog hold their choices for the life
//! of the program, so the lists are made once.

use super::picture_rows::Choices;
use crate::analysis::{Beside, FieldId, Shown, FREE_SHAPE};
use crate::picture::name_of;
use std::sync::OnceLock;

struct Of {
    shown: Vec<Shown>,
    names: Vec<&'static str>,
    valued: usize,
}

fn made(beside: Beside) -> Of {
    let mut shown = vec![Shown::VonMises, Shown::PlasticStrain];
    if beside.creep {
        shown.push(Shown::CreepStrain);
    }
    if beside.contact {
        shown.push(Shown::ContactPressure);
    }
    if beside.wear {
        shown.push(Shown::WornDepth);
    }
    if beside.free {
        shown.push(Shown::Form(FieldId(&FREE_SHAPE)));
    }
    shown.push(Shown::Displacement);
    shown.extend([0, 1, 2].map(Shown::Along));
    shown.extend([Shown::PrincipalMax, Shown::PrincipalMin, Shown::Tresca]);
    let valued = shown.len();
    shown.extend([Shown::Mesh, Shown::Part]);
    Of {
        names: shown.iter().map(|s| name_of(*s, false)).collect(),
        shown,
        valued,
    }
}

/// Of a solution that has `beside`.
pub(super) fn of(beside: Beside) -> Choices {
    static ALL: OnceLock<[Of; 16]> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        std::array::from_fn(|i| {
            made(Beside {
                creep: i & 1 != 0,
                contact: i & 2 != 0,
                wear: i & 4 != 0,
                free: i & 8 != 0,
            })
        })
    });
    let bits = [beside.creep, beside.contact, beside.wear, beside.free].map(usize::from);
    let own = &all[bits[0] + 2 * bits[1] + 4 * bits[2] + 8 * bits[3]];
    (&own.shown, &own.names, own.valued)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_there_is_offered() {
        let (shown, names, valued) = of(Beside {
            creep: true,
            ..Beside::NOTHING
        });
        assert!(shown[..valued].contains(&Shown::CreepStrain));
        assert!(!shown.contains(&Shown::ContactPressure));
        assert_eq!(shown.len(), names.len());
        let wear = true;
        let worn = Beside {
            wear,
            ..Beside::NOTHING
        };
        assert!(of(worn).0.contains(&Shown::WornDepth));
        assert!(!of(Beside::NOTHING).0.contains(&Shown::CreepStrain));
        let own = Shown::Form(FieldId(&FREE_SHAPE));
        assert!(!shown.contains(&own));
        let (shown, ..) = of(Beside {
            free: true,
            ..Beside::NOTHING
        });
        assert!(shown.contains(&own));
    }
}
