// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is wrong with a tolerance frame (docs/design/part-notes.md, "What a
//! frame is checked for"). Rules after ISO 1101 and ISO 5459 as the open
//! literature gives them; what could not be confirmed only warns.

use crate::motions::{holds, taken, Element, Hold};
use crate::{Characteristic, DatumRef, Material};

/// A frame as it is written.
#[derive(Clone, Copy, Debug)]
pub struct Said<'a> {
    pub characteristic: Characteristic,
    /// A zone that is a cylinder or a ball.
    pub round_zone: bool,
    pub value: &'a str,
    pub modifier: Option<Material>,
    pub datums: &'a [DatumRef],
}

/// A datum of the part or drawing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    pub letter: String,
    /// Has it a size (a hole, a shaft)? `None`: it cannot be told.
    pub size: Option<bool>,
    /// Where it is; empty when that cannot be told.
    pub elements: Vec<Element>,
}

/// What is known of where the frame stands.
#[derive(Clone, Copy, Debug, Default)]
pub struct Place<'a> {
    /// Every datum there is; `None`: it is not known which there are.
    pub known: Option<&'a [Known]>,
    /// How many features it stands for.
    pub count: Option<usize>,
    /// Has what it points at a size?
    pub size: Option<bool>,
    /// The exact place of what it points at.
    pub zone: Option<Element>,
    /// The size of the part, mm.
    pub part: f64,
}

/// Something wrong with a frame, the worst first.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Wrong {
    DatumMissing,
    /// One hole alone cannot be placed among itself.
    OneNeedsDatum,
    DatumUnlawful,
    UnknownLetter(String),
    Twice(String),
    /// Ⓜ or Ⓛ where nothing has a size, or for a form that takes none.
    Modifier,
    DatumModifier(String),
    /// Ø where the zone is no cylinder.
    RoundZone,
    Value,
    /// Ⓜ or Ⓛ on a coaxial or symmetric tolerance: not every rule book has it.
    ModifierUnsure,
    AddsNothing(String),
    /// The datums leave a motion that moves the zone.
    NotHeld,
}

impl Wrong {
    /// The word for it; a letter goes in place of `{}`.
    pub fn key(&self) -> &'static str {
        match self {
            Wrong::DatumMissing => "gdt_wrong_datum_missing",
            Wrong::OneNeedsDatum => "gdt_wrong_one_needs_datum",
            Wrong::DatumUnlawful => "gdt_wrong_datum_unlawful",
            Wrong::UnknownLetter(_) => "gdt_wrong_unknown_letter",
            Wrong::Twice(_) => "gdt_wrong_twice",
            Wrong::Modifier => "gdt_wrong_modifier",
            Wrong::DatumModifier(_) => "gdt_wrong_datum_modifier",
            Wrong::RoundZone => "gdt_wrong_round_zone",
            Wrong::Value => "gdt_wrong_value",
            Wrong::ModifierUnsure => "gdt_wrong_modifier_unsure",
            Wrong::AddsNothing(_) => "gdt_wrong_adds_nothing",
            Wrong::NotHeld => "gdt_wrong_not_held",
        }
    }

    pub fn letter(&self) -> &str {
        match self {
            Wrong::UnknownLetter(l)
            | Wrong::Twice(l)
            | Wrong::DatumModifier(l)
            | Wrong::AddsNothing(l) => l,
            _ => "",
        }
    }
}

/// What the datums have to hold for `c`.
fn hold(c: Characteristic) -> Hold {
    use Characteristic::*;
    match c {
        Parallelism | Perpendicularity | Angularity => Hold::Direction,
        Concentricity | CircularRunout | TotalRunout => Hold::SameAxis,
        _ => Hold::Place,
    }
}

/// Everything wrong with `said` at `place`, the worst first.
pub fn check(said: &Said, place: &Place) -> Vec<Wrong> {
    let c = said.characteristic;
    let mut out = Vec::new();
    let (least, most) = c.datums();
    if said.datums.len() < least {
        out.push(Wrong::DatumMissing);
    }
    if c == Characteristic::Position && said.datums.is_empty() && place.count == Some(1) {
        out.push(Wrong::OneNeedsDatum);
    }
    if said.datums.len() > most {
        out.push(Wrong::DatumUnlawful);
    }
    let find = |letter: &str| {
        let mut known = place.known.unwrap_or_default().iter();
        known.find(|k| k.letter == letter)
    };
    let mut seen: Vec<&str> = Vec::new();
    for datum in said.datums {
        for letter in datum.letters() {
            if place.known.is_some() && find(letter).is_none() {
                out.push(Wrong::UnknownLetter(letter.to_owned()));
            }
            if seen.contains(&letter) {
                out.push(Wrong::Twice(letter.to_owned()));
            }
            seen.push(letter);
            let no_size = find(letter).is_some_and(|k| k.size == Some(false));
            if datum.modifier.is_some() && no_size {
                out.push(Wrong::DatumModifier(letter.to_owned()));
            }
        }
    }
    if said.modifier.is_some() {
        if !c.material() || place.size == Some(false) {
            out.push(Wrong::Modifier);
        } else if matches!(c, Characteristic::Concentricity | Characteristic::Symmetry) {
            out.push(Wrong::ModifierUnsure);
        }
    }
    let flat = matches!(place.zone, Some(Element::Plane { .. }));
    if said.round_zone && (!c.round_zone() || flat) {
        out.push(Wrong::RoundZone);
    }
    let value = said.value.trim().replace(',', ".").parse::<f64>();
    let lawful = |v: f64| v > 0.0 || (v == 0.0 && said.modifier.is_some());
    if !value.is_ok_and(|v| v.is_finite() && lawful(v)) {
        out.push(Wrong::Value);
    }
    if let Some(elements) = elements_of(said.datums, &find) {
        let taken = taken(&elements, place.part);
        for (datum, n) in said.datums.iter().zip(&taken) {
            if *n == 0 {
                out.push(Wrong::AddsNothing(datum.letter.clone()));
            }
        }
        let all = elements.concat();
        let held = |zone| holds(&all, &zone, hold(c), place.part);
        if most > 0 && place.zone.is_some_and(|zone| !held(zone)) {
            out.push(Wrong::NotHeld);
        }
    }
    out.sort();
    out
}

