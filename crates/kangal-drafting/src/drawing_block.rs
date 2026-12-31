// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stored 2D strokes of a drawing (docs/design/drafting.md): the form in
//! which the drawing file keeps any `draw2d::Stroke` it does not compute
//! itself, and the 2D blocks Insert DXF puts on a sheet.
//!
//! A block is a DXF drawing read once (`export::dxf_import::read`) and kept
//! in the drawing: the file it came from is not needed again. Its strokes
//! are in its own millimetres, with the lower left corner of their box at
//! the origin; `position` puts that corner on the sheet and `scale`
//! enlarges them.

use crate::drawing::ItemId;
use glam::DVec2;
use kangal_kernel::draw2d::{Anchor, LineType, Pen, Prim, Stroke};
use serde::{Deserialize, Serialize};

/// An ISO 128 line type as stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredLine {
    #[default]
    Continuous,
    Dashed,
    Chain,
    Phantom,
}

/// A pen as stored.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoredPen {
    #[serde(default, skip_serializing_if = "is_continuous")]
    pub line: StoredLine,
    /// Line width on paper, mm.
    pub width: f64,
    /// sRGB; black when absent.
    #[serde(default, skip_serializing_if = "is_black")]
    pub color: [u8; 3],
}

fn is_continuous(l: &StoredLine) -> bool {
    *l == StoredLine::Continuous
}

fn is_black(c: &[u8; 3]) -> bool {
    *c == [0, 0, 0]
}

impl StoredPen {
    pub fn of(p: &Pen) -> StoredPen {
        StoredPen {
            line: match p.line {
                LineType::Continuous | LineType::Mark => StoredLine::Continuous,
                LineType::Dashed => StoredLine::Dashed,
                LineType::Chain => StoredLine::Chain,
                LineType::Phantom => StoredLine::Phantom,
            },
            width: p.width,
            color: p.color,
        }
    }

    pub fn pen(&self) -> Pen {
        Pen {
            line: match self.line {
                StoredLine::Continuous => LineType::Continuous,
                StoredLine::Dashed => LineType::Dashed,
                StoredLine::Chain => LineType::Chain,
                StoredLine::Phantom => LineType::Phantom,
            },
            width: self.width,
            color: self.color,
        }
    }
}

/// Text anchoring as stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredAnchor {
    #[default]
    BottomLeft,
    BottomCenter,
    Center,
    TopLeft,
}

fn is_bottom_left(a: &StoredAnchor) -> bool {
    *a == StoredAnchor::BottomLeft
}

/// A 2D primitive as stored (`draw2d::Prim`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum StoredPrim {
    Line {
        a: [f64; 2],
        b: [f64; 2],
    },
    Arc {
        center: [f64; 2],
        radius: f64,
        start: f64,
        end: f64,
    },
    Circle {
        center: [f64; 2],
        radius: f64,
    },
    Polyline {
        points: Vec<[f64; 2]>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        closed: bool,
    },
    Text {
        at: [f64; 2],
        height: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        angle: f64,
        #[serde(default, skip_serializing_if = "is_bottom_left")]
        anchor: StoredAnchor,
        text: String,
    },
    Area {
        loops: Vec<Vec<[f64; 2]>>,
        /// Hatch angle (radians) and spacing (mm); absent for a solid fill.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pattern: Option<[f64; 2]>,
    },
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl StoredPrim {
    pub fn of(p: &Prim) -> StoredPrim {
        let a = |v: DVec2| v.to_array();
        match p {
            Prim::Line { a: p0, b } => StoredPrim::Line {
                a: a(*p0),
                b: a(*b),
            },
            Prim::Arc {
                center,
                radius,
                start,
                end,
            } => StoredPrim::Arc {
                center: a(*center),
                radius: *radius,
                start: *start,
                end: *end,
            },
            Prim::Circle { center, radius } => StoredPrim::Circle {
                center: a(*center),
                radius: *radius,
            },
            Prim::Polyline { points, closed } => StoredPrim::Polyline {
                points: points.iter().map(|v| a(*v)).collect(),
                closed: *closed,
            },
            Prim::Text {
                at,
                height,
                angle,
                anchor,
                text,
            } => StoredPrim::Text {
                at: a(*at),
                height: *height,
                angle: *angle,
                anchor: match anchor {
                    Anchor::BottomLeft => StoredAnchor::BottomLeft,
                    Anchor::BottomCenter => StoredAnchor::BottomCenter,
                    Anchor::Center => StoredAnchor::Center,
                    Anchor::TopLeft => StoredAnchor::TopLeft,
                },
                text: text.clone(),
            },
            Prim::Area { loops, pattern } => StoredPrim::Area {
                loops: loops
                    .iter()
                    .map(|l| l.iter().map(|v| a(*v)).collect())
                    .collect(),
                pattern: pattern.map(|(angle, step)| [angle, step]),
            },
        }
    }

    pub fn prim(&self) -> Prim {
        let v = |p: [f64; 2]| DVec2::from_array(p);
        match self {
            StoredPrim::Line { a, b } => Prim::Line { a: v(*a), b: v(*b) },
            StoredPrim::Arc {
                center,
                radius,
                start,
                end,
            } => Prim::Arc {
                center: v(*center),
                radius: *radius,
                start: *start,
                end: *end,
            },
            StoredPrim::Circle { center, radius } => Prim::Circle {
                center: v(*center),
                radius: *radius,
            },
            StoredPrim::Polyline { points, closed } => Prim::Polyline {
                points: points.iter().map(|p| v(*p)).collect(),
                closed: *closed,
            },
            StoredPrim::Text {
                at,
                height,
                angle,
                anchor,
                text,
            } => Prim::Text {
                at: v(*at),
                height: *height,
                angle: *angle,
                anchor: match anchor {
                    StoredAnchor::BottomLeft => Anchor::BottomLeft,
                    StoredAnchor::BottomCenter => Anchor::BottomCenter,
                    StoredAnchor::Center => Anchor::Center,
                    StoredAnchor::TopLeft => Anchor::TopLeft,
                },
                text: text.clone(),
            },
            StoredPrim::Area { loops, pattern } => Prim::Area {
                loops: loops
                    .iter()
                    .map(|l| l.iter().map(|p| v(*p)).collect())
                    .collect(),
                pattern: pattern.map(|[angle, step]| (angle, step)),
            },
        }
    }
}

