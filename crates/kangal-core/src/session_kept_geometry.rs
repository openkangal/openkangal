// SPDX-License-Identifier: AGPL-3.0-or-later
//! When a session reads and writes kept results
//! (docs/design/kept-geometry.md, "When"): read before the first update of a
//! document that was opened, written when it is saved or when opening it took
//! long.

use crate::artisan;
use crate::doc::{Document, Feature, FeatureKind};
use crate::kept_geometry::{state, step, KeptGeometry, Place, Results};
use crate::options::table::{KEEP_BESIDE, KEEP_GEOMETRY, KEEP_GEOMETRY_ROOM};
use crate::session::Session;
use crate::update::{definition_key, Key, KeyHasher, Step};
use std::collections::HashSet;
use std::sync::Arc;

/// What a session knows of the kept results of its document.
#[derive(Default)]
pub(crate) struct State {
    store: Option<KeptGeometry>,
    /// The document was just read: its results are looked for before the
    /// update that follows, beside the file at this location too.
    due: Option<Option<String>>,
    /// The state of the file the document was read from or saved to last.
    state: Option<u64>,
    /// Everything is computed again: the store takes it when it is done.
    renewing: bool,
    /// The document whose results the store has, and which they are.
    stored: Option<(String, HashSet<Key>)>,
    /// The state the results in the store are marked with.
    stored_state: Option<u64>,
    /// Results of graphs were taken that are not of the very state opened:
    /// the update tells by their keys whether they still are the graphs'.
    unsure_graphs: bool,
    /// Why features were computed though a file with their results was there.
    refused: Option<&'static str>,
    /// The file beside the document that is of `state`.
    beside: Option<String>,
    /// The document is being stored as what the vault holds now.
    vaulting: Option<Vaulted>,
    /// The file of the vault the results of `state` go to, once they are
    /// whole.
    vault: Option<String>,
}

/// What the vault took of a document.
struct Vaulted {
    /// The digest of the text it holds: with the pins of its links.
    state: Option<u64>,
    /// Where its results go, unless they are there.
    file: Option<String>,
}

/// The name of `doc` in a store. The id comes from a file, so it is not
/// used as it is.
fn document_name(doc: &Document) -> String {
    let mut h = KeyHasher::new("kept document");
    h.str(&doc.meta.id);
    format!("{:032x}", h.finish().0)
}

/// Whether an update makes something of `f` that is kept.
fn has_result(f: &Feature) -> bool {
    use FeatureKind::{Plane, ThreadTap};
    let given = matches!(f.kind, Plane(_) | ThreadTap(_));
    !f.deactivated && !f.kind.is_container() && !given
}

/// The name of the state `doc` is in: what its features make.
fn variant_name(doc: &Document) -> String {
    let mut h = KeyHasher::new("kept variant");
    for f in &doc.state.features {
        h.key(definition_key(f));
        h.u64(f.deactivated.into());
    }
    h.u64(doc.state.in_work.map_or(0, |f| f.0));
    format!("{:032x}", h.finish().0)
}

impl Session {
    /// Keeps the results of this session's document in `store`.
    pub fn set_kept_geometry(&mut self, store: Option<KeptGeometry>) {
        self.update.geometry.store = store;
    }

    /// The store and the room it may take, unless the user keeps nothing.
    fn kept_geometry(&self) -> Option<(KeptGeometry, u64)> {
        let options = &self.cx.options;
        let megabytes = options.whole(&KEEP_GEOMETRY_ROOM).max(0) as u64;
        let store = self.update.geometry.store.as_ref()?;
        let on = options.flag(&KEEP_GEOMETRY) && self.cx.doc.is_part();
        on.then(|| (store.clone(), megabytes.saturating_mul(1 << 20)))
    }

    /// The document in `text` was read, from `location`: its results may be
    /// kept.
    pub(crate) fn expect_kept_geometry(&mut self, text: Option<&str>, location: Option<&str>) {
        let keeps = self.update.geometry.store.is_some();
        let geometry = &mut self.update.geometry;
        geometry.due = Some(location.map(state::beside));
        geometry.state = text.filter(|_| keeps).and_then(state::of_text);
        geometry.stored = None;
        geometry.stored_state = None;
        geometry.unsure_graphs = false;
        geometry.refused = None;
        geometry.beside = None;
        geometry.vault = None;
    }

