// SPDX-License-Identifier: AGPL-3.0-or-later
//! The papers of released drawings (docs/design/hand-over.md, "The paper
//! made at release"): the PDF that was approved, kept beside its revision
//! with the hashes of what it was made from. It is stored before the
//! revision becomes Released and never written again after.

use crate::model::*;
use crate::revision;
use crate::store::VaultStore;
use crate::text::is_plain_id;
use crate::vault::Vault;
use kangal_base::{base64, sha256};
use serde::{Deserialize, Serialize};

/// `papers/<id>/<letter>.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paper {
    /// The revision, and the iteration of it the paper shows.
    pub revision: String,
    pub label: String,
    /// The content hash of that iteration.
    pub drawing: String,
    /// The documents it shows, as pinned.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shown: Vec<Pin>,
    pub by: String,
    pub date: String,
    /// `sha256:` and the digits of the PDF.
    pub file: String,
}

fn paper_key(id: &str, letter: &str) -> Result<String, Error> {
    if is_plain_id(id) && is_plain_id(letter) {
        Ok(format!("papers/{id}/{letter}.json"))
    } else {
        Err(Error::Invalid(format!("no paper of {id} {letter}")))
    }
}

/// The PDF as base64 text, named by its own hash.
fn file_key(hash: &str) -> Result<String, Error> {
    let hex = hash.strip_prefix("sha256:").unwrap_or_default();
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(format!("paper_files/{hex}.txt"))
    } else {
        Err(Error::Invalid(format!("{hash:?} is not a content hash")))
    }
}

fn hash_of(pdf: &[u8]) -> String {
    format!("sha256:{}", sha256::hex(&sha256::sha256(pdf)))
}

impl<S: VaultStore> Vault<S> {
    /// Keeps `pdf` as the paper of the newest iteration of revision `letter`
    /// of drawing `id`, which is about to be Released. Refused once it is.
    pub fn keep_paper(
        &mut self,
        ctx: &Ctx,
        id: &str,
        letter: &str,
        pdf: &[u8],
    ) -> Result<Paper, Error> {
        let item = self
            .item(id)?
            .ok_or_else(|| Error::NotInVault(id.to_owned()))?;
        let rev = item
            .revision(letter)
            .ok_or_else(|| Error::NoSuchRevision(letter.to_owned()))?;
        if matches!(rev.state, State::Released | State::Obsolete) {
            return Err(Error::Invalid(format!(
                "{} {letter} is released: its paper is not written again",
                item.name
            )));
        }
        let it = rev
            .iterations
            .last()
            .ok_or_else(|| Error::Invalid("no iteration".into()))?;
        let paper = Paper {
            revision: letter.to_owned(),
            label: revision::label(letter, it.number),
            drawing: it.hash.clone(),
            shown: it.links.clone(),
            by: ctx.actor.name.clone(),
            date: ctx.now.clone(),
            file: hash_of(pdf),
        };
        let text =
            serde_json::to_string_pretty(&paper).map_err(|e| Error::Invalid(e.to_string()))?;
        let file = file_key(&paper.file)?;
        self.store
            .put_new(&file, &base64::encode(pdf))
            .map_err(Error::Store)?;
        self.put(&paper_key(id, letter)?, &text)?;
        Ok(paper)
    }

    /// Takes a paper away whose release did not happen; that of a revision
    /// that is Released stays.
    pub fn drop_paper(&mut self, id: &str, letter: &str) -> Result<(), Error> {
        let item = self.item(id)?;
        let state = item.as_ref().and_then(|i| i.revision(letter));
        if state.is_some_and(|r| matches!(r.state, State::Released | State::Obsolete)) {
            return Ok(());
        }
        // The PDF itself stays: another paper may be the same file.
        self.store
            .delete(&paper_key(id, letter)?)
            .map_err(Error::Store)
    }

    /// The paper of revision `letter` of `id`; `None`: there is none, or the
    /// revision was never Released.
    pub fn paper(&mut self, id: &str, letter: &str) -> Result<Option<Paper>, Error> {
        let state = self.item(id)?;
        let state = state.and_then(|i| i.revision(letter).map(|r| r.state));
        if !matches!(state, Some(State::Released | State::Obsolete)) {
            return Ok(None);
        }
        let Some(text) = self
            .store
            .get(&paper_key(id, letter)?)
            .map_err(Error::Store)?
        else {
            return Ok(None);
        };
        let paper = serde_json::from_str(&text);
        paper
            .map(Some)
            .map_err(|e| Error::Invalid(format!("the paper of {id} {letter}: {e}")))
    }

