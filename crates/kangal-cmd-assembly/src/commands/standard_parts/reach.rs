// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the picked place says about the part (docs/design/standard-parts.md
//! section 6): a stand-off is as long as the gap it fills, a rivet as long as
//! its sheets ask for, an insert no longer than its hole, a grommet has the
//! groove its panel needs.

use super::sites::{Ground, Site, Stack};
use crate::params::fields::standard_input_key;
use crate::standard_part::library::{self, Choice, Family, Reach};

/// Lengths this close are one, mm.
const NEAR: f64 = 1e-3;

/// How much room a site gives, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// To the next part in line, on the side the site looks to.
    pub gap: Option<f64>,
    /// Through all parts below.
    pub sheets: f64,
    /// Of the picked hole alone.
    pub hole: f64,
}

impl Room {
    pub fn of(ground: &Ground, site: &Site, stack: &Stack) -> Room {
        Room {
            gap: ground.across(site).map(|(gap, _)| gap),
            sheets: stack.depth,
            hole: ground.depth(site),
        }
    }
}

/// What follows for the part.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fitted {
    pub length: Option<f64>,
    /// A free value by the key of its row.
    pub value: Option<(&'static str, f64)>,
    pub note: Option<&'static str>,
}

impl Fitted {
    fn note(key: &'static str) -> Fitted {
        Fitted {
            note: Some(key),
            ..Fitted::default()
        }
    }
}

/// How the place decides about the family and size of `choice`, whatever its
/// length is now.
pub fn reach(choice: &Choice) -> Reach {
    let any = Choice {
        length: None,
        ..choice.clone()
    };
    library::data(&any).map_or(Reach::Free, |d| d.reach)
}

/// The number of `choice` the place decides: once it is typed it stays.
pub fn decided(choice: &Choice) -> Option<f64> {
    match reach(choice) {
        Reach::Panel(key) => choice.values.get(key).copied(),
        _ => choice.length,
    }
}

/// What `rooms`, one for every site, say about `choice`.
pub fn fitted(choice: &Choice, rooms: &[Room]) -> Fitted {
    let Some(family) = library::catalogue::family(&choice.family) else {
        return Fitted::default();
    };
    let Some(first) = rooms.first() else {
        return Fitted::default();
    };
    match reach(choice) {
        Reach::Free => Fitted::default(),
        Reach::Gap => by_gap(family, choice, rooms),
        Reach::Grip(_) => by_sheets(family, choice, rooms),
        Reach::Hole => by_hole(family, choice, rooms),
        Reach::Panel(key) => by_panel(family, choice, key, first.hole),
    }
}

/// As long as the gap at the first site that has one.
fn by_gap(family: &dyn Family, choice: &Choice, rooms: &[Room]) -> Fitted {
    let Some(gap) = rooms.iter().find_map(|r| r.gap) else {
        return Fitted::note("note_stdp_no_gap");
    };
    let Some(lengths) = family.lengths(choice) else {
        return Fitted::default();
    };
    // Without the dust of the places in the product.
    let gap = (gap * 1000.0).round() / 1000.0;
    let stock = lengths.usual.iter().find(|l| (*l - gap).abs() <= NEAR);
    let gap = stock.copied().unwrap_or(gap);
    if !(lengths.least..=lengths.most).contains(&gap) {
        return Fitted::note("note_stdp_gap_range");
    }
    let differs = |r: &Room| r.gap.is_none_or(|g| (g - gap).abs() > 2.0 * NEAR);
    let note = if rooms.iter().any(differs) {
        Some("note_stdp_gaps")
    } else {
        stock.is_none().then_some("note_stdp_gap_odd")
    };
    Fitted {
        length: Some(gap),
        value: None,
        note,
    }
}

/// The shortest length made for the thickness; of several sites the longest
/// one.
fn by_sheets(family: &dyn Family, choice: &Choice, rooms: &[Room]) -> Fitted {
    let usual = family.lengths(choice).map_or(Vec::new(), |l| l.usual);
    let holds = |length: f64, sheets: f64| {
        let grip = library::data(&choice.clone().long(length)).map(|d| d.reach);
        match grip {
            Ok(Reach::Grip([least, most])) => (least - NEAR..=most + NEAR).contains(&sheets),
            _ => false,
        }
    };
    let made_for = |r: &Room| usual.iter().copied().find(|l| holds(*l, r.sheets));
    let found: Option<Vec<f64>> = rooms.iter().map(made_for).collect();
    match found {
        Some(lengths) => Fitted {
            length: lengths.into_iter().reduce(f64::max),
            ..Fitted::default()
        },
        None => Fitted::note("note_stdp_no_grip"),
    }
}

