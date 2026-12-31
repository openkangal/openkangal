// SPDX-License-Identifier: AGPL-3.0-or-later
//! The paper of a drawing at its Release (docs/design/hand-over.md, "The
//! paper made at release"): the PDF is made from exactly the iteration that
//! is released and the documents it pins, read into a workspace of their own,
//! and kept in the vault before the state changes. When a paper cannot be
//! made, nothing is released.

use super::*;
use crate::drawing_paper::{paper, Faults, Stamp};
use kangal_vault::Moved;

/// A paper out of the vault.
pub(in crate::workspace) struct Released {
    pub name: String,
    pub pdf: Vec<u8>,
    pub by: String,
    pub day: String,
}

/// The papers kept for a release that is still to happen: item and letter.
type Kept = Vec<(String, String)>;

impl Workspace {
    pub(super) fn vault_promote(&mut self, id: &str, with_links: bool) {
        let kept = match self.papers_before(&[id.to_owned()], false, with_links) {
            Ok(kept) => kept,
            Err(why) => return self.vault_refuse(why),
        };
        let ctx = self.vault_ctx();
        let Some(v) = self.vault.vault.as_mut() else {
            return;
        };
        match v.promote(&ctx, id, None, with_links) {
            Ok(m) => {
                let mut note = moved_text(&m);
                if !kept.is_empty() {
                    note += "; its paper is kept in the vault";
                }
                if m.to == State::Released {
                    note += &self.behind_text(id, &m.letter);
                }
                self.vault_note(note);
            }
            Err(e) => {
                self.drop_papers(kept);
                self.vault_error(&e);
            }
        }
    }

    /// Moves a change on; the step that releases its items makes the papers
    /// of the drawings among them first.
    pub(super) fn vault_move_change(&mut self, name: &str, reject: bool, comment: &str) {
        let ctx = self.vault_ctx();
        let Some(v) = self.vault.vault.as_mut() else {
            return;
        };
        let change = v.change(name).ok().flatten();
        let releases = change.filter(|c| {
            !reject && c.state().next() == Some(kangal_vault::ChangeState::Implemented)
        });
        let ids: Vec<String> = releases
            .iter()
            .flat_map(|c| c.items.iter().map(|a| a.id.clone()))
            .collect();
        let kept = match self.papers_before(&ids, true, true) {
            Ok(kept) => kept,
            Err(why) => return self.vault_refuse(why),
        };
        let Some(v) = self.vault.vault.as_mut() else {
            return;
        };
        match v.move_change(&ctx, name, reject, comment) {
            Ok(c) => {
                self.vault_note(format!("Change {}: {}", c.name, c.state().key()));
                self.show_records();
            }
            Err(e) => {
                self.drop_papers(kept);
                self.vault_error(&e);
            }
        }
    }

    /// Makes and keeps the papers of the drawings among `ids` that the next
    /// step releases. `whole`: that step takes one In Work to Released too.
    /// Whatever the vault itself will refuse is left to it.
    fn papers_before(
        &mut self,
        ids: &[String],
        whole: bool,
        with_links: bool,
    ) -> Result<Kept, String> {
        let ctx = self.vault_ctx();
        let mut kept = Kept::new();
        for id in ids {
            let Some(v) = self.vault.vault.as_mut() else {
                break;
            };
            if ctx.actor.agent.is_some() && !v.settings().agents_may_release {
                break;
            }
            let Ok(Some(item)) = v.item(id) else {
                continue;
            };
            let Some((rev, label)) = item.latest().zip(item.latest_label()) else {
                continue;
            };
            let goes = rev.state == State::Frozen || (whole && rev.state == State::InWork);
            if item.kind != ending::DRAWING || !goes {
                continue;
            }
            let letter = rev.letter.clone();
            let blocked = v.blockers(&item, &letter).map_or(true, |b| !b.is_empty());
            if blocked && !with_links {
                continue;
            }
            let made = self.make_paper(id, &label, &letter, &ctx);
            let made = made.and_then(|pdf| {
                let v = self.vault.vault.as_mut().ok_or(Error::NoVault);
                let stored = v.and_then(|v| v.keep_paper(&ctx, id, &letter, &pdf));
                stored.map_err(|e| e.to_string())
            });
            if let Err(why) = made {
                self.drop_papers(kept);
                return Err(format!("{} {label} is not released: {why}", item.name));
            }
            kept.push((id.clone(), letter));
        }
        Ok(kept)
    }

    /// The PDF of iteration `label` of drawing `id` as Released.
    fn make_paper(
        &mut self,
        id: &str,
        label: &str,
        letter: &str,
        ctx: &Ctx,
    ) -> Result<Vec<u8>, String> {
        let (_, texts) = self.iteration_texts(id, label).map_err(|e| e.to_string())?;
        let ws = self.workspace_of_texts(&texts)?;
        let ws = ws.ok_or_else(|| self.say("vault_paper_stopped"))?;
        let cx = &ws.docs[0].session.cx;
        let nothing = || self.say("vault_paper_not_made");
        let drawing = cx.doc.drawing().ok_or_else(nothing)?;
        let faults = Faults::of(drawing, &cx.drawing);
        if !faults.none() {
            return Err(faults.text());
        }
        let day = ctx.now.chars().take(10).collect();
        let stamp = Stamp {
            state: State::Released,
            revision: letter.to_owned(),
            released: Some((ctx.actor.name.clone(), day)),
        };
        paper(&cx.doc, &cx.drawing, Some(&stamp)).ok_or_else(nothing)
    }

