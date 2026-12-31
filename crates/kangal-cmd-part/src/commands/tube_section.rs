// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Tube or Bar about its section (docs/design/tubes.md §1).

use crate::command::{Field, FieldValue};
use crate::doc::BarSection;

const SECTION: &str = "f_tube_section";
const OUTER: &str = "f_tube_outer";
const INNER: &str = "f_tube_inner";
/// The wall of a round tube: it changes the inner diameter.
const ROUND_WALL: &str = "f_tube_round_wall";
const WIDTH: &str = "f_tube_width";
const HEIGHT: &str = "f_tube_height";
const WALL: &str = "f_tube_wall";
const RADIUS: &str = "f_tube_radius";
const FAMILY: &str = "f_tube_family";
const SIZE: &str = "f_tube_size";

const SECTIONS: &[&str] = &[
    "ts_section_round",
    "ts_section_rectangle",
    "ts_section_stock",
];

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

/// The families of the standard library with their sizes.
fn stock() -> Vec<(&'static str, &'static str, Vec<&'static str>)> {
    crate::rib::section::stock_sections().collect()
}

pub fn rows(section: &Option<BarSection>) -> Vec<Field> {
    let Some(section) = section else {
        return Vec::new();
    };
    let selected = match section {
        BarSection::Round { .. } => 0,
        BarSection::Rectangle { .. } => 1,
        BarSection::Stock { .. } => 2,
    };
    let choice = |options, selected| FieldValue::Choice { options, selected };
    let mut rows = vec![row(SECTION, choice(SECTIONS, selected))];
    let length = |key, v: &f64| row(key, FieldValue::Length(*v));
    match section {
        BarSection::Round { outer, inner } => {
            rows.push(length(OUTER, outer));
            let wall = if *inner > 0.0 {
                (outer - inner) / 2.0
            } else {
                0.0
            };
            rows.push(length(ROUND_WALL, &wall));
            rows.push(length(INNER, inner));
        }
        BarSection::Rectangle {
            width,
            height,
            wall,
            radius,
        } => {
            rows.push(length(WIDTH, width));
            rows.push(length(HEIGHT, height));
            rows.push(length(WALL, wall));
            rows.push(length(RADIUS, radius));
        }
        BarSection::Stock { family, size } => {
            let all = stock();
            let at = all.iter().position(|f| f.0 == family.as_str()).unwrap_or(0);
            let names = all.iter().map(|f| crate::intern::text(f.1)).collect();
            rows.push(row(FAMILY, choice(crate::intern::list(names), at)));
            let sizes = all[at].2.clone();
            let chosen = sizes.iter().position(|s| s == size).unwrap_or(0);
            rows.push(row(SIZE, choice(crate::intern::list(sizes), chosen)));
        }
    }
    rows
}