    /// The PDF of `paper`; refused when it is not the one that was kept.
    pub fn paper_file(&mut self, paper: &Paper) -> Result<Vec<u8>, Error> {
        let text = self
            .store
            .get(&file_key(&paper.file)?)
            .map_err(Error::Store)?;
        let pdf = text.and_then(|t| base64::decode(t.trim()));
        pdf.filter(|p| hash_of(p) == paper.file).ok_or_else(|| {
            Error::Invalid(format!(
                "the paper of {} is missing or damaged",
                paper.label
            ))
        })
    }

    /// Does `paper` show what revision `letter` of `id` holds now?
    pub fn paper_fits(&mut self, id: &str, paper: &Paper) -> Result<bool, Error> {
        let item = self.item(id)?;
        let rev = item.as_ref().and_then(|i| i.revision(&paper.revision));
        let now = rev.and_then(|r| r.iterations.last());
        Ok(now.is_some_and(|i| i.hash == paper.drawing && i.links == paper.shown))
    }

    /// The items of `kind` whose newest iteration still pins an earlier
    /// revision of `id` than `letter`: their names and the letter they pin.
    pub fn still_on(
        &mut self,
        id: &str,
        letter: &str,
        kind: &str,
    ) -> Result<Vec<(String, String)>, Error> {
        let mut out = Vec::new();
        for item in self.items()? {
            let newest = item.latest().and_then(|r| r.iterations.last());
            let Some(newest) = newest.filter(|_| item.kind == kind) else {
                continue;
            };
            let pin = newest.links.iter().find(|p| p.id == id);
            let pinned = pin.and_then(|p| revision::split(p.label.as_deref()?));
            if let Some((old, _)) = pinned {
                if revision::number(old) < revision::number(letter) {
                    out.push((item.name.clone(), old.to_owned()));
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{alice, part, vault};
    use super::*;

    #[test]
    fn a_paper_is_kept_before_the_release_and_never_written_after_it() {
        let (mut v, _) = vault();
        v.save_new(&alice(), &part("p1", "Case", "C-1", 8.0), "")
            .unwrap();
        let pdf = b"%PDF-1.4 the first".to_vec();
        let kept = v.keep_paper(&alice(), "p1", "A", &pdf).unwrap();
        assert_eq!(kept.label, "A.1");
        // It is nothing before the revision is Released.
        assert_eq!(v.paper("p1", "A").unwrap(), None);
        v.promote(&alice(), "p1", None, false).unwrap();
        v.promote(&alice(), "p1", None, false).unwrap();
        let paper = v.paper("p1", "A").unwrap().unwrap();
        assert_eq!(paper, kept);
        assert_eq!(v.paper_file(&paper).unwrap(), pdf);
        assert!(v.paper_fits("p1", &paper).unwrap());
        assert!(v.keep_paper(&alice(), "p1", "A", b"other").is_err());
        v.drop_paper("p1", "A").unwrap();
        assert!(v.paper("p1", "A").unwrap().is_some());
        // One that is not what it was is not handed out.
        let key = file_key(&paper.file).unwrap();
        v.store.put(&key, &base64::encode(b"another")).unwrap();
        assert!(v.paper_file(&paper).is_err());
        let (_, faults) = v.verify().unwrap();
        assert_eq!(faults, [crate::Fault::Paper("Case".into(), "A.1".into())]);
    }

    #[test]
    fn a_paper_whose_release_failed_goes() {
        let (mut v, _) = vault();
        v.save_new(&alice(), &part("p1", "Case", "C-1", 8.0), "")
            .unwrap();
        v.keep_paper(&alice(), "p1", "A", b"%PDF").unwrap();
        v.drop_paper("p1", "A").unwrap();
        assert!(v.store.list("papers/").unwrap().is_empty());
        for wrong in ["../x", "", "a/b"] {
            assert!(paper_key(wrong, "A").is_err(), "{wrong}");
        }
    }
}
