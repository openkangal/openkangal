// SPDX-License-Identifier: AGPL-3.0-or-later
//! Opening the documents of a product side by side
//! (docs/design/large-documents.md, "Opening a product").
//!
//! The front end is asked for one document at a time
//! (`FileRequest::Find`). When it finds one, the others that wait are
//! looked up with the same file access, and all of them are updated at
//! once, each on a thread of its own; they are then added in the order they
//! would have been opened in, one after another. A document that cannot be
//! opened ahead stays in the queue, and its own turn says why.

use super::assembly::Finding;
use super::Workspace;
use crate::product;
use crate::progress::{self, Progress};
use crate::progress_beside::Beside;
use crate::session::Session;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A document read, to be opened: its text and location.
pub(super) type Read = (String, Option<String>);

/// What the search for a document came to.
enum Search {
    Found(Read),
    /// These files hold it and differ: which one is meant is not known.
    Several(Vec<String>),
    Nowhere,
}

/// The front end's file access with what it already read.
struct Reader<R, L> {
    read: R,
    list: L,
    seen: Seen,
}

/// What was read while documents were looked for. The search for the next
/// one starts with it: a product with three documents gone reads the files
/// of its folder once.
#[derive(Default)]
pub(super) struct Seen {
    /// The files by location, each with the id of the document it is.
    texts: HashMap<String, Option<(String, Option<String>)>>,
    folders: HashMap<String, Vec<String>>,
    /// The documents in the folders below a folder, the nearest first.
    below: HashMap<String, Vec<String>>,
}

/// How deep below the folder of a product its documents are looked for, how
/// many folders are looked into, and how many documents of other names are
/// read on the way (a project's folder may hold thousands).
const DEEP: usize = 5;
const MANY_FOLDERS: usize = 1000;
const MANY_FILES: usize = 200;

/// Whether `location` is that of a part or a product.
fn is_document(location: &str) -> bool {
    let l = location.to_lowercase();
    [crate::format::EXTENSION, product::EXTENSION]
        .iter()
        .any(|e| l.ends_with(&format!(".{e}")))
}

/// The name of the file at `location`, without folder and extension.
fn stem(location: &str) -> &str {
    let file = location.rsplit(['/', '\\']).next().unwrap_or(location);
    file.rsplit_once('.').map_or(file, |(name, _)| name)
}

impl<R: FnMut(&str) -> Option<String>, L: FnMut(&str) -> Vec<String>> Reader<R, L> {
    /// The file at `l` when it is the document `id`.
    fn is(&mut self, l: &str, id: &str) -> Option<Read> {
        let read = &mut self.read;
        let known = self.seen.texts.entry(l.to_owned()).or_insert_with(|| {
            let text = read(l)?;
            let id = product::identity_of(&text).map(|i| i.0);
            Some((text, id))
        });
        let (text, is) = known.as_ref()?;
        (is.as_deref() == Some(id)).then(|| (text.clone(), Some(l.to_owned())))
    }

    /// Where another document lies than the one looked for, which was not
    /// found.
    fn other(&self, f: &Finding) -> Option<String> {
        let holds = |l: &&String| matches!(self.seen.texts.get(*l), Some(Some((_, Some(_)))));
        f.candidates.iter().find(holds).cloned()
    }

    /// The part and product files in the folders below `folder`. `list` also
    /// gives the folders in a folder; of a file it gives nothing.
    fn below(&mut self, folder: &str) -> Vec<String> {
        if let Some(known) = self.seen.below.get(folder) {
            return known.clone();
        }
        let mut out = Vec::new();
        let mut level = vec![folder.to_owned()];
        let mut looked = 0;
        for depth in 0..=DEEP {
            let mut next = Vec::new();
            for f in &level {
                if looked >= MANY_FOLDERS {
                    break;
                }
                let mut inside = (self.list)(f);
                looked += usize::from(!inside.is_empty());
                inside.sort();
                let (files, others): (Vec<_>, Vec<_>) =
                    inside.into_iter().partition(|l| is_document(l));
                if depth > 0 {
                    out.extend(files);
                }
                next.extend(others.into_iter().filter(|l| !stem(l).is_empty()));
            }
            level = next;
        }
        self.seen.below.insert(folder.to_owned(), out.clone());
        out
    }

