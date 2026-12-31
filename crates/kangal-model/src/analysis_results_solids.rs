// SPDX-License-Identifier: AGPL-3.0-or-later
//! The volume meshes in a results file (docs/format/kresults.md, "The
//! volume meshes"): sections, probes and the quality of a solution need the
//! elements inside, and the next computation on the same mesh need not make
//! it again. They stand between the values of the studies and the walls and
//! rooms, which a reader without them finds from the end of the file.

use super::{bytes_beside, checksum, Header, HEAD, SUM};
use crate::analysis::ItemId;
use kangal_analysis::Meshed;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// How the bytes of a mesh are laid out. A change of them is another form: a
/// mesh of a form not known here is passed over.
const FORM: u32 = 1;

/// What a kept mesh is the mesh of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeshOf {
    /// The one solid that is analysed.
    Solid,
    /// One body of several.
    Body,
    /// Body `place` of what the refinement of `study` ended with.
    Refined { study: ItemId, place: usize },
}

/// A volume mesh with the stamp of what it was made from.
#[derive(Clone, Debug)]
pub struct KeptMesh {
    pub of: MeshOf,
    pub stamp: String,
    pub mesh: Arc<Meshed>,
}

#[derive(Serialize, Deserialize)]
struct SolidHeader {
    of: MeshOf,
    stamp: String,
    form: u32,
    bytes: usize,
}

/// Only what a header says of volume meshes. One that is not understood
/// (`of` something new) is no reason to pass over the others.
#[derive(Deserialize)]
struct Solids {
    #[serde(default)]
    solids: Vec<serde_json::Value>,
}

/// The header of `file` and where the bytes after it begin.
fn header_of(file: &[u8]) -> Option<(&[u8], usize)> {
    let length = file.get(HEAD - 4..HEAD)?.try_into().ok()?;
    let end = HEAD.checked_add(u32::from_le_bytes(length) as usize)?;
    Some((file.get(HEAD..end)?, end))
}

/// The end of the values of the studies, or of the volume meshes after them.
fn end_of_meshes(file: &[u8], header: &[u8], start: usize) -> Option<usize> {
    let known: Header = serde_json::from_slice(header).ok()?;
    let end = file.len().checked_sub(SUM)?;
    let at = end.checked_sub(bytes_beside(&known)?)?;
    (at >= start).then_some(at)
}

/// The results file `file`, as [`super::encode`] wrote it, with `meshes`. A
/// mesh that cannot be written is left out.
pub fn with_meshes(file: Vec<u8>, meshes: &[KeptMesh]) -> Vec<u8> {
    let written = meshes.iter().filter_map(|m| Some((m, m.mesh.to_bytes()?)));
    let written: Vec<(&KeptMesh, Vec<u8>)> = written.collect();
    if written.is_empty() {
        return file;
    }
    insert(&file, &written).unwrap_or(file)
}

fn insert(file: &[u8], meshes: &[(&KeptMesh, Vec<u8>)]) -> Option<Vec<u8>> {
    let (header, start) = header_of(file)?;
    let at = end_of_meshes(file, header, start)?;
    let solids = meshes.iter().map(|(m, bytes)| SolidHeader {
        of: m.of,
        stamp: m.stamp.clone(),
        form: FORM,
        bytes: bytes.len(),
    });
    let solids: Vec<SolidHeader> = solids.collect();
    let mut all: serde_json::Value = serde_json::from_slice(header).ok()?;
    all["solids"] = serde_json::to_value(solids).ok()?;
    let header = serde_json::to_vec(&all).ok()?;

    let more: usize = meshes.iter().map(|m| m.1.len()).sum();
    let mut out = Vec::with_capacity(file.len() + more + header.len());
    out.extend(&file[..HEAD - 4]);
    out.extend(u32::try_from(header.len()).ok()?.to_le_bytes());
    out.extend(header);
    out.extend(&file[start..at]);
    meshes.iter().for_each(|m| out.extend(&m.1));
    out.extend(&file[at..file.len() - SUM]);
    let sum = checksum(&out);
    out.extend(sum.to_le_bytes());
    Some(out)
}

/// The volume meshes in `file`, which [`super::decode`] has taken. What is
/// not known here or does not hold together is passed over: the mesh is made
/// again when it is needed.
pub fn meshes_in(file: &[u8]) -> Vec<KeptMesh> {
    read(file).unwrap_or_default()
}

fn read(file: &[u8]) -> Option<Vec<KeptMesh>> {
    let (header, start) = header_of(file)?;
    let own: Solids = serde_json::from_slice(header).ok()?;
    if own.solids.is_empty() {
        return None;
    }
    let size = |s: &serde_json::Value| usize::try_from(s.get("bytes")?.as_u64()?).ok();
    let sizes: Option<Vec<usize>> = own.solids.iter().map(size).collect();
    let sizes = sizes?;
    let sum = sizes.iter().try_fold(0_usize, |a, b| a.checked_add(*b))?;
    let end = end_of_meshes(file, header, start)?;
    let mut at = end.checked_sub(sum).filter(|a| *a >= start)?;
    let mut out = Vec::new();
    for (solid, size) in own.solids.into_iter().zip(sizes) {
        let bytes = &file[at..at + size];
        at += size;
        let known = serde_json::from_value::<SolidHeader>(solid).ok();
        let Some(known) = known.filter(|s| s.form == FORM) else {
            continue;
        };
        match Meshed::from_bytes(bytes) {
            Ok(mesh) if mesh.elements() == 0 => {}
            Ok(mesh) => out.push(KeptMesh {
                of: known.of,
                stamp: known.stamp,
                mesh: Arc::new(mesh),
            }),
            Err(why) => {
                log::warn!(target: "kangal_core::analysis", "a kept mesh is not used: {why:?}");
            }
        }
    }
    Some(out)
}

#[cfg(test)]
#[path = "analysis_results_solids_tests.rs"]
mod tests;
