// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reporting what was done on the Artisan canvas to the session: batches of
//! edits, and things of the part dropped on it.

use super::*;

impl ArtisanCanvas {
    /// Something of the part was dropped at `at` on screen (None: in the
    /// middle): it becomes blocks there.
    pub(crate) fn drop_source(&mut self, source: Source, at: Option<Pos2>) {
        let at = self.cam.to_graph(at.unwrap_or(self.rect.center()));
        self.dropped = Some((Some(source), at));
    }

    /// The edit that makes blocks of what was dropped, or of the selection
    /// (Reference from Part by picks): one pasted fragment.
    pub(super) fn dropped_edits(
        &mut self,
        session: &Session,
        id: FeatureId,
        now: f64,
    ) -> Option<Vec<ArtisanEdit>> {
        let (source, at) = self.dropped.take()?;
        let fragment = match &source {
            Some(s) => session.artisan_source_fragment(id, s),
            None => session.artisan_selection_fragment(id),
        };
        match fragment {
            Ok(fragment) => Some(vec![ArtisanEdit::Paste {
                fragment,
                offset: [at.x.round(), at.y.round()],
            }]),
            Err(e) => {
                self.message = Some((e, now));
                None
            }
        }
    }

    /// Reports `batches`: each stops at its first refused edit, whose
    /// reason shows on the canvas. The part is updated once for the
    /// frame's edits, as a long operation (`take_update`).
    pub(super) fn report_edits(
        &mut self,
        session: &mut Session,
        home: Home,
        batches: Vec<Vec<ArtisanEdit>>,
        now: f64,
    ) {
        for batch in batches {
            let mut made_node = None;
            for e in batch {
                let e = match made_node {
                    Some(n) => with_new(e, n),
                    None => e,
                };
                match home.edit(session, &e.clone().within(&self.inside)) {
                    Ok(made) => {
                        if self.holds_update() {
                            self.update_held = true;
                        } else {
                            self.update_asked |= !home.is_design();
                        }
                        if let Some(n) = self.follow(&e, made) {
                            made_node = Some(n);
                        }
                    }
                    Err(why) => {
                        if !(home.is_design() && self.offer_back(session, &e)) {
                            self.message = Some((why, now));
                        }
                        // The rest of a gesture depends on this step.
                        break;
                    }
                }
            }
        }
    }

    /// Selects what an edit made and forgets what it removed; returns the
    /// node an AddNode made.
    fn follow(&mut self, e: &ArtisanEdit, made: Option<u32>) -> Option<NodeId> {
        match (e, made) {
            (ArtisanEdit::AddNode { .. } | ArtisanEdit::Cluster { .. }, Some(n)) => {
                self.selected = BTreeSet::from([NodeId(n)]);
                return Some(NodeId(n));
            }
            // The pasted nodes are selected, to be moved on.
            (ArtisanEdit::Paste { fragment, .. }, Some(n)) => {
                self.selected = (n..n + fragment.nodes.len() as u32).map(NodeId).collect();
            }
            (ArtisanEdit::RemoveNode { node }, _) => {
                self.selected.remove(node);
            }
            _ => {}
        }
        None
    }
}
