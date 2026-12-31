// SPDX-License-Identifier: AGPL-3.0-or-later
//! The results files of open analyses (docs/format/kresults.md): written
//! beside a document after it was saved, read after it was opened. The
//! front end does the file work ([`Workspace::take_results_file`]) and may
//! leave it out (a browser has no folder to write beside a document):
//! without the file only the pictures are missing until the next Compute.

use super::{DocumentId, Workspace};
use crate::analysis_results::{
    decode, encode, location, meshes_in, with_meshes, Entry, KeptMesh, MeshOf,
};
use crate::analysis_source::Sources;
use crate::options::table::KEEP_MESHES;
use kangal_analysis::Meshed;
use std::collections::BTreeMap;
use std::sync::Arc;

/// What a front end is asked to do with a results file.
#[derive(Clone, Debug, PartialEq)]
pub enum ResultsFile {
    /// Store the bytes there, whole or not at all (a temporary file, then a
    /// rename). A failure is no error of the document's save.
    Write { location: String, bytes: Vec<u8> },
    /// Read the file there, if there is one, and give it to
    /// [`Workspace::results_read`].
    Read {
        document: DocumentId,
        location: String,
    },
}

impl Workspace {
    /// The next results file to write or read. Front ends ask after their
    /// other file work, before they wait for the user again.
    pub fn take_results_file(&mut self) -> Option<ResultsFile> {
        self.results.pop_front()
    }

    /// Document `id` was stored at `at`: its fields go beside it. Only
    /// those of the solutions in the document: others would be of a state
    /// that is not saved.
    pub(super) fn save_results(&mut self, id: DocumentId, at: &str) {
        let Some(i) = self.index(id) else { return };
        let cx = &self.docs[i].session.cx;
        let Some(a) = cx.doc.analysis() else { return };
        let entry = |s: &crate::analysis::Study| -> Option<Entry> {
            let stamp = &s.solution.as_ref()?.stamp;
            let fields = cx.analysis.fields(s.id, stamp)?;
            Some((s.id, stamp.clone(), fields))
        };
        let entries: Vec<Entry> = a.studies.iter().filter_map(entry).collect();
        if !entries.is_empty() {
            let mut bytes = encode(&cx.doc.meta.id, &entries);
            if cx.options.flag(&KEEP_MESHES) {
                let solved = |study, stamp: &str| {
                    entries
                        .iter()
                        .any(|(id, own, _)| *id == study && own == stamp)
                };
                bytes = with_meshes(bytes, &meshes_of(&cx.analysis, solved));
            }
            let location = location(at);
            self.results
                .push_back(ResultsFile::Write { location, bytes });
        }
    }

    /// Document `id` was opened: its results file is asked for.
    pub(super) fn look_for_results(&mut self, id: DocumentId) {
        let Some(i) = self.index(id) else { return };
        let s = &self.docs[i].session;
        let solved = |a: &crate::analysis::Analysis| a.studies.iter().any(|s| s.solution.is_some());
        if let (Some(at), true) = (&s.location, s.cx.doc.analysis().is_some_and(solved)) {
            let location = location(at);
            self.results.push_back(ResultsFile::Read {
                document: id,
                location,
            });
        }
    }

    /// The front end read the results file of `document` (`None`: there is
    /// none). One that cannot be used is passed over: the pictures are not
    /// computed then, the document is as good as before.
    pub fn results_read(&mut self, document: DocumentId, bytes: Option<&[u8]>) {
        let (Some(i), Some(bytes)) = (self.index(document), bytes) else {
            return;
        };
        let s = &mut self.docs[i].session;
        match decode(bytes, &s.cx.doc.meta.id) {
            Ok(entries) => {
                for (study, stamp, fields) in entries {
                    // What was computed since the open is newer.
                    let results = &mut s.cx.analysis.results;
                    results.entry(study).or_insert((stamp, fields));
                }
                take_meshes(&mut s.cx.analysis, meshes_in(bytes));
                s.refresh();
            }
            Err(why) => {
                log::warn!(target: "kangal_core::analysis", "results file not used: {why}");
            }
        }
    }
}

/// The volume meshes of `sources` to keep; of a refinement only those of a
/// solution that is `solved`.
fn meshes_of(sources: &Sources, solved: impl Fn(u64, &str) -> bool) -> Vec<KeptMesh> {
    let kept = |of, stamp: &String, mesh: &Arc<Meshed>| KeptMesh {
        of,
        stamp: stamp.clone(),
        mesh: mesh.clone(),
    };
    let mut out = Vec::new();
    out.extend(sources.mesh.iter().map(|(s, m)| kept(MeshOf::Solid, s, m)));
    let bodies = sources.body_meshes.iter();
    out.extend(bodies.map(|(s, m)| kept(MeshOf::Body, s, m)));
    for (&study, (stamp, meshes)) in &sources.refined {
        if solved(study, stamp) {
            let of = |place| MeshOf::Refined { study, place };
            let own = meshes.iter().enumerate();
            out.extend(own.map(|(place, m)| kept(of(place), stamp, m)));
        }
    }
    out
}

/// Puts `meshes` where a computation leaves them; what was made since the
/// document opened is newer.
fn take_meshes(sources: &mut Sources, meshes: Vec<KeptMesh>) {
    let mut refined: BTreeMap<u64, (String, Vec<_>)> = BTreeMap::new();
    let mut whole = true;
    for m in meshes {
        match m.of {
            MeshOf::Solid => {
                sources.mesh.get_or_insert((m.stamp, m.mesh));
            }
            MeshOf::Body => {
                sources.body_meshes.entry(m.stamp).or_insert(m.mesh);
            }
            MeshOf::Refined { study, place } => {
                let own = refined.entry(study).or_insert((m.stamp, Vec::new()));
                // One that is missing would shift the bodies after it.
                whole &= own.1.len() == place;
                own.1.push(m.mesh);
            }
        }
    }
    for (study, own) in refined.into_iter().filter(|_| whole) {
        sources.refined.entry(study).or_insert(own);
    }
}
