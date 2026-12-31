// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the window Print Plate lays: a body of the part standing on its way
//! up, with its supports and its foot, in the sizes it is printed in.

use super::{kept_up, subject};
use crate::build::Shape;
use crate::command::Cx;
use crate::doc::{FeatureId, FeatureKind};
use crate::export::{mesh_of, Quality};
use crate::implicit::SupportRecipe;
use glam::DVec3;
use kangal_make::printing::plate::{
    brim, raft, resized, shadow, stand, stood, Item, Raft, Sizes, Stand, Tri3,
};

/// What is laid under a print so that it holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Foot {
    #[default]
    None,
    Brim,
    Raft,
}

impl Foot {
    pub const ALL: [Foot; 3] = [Foot::None, Foot::Brim, Foot::Raft];
}

/// How every piece is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Making {
    pub foot: Foot,
    pub layer: f64,
    pub brim: f64,
    pub raft_out: f64,
    pub raft_layers: usize,
    pub raft_gap: f64,
    pub sizes: Sizes,
}

/// A piece as it is printed, in the axes of the printer.
pub(super) struct Stood {
    pub part: Vec<Tri3>,
    pub supports: Vec<Tri3>,
    pub foot: Vec<Tri3>,
    pub stand: Option<Stand>,
    pub item: Item,
}

pub(super) struct Piece {
    pub body: FeatureId,
    pub name: String,
    pub shape: Shape,
    /// The supports made for it, and whether the body has changed since.
    pub supports: Option<(String, Shape, bool)>,
    pub up: DVec3,
    pub count: usize,
    /// `None`: it throws no shadow, or the sizes make no sense.
    pub made: Option<Stood>,
    seen: Option<(DVec3, Making)>,
}

/// The supports of the part whose grid is there: the shape and how it was made.
fn held<'a>(cx: &'a Cx, body: FeatureId) -> Option<(&'a Shape, &'a SupportRecipe)> {
    let recipe = |s: &'a Shape| match &cx.doc.feature(s.feature)?.kind {
        FeatureKind::Implicit(own) => own.support.as_ref().map(|r| (s, r)),
        _ => None,
    };
    // The last ones made for it.
    let mut all = cx.build.shapes.iter().rev().filter_map(recipe);
    all.find(|(_, r)| cx.build.home(r.body) == body)
}

/// The bodies that can be printed: all with triangles but supports, which go
/// with the body they hold.
pub(super) fn bodies(cx: &Cx) -> Vec<&Shape> {
    let is_support = |id| {
        let own = cx.doc.feature(id).map(|f| &f.kind);
        matches!(own, Some(FeatureKind::Implicit(i)) if i.support.is_some())
    };
    let all = cx.build.shapes.iter();
    all.filter(|s| !s.mesh.tris.is_empty() && !is_support(s.feature))
        .collect()
}

impl Piece {
    pub fn of(cx: &Cx, shape: &Shape) -> Piece {
        let body = shape.feature;
        let name = |id| {
            let own = cx.doc.feature(id);
            own.map_or_else(String::new, |f| f.name.clone())
        };
        let held = held(cx, body);
        let up = match held {
            Some((_, r)) => DVec3::from(r.up).normalize_or(DVec3::Z),
            None => kept_up::of(cx).unwrap_or(DVec3::Z),
        };
        Piece {
            body,
            name: name(body),
            shape: shape.clone(),
            supports: held.map(|(s, r)| {
                let old = subject::is_solid(cx, body) && !r.fits(&shape.solid);
                (name(s.feature), s.clone(), old)
            }),
            up,
            count: 1,
            made: None,
            seen: None,
        }
    }

    /// Is it made of the same shapes as `other`?
    pub fn same(&self, other: &Piece) -> bool {
        let supports = |p: &Piece| p.supports.as_ref().map(|s| s.1.clone());
        let held = match (supports(self), supports(other)) {
            (Some(a), Some(b)) => Shape::ptr_eq(&a, &b),
            (None, None) => true,
            _ => false,
        };
        self.body == other.body && Shape::ptr_eq(&self.shape, &other.shape) && held
    }