    /// The candidates of `f` first, then the part and product files of its
    /// folder, then those of the folders below: the ones with its name, then
    /// the others. A candidate is where it should be; among the rest several
    /// files that hold it, such as a copy of an older state, must be the same.
    fn find(&mut self, f: &Finding) -> Search {
        for c in &f.candidates {
            if let Some(r) = self.is(c, &f.id) {
                return Search::Found(r);
            }
        }
        let Some(folder) = f.folder.as_deref() else {
            return Search::Nowhere;
        };
        let list = &mut self.list;
        let files = self
            .seen
            .folders
            .entry(folder.to_owned())
            .or_insert_with(|| {
                let mut files = list(folder);
                files.retain(|l| is_document(l));
                files.sort();
                files
            })
            .clone();
        let here = files.iter().filter(|l| !f.candidates.contains(l));
        if let Some(found) = self.only(here, &f.id) {
            return found;
        }
        let (named, others): (Vec<_>, Vec<_>) =
            (self.below(folder).into_iter()).partition(|l| stem(l).eq_ignore_ascii_case(&f.name));
        (self.only(named.iter(), &f.id))
            .or_else(|| self.only(others.iter().take(MANY_FILES), &f.id))
            .unwrap_or(Search::Nowhere)
    }

    /// The document `id` among the files `at`; `None`: none of them holds it.
    fn only<'a>(&mut self, at: impl Iterator<Item = &'a String>, id: &str) -> Option<Search> {
        let mut all: Vec<Read> = at.filter_map(|l| self.is(l, id)).collect();
        if all.iter().any(|(text, _)| *text != all[0].0) {
            let places = all.into_iter().filter_map(|(_, location)| location);
            return Some(Search::Several(places.collect()));
        }
        (!all.is_empty()).then(|| Search::Found(all.swap_remove(0)))
    }
}

impl Workspace {
    /// The reading half of [`Workspace::find_with`]: the text and location
    /// of the document looked for, read with `read` and `list` (the
    /// candidates first, then the part and product files of the folder),
    /// without opening it. The other documents that wait are read too, for
    /// [`Workspace::found`] to open them along. A front end that opens
    /// documents away from its window (long-operations.md) looks up here,
    /// then opens with [`Workspace::found`], or calls `find_failed` on
    /// `None`.
    pub fn look_up_found(
        &self,
        candidates: &[String],
        folder: Option<&str>,
        read: impl FnMut(&str) -> Option<String>,
        list: impl FnMut(&str) -> Vec<String>,
    ) -> Option<Read> {
        let mut files = Reader {
            read,
            list,
            seen: self.assembly.read.take(),
        };
        let wanted = Finding {
            candidates: candidates.to_vec(),
            folder: folder.map(str::to_owned),
            ..self.assembly.finding.clone()?
        };
        let mut others = self.assembly.others.borrow_mut();
        others.remove(&wanted.id);
        let mut several = self.assembly.several.borrow_mut();
        several.remove(&wanted.id);
        let first = match files.find(&wanted) {
            Search::Found(first) => first,
            nothing => {
                others.extend(files.other(&wanted).map(|at| (wanted.id.clone(), at)));
                if let Search::Several(at) = nothing {
                    several.insert(wanted.id, at);
                }
                *self.assembly.read.borrow_mut() = files.seen;
                return None;
            }
        };
        let ahead = self
            .assembly
            .finds
            .iter()
            .filter(|f| self.index_permanent(&f.id).is_none())
            .filter_map(|f| match files.find(f) {
                Search::Found(read) => Some(read),
                // Its own turn says so.
                Search::Several(_) | Search::Nowhere => None,
            })
            .collect();
        *self.assembly.ahead.borrow_mut() = ahead;
        *self.assembly.read.borrow_mut() = files.seen;
        Some(first)
    }

