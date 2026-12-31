// SPDX-License-Identifier: AGPL-3.0-or-later
//! Icons as data (docs/patterns/study-kinds.md, "Icons"): a module without
//! code of its own in the front end registers the strokes of an icon beside
//! the command it belongs to.

/// A place in the unit square: x to the right, y down.
pub type IconPoint = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// The colour of the text.
    Plain,
    /// The colour of what the command acts on.
    Accent,
}

/// A piece of an icon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stroke {
    Line(Ink, &'static [IconPoint]),
    /// A line back to its start.
    Closed(Ink, &'static [IconPoint]),
    Circle(Ink, IconPoint, f32),
    Dot(Ink, IconPoint, f32),
    /// From the first point to the second, where its head is.
    Arrow(Ink, IconPoint, IconPoint),
}

/// The icon of a command: its id and its strokes.
pub type Icon = (&'static str, &'static [Stroke]);

impl Stroke {
    /// Is all of it in the unit square?
    pub fn fits(&self) -> bool {
        let within =
            |(x, y): IconPoint, r: f32| [x, y].iter().all(|v| v - r >= 0.0 && v + r <= 1.0);
        match *self {
            Stroke::Line(_, all) | Stroke::Closed(_, all) => {
                all.len() > 1 && all.iter().all(|p| within(*p, 0.0))
            }
            Stroke::Circle(_, at, r) | Stroke::Dot(_, at, r) => r > 0.0 && within(at, r),
            Stroke::Arrow(_, from, to) => within(from, 0.0) && within(to, 0.0),
        }
    }
}
