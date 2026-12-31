// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of a document stands in a view and where (docs/design/
//! drawing-parts.md): a product as one of its named views keeps it, the parts
//! its rules leave out, the ribs a section does not hatch, and parts shown in
//! a second place besides.

use crate::drawing::{CachedEdge, CachedMove, ViewCache, ViewKind};
use crate::drawing_dim::nearest;
use crate::drawing_source::{bounds_of, Resolved};
use crate::drawing_view_look::{Parts, ViewLook};
use crate::view_rules::{show_of, EdgePen, PartShow};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::draw2d::{prim_points, ClipRegion};
use kangal_kernel::hlr::{self, HlrError, HlrOptions, Rib, ThreadCylinder, ViewFrame};
use kangal_kernel::transform::Transform;
use std::borrow::Cow;

/// The places of the components of a product in a named view that keeps them.
#[derive(Clone, Debug)]
pub struct KeptScene {
    pub name: String,
    /// For every solid of the document how it is moved from where it is now.
    pub moves: Vec<Transform>,
    /// Is it hidden there?
    pub hidden: Vec<bool>,
    /// Changes when the scene does.
    pub print: String,
}

/// A rib, web or stiffener as its feature made it.
#[derive(Clone, Debug)]
pub struct RibPlate {
    pub tool: Solid,
    /// Across its thickness, unit.
    pub across: DVec3,
}

/// Along its flat side, within 20 degrees, a rib is not hatched.
const ALONG: f64 = 0.94;

/// Edges of the second place are numbered as those of this cut.
pub const SECOND_PLACE: usize = 31;

impl Resolved {
    pub fn scene(&self, name: &str) -> Option<&KeptScene> {
        self.scenes.iter().find(|s| s.name == name)
    }

    /// Are the scenes `look` names there?
    pub fn has_scenes(&self, look: &ViewLook) -> bool {
        let named = look.scene.iter().chain(&look.second);
        named.into_iter().all(|n| self.scene(n).is_some())
    }

    /// The fingerprint of what a view with `look` shows of it: a scene that
    /// changed makes the view out of date.
    pub fn print_for(&self, look: &ViewLook) -> String {
        let mut out = self.fingerprint.clone();
        for name in look.scene.iter().chain(&look.second) {
            out.push('+');
            out.push_str(self.scene(name).map_or("-", |s| &s.print));
        }
        out
    }
}

/// The solids a view shows.
pub(crate) struct Cast<'a> {
    pub solids: Vec<Cow<'a, Solid>>,
    /// The number in the document of each.
    pub kept: Vec<usize>,
    /// The part each belongs to, and the ribs among them.
    pub parts: Parts,
    pub threads: Cow<'a, [ThreadCylinder]>,
}

fn is_still(t: &Transform) -> bool {
    *t == Transform::identity()
}

fn placed<'a>(s: &'a Solid, scene: Option<&KeptScene>, i: usize) -> Cow<'a, Solid> {
    let t = scene.and_then(|s| s.moves.get(i)).filter(|t| !is_still(t));
    t.map_or(Cow::Borrowed(s), |t| Cow::Owned(s.transformed(t)))
}

fn is_hidden(scene: Option<&KeptScene>, i: usize) -> bool {
    scene.is_some_and(|s| s.hidden.get(i) == Some(&true))
}

/// How the scene of `look` moves each solid of `r`, seen in `frame`; empty:
/// they all stand to each other as they do now.
pub(crate) fn moves(r: &Resolved, look: &ViewLook, frame: &ViewFrame) -> Vec<CachedMove> {
    let Some(scene) = look.scene.as_deref().and_then(|n| r.scene(n)) else {
        return Vec::new();
    };
    let mut turns = vec![Transform::identity().rot];
    let mut out: Vec<CachedMove> = Vec::new();
    for t in &scene.moves {
        let same = turns.iter().position(|q| q.abs_diff_eq(t.rot, 1e-9));
        let turned = same.unwrap_or_else(|| {
            turns.push(t.rot);
            turns.len() - 1
        });
        let shift = frame.to_plane(t.translation) - frame.to_plane(DVec3::ZERO);
        out.push(CachedMove {
            shift: shift.to_array(),
            turned,
        });
    }
    let alike = |m: &CachedMove| {
        let by = DVec2::from_array(m.shift).distance(DVec2::from_array(out[0].shift));
        m.turned == out[0].turned && by < 1e-6
    };
    match out.iter().all(alike) {
        true => Vec::new(),
        false => out,
    }
}

/// How solid `i` is drawn.
fn show(parts: &Parts, look: &ViewLook, i: usize) -> PartShow {
    let name = parts.rows.get(i).and_then(|r| parts.names.get(*r));
    name.map_or(PartShow::Whole, |n| show_of(&look.parts, n))
}

