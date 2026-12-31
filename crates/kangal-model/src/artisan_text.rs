// SPDX-License-Identifier: AGPL-3.0-or-later
//! The block *Text outlines* (docs/design/sketch-text.md): a line of text as
//! planar curves in a plane, to pad, pocket or lay onto a surface. It reads
//! the font as the Text command of the Sketcher does.

use crate::artisan_geometry::{Profile, Shape};
use crate::artisan_nodes::{kplane, node, num, opt, port, set_shape, xy};
use crate::artisan_solids::choice;
use crate::text_outline::{line, OWN_FONT};
use kangal_artisan::node::{Call, Group, NodeDef};
use kangal_artisan::{Value, ValueType as T};

/// The most letters of one line.
const MAX_LETTERS: usize = 200;

fn why(key: &str) -> String {
    match key {
        "err_text_letter" => "the font has no such letter".into(),
        _ => "the font cannot be read".into(),
    }
}

fn text(c: &mut Call) -> Result<(), String> {
    let mut plane = kplane(&c.plane(0)?)?;
    let words = c.text(1)?;
    let (height, spacing) = (c.num(2)?, c.num(3)?);
    if !(height.is_finite() && height > 0.0 && spacing.is_finite()) {
        return Err(format!("the height must be above zero (it is {height})"));
    }
    if words.chars().count() > MAX_LETTERS {
        return Err(format!("a line has {MAX_LETTERS} letters at most"));
    }
    let share = choice(c, "align", &[("start", 0.0), ("middle", 0.5), ("end", 1.0)])?;
    let made = line(OWN_FONT, &words, height, spacing).map_err(why)?;
    c.set(1, num(made.width));
    if made.outlines.is_empty() {
        c.warn("the text has no outline");
        return Ok(());
    }
    plane.origin -= plane.x * (share * made.width);
    let curves = made.outlines.into_iter().flatten().collect();
    set_shape(c, 0, Shape::of_profile(Profile { plane, curves }))
}

/// The block of this file, for the part's registry.
pub fn text_nodes() -> Vec<NodeDef> {
    vec![node(
        "curve.text@1",
        "Text outlines",
        Group::Curves,
        "Writes a line of text as outlines in a plane, to extrude, cut or lay onto a surface. The letters are those of the font the program ships.",
        vec![
            port("plane", T::Plane, "The plane; the text stands on its origin and runs along x.").default(xy()),
            port("text", T::Text, "The text.").default(Value::Text("Text".into())),
            port("height", T::Number, "The height of the capitals, in mm.").default(num(10.0)),
            port("spacing", T::Number, "How much further apart the letters are, in mm.").default(num(0.0)),
        ],
        vec![
            port("curve", T::Curve, "The outlines of all letters."),
            port("width", T::Number, "The width of the line, in mm."),
        ],
        vec![opt(
            "align",
            Value::Text("start".into()),
            "Which part of the line stands on the origin: start, middle or end.",
        )],
        text,
    )]
}