    pub fn stand_up(&mut self, making: &Making) {
        let now = (self.up, *making);
        if self.seen == Some(now) {
            return;
        }
        self.made = self.stood(making);
        self.seen = Some(now);
    }

    fn stood(&self, m: &Making) -> Option<Stood> {
        let fine = Quality::Normal.tolerance();
        let own: Vec<Tri3> = match self.shape.is_mesh() {
            true => self.shape.mesh.tris.iter().map(|t| t.p).collect(),
            false => {
                let mesh = mesh_of(&self.shape.solid, fine);
                mesh.tris.iter().map(|t| t.p).collect()
            }
        };
        let held = self.supports.iter().flat_map(|s| &s.1.mesh.tris);
        let held: Vec<Tri3> = held.map(|t| t.p).collect();
        // Both stand on the one plate.
        let mut part = stood(own.iter().chain(&held), self.up);
        let supports = part.split_off(own.len());
        // Holes and outlines are those of the part; supports only shrink.
        let mut part = resized(&part, &m.sizes)?;
        let shrunk = Sizes {
            inwards: 0.0,
            ..m.sizes
        };
        let mut supports = resized(&supports, &shrunk)?;
        let all = |part: &[Tri3], supports: &[Tri3]| [part, supports].concat();
        let mut whole = all(&part, &supports);
        let wide = match m.foot {
            Foot::None => 0.0,
            Foot::Brim => m.brim,
            Foot::Raft => m.raft_out,
        };
        let stand = stand(&whole, wide);
        let foot = match m.foot {
            Foot::None => None,
            Foot::Brim => brim(&whole, m.layer, m.brim, 0.0),
            Foot::Raft => {
                let own = Raft {
                    out: m.raft_out,
                    layers: m.raft_layers,
                    layer: m.layer,
                    gap: m.raft_gap,
                };
                let under = raft(&whole, &own);
                if under.is_some() {
                    let up = DVec3::Z * own.lift();
                    let corners = part.iter_mut().chain(&mut supports).flatten();
                    corners.for_each(|p| *p += up);
                    whole = all(&part, &supports);
                }
                under
            }
        }
        .unwrap_or_default();
        whole.extend(&foot);
        let item = Item {
            shadow: shadow(&whole, fine.linear)?,
            height: whole.iter().flatten().map(|p| p.z).fold(0.0, f64::max),
            volume: volume(&part) + volume(&supports) + volume(&foot),
            count: self.count,
        };
        Some(Stood {
            part,
            supports,
            foot,
            stand,
            item,
        })
    }
}

fn volume(tris: &[Tri3]) -> f64 {
    let six: f64 = tris.iter().map(|[a, b, c]| a.dot(b.cross(*c))).sum();
    six.abs() / 6.0
}

/// A way up as it is typed: an axis by its name, or three numbers.
pub(super) fn typed_up(text: &str) -> Option<DVec3> {
    let text = text.trim();
    let (sign, name) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    let axis = match name.to_ascii_uppercase().as_str() {
        "X" => Some(DVec3::X),
        "Y" => Some(DVec3::Y),
        "Z" => Some(DVec3::Z),
        _ => None,
    };
    if let Some(axis) = axis {
        return Some(sign * axis);
    }
    let apart = |c: char| c.is_whitespace() || ",;()".contains(c);
    let parts = text.split(apart).filter(|t| !t.is_empty());
    let all: Vec<f64> = parts.map(|t| t.parse().ok()).collect::<Option<_>>()?;
    let all: [f64; 3] = all.try_into().ok()?;
    DVec3::from(all).try_normalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_up_is_an_axis_or_three_numbers() {
        assert_eq!(typed_up("+Z"), Some(DVec3::Z));
        assert_eq!(typed_up(" -x "), Some(-DVec3::X));
        assert_eq!(typed_up("(0, 0, -2)"), Some(-DVec3::Z));
        // To the last figure or so: it is divided by its length.
        let slanted = typed_up("0 3 4").unwrap();
        assert!(slanted.abs_diff_eq(DVec3::new(0.0, 0.6, 0.8), 1e-15));
        for wrong in ["", "up", "0 0 0", "1 2", "1 2 3 4", "nan 0 1"] {
            assert_eq!(typed_up(wrong), None, "{wrong}");
        }
    }
}