    /// Before [`Session::saved`]: what is stored is `text`, as the vault
    /// holds it, and the results go to `file` there too.
    pub(crate) fn vaulted(&mut self, text: &str, file: Option<String>) {
        let on = self.kept_geometry().is_some() && self.keeps_beside();
        self.update.geometry.vaulting = on.then(|| Vaulted {
            state: state::of_text(text),
            file,
        });
    }

    /// Whether results are kept beside the document too.
    fn keeps_beside(&self) -> bool {
        self.cx.options.flag(&KEEP_BESIDE)
    }

    /// How many features show what an earlier version of the program made
    /// of them (Compute Again makes them anew).
    pub fn made_earlier(&self) -> usize {
        self.update.cache.earlier()
    }

    /// Why the geometry kept with the file was not used, all of it or some:
    /// it was damaged or does not hold together, and was computed. Until the
    /// part is saved or computed again.
    pub fn kept_refused(&self) -> Option<&'static str> {
        self.update.geometry.refused
    }

    /// Before an update: the kept results of a document just read become
    /// results of the cache.
    pub(crate) fn take_kept_geometry(&mut self) {
        let Some(beside) = self.update.geometry.due.take() else {
            return;
        };
        let Some((store, room)) = self.kept_geometry() else {
            return;
        };
        let place = Place {
            document: document_name(&self.cx.doc),
            variant: variant_name(&self.cx.doc),
            beside,
            vault: None,
        };
        let state = self.update.geometry.state;
        let mut keys = HashSet::new();
        // A file beside it that an earlier version wrote, or that holds less
        // than all, does not hide what was computed since.
        let doc = &self.cx.doc;
        let whole = |r: &Results| {
            let held: HashSet<_> = r.steps.iter().filter_map(|s| s.feature).collect();
            let mut made = doc.state.features.iter().filter(|f| has_result(f));
            made.all(|f| held.contains(&f.id))
        };
        let found = store.read(&place, state, room, whole);
        self.update.geometry.refused = found.refused;
        let of_a_graph = |r: &Results| {
            let mut steps = r.steps.iter();
            steps.any(|s| matches!(s.step, Step::Graph { .. }))
        };
        let same = |r: &Results| state.is_some() && r.state == state;
        self.update.geometry.unsure_graphs =
            !found.results.iter().any(same) && found.results.iter().any(of_a_graph);
        // The store comes last. When only what lies beside the part is read,
        // that says it too.
        self.update.geometry.stored_state = found.results.last().and_then(|r| r.state);
        for results in found.results {
            keys.extend(results.steps.iter().map(|s| s.key));
            if state.is_some() && results.state == state {
                self.publish_kept(&results);
                self.update.cache.put_back_saved(results);
            } else {
                self.update.cache.put_back(results);
            }
        }
        self.update.geometry.stored = Some((place.document, keys));
    }

    /// Whether the graphs wait for the update that follows, once: a file
    /// changed since its results were kept (another colour, another name)
    /// has them under keys only the update can tell. A graph run before it
    /// would be run for nothing.
    pub(crate) fn graphs_follow_update(&mut self) -> bool {
        std::mem::take(&mut self.update.geometry.unsure_graphs)
    }

    /// What graphs published when the document was saved is what formulas and
    /// other graphs read now: they do not run to be opened.
    fn publish_kept(&mut self, results: &Results) {
        let doc = &mut self.cx.doc;
        for kept in &results.steps {
            let (Some(id), Step::Graph { results, .. }) = (kept.feature, &kept.step) else {
                continue;
            };
            let Some(FeatureKind::Artisan(a)) = doc.feature(id).map(|f| &f.kind) else {
                continue;
            };
            let known = Arc::new(artisan::Results {
                stamp: Some(artisan::stamp(doc, id, a)),
                ..(**results).clone()
            });
            if let Some(FeatureKind::Artisan(a)) = doc.feature_mut(id).map(|f| &mut f.kind) {
                a.results = known;
            }
        }
    }

    /// After an update: results that were asked for anew replace the kept
    /// ones, also beside the file while the document is what the file says.
    pub(crate) fn renew_kept_geometry(&mut self, interrupted: bool) {
        if !interrupted && std::mem::take(&mut self.update.geometry.renewing) {
            let saved = !self.cx.doc.is_modified();
            let location = self.location.clone().filter(|_| saved);
            self.keep(location, saved);
        }
    }

    /// The document was stored at `location` as `text`: its results go
    /// along.
    pub(crate) fn keep_geometry_saved(&mut self, text: &str, location: &str) {
        let vaulted = self.update.geometry.vaulting.take();
        self.update.geometry.refused = None;
        if self.kept_geometry().is_none() {
            return;
        }
        let (state, vault) = match vaulted {
            Some(v) => (v.state, v.file),
            None => (state::of_text(text), None),
        };
        self.update.geometry.state = state;
        self.update.geometry.vault = vault;
        self.update.geometry.beside = None;
        // Results that are not whole do not take the place of whole ones.
        if !self.results_owed() && !self.cx.build.interrupted {
            self.keep_geometry_at(location.to_owned());
        }
    }

    /// The results of the document as it is stored at `location` go along.
    pub(crate) fn keep_geometry_at(&mut self, location: String) {
        self.keep(Some(location), true);
    }

    /// The document was opened: what that computed is there the next time.
    pub(crate) fn keep_geometry(&mut self) {
        self.keep(None, !self.cx.doc.is_modified());
    }

    /// Keeps the results the document has now: in the store when computing
    /// what it lacks took long enough, and beside the document at
    /// `location` when all of them did. `saved`: the document is the one of
    /// the file.
    fn keep(&mut self, location: Option<String>, saved: bool) {
        let Some((store, room)) = self.kept_geometry() else {
            return;
        };
        let mut results: Results = self.update.cache.latest();
        results.steps.retain(|s| step::can_be_kept(&s.step));
        results.state = self.update.geometry.state.filter(|_| saved);
        let took = |known: &HashSet<Key>| -> f64 {
            let lacking = results.steps.iter().filter(|s| !known.contains(&s.key));
            lacking.map(|s| s.ms).sum()
        };
        let place = Place {
            document: document_name(&self.cx.doc),
            variant: variant_name(&self.cx.doc),
            beside: location
                .filter(|_| self.keeps_beside() && store.is_worth(took(&HashSet::new())))
                .map(|l| state::beside(&l))
                .filter(|at| self.update.geometry.beside.as_ref() != Some(at)),
            vault: match saved && store.is_worth(took(&HashSet::new())) {
                true => self.update.geometry.vault.take(),
                false => None,
            },
        };
        let stored = self.update.geometry.stored.take();
        let known = stored
            .filter(|(document, _)| *document == place.document)
            .map(|(_, keys)| keys)
            .unwrap_or_default();
        // Another state with the same results (a new colour) is marked in the
        // store as well: an opening trusts what has the mark of the file.
        let marked = results.state.is_none()
            || results.state == self.update.geometry.stored_state
            || !store.is_worth(took(&HashSet::new()));
        let lacks = store.is_worth(took(&known)) || !marked;
        if lacks {
            self.update.geometry.stored_state = results.state;
        }
        let keys = match lacks {
            true => results.steps.iter().map(|s| s.key).collect(),
            false => known,
        };
        self.update.geometry.stored = Some((place.document.clone(), keys));
        if place.beside.is_some() {
            self.update.geometry.beside.clone_from(&place.beside);
        }
        if lacks || place.beside.is_some() || place.vault.is_some() {
            store.write(place, lacks, results, room);
        }
    }

    /// Drops the kept results of every document (the option was switched
    /// off).
    pub(crate) fn drop_kept_geometry(&mut self) {
        self.update.geometry.stored = None;
        if let Some(store) = &self.update.geometry.store {
            store.clear();
        }
    }

    /// Computes every feature again, whatever was kept (Edit > Compute
    /// Again).
    pub(crate) fn compute_again(&mut self) {
        if let Some(store) = &self.update.geometry.store {
            store.remove(&document_name(&self.cx.doc));
        }
        self.update.geometry.stored = None;
        self.update.geometry.stored_state = None;
        self.update.geometry.beside = None;
        self.update.geometry.refused = None;
        self.update.geometry.renewing = true;
        self.update.cache = Default::default();
        self.update.force = true;
        self.built_from = None;
    }
}