/// Takes a row's new value; `false` when `key` is another row.
pub fn set(section: &mut Option<BarSection>, key: &str, value: &FieldValue) -> bool {
    let Some(section) = section else {
        return false;
    };
    if let (SECTION, FieldValue::Choice { selected, .. }) = (key, value) {
        let wide = widest(&Some(section.clone()));
        *section = match selected {
            0 => BarSection::Round {
                outer: wide,
                inner: 0.8 * wide,
            },
            1 => BarSection::Rectangle {
                width: wide,
                height: wide,
                wall: 0.1 * wide,
                radius: 0.0,
            },
            _ => BarSection::Stock {
                family: "tube_round".to_owned(),
                size: "48.3x3.2".to_owned(),
            },
        };
        return true;
    }
    match (key, value, section) {
        // The wall stays when the outside changes.
        (OUTER, FieldValue::Length(v), BarSection::Round { outer, inner }) => {
            if *inner > 0.0 {
                *inner = (*inner + v - *outer).max(0.0);
            }
            *outer = *v;
        }
        (INNER, FieldValue::Length(v), BarSection::Round { inner, .. }) => *inner = *v,
        (ROUND_WALL, FieldValue::Length(v), BarSection::Round { outer, inner }) => {
            // 0 is a full bar; a wall that fills the tube is one too.
            *inner = if *v > 0.0 {
                (*outer - 2.0 * v).max(0.0)
            } else {
                0.0
            };
        }
        (WIDTH, FieldValue::Length(v), BarSection::Rectangle { width, .. }) => *width = *v,
        (HEIGHT, FieldValue::Length(v), BarSection::Rectangle { height, .. }) => *height = *v,
        (WALL, FieldValue::Length(v), BarSection::Rectangle { wall, .. }) => *wall = *v,
        (RADIUS, FieldValue::Length(v), BarSection::Rectangle { radius, .. }) => *radius = *v,
        (FAMILY, FieldValue::Choice { selected, .. }, BarSection::Stock { family, size }) => {
            if let Some((id, _, sizes)) = stock().get(*selected) {
                if family.as_str() != *id {
                    *family = (*id).to_owned();
                    *size = sizes[0].to_owned();
                }
            }
        }
        (SIZE, FieldValue::Choice { selected, .. }, BarSection::Stock { family, size }) => {
            let all = stock();
            let sizes = all.iter().find(|f| f.0 == family.as_str()).map(|f| &f.2);
            if let Some(s) = sizes.and_then(|s| s.get(*selected)) {
                *size = (*s).to_owned();
            }
        }
        _ => return false,
    }
    true
}

/// The larger side, or the diameter.
pub fn widest(section: &Option<BarSection>) -> f64 {
    match section {
        Some(BarSection::Round { outer, .. }) => *outer,
        Some(BarSection::Rectangle { width, height, .. }) => width.max(*height),
        Some(BarSection::Stock { family, size }) => {
            let region = crate::rib::section::stock_section(family, size);
            let points = region.map(|r| r.outer.outline()).unwrap_or_default();
            2.0 * points
                .iter()
                .map(|p| p.abs().max_element())
                .fold(10.0, f64::max)
        }
        None => 20.0,
    }
}

/// The outer diameter of a round one.
pub fn round(section: &Option<BarSection>) -> Option<f64> {
    match section {
        Some(BarSection::Round { outer, .. }) => Some(*outer),
        Some(BarSection::Stock { family, .. })
            if matches!(&**family, "tube_round" | "bar_round") =>
        {
            Some(widest(section))
        }
        _ => None,
    }
}

/// Has it a hollow?
pub fn is_hollow(section: &Option<BarSection>) -> bool {
    match section {
        Some(BarSection::Round { inner, .. }) => *inner > 0.0,
        Some(BarSection::Rectangle { wall, .. }) => *wall > 0.0,
        Some(BarSection::Stock { family, size }) => {
            crate::rib::section::stock_section(family, size).is_some_and(|r| !r.holes.is_empty())
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wall_and_the_inner_diameter_are_two_words_for_one() {
        let mut tube = Some(BarSection::Round {
            outer: 20.0,
            inner: 16.0,
        });
        let inner = |t: &Option<BarSection>| match t {
            Some(BarSection::Round { inner, .. }) => *inner,
            _ => f64::NAN,
        };
        assert!(set(&mut tube, OUTER, &FieldValue::Length(30.0)));
        assert_eq!(inner(&tube), 26.0);
        assert!(set(&mut tube, ROUND_WALL, &FieldValue::Length(3.0)));
        assert_eq!(inner(&tube), 24.0);
        assert!(set(&mut tube, ROUND_WALL, &FieldValue::Length(0.0)));
        assert!(!is_hollow(&tube));
        let stock = |selected| FieldValue::Choice {
            options: &[],
            selected,
        };
        assert!(set(&mut tube, SECTION, &stock(2)));
        assert_eq!(rows(&tube).len(), 3);
        assert_eq!(round(&tube).map(|d| (d * 10.0).round()), Some(483.0));
    }
}
