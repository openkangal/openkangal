// SPDX-License-Identifier: AGPL-3.0-or-later
//! All families, the search by words, and the answers for a choice.

use crate::families;
use crate::family::{Choice, Family, Group, Refusal, ThreadLook};
use crate::part::Data;
use crate::shape::Shape;
use kangal_kernel::measure::solid_properties;
use kangal_kernel::profile::Region;
use std::f64::consts::PI;
use std::sync::Arc;

/// Every family, in the order it is shown.
pub fn all() -> &'static [&'static dyn Family] {
    families::ALL
}

pub fn family(id: &str) -> Option<&'static dyn Family> {
    all().iter().copied().find(|f| f.about().id == id)
}

/// The choice with size, length and class filled in and checked, and its
/// family.
pub fn complete(choice: &Choice) -> Result<(&'static dyn Family, Choice), Refusal> {
    let family = family(&choice.family).ok_or_else(|| Refusal::Family(choice.family.clone()))?;
    let mut full = choice.clone();
    let sizes = family.sizes();
    if full.size.is_empty() {
        full.size = usual_size(&sizes).unwrap_or_default().to_owned();
    }
    if !sizes.is_empty() && !sizes.contains(&full.size.as_str()) {
        return Err(Refusal::Size(full.size));
    }
    let classes = family.classes();
    match &full.class {
        None => full.class = classes.first().map(|c| (*c).to_owned()),
        Some(c) if !classes.contains(&c.as_str()) => return Err(Refusal::Class(c.clone())),
        Some(_) => {}
    }
    full.length = match family.lengths(&full) {
        None => None,
        Some(l) => {
            let length = full.length.unwrap_or(l.start);
            if !(l.least..=l.most).contains(&length) {
                return Err(Refusal::Length {
                    least: l.least,
                    most: l.most,
                });
            }
            Some(length)
        }
    };
    Ok((family, full))
}

/// `choice` in another size. A free value that was the usual one of the old
/// size becomes that of the new one; what a user gave stays.
pub fn resized(choice: &Choice, size: &str) -> Choice {
    let mut to = choice.clone();
    to.size = size.to_owned();
    let Some(family) = family(&choice.family) else {
        return to;
    };
    let (old, new) = (family.inputs(&choice.size), family.inputs(size));
    for (a, b) in old.iter().zip(&new) {
        if let Some(value) = to.values.get_mut(a.key) {
            if (*value - a.usual).abs() < 1e-9 {
                *value = b.usual;
            }
        }
    }
    to
}

/// M8 where there is one, else the size in the middle.
fn usual_size<'a>(sizes: &[&'a str]) -> Option<&'a str> {
    let found = sizes.iter().find(|s| **s == "M8");
    found.or_else(|| sizes.get(sizes.len() / 2)).copied()
}

/// The size that belongs to a hole or shaft of `diameter` mm: for a screw by
/// its clearance holes and its tapping drill, else by the diameter the part
/// sits on. Of several (6000, 6200 and 6300) the one written most like `now`.
/// `None` if none is within 3 %.
pub fn size_for(family: &dyn Family, now: &str, diameter: f64) -> Option<&'static str> {
    let off = |size: &'static str| {
        let data = data(&Choice::new(family.about().id, size)).ok()?;
        Some((size, misfit(&data, diameter)))
    };
    let sizes = family.sizes().into_iter();
    let known: Vec<(&'static str, f64)> = sizes.filter_map(off).collect();
    let least = known.iter().map(|k| k.1).fold(f64::INFINITY, f64::min);
    if least > 0.03 * diameter {
        return None;
    }
    let best = known.iter().rev().filter(|k| k.1 <= least + 1e-9);
    crate::size_number::most_like(best.map(|k| k.0), now)
}

/// How far `diameter` is from one the part is made for, mm.
fn misfit(data: &Data, diameter: f64) -> f64 {
    let away = |d: f64| (d - diameter).abs();
    match &data.thread {
        Some(t) if !data.seat.around && data.hole.is_none() => {
            let through = t.clearance.into_iter().flatten().map(away);
            through.fold(away(t.tap_drill), f64::min)
        }
        _ => {
            let seat = data.seat;
            // The upper end of a range belongs to the next size.
            away(diameter.clamp(seat.diameter, seat.up_to))
        }
    }
}

/// Designation, dimensions, strengths, holes and matching parts.
pub fn data(choice: &Choice) -> Result<Data, Refusal> {
    let (family, full) = complete(choice)?;
    family.data(&full)
}

/// The solid. The last ones are kept: a preview, the document's update and
/// the mass ask for the same one.
pub fn shape(choice: &Choice) -> Result<Arc<Shape>, Refusal> {
    let (family, mut full) = complete(choice)?;
    let key = {
        // The class changes no shape.
        full.class = None;
        full
    };
    kangal_kernel::recent::run("standard_part", &[], &key, || {
        let shape = family.shape(&key)?;
        let shape = match key.thread {
            ThreadLook::Cosmetic => shape,
            ThreadLook::Modelled => shape.with_modelled_threads()?,
        };
        Ok(Arc::new(shape))
    })
}

/// The section of a profile that comes by length, in (x, y): its height along y,
/// the middle of its box at the origin.
pub fn section(choice: &Choice) -> Result<Region, Refusal> {
    let family = family(&choice.family).ok_or_else(|| Refusal::Family(choice.family.clone()))?;
    let found = family.section(&choice.size)?;
    found.ok_or_else(|| Refusal::Family(choice.family.clone()))
}

/// The families that have a section.
pub fn profiles() -> impl Iterator<Item = &'static dyn Family> {
    all()
        .iter()
        .copied()
        .filter(|f| f.about().group == Group::Profiles)
}

/// kg. The grooves of a thread are taken off, or left in a nut, at the
/// pitch diameter.
pub fn mass(choice: &Choice) -> Result<f64, Refusal> {
    let shape = shape(choice)?;
    let solid = solid_properties(&shape.solid)
        .ok_or_else(|| Refusal::Shape("its volume cannot be measured".into()))?;
    let grooves: f64 = shape
        .threads
        .iter()
        .map(|t| {
            let middle = t.size.pitch_diameter().powi(2);
            let drawn = if t.internal {
                t.size.minor_internal().powi(2)
            } else {
                t.size.diameter.powi(2)
            };
            PI / 4.0 * (middle - drawn).abs() * t.length()
        })
        .sum();
    let drawn_as_cylinder = choice.thread == ThreadLook::Cosmetic;
    let volume = solid.volume - if drawn_as_cylinder { grooves } else { 0.0 };
    Ok(volume * 1e-9 * data(choice)?.material.density)
}