/// A stroke as stored.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoredStroke {
    pub prim: StoredPrim,
    pub pen: StoredPen,
}

impl StoredStroke {
    pub fn of(s: &Stroke) -> StoredStroke {
        StoredStroke {
            prim: StoredPrim::of(&s.prim),
            pen: StoredPen::of(&s.pen),
        }
    }

    pub fn stroke(&self) -> Stroke {
        Stroke {
            prim: self.prim.prim(),
            pen: self.pen.pen(),
        }
    }
}

fn one() -> f64 {
    1.0
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

/// A 2D block on a sheet: a DXF drawing inserted (Insert DXF).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub id: ItemId,
    /// The file name it was read from, without folders (`logo.dxf`).
    pub name: String,
    /// Where the lower left corner of its box is on the sheet, mm.
    pub position: [f64; 2],
    /// Paper mm per block mm, greater than 0.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f64,
    /// The size of its box, block mm.
    pub size: [f64; 2],
    pub strokes: Vec<StoredStroke>,
}

impl Block {
    /// The block of a DXF drawing read from file `name`, its lower left
    /// corner at `position`.
    pub fn of_dxf(
        id: ItemId,
        name: &str,
        dxf: &kangal_exchange::export::dxf_import::DxfDrawing,
        position: DVec2,
    ) -> Block {
        let name = name.rsplit(['/', '\\']).next().unwrap_or(name).to_owned();
        let strokes = dxf
            .strokes
            .iter()
            .map(|s| StoredStroke {
                prim: StoredPrim::of(&s.prim.placed(1.0, -dxf.min)),
                pen: StoredPen::of(&s.pen),
            })
            .collect();
        Block {
            id,
            name,
            position: position.to_array(),
            scale: 1.0,
            size: (dxf.max - dxf.min).max(DVec2::ZERO).to_array(),
            strokes,
        }
    }

    pub fn position(&self) -> DVec2 {
        DVec2::from_array(self.position)
    }

    /// Its strokes placed on the sheet.
    pub fn sheet_strokes(&self) -> impl Iterator<Item = Stroke> + '_ {
        let (s, t) = (self.scale, self.position());
        self.strokes.iter().map(move |st| Stroke {
            prim: st.prim.prim().placed(s, t),
            pen: st.pen.pen(),
        })
    }

    /// Its box on the sheet: lower left and upper right corners.
    pub fn rect(&self) -> (DVec2, DVec2) {
        let lo = self.position();
        (lo, lo + DVec2::from_array(self.size) * self.scale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_primitive_is_stored_and_read_back() {
        let prims = [
            Prim::Line {
                a: DVec2::ZERO,
                b: DVec2::X,
            },
            Prim::Arc {
                center: DVec2::ONE,
                radius: 2.0,
                start: 0.5,
                end: 2.0,
            },
            Prim::Text {
                at: DVec2::Y,
                height: 3.5,
                angle: 0.25,
                anchor: Anchor::Center,
                text: "A".into(),
            },
            Prim::Area {
                loops: vec![vec![DVec2::ZERO, DVec2::X, DVec2::Y]],
                pattern: Some((0.7, 2.5)),
            },
        ];
        for p in prims {
            let s = Stroke {
                prim: p,
                pen: Pen {
                    line: LineType::Chain,
                    width: 0.25,
                    color: [10, 20, 30],
                },
            };
            let stored = StoredStroke::of(&s);
            let text = serde_json::to_string(&stored).unwrap();
            let back: StoredStroke = serde_json::from_str(&text).unwrap();
            assert_eq!(back.stroke(), s);
        }
    }
}
