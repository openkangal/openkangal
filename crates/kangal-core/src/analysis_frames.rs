// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bars of the frames of an analysed part (docs/design/frame.md, "In the frame
//! study"): the study takes a bar from node to node, whatever is cut from its ends,
//! and joins the bars at the nodes. A bar that was drilled or cut since is an ordinary
//! body to it. Those of a product are not known here.

use crate::build::{Form, Shape, ShapeData};
use crate::doc::{FeatureId, FeatureKind};
use crate::frame::{every, own_key, plain};
use crate::session::Session;
use glam::DVec3;
use kangal_kernel::tess::tessellate;
use serde::{Deserialize, Serialize};

/// Two bars that meet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameJoint {
    pub at: DVec3,
    /// The bodies the bars are shown under.
    pub bars: [FeatureId; 2],
    /// Do they end there, or pass?
    pub ends: [bool; 2],
}

/// A frame of a part.
#[derive(Clone, Debug)]
pub struct FrameNow {
    /// Its name in the tree.
    pub name: String,
    /// The bars from node to node without any cut, each under its body.
    pub bars: Vec<Shape>,
    pub joints: Vec<FrameJoint>,
}

impl FrameNow {
    /// Of the part session `s` holds.
    pub(crate) fn of(s: &Session) -> Vec<FrameNow> {
        let (doc, build) = (&s.cx.doc, &s.cx.build);
        let body_of = |f: FeatureId| build.body(build.home(f));
        let mut out = Vec::new();
        for f in &doc.state.features {
            let FeatureKind::Frame(data) = &f.kind else {
                continue;
            };
            let input = build.input(doc, Some(f.id));
            let made = every(doc, build, data, Some(f.id), input.as_deref(), &body_of);
            let Ok(made) = made else {
                continue;
            };
            let own = own_key(data, &made.found);
            let pieces = doc.pieces_of(f.id);
            let maker = |key: &[u32]| {
                if own.as_deref() == Some(key) {
                    return Some(f.id);
                }
                let is = |id: &&FeatureId| {
                    let kind = doc.feature(**id).map(|p| &p.kind);
                    matches!(kind, Some(FeatureKind::Piece(p)) if p.behind == key)
                };
                pieces.iter().find(is).copied()
            };
            // The body of each bar, when it holds nothing but the bar.
            let bare = |key: &[u32]| {
                let maker = maker(key)?;
                let body = doc.body_of(maker)?;
                let shown = build.shapes.iter().any(|x| x.feature == body);
                // Sketches and planes beside the bar do not change it: the first
                // bar is made in the body its lines were drawn in.
                let cuts = |id: &FeatureId| {
                    let kind = doc.feature(*id).map(|f| &f.kind);
                    kind.is_some_and(FeatureKind::is_solid_feature)
                };
                let mut solid = doc.members(body).into_iter().filter(cuts);
                let alone = solid.next() == Some(maker) && solid.next().is_none();
                (shown && alone).then_some(body)
            };
            let layout = &made.layout;
            let bodies: Vec<Option<FeatureId>> = layout.bars.iter().map(|b| bare(&b.key)).collect();
            let bars = layout.bars.iter().zip(&bodies).filter_map(|(bar, body)| {
                let made = plain(bar).ok()?;
                let form = Form::new(tessellate(&made.solid), &made.solid.vertices);
                Some(Shape::new(ShapeData {
                    feature: (*body)?,
                    index: form.index(),
                    mesh: form.mesh(),
                    solid: made.solid,
                    faces: made.faces,
                    merged: Vec::new(),
                    lone: Vec::new(),
                    moved: None,
                    from: None,
                }))
            });
            let mut joints = Vec::new();
            for (n, at) in layout.nodes.iter().enumerate() {
                // One of them has all others joined to it.
                let ending = layout.ending(n).into_iter().map(|h| (h.0, true));
                let passing = layout.passing[n].iter().map(|b| (*b, false));
                let known = passing.chain(ending);
                let mut here = known.filter_map(|(b, ends)| Some((bodies[b]?, ends)));
                let Some(first) = here.next() else {
                    continue;
                };
                joints.extend(here.map(|other| FrameJoint {
                    at: *at,
                    bars: [first.0, other.0],
                    ends: [first.1, other.1],
                }));
            }
            out.push(FrameNow {
                name: f.name.clone(),
                bars: bars.collect(),
                joints,
            });
        }
        out
    }
}