/// The usual length where the hole is deep enough, else the longest that
/// goes into it.
fn by_hole(family: &dyn Family, choice: &Choice, rooms: &[Room]) -> Fitted {
    let Some(lengths) = family.lengths(choice) else {
        return Fitted::default();
    };
    let deep = rooms.iter().map(|r| r.hole).fold(f64::INFINITY, f64::min);
    let fits = |l: &f64| *l <= deep + NEAR;
    let shorter = || lengths.usual.iter().copied().rev().find(fits);
    match Some(lengths.start).filter(fits).or_else(shorter) {
        Some(length) => Fitted {
            length: Some(length),
            ..Fitted::default()
        },
        None => Fitted::note("note_stdp_short_hole"),
    }
}

/// The groove as wide as the panel is thick, if the part can have it.
fn by_panel(family: &dyn Family, choice: &Choice, key: &str, thickness: f64) -> Fitted {
    let inputs = family.inputs(&choice.size);
    let row = inputs.iter().find(|i| i.key == key).map(standard_input_key);
    let made = library::data(&choice.clone().with(key, thickness)).is_ok();
    match row.filter(|_| made) {
        Some(row) => Fitted {
            value: Some((row, thickness)),
            ..Fitted::default()
        },
        None => Fitted::note("note_stdp_panel"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(gap: Option<f64>, sheets: f64) -> Room {
        Room {
            gap,
            sheets,
            hole: sheets,
        }
    }

    #[test]
    fn a_gap_gives_the_length() {
        let c = Choice::new("stand_off", "M3");
        let of = |gaps: &[Option<f64>]| {
            let rooms: Vec<Room> = gaps.iter().map(|g| room(*g, 2.0)).collect();
            fitted(&c, &rooms)
        };
        let exact = of(&[Some(25.000_000_4)]);
        assert_eq!((exact.length, exact.note), (Some(25.0), None));
        let odd = of(&[Some(23.4)]);
        assert!((odd.length.unwrap() - 23.4).abs() < 1e-9);
        assert_eq!(odd.note, Some("note_stdp_gap_odd"));
        assert_eq!(of(&[Some(25.0), Some(30.0)]).note, Some("note_stdp_gaps"));
        assert_eq!(of(&[None]), Fitted::note("note_stdp_no_gap"));
        assert_eq!(of(&[Some(900.0)]), Fitted::note("note_stdp_gap_range"));
        assert_eq!(of(&[]), Fitted::default());
    }

    #[test]
    fn sheets_give_the_length_of_a_rivet() {
        let c = Choice::new("blind_rivet", "4");
        let of = |t: &[f64]| {
            let rooms: Vec<Room> = t.iter().map(|t| room(None, *t)).collect();
            fitted(&c, &rooms)
        };
        assert_eq!(of(&[3.0]).length, Some(8.0));
        // Where two lengths meet the shorter one holds.
        assert_eq!(of(&[4.0]).length, Some(8.0));
        assert_eq!(of(&[3.0, 7.0]).length, Some(12.0));
        assert_eq!(of(&[60.0]), Fitted::note("note_stdp_no_grip"));
        let nut = Choice::new("rivet_nut", "M5").long(18.0);
        assert_eq!(fitted(&nut, &[room(None, 2.0)]).length, Some(12.0));
    }

    #[test]
    fn a_hole_and_a_panel_limit_what_is_in_them() {
        let c = Choice::new("heat_set_insert", "M3");
        let of = |deep| fitted(&c, &[room(None, deep)]);
        assert_eq!(of(20.0).length, Some(5.0));
        assert_eq!(of(4.5).length, Some(4.0));
        assert_eq!(of(2.0), Fitted::note("note_stdp_short_hole"));
        let g = Choice::new("rubber_grommet", "10");
        let of = |t| fitted(&g, &[room(None, t)]);
        assert_eq!(of(2.0).value, Some(("f_std_panel", 2.0)));
        assert_eq!(of(9.0), Fitted::note("note_stdp_panel"));
        let screw = Choice::new("hexagon_screw", "M8");
        assert_eq!(fitted(&screw, &[room(Some(9.0), 9.0)]), Fitted::default());
    }
}