    /// The front end read a file while looking for a document
    /// (`FileRequest::Find`): when it is the document looked for, it is
    /// opened (not made active), with the others read ahead, and true is
    /// returned; else nothing happens.
    pub fn offer_found(&mut self, text: &str, location: Option<String>) -> bool {
        let Some(f) = self.assembly.finding.clone() else {
            return false;
        };
        if product::identity_of(text).is_none_or(|(id, _)| id != f.id) {
            return false;
        }
        let mut files = Vec::new();
        if self.index_permanent(&f.id).is_none() {
            files.push((text.to_owned(), location));
            files.append(&mut self.assembly.ahead.borrow_mut());
        }
        let mut opened = self.open_apart(&files).into_iter();
        if let Some(first) = opened.next() {
            let Ok(s) = first else {
                return false;
            };
            self.insert_inactive(s);
        }
        for s in opened.flatten() {
            // Twice the same document read: the first one stays.
            if self.index_permanent(&s.cx.doc.meta.id).is_none() {
                self.insert_inactive(s);
            }
        }
        self.assembly.finding = None;
        self.assembly.asked.remove(&f.id);
        self.sync_products();
        true
    }

    /// Files chosen for a product (Existing Component), with those that are
    /// documents not open yet opened side by side. What cannot be opened is
    /// left for its turn to refuse.
    pub(super) fn open_new(&self, files: Vec<Read>) -> Vec<(Read, Option<Session>)> {
        let mut seen = std::collections::BTreeSet::new();
        let new: Vec<usize> = (0..files.len())
            .filter(|&k| {
                let (text, location) = &files[k];
                let at = location.as_deref().and_then(|l| self.find_location(l));
                product::identity_of(text).is_some_and(|(id, _)| {
                    at.is_none() && self.index_permanent(&id).is_none() && seen.insert(id)
                })
            })
            .collect();
        let mut opened: HashMap<usize, Session> = HashMap::new();
        if new.len() > 1 {
            let texts: Vec<Read> = new.iter().map(|&k| files[k].clone()).collect();
            let made = self.open_apart(&texts);
            opened.extend(
                new.into_iter()
                    .zip(made)
                    .filter_map(|(k, s)| Some((k, s.ok()?))),
            );
        }
        files
            .into_iter()
            .enumerate()
            .map(|(k, f)| (f, opened.remove(&k)))
            .collect()
    }

    /// Opens `files` as sessions of their own, side by side, not yet
    /// documents of the workspace: the session, or the one that refused the
    /// text with its notice.
    pub(super) fn open_apart(&self, files: &[Read]) -> Vec<Result<Session, Box<Session>>> {
        let fresh: Vec<Mutex<Option<Session>>> = files
            .iter()
            .map(|_| {
                let mut s = self.fresh_session();
                s.compute_beside(self.computes_beside());
                Mutex::new(Some(s))
            })
            .collect();
        let operation = progress::current();
        let works = Beside::new(operation.clone(), "progress_open_parts", files.len());
        // The longest text first: about the longest update.
        let mut order: Vec<usize> = (0..files.len()).collect();
        order.sort_by_key(|&k| (std::cmp::Reverse(files[k].0.len()), k));
        kangal_kernel::parallel::map_in_order(&order, |k| {
            let (text, location) = &files[k];
            // One document reports its features; several report themselves.
            let own = operation.as_ref().map(|p| {
                if files.len() == 1 {
                    return p.clone();
                }
                let name = product::identity_of(text).map_or_else(String::new, |i| i.1);
                works.begin(k, || name);
                Arc::new(Progress::part_of(p.clone()))
            });
            let _installed = own.map(progress::install);
            let mut s = fresh[k]
                .lock()
                .ok()
                .and_then(|mut s| s.take())
                .expect("a session for each file");
            let ok = s.opened(text, location.clone());
            if files.len() > 1 {
                works.end(k);
            }
            if ok {
                Ok(s)
            } else {
                Err(Box::new(s))
            }
        })
    }
}
