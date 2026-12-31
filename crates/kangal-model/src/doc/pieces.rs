// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies a Split or a Frame makes beside its own (docs/adr/0013-several-bodies.md):
//! given at OK of its dialog, never by an update.

use super::{Document, FeatureId, FeatureKind};
use crate::cutting::Split;
use crate::material::Target;
use crate::pieces::Piece;

impl Document {
    fn split_data(&self, split: FeatureId) -> Option<&Split> {
        match &self.feature(split)?.kind {
            FeatureKind::Split(data) => Some(data),
            _ => None,
        }
    }

    /// The Piece features of `split` (or a Frame), in list order.
    pub fn pieces_of(&self, split: FeatureId) -> Vec<FeatureId> {
        let of = |kind: &FeatureKind| matches!(kind, FeatureKind::Piece(p) if p.of == split);
        let all = self.state.features.iter().filter(|f| of(&f.kind));
        all.map(|f| f.id).collect()
    }

    /// Brings the bodies of `split` up to its data, which was `before` until
    /// now (`None`: it is new) and leaves the pieces `found`: every piece
    /// without a body gets one; a cutting element taken out is taken out of the
    /// keys; the piece the own body gave up goes to the body whose piece it
    /// took. Within the undo step of the caller.
    pub fn settle_pieces(&mut self, split: FeatureId, before: Option<&Split>, found: &[Vec<u32>]) {
        let Some(data) = self.split_data(split) else {
            return;
        };
        let (own, all, tools) = (data.own_key(), data.all, data.tool_ids());
        let mut known = data.bodies.clone();
        let mut given_up = before.map_or_else(|| own.clone(), Split::own_key);
        given_up.retain(|t| tools.contains(t));
        let now = |key: &mut Vec<u32>| {
            key.retain(|t| tools.contains(t));
            if *key == own {
                key.clone_from(&given_up);
            }
        };
        known.iter_mut().for_each(now);
        known.retain(|key| *key != own);
        let mut seen: Vec<Vec<u32>> = Vec::new();
        known.retain(|key| {
            let first = !seen.contains(key);
            seen.push(key.clone());
            first
        });
        for id in self.pieces_of(split) {
            if let Some(FeatureKind::Piece(p)) = self.feature_mut(id).map(|f| &mut f.kind) {
                now(&mut p.behind);
            }
        }
        // Without an element two pieces are one: the first body has it.
        let mut had = vec![own.clone()];
        for id in self.pieces_of(split) {
            let Some(FeatureKind::Piece(p)) = self.feature(id).map(|f| &f.kind) else {
                continue;
            };
            if had.contains(&p.behind) {
                self.drop_bare_piece(id);
            } else {
                had.push(p.behind.clone());
            }
        }
        if all {
            for key in found {
                if *key != own && !known.contains(key) {
                    self.add_piece(split, key.clone());
                    known.push(key.clone());
                }
            }
        } else {
            for piece in self.pieces_of(split) {
                self.drop_bare_piece(piece);
            }
            known.clear();
        }
        if let Some(FeatureKind::Split(data)) = self.feature_mut(split).map(|f| &mut f.kind) {
            data.bodies = known;
        }
    }

    /// A body for the piece `behind` of `split`, with the material and the look
    /// of the body that is cut.
    fn add_piece(&mut self, split: FeatureId, behind: Vec<u32>) {
        let whole = self.body_of(split);
        let several = self.split_data(split).is_some_and(|d| !d.more.is_empty());
        let base = whole.and_then(|b| self.feature(b)).map(|f| f.name.clone());
        let base = base.unwrap_or_default();
        let name = match (several, behind.is_empty()) {
            (false, true) => format!("{base} front"),
            (false, false) => format!("{base} back"),
            (true, _) => {
                let taken = |name: &String| self.state.features.iter().any(|f| f.name == *name);
                let mut names = (1..).map(|n| format!("{base} piece {n}"));
                names.find(|name| !taken(name)).unwrap_or_default()
            }
        };
        self.add_piece_named(split, behind, &name);
    }

    /// Brings the bodies of the Frame `frame` up to the bars and plates `found`:
    /// each without a body gets one, except that of the frame itself; the body of
    /// one that is gone goes, when it holds nothing else. Within the undo step of
    /// the caller.
    pub fn settle_frame(&mut self, frame: FeatureId, found: &[Vec<u32>]) {
        let body = self.body_of(frame);
        let base = body.and_then(|b| self.feature(b)).map(|f| f.name.clone());
        let base = base.unwrap_or_default();
        let Some(FeatureKind::Frame(data)) = self.feature_mut(frame).map(|f| &mut f.kind) else {
            return;
        };
        if !found.contains(&data.own) {
            data.own = found.first().cloned().unwrap_or_default();
        }
        let own = data.own.clone();
        data.bodies.retain(|key| found.contains(key) && *key != own);
        let known = data.bodies.clone();
        for id in self.pieces_of(frame) {
            let gone = matches!(self.feature(id).map(|f| &f.kind),
                Some(FeatureKind::Piece(p)) if p.behind == own || !found.contains(&p.behind));
            if gone {
                self.drop_bare_piece(id);
            }
        }
        for key in found.iter().filter(|k| **k != own && !known.contains(k)) {
            let what = match key.first() {
                Some(0) => "plate",
                _ => "bar",
            };
            let taken = |name: &String| self.state.features.iter().any(|f| f.name == *name);
            let mut names = (1..).map(|n| format!("{base} {what} {n}"));
            let name = names.find(|name| !taken(name)).unwrap_or_default();
            self.add_piece_named(frame, key.clone(), &name);
            if let Some(FeatureKind::Frame(data)) = self.feature_mut(frame).map(|f| &mut f.kind) {
                data.bodies.push(key.clone());
            }
        }
    }

    /// A body `name` for the result `behind` of `maker`, with the material and the
    /// look of the body of the maker.
    fn add_piece_named(&mut self, maker: FeatureId, behind: Vec<u32>, name: &str) {
        let whole = self.body_of(maker);
        let kind = FeatureKind::Piece(Piece { of: maker, behind });
        let piece = self.add_body_of(Some(name), "Piece", kind);
        let (Some(whole), Some(body)) = (whole, self.body_of(piece)) else {
            return;
        };
        let material = self.state.materials.own(Target::Body(whole)).cloned();
        self.state.materials.set(Target::Body(body), material);
        let look = self.state.graphics.of(whole);
        self.state.graphics.set(body, look);
    }

    /// Deletes the body of `piece` when it holds nothing else and nothing uses
    /// it. Any other stays, and says that the piece is gone.
    fn drop_bare_piece(&mut self, piece: FeatureId) {
        let Some(body) = self.body_of(piece) else {
            return;
        };
        let bare = self.members(body) == [piece]
            && self.users_of(piece).is_empty()
            && self.users_of(body).is_empty()
            && self.operated_by(body).is_none();
        if bare {
            self.delete(body);
        }
    }
}