impl<'a> Cast<'a> {
    pub fn of(r: &'a Resolved, look: &ViewLook) -> Cast<'a> {
        let scene = look.scene.as_deref().and_then(|n| r.scene(n));
        let all = Parts::of(r);
        let kept: Vec<usize> = (0..r.solids.len())
            .filter(|i| !is_hidden(scene, *i) && show(&all, look, *i) != PartShow::Off)
            .collect();
        let mut parts = Parts {
            rows: kept.iter().map(|i| all.rows[*i]).collect(),
            names: all.names,
            ribs: Vec::new(),
        };
        if look.ribs_whole {
            parts.ribs = ribs(r, scene, &kept);
        }
        // Which solid a thread is of is not known: it cannot go along.
        let moved = scene.is_some_and(|s| s.moves.iter().any(|t| !is_still(t)));
        Cast {
            solids: (kept.iter())
                .map(|i| placed(&r.solids[*i], scene, *i))
                .collect(),
            kept,
            parts,
            threads: match moved {
                true => Cow::Owned(Vec::new()),
                false => Cow::Borrowed(&r.threads[..]),
            },
        }
    }

    /// Names the solids of `cache` as the document does, and gives the edges
    /// the lines of their parts.
    pub fn name(&self, cache: &mut ViewCache, look: &ViewLook) {
        for e in &mut cache.edges {
            let Some([solid, _]) = &mut e.source else {
                continue;
            };
            e.pen = show(&self.parts, look, *solid).pen();
            *solid = self.kept.get(*solid).copied().unwrap_or(*solid);
        }
    }

    /// An error of the kernel with the document's number of the solid.
    pub fn named(&self, e: HlrError) -> HlrError {
        let of = |i: usize| self.kept.get(i).copied().unwrap_or(i);
        match e {
            HlrError::Face(s, f) => HlrError::Face(of(s), f),
            HlrError::Cut(s) => HlrError::Cut(of(s)),
            other => other,
        }
    }
}

/// The ribs of the solids `kept`, where they are in `scene`.
fn ribs(r: &Resolved, scene: Option<&KeptScene>, kept: &[usize]) -> Vec<(Rib, DVec3)> {
    let boxes: Vec<_> = (kept.iter())
        .map(|i| bounds_of(std::slice::from_ref(&r.solids[*i])))
        .collect();
    let mut out = Vec::new();
    for rib in r.ribs.iter() {
        let Some((lo, hi)) = bounds_of(std::slice::from_ref(&rib.tool)) else {
            continue;
        };
        for (of, b) in boxes.iter().enumerate() {
            let over = |(a, b): &(DVec3, DVec3)| a.cmplt(hi).all() && b.cmpgt(lo).all();
            if !b.as_ref().is_some_and(over) {
                continue;
            }
            let t = scene.and_then(|s| s.moves.get(kept[of]));
            let across = t.map_or(rib.across, |t| t.rot * rib.across);
            let tool = placed(&rib.tool, scene, kept[of]).into_owned();
            out.push((Rib { of, tool }, across));
        }
    }
    out
}

impl Parts {
    /// The ribs a plane that looks along `look` runs along.
    pub(crate) fn ribs_along(&self, look: DVec3) -> Vec<Rib> {
        let along = |r: &&(Rib, DVec3)| r.1.dot(look).abs() > ALONG;
        let ribs = self.ribs.iter().filter(along);
        ribs.map(|(rib, _)| rib.clone()).collect()
    }
}

/// The edges of the parts of `r` that stand elsewhere in the second scene of
/// `look`, there, without those that lie on `edges`. Nothing hides them.
pub(crate) fn second_place(
    r: &Resolved,
    look: &ViewLook,
    kind: &ViewKind,
    frame: &ViewFrame,
    edges: &[CachedEdge],
) -> Result<Vec<CachedEdge>, HlrError> {
    let second = look.second.as_deref().and_then(|n| r.scene(n));
    let Some(second) = second.filter(|_| !matches!(kind, ViewKind::Section { .. })) else {
        return Ok(Vec::new());
    };
    let first = look.scene.as_deref().and_then(|n| r.scene(n));
    let still = Transform::identity();
    let parts = Parts::of(r);
    let goes = |i: &usize| {
        let of = |s: Option<&KeptScene>| s.and_then(|s| s.moves.get(*i)).copied().unwrap_or(still);
        let (a, b) = (of(first), of(Some(second)));
        let apart =
            (a.translation - b.translation).length() > 1e-6 || !a.rot.abs_diff_eq(b.rot, 1e-9);
        apart && !is_hidden(Some(second), *i) && show(&parts, look, *i) != PartShow::Off
    };
    let moving: Vec<usize> = (0..r.solids.len()).filter(goes).collect();
    let solids: Vec<Solid> = (moving.iter())
        .map(|i| placed(&r.solids[*i], Some(second), *i).into_owned())
        .collect();
    let refs: Vec<&Solid> = solids.iter().collect();
    let region = kind.detail().map(|(_, _, region)| region);
    let mut out = Vec::new();
    for mut e in hlr::project(&refs, frame, &HlrOptions::default())? {
        let outside = |r: &ClipRegion| e.prim.clipped(r, true).is_empty();
        if !e.visible || region.as_ref().is_some_and(outside) {
            continue;
        }
        let points = prim_points(&e.prim);
        let on = |p: &glam::DVec2| {
            let drawn = edges.iter().filter(|o| o.visible);
            drawn.into_iter().any(|o| nearest(&o.prim, *p).0 < 1e-6)
        };
        let middle = (points.windows(2)).map(|w| (w[0] + w[1]) / 2.0);
        if points.iter().all(on) && middle.collect::<Vec<_>>().iter().all(on) {
            continue;
        }
        let of = |(s, n): (usize, usize)| (moving[s], hlr::cut_source(SECOND_PLACE, n));
        e.source = e.source.map(of);
        out.extend(CachedEdge::of(&e).map(|e| CachedEdge {
            pen: EdgePen::Phantom,
            ..e
        }));
    }
    Ok(out)
}
