// SPDX-License-Identifier: AGPL-3.0-or-later
//! Undo across documents (docs/design/assembly.md "Undo and journal"): a
//! command of a product that changes another document (New Part into the
//! document of a sub-product, a part number set from the product's tree)
//! leaves one undo step in each, and the two are undone and redone
//! together, from either document, while both are the last steps there.

use super::{DocumentId, Workspace};

/// One end of a linked step: the document and its undo depth once the step
/// was taken.
#[derive(Clone, Copy, Debug)]
struct End {
    document: DocumentId,
    depth: usize,
    /// `Document::steps_taken` when the link was last seen whole: a new
    /// step of an undone document ends what could be redone.
    steps: u64,
}

/// A change made in one document from another.
#[derive(Clone, Copy, Debug)]
struct Linked {
    /// The product the command ran in, then the document it changed.
    ends: [End; 2],
    undone: bool,
}

/// The linked steps of the open documents, the oldest first.
#[derive(Default)]
pub(super) struct State(Vec<Linked>);

impl Workspace {
    fn end(&self, i: usize) -> End {
        let doc = &self.docs[i].session.cx.doc;
        End {
            document: self.docs[i].id,
            depth: doc.undo_depth(),
            steps: doc.steps_taken(),
        }
    }

    /// The undo depth of document `j`, before a command of another one
    /// changes it (`link_steps`).
    pub(super) fn depth_of(&self, j: usize) -> usize {
        self.docs[j].session.cx.doc.undo_depth()
    }

    /// The command run in document `i` changed document `j`, whose undo
    /// depth was `before`: `i` gets an undo step too, linked to it.
    pub(super) fn link_steps(&mut self, i: usize, j: usize, before: usize) {
        if i == j || self.depth_of(j) != before + 1 {
            return;
        }
        self.docs[i].session.cx.doc.checkpoint();
        let ends = [self.end(i), self.end(j)];
        self.linked.0.push(Linked {
            ends,
            undone: false,
        });
    }

    /// Whether document `end` is where the link left it: the linked step
    /// is its last one, or with `undone` the next one to redo.
    fn stands(&self, end: &End, undone: bool) -> bool {
        let Some(i) = self.index(end.document) else {
            return false;
        };
        let doc = &self.docs[i].session.cx.doc;
        if undone {
            doc.undo_depth() + 1 == end.depth && doc.steps_taken() == end.steps && doc.can_redo()
        } else {
            doc.undo_depth() == end.depth
        }
    }

    /// Undo or Redo (`redo`) of the active document. When its step is
    /// linked to one of another document, that one is undone or redone
    /// too, or a note says that it stays. `None`: no such step.
    pub(super) fn run_linked(&mut self, redo: bool) -> Option<bool> {
        let i = self.active?;
        let id = if redo { "redo" } else { "undo" };
        let here = self.docs[i].id;
        // Links whose documents are gone or that a new step cut off.
        let links = std::mem::take(&mut self.linked.0);
        let links: Vec<Linked> = links
            .into_iter()
            .filter(|l| {
                l.ends.iter().all(|e| match self.index(e.document) {
                    Some(k) => {
                        let doc = &self.docs[k].session.cx.doc;
                        if l.undone {
                            doc.steps_taken() == e.steps
                        } else {
                            doc.undo_depth() >= e.depth
                        }
                    }
                    None => false,
                })
            })
            .collect();
        self.linked.0 = links;
        let at = self.linked.0.iter().rposition(|l| {
            l.undone == redo
                && l.ends
                    .iter()
                    .any(|e| e.document == here && self.stands(e, redo))
        })?;
        if !self.docs[i].session.enabled(id) {
            return Some(false);
        }
        let link = self.linked.0[at];
        let other = link.ends.iter().find(|e| e.document != here)?;
        let k = self.index(other.document)?;
        let together = self.stands(other, redo);
        let done = self.docs[i].session.run(id);
        let name = self.docs[k].session.cx.doc.state.name.clone();
        let key = if together {
            self.docs[k].session.run(id);
            let ends = link.ends.map(|e| End {
                steps: self
                    .document(e.document)
                    .map_or(0, |s| s.cx.doc.steps_taken()),
                ..e
            });
            self.linked.0[at] = Linked {
                ends,
                undone: !redo,
            };
            if redo {
                "note_redo_linked"
            } else {
                "note_undo_linked"
            }
        } else {
            self.linked.0.remove(at);
            "note_undo_not_linked"
        };
        let s = &mut self.docs[i].session;
        s.cx.note = Some((key, name));
        s.take_note();
        Some(done)
    }
}
