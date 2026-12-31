// SPDX-License-Identifier: AGPL-3.0-or-later
//! Frame (docs/design/frame.md): bars of one profile along picked lines, all at
//! once, cut where they meet, each in a body of its own
//! (docs/adr/0013-several-bodies.md).
//!
//! `lines.rs` makes nodes and bars of the lines, `section.rs` has the profile and
//! how it stands on its line, `corner.rs` says where each bar ends, `plates.rs`
//! what is welded to ends and corners, `make.rs` makes the solids, `saw.rs` reads
//! the list for the saw.

mod corner;
mod lines;
mod make;
mod plates;
pub mod saw;
mod section;
#[cfg(test)]
mod tests;

pub use lines::{layout, Bar, Layout};
pub use make::{every, own_key, plain, tool, Made};
pub use section::Cut;

use crate::doc::{is_default, FeatureId, Reference};
use crate::standard_part::library::Choice;
use serde::{Deserialize, Serialize};

/// A frame has no more bars than this.
pub const MOST: usize = 400;

/// What the bars run along: a straight line, or all straight lines of a sketch or
/// of a curve in space.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameLine {
    /// Its number in this frame, from 1, kept while others come and go.
    pub id: u32,
    pub of: Reference,
}

/// Where the profile comes from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Profile {
    /// A profile of the library, without its length.
    Library(Choice),
    /// The closed outline of a sketch.
    Drawn(FeatureId),
}

/// Which point of the section lies on the line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OnLine {
    /// The centre of mass.
    Mass,
    /// The middle of its box.
    #[default]
    Middle,
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl OnLine {
    pub const ALL: [OnLine; 10] = [
        OnLine::Middle,
        OnLine::Mass,
        OnLine::Top,
        OnLine::Bottom,
        OnLine::Left,
        OnLine::Right,
        OnLine::TopLeft,
        OnLine::TopRight,
        OnLine::BottomLeft,
        OnLine::BottomRight,
    ];
    /// The text keys of their names.
    pub const KEYS: &'static [&'static str] = &[
        "frame_at_middle",
        "frame_at_mass",
        "frame_at_top",
        "frame_at_bottom",
        "frame_at_left",
        "frame_at_right",
        "frame_at_top_left",
        "frame_at_top_right",
        "frame_at_bottom_left",
        "frame_at_bottom_right",
    ];
}

/// The profile and how it stands on its line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub profile: Profile,
    #[serde(default, skip_serializing_if = "is_default")]
    pub at: OnLine,
    /// That point lies beside the line by so much, along the width and the
    /// height of the section, mm.
    #[serde(default, skip_serializing_if = "is_default")]
    pub offset: [f64; 2],
    /// Turned about the line, rad.
    #[serde(default, skip_serializing_if = "is_default")]
    pub turn: f64,
    /// Left and right of the section changed over.
    #[serde(default, skip_serializing_if = "is_default")]
    pub mirrored: bool,
}

impl Section {
    pub fn new(profile: Profile) -> Section {
        Section {
            profile,
            at: OnLine::Middle,
            offset: [0.0; 2],
            turn: 0.0,
            mirrored: false,
        }
    }
}

/// A bar with a section of its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnSection {
    /// The key of the bar.
    pub bar: Vec<u32>,
    pub section: Section,
}

/// How bars end where they meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CornerKind {
    /// Each is cut half way to the others.
    Mitre,
    /// The first runs to the far side of the others, each other one ends on
    /// those before it.
    InTurn,
}

/// A corner that is not made by the rule of the frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Corner {
    /// It is where this bar begins, or ends with `end`.
    pub bar: Vec<u32>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub end: bool,
    pub kind: CornerKind,
    /// The bars that go before the others, the first one first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<Vec<u32>>,
}

/// A plate of the frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plate {
    /// Its number in this frame, from 1; its key is 0 and this.
    pub id: u32,
    /// It is where this bar begins, or ends with `end`.
    pub bar: Vec<u32>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub end: bool,
    pub kind: PlateKind,
    pub thickness: f64,
}

impl Plate {
    pub fn key(&self) -> Vec<u32> {
        vec![0, self.id]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PlateKind {
    /// The outline of the bar, on its end; the bar gets shorter by it.
    Cap,
    /// Inside a closed profile, flush with its end, with so much room to the wall.
    Inside { room: f64 },
    /// A rectangle that stands out over the box of the section by `border`, with
    /// four holes at its corners (diameter 0: none), so far from its edges.
    Foot { border: f64, hole: f64, edge: f64 },
    /// A triangle in the corner between the bar and `other`, so long along each, its
    /// inner corner cut off by `clear`.
    Gusset {
        other: Vec<u32>,
        legs: [f64; 2],
        clear: f64,
    },
}

/// The bars of a frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub lines: Vec<FrameLine>,
    pub section: Section,
    /// The bars whose section is another.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<OwnSection>,
    /// The height of every section points along this; none: up (Z), of upright
    /// bars along X.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up: Option<Reference>,
    /// Where two bars meet.
    pub two: CornerKind,
    /// Where three or more do.
    pub more: CornerKind,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corners: Vec<Corner>,
    /// Between the bars, for the weld, mm.
    #[serde(default, skip_serializing_if = "is_default")]
    pub gap: f64,
    /// Bars are cut flat, also where they end on something round.
    #[serde(default, skip_serializing_if = "is_default")]
    pub flat: bool,
    /// Lines that follow each other straight are a bar each, not one together.
    #[serde(default, skip_serializing_if = "is_default")]
    pub parted: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plates: Vec<Plate>,
    /// The bar the body of this feature keeps.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<u32>,
    /// The bars and plates that were given a body, also of those whose body was
    /// deleted since.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<Vec<u32>>,
}

impl Frame {
    pub fn new(section: Section) -> Frame {
        Frame {
            lines: Vec::new(),
            section,
            others: Vec::new(),
            up: None,
            two: CornerKind::Mitre,
            more: CornerKind::InTurn,
            corners: Vec::new(),
            gap: 0.0,
            flat: false,
            parted: false,
            plates: Vec::new(),
            own: Vec::new(),
            bodies: Vec::new(),
        }
    }

    /// The section of the bar `key`.
    pub fn section_of(&self, key: &[u32]) -> &Section {
        let own = self.others.iter().find(|o| o.bar == key);
        own.map_or(&self.section, |o| &o.section)
    }

    /// Every section it has.
    fn sections(&self) -> impl Iterator<Item = &Section> {
        std::iter::once(&self.section).chain(self.others.iter().map(|o| &o.section))
    }

    /// The features it is made of.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let picked = self.lines.iter().map(|l| &l.of).chain(&self.up);
        let drawn = self.sections().filter_map(|s| match s.profile {
            Profile::Drawn(sketch) => Some(sketch),
            Profile::Library(_) => None,
        });
        picked.flat_map(|r| r.features()).chain(drawn)
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.lines.iter_mut().map(|l| &mut l.of).chain(&mut self.up)
    }

    pub fn sketches_mut(&mut self) -> impl Iterator<Item = &mut FeatureId> {
        let all = std::iter::once(&mut self.section)
            .chain(self.others.iter_mut().map(|o| &mut o.section));
        all.filter_map(|s| match &mut s.profile {
            Profile::Drawn(sketch) => Some(sketch),
            Profile::Library(_) => None,
        })
    }
}