    fn drop_papers(&mut self, kept: Kept) {
        let Some(v) = self.vault.vault.as_mut() else {
            return;
        };
        for (id, letter) in kept {
            if let Err(e) = v.drop_paper(&id, &letter) {
                log::warn!(target: "kangal_core::vault", "paper of {id} {letter}: {e}");
            }
        }
    }

    /// The drawings that still show an earlier revision than the one of `id`
    /// just released.
    fn behind_text(&mut self, id: &str, letter: &str) -> String {
        let v = self.vault.vault.as_mut();
        let behind = v.and_then(|v| v.still_on(id, letter, ending::DRAWING).ok());
        let mut out = String::new();
        for (name, old) in behind.unwrap_or_default() {
            out += &format!("; the drawing {name} still shows {old}");
        }
        out
    }

    /// Hands out the paper of revision `letter` of `id`, the newest one with
    /// a paper when none is named.
    pub(super) fn vault_paper(&mut self, id: &str, letter: Option<&str>) {
        match self.paper_of_item(id, letter) {
            Ok(Released { name, pdf, .. }) => {
                self.vault_note(format!("The paper of {name}, as it was released"));
                self.holder_mut().cx.file_request = Some(FileRequest::Export {
                    name,
                    extension: "pdf",
                    bytes: pdf,
                });
            }
            Err(e) => self.vault_error(&e),
        }
    }

    pub(in crate::workspace) fn released_paper(
        &mut self,
        id: &str,
        letter: &str,
    ) -> Result<Released, Error> {
        self.paper_of_item(id, Some(letter))
    }

    /// What the vault says of iteration `label` of `id`.
    pub(in crate::workspace) fn stamp_of_iteration(
        &mut self,
        id: &str,
        label: &str,
    ) -> Option<Stamp> {
        let item = self.vault.vault.as_mut()?.item(id).ok()??;
        let (rev, _) = item.iteration(label)?;
        Some(Stamp {
            state: rev.state,
            revision: rev.letter.clone(),
            released: None,
        })
    }

    /// The newest iteration of every drawing in the vault that pins one of
    /// `wanted`: its label and its text.
    pub(in crate::workspace) fn vault_drawings(
        &mut self,
        wanted: &[(String, String)],
    ) -> Vec<(String, String)> {
        let Some(v) = self.vault.vault.as_mut() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for item in v.items().unwrap_or_default() {
            let newest = item.latest().and_then(|r| r.iterations.last());
            let Some(newest) = newest.filter(|_| item.kind == ending::DRAWING) else {
                continue;
            };
            let shows = |id: &String| item.id == *id || newest.links.iter().any(|l| l.id == *id);
            let Some(label) = item
                .latest_label()
                .filter(|_| wanted.iter().any(|w| shows(&w.0)))
            else {
                continue;
            };
            if let Ok(text) = v.read(&item.id, &label) {
                out.push((label, text));
            }
        }
        out
    }

    fn paper_of_item(&mut self, id: &str, letter: Option<&str>) -> Result<Released, Error> {
        let v = self.vault.vault.as_mut().ok_or(Error::NoVault)?;
        let item = v.item(id)?.ok_or_else(|| Error::NotInVault(id.into()))?;
        let mut found = None;
        for rev in item.revisions.iter().rev() {
            if letter.is_none_or(|l| l == rev.letter) {
                found = v.paper(id, &rev.letter)?;
            }
            if found.is_some() {
                break;
            }
        }
        let paper = found.ok_or_else(|| {
            let which = letter.map(|l| format!(" {l}")).unwrap_or_default();
            Error::Invalid(format!(
                "there is no paper of {}{which}: one is made when a drawing is released",
                item.name
            ))
        })?;
        if !v.paper_fits(id, &paper)? {
            return Err(Error::Invalid(format!(
                "the paper of {} {} was not made from what that revision holds",
                item.name, paper.revision
            )));
        }
        let pdf = v.paper_file(&paper)?;
        let number = item.part_number.as_ref().filter(|n| !n.trim().is_empty());
        let number = number.unwrap_or(&item.name);
        let name = crate::export::names::safe(&format!("{number}_{}", paper.revision));
        Ok(Released {
            name,
            pdf,
            by: paper.by,
            day: paper.date.chars().take(10).collect(),
        })
    }
}

fn moved_text(m: &Moved) -> String {
    let mut out = format!("{} -> {}", m.from.key(), m.to.key());
    if !m.also.is_empty() {
        let name = |(n, l, s): &(String, String, State)| format!("{n} {l} {}", s.key());
        let names: Vec<String> = m.also.iter().map(name).collect();
        out.push_str(&format!(" (also {})", names.join(", ")));
    }
    out
}
