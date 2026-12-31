// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values of one study less those of another, whatever the two meshes are
//! (docs/design/looking-inside.md): node by node where the mesh is the same,
//! else the other study is read between its nodes.

use super::{values_of, Solved};
use crate::analysis::Picture;
use crate::analysis_fields::Skin;
use glam::DVec3;
use kangal_post::Overlay;

/// The values of the other study, ready to be read at any place.
pub(super) struct Theirs {
    values: Vec<f64>,
    overlay: Option<Overlay>,
}

/// Nodes nearer than this, mm, are the same.
const SAME: f64 = 1e-6;

impl Theirs {
    /// `None` when there are too few nodes to read between.
    pub(super) fn new(own: &Skin, other: &Solved, values: Vec<f64>) -> Option<Theirs> {
        let skin = &other.fields.skin;
        if values.len() != skin.nodes.len() {
            return None;
        }
        let mut pairs = own.nodes.iter().zip(&skin.nodes);
        let same = own.nodes.len() == skin.nodes.len()
            && pairs.all(|(a, b)| a.distance_squared(*b) < SAME * SAME);
        let overlay = match same {
            true => None,
            false => Some(Overlay::new(&skin.nodes)?),
        };
        Some(Theirs { values, overlay })
    }

    pub(super) fn is_same_mesh(&self) -> bool {
        self.overlay.is_none()
    }

    /// Takes them from `own`, a value for each place in `at`; not a number
    /// outside the other body. `at` are the nodes when the mesh is the same.
    pub(super) fn take_from(&self, own: &mut [f64], at: &[DVec3]) {
        for (i, (v, p)) in own.iter_mut().zip(at).enumerate() {
            let theirs = match &self.overlay {
                None => self.values.get(i).copied(),
                Some(o) => o.read(*p, &self.values),
            };
            *v -= theirs.unwrap_or(f64::NAN);
        }
    }
}

/// How far two results are from each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Apart {
    /// The largest difference, with its sign, and where it is.
    pub(crate) largest: f64,
    pub(crate) at: DVec3,
    /// The root of the mean square.
    pub(crate) rms: f64,
    /// The largest one over the span of the values of this study.
    pub(crate) share: Option<f64>,
    /// So many nodes lie outside the other body or have no value.
    pub(crate) without: usize,
    pub(crate) other_mesh: bool,
}

/// The difference `picture` shows, over all nodes; `None` where nothing can be
/// compared, as in the room of a flow.
pub(crate) fn apart(solved: &Solved, picture: &Picture, other: &Solved) -> Option<Apart> {
    let held = picture.against?;
    let mut theirs = picture.clone();
    (theirs.step, theirs.against) = (held.step, None);
    // Of the nodes alone, without cuts and limits.
    theirs.each_element = false;
    let mut mine = theirs.clone();
    mine.step = picture.step;
    let own = values_of(solved, &mine)?.on_nodes;
    let skin = &solved.fields.skin;
    let theirs = Theirs::new(skin, other, values_of(other, &theirs)?.on_nodes)?;
    let mut off = own.clone();
    theirs.take_from(&mut off, &skin.nodes);
    let known = || off.iter().zip(&skin.nodes).filter(|(v, _)| v.is_finite());
    let (largest, at) = known().max_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))?;
    let count = known().count();
    let squares: f64 = known().map(|(v, _)| v * v).sum();
    let real = own.iter().copied().filter(|v| v.is_finite());
    let [lo, hi] = real.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], v| {
        [lo.min(v), hi.max(v)]
    });
    Some(Apart {
        largest: *largest,
        at: *at,
        rms: (squares / count as f64).sqrt(),
        share: (hi > lo).then(|| largest.abs() / (hi - lo)),
        without: off.len() - count,
        other_mesh: !theirs.is_same_mesh(),
    })
}