/// Where each datum is; `None` when one is not known or there is none.
fn elements_of<'a>(
    datums: &[DatumRef],
    find: &dyn Fn(&str) -> Option<&'a Known>,
) -> Option<Vec<Vec<Element>>> {
    let of = |datum: &DatumRef| {
        let mut all = Vec::new();
        for letter in datum.letters() {
            let known = find(letter).filter(|k| !k.elements.is_empty())?;
            all.extend(&known.elements);
        }
        Some(all)
    };
    let all: Option<Vec<Vec<Element>>> = datums.iter().map(of).collect();
    all.filter(|a| !a.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    fn found(c: Characteristic, datums: &str, place: &Place) -> Vec<Wrong> {
        let datums: Vec<DatumRef> = datums.split_whitespace().map(DatumRef::read).collect();
        let said = Said {
            characteristic: c,
            round_zone: false,
            value: "0.1",
            modifier: None,
            datums: &datums,
        };
        check(&said, place)
    }

    fn known() -> Vec<Known> {
        let plane = |letter: &str, normal| Known {
            letter: letter.into(),
            size: Some(false),
            elements: vec![Element::Plane {
                at: DVec3::ZERO,
                normal,
            }],
        };
        let bore = Known {
            letter: "D".into(),
            size: Some(true),
            elements: vec![Element::Axis {
                at: DVec3::new(30.0, 30.0, 0.0),
                along: DVec3::Z,
            }],
        };
        let top = Known {
            elements: vec![Element::Plane {
                at: DVec3::Z * 10.0,
                normal: DVec3::Z,
            }],
            ..plane("E", DVec3::Z)
        };
        vec![
            plane("A", -DVec3::Z),
            plane("B", -DVec3::X),
            plane("C", -DVec3::Y),
            bore,
            top,
        ]
    }

    #[test]
    fn datums_are_asked_for_where_they_are_needed() {
        use Characteristic::*;
        let nothing = Place::default();
        assert_eq!(found(Parallelism, "", &nothing), [Wrong::DatumMissing]);
        assert_eq!(found(Flatness, "A", &nothing), [Wrong::DatumUnlawful]);
        assert_eq!(found(SurfaceProfile, "", &nothing), []);
        // A pattern of holes among themselves is lawful, one hole is not.
        assert_eq!(found(Position, "", &nothing), []);
        let holes = |count| Place {
            count: Some(count),
            ..Place::default()
        };
        assert_eq!(found(Position, "", &holes(4)), []);
        assert_eq!(found(Position, "", &holes(1)), [Wrong::OneNeedsDatum]);
        // Letters are only looked for where it is known which there are.
        assert_eq!(found(Position, "A X", &nothing), []);
        assert_eq!(found(Position, "A A", &nothing), [Wrong::Twice("A".into())]);
    }

    #[test]
    fn a_hole_and_its_datums() {
        use Characteristic::*;
        let known = known();
        let hole = Place {
            known: Some(&known),
            count: Some(1),
            size: Some(true),
            zone: Some(Element::Axis {
                at: DVec3::new(70.0, 20.0, 0.0),
                along: DVec3::Z,
            }),
            part: 120.0,
        };
        assert_eq!(found(Position, "A B C", &hole), []);
        assert_eq!(found(Position, "A B", &hole), [Wrong::NotHeld]);
        assert_eq!(found(Position, "A D", &hole), [Wrong::NotHeld]);
        assert_eq!(found(Perpendicularity, "A", &hole), []);
        let e = Wrong::AddsNothing("E".into());
        assert_eq!(found(Position, "A E", &hole), [e, Wrong::NotHeld]);
        assert_eq!(
            found(Position, "A B X", &hole),
            [Wrong::UnknownLetter("X".into())]
        );
        assert_eq!(
            found(Perpendicularity, "A(M)", &hole),
            [Wrong::DatumModifier("A".into())]
        );
    }

    #[test]
    fn modifiers_zones_and_values() {
        use Characteristic::*;
        let check = |c, round_zone, value, modifier| {
            let datums = [DatumRef::new("A")];
            let (least, _) = Characteristic::datums(c);
            let said = Said {
                characteristic: c,
                round_zone,
                value,
                modifier,
                datums: &datums[..least],
            };
            super::check(&said, &Place::default())
        };
        let max = Some(Material::Max);
        assert_eq!(check(Position, true, "0", max), []);
        assert_eq!(check(Position, true, "0", None), [Wrong::Value]);
        assert_eq!(check(Position, false, "wide", None), [Wrong::Value]);
        assert_eq!(check(Position, false, "0,05", None), []);
        assert_eq!(check(Roundness, false, "0.1", max), [Wrong::Modifier]);
        assert_eq!(check(Flatness, true, "0.1", None), [Wrong::RoundZone]);
        assert_eq!(check(Symmetry, false, "0.1", max), [Wrong::ModifierUnsure]);
    }
}
