// SPDX-License-Identifier: AGPL-3.0-or-later
//! Results pasted with a link follow their bodies (Paste Special As Result
//! With Link, docs/design/paste-special.md): while the source part is open
//! in this workspace, every change of the source body's result is written
//! into the linked solid (no undo step; the part then needs saving).
//! A source that is not open, or whose body no longer has a result,
//! leaves the solid where it was.

use super::{DocumentId, Workspace};
use crate::doc::{FeatureId, FeatureKind};
use crate::import::stored::ResultLink;
use crate::import::StoredSolid;

impl Workspace {
    /// The linked results of every open part brought up to their sources.
    pub(super) fn sync_result_links(&mut self) {
        // Cheap when nothing is linked: one pass over the features.
        let mut wanted: Vec<(usize, FeatureId, ResultLink)> = Vec::new();
        for (i, e) in self.docs.iter().enumerate() {
            for f in &e.session.cx.doc.state.features {
                if let FeatureKind::DatumSolid(d) = &f.kind {
                    if let Some(link) = &d.link {
                        wanted.push((i, f.id, link.clone()));
                    }
                }
            }
        }
        let live: Vec<(DocumentId, FeatureId)> = wanted
            .iter()
            .map(|(i, id, _)| (self.docs[*i].id, *id))
            .collect();
        self.result_links.retain(|k, _| live.contains(k));
        let mut touched: Vec<usize> = Vec::new();
        for (i, id, link) in wanted {
            let Some(j) = self
                .docs
                .iter()
                .position(|e| e.session.cx.doc.meta.id == link.document)
            else {
                continue;
            };
            if i == j {
                continue;
            }
            let source = &self.docs[j].session;
            let seen = (source.serial, source.generation);
            let key = (self.docs[i].id, id);
            if self.result_links.get(&key) == Some(&seen) {
                continue;
            }
            self.result_links.insert(key, seen);
            let Some(stored) = source
                .cx
                .build
                .shapes
                .iter()
                .find(|s| s.feature == link.feature && !s.solid.faces.is_empty())
                .and_then(|s| StoredSolid::of(&s.solid))
            else {
                continue;
            };
            let doc = &mut self.docs[i].session.cx.doc;
            let same = matches!(
                doc.feature(id).map(|f| &f.kind),
                Some(FeatureKind::DatumSolid(d)) if *d.solid == stored
            );
            if same {
                continue;
            }
            if let Some(f) = doc.feature_mut(id) {
                if let FeatureKind::DatumSolid(d) = &mut f.kind {
                    d.solid = stored.into();
                    if !touched.contains(&i) {
                        touched.push(i);
                    }
                }
            }
        }
        for i in touched {
            self.docs[i].session.refresh();
        }
    }
}
