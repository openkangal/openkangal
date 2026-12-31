// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flat piece for the cutting machine (docs/design/sheet-order.md, "The
//! file of a piece"): every kind of line on a layer of its own, in the order
//! they are to be cut.

use super::{compose, entity_on, Frame};
use glam::DVec2;
use kangal_kernel::draw2d::{Pen, Prim};

/// What a line is, in the order of the file: a machine that cuts in that
/// order must not lose the piece before its openings are cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Class {
    /// What to bend there, the number of the piece.
    Text,
    /// What is engraved: lines and texts.
    Mark,
    /// Where a stamp is pressed and how high: a sign, never cut.
    Stamp,
    BendUp,
    BendDown,
    Inner,
    Outer,
}

impl Class {
    pub const ALL: [Class; 7] = [
        Class::Outer,
        Class::Inner,
        Class::BendUp,
        Class::BendDown,
        Class::Text,
        Class::Mark,
        Class::Stamp,
    ];

    /// The layer when the shop names none.
    pub fn name(self) -> &'static str {
        match self {
            Class::Outer => "OUTER",
            Class::Inner => "INNER",
            Class::BendUp => "BEND_UP",
            Class::BendDown => "BEND_DOWN",
            Class::Text => "TEXT",
            Class::Mark => "MARK",
            Class::Stamp => "STAMP",
        }
    }

    fn line(self) -> &'static str {
        match self {
            Class::BendUp => "CENTER",
            Class::BendDown => "PHANTOM",
            _ => "CONTINUOUS",
        }
    }
}

/// The names of the layers, as [`Class::ALL`] has them.
pub type Names = [String; 7];

/// The names every shop starts with.
pub fn usual_names() -> Names {
    Class::ALL.map(|c| c.name().to_owned())
}

/// A name a layer can have: without what the format keeps for itself.
pub fn is_name(name: &str) -> bool {
    let bad = |c: char| !c.is_ascii() || c.is_control() || r#"<>/\":;?*|,=`"#.contains(c);
    !name.trim().is_empty() && name.len() <= 200 && !name.contains(bad)
}

/// The DXF of `items`, mm, in a box of `size` from the origin; in inches when
/// `inches`.
pub fn write_cut(items: &[(Class, Prim)], size: DVec2, names: &Names, inches: bool) -> String {
    let k = if inches { 1.0 / 25.4 } else { 1.0 };
    let mut layers: Vec<(&str, &str, i32)> = Vec::new();
    for (class, name) in Class::ALL.iter().zip(names) {
        // Two classes may share a layer.
        if !layers.iter().any(|l| l.0.eq_ignore_ascii_case(name)) {
            layers.push((name, class.line(), 25));
        }
    }
    let frame = Frame {
        what: match inches {
            true => concat!(kangal_base::name::shown!(), " flat piece, inches"),
            false => concat!(kangal_base::name::shown!(), " flat piece, millimetres"),
        },
        layers: &layers,
        units: if inches { 1 } else { 4 },
        corners: [DVec2::ZERO, size * k],
    };
    let mut sorted: Vec<&(Class, Prim)> = items.iter().collect();
    sorted.sort_by_key(|i| i.0);
    compose(&frame, &[], |w, model| {
        for (class, prim) in sorted {
            let at = Class::ALL.iter().position(|c| c == class).unwrap_or(0);
            let prim = prim.placed(k, DVec2::ZERO);
            entity_on(w, model, &names[at], &prim, &Pen::default());
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(inches: bool, names: &Names) -> String {
        let ring = |r: f64| Prim::Circle {
            center: DVec2::splat(50.0),
            radius: r,
        };
        let items = [(Class::Outer, ring(50.8)), (Class::Inner, ring(25.4))];
        write_cut(&items, DVec2::splat(101.6), names, inches)
    }

    #[test]
    fn openings_come_before_the_outline() {
        let text = written(false, &usual_names());
        let entities = &text[text.find("ENTITIES").unwrap()..];
        let at = |name: &str| entities.find(name).unwrap();
        assert!(at("INNER") < at("OUTER"));
        assert!(entities.contains("50.8") && entities.contains("25.4"));
    }

    #[test]
    fn marks_and_signs_of_stamps_have_layers_of_their_own() {
        let line = |x: f64| Prim::Line {
            a: DVec2::new(x, 0.0),
            b: DVec2::new(x, 10.0),
        };
        let items = [
            (Class::Outer, line(0.0)),
            (Class::Stamp, line(5.0)),
            (Class::Mark, line(7.0)),
        ];
        let text = write_cut(&items, DVec2::splat(10.0), &usual_names(), false);
        let entities = &text[text.find("ENTITIES").unwrap()..];
        let at = |name: &str| entities.find(name).unwrap();
        assert!(at("MARK") < at("STAMP") && at("STAMP") < at("OUTER"));
        // The names a shop kept keep their places.
        let first = Class::ALL.map(Class::name);
        assert_eq!(
            first[..5],
            ["OUTER", "INNER", "BEND_UP", "BEND_DOWN", "TEXT"]
        );
    }

    #[test]
    fn a_file_in_inches_says_so_and_a_shop_names_its_layers() {
        let mut names = usual_names();
        names[0] = "CUT".into();
        names[1] = "cut".into();
        let text = written(true, &names);
        let entities = &text[text.find("ENTITIES").unwrap()..];
        assert!(
            entities.contains("\r\n2\r\n") && entities.contains("\r\n1\r\n"),
            "radii"
        );
        assert_eq!(text.matches("AcDbLayerTableRecord").count(), 7);
        assert!(is_name("CUT_1") && !is_name("A/B") && !is_name(" "));
    }
}
