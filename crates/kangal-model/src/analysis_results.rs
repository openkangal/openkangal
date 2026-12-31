// SPDX-License-Identifier: AGPL-3.0-or-later
//! The results file beside an analysis document (docs/format/
//! kresults.md): the fields of its solutions, so that their pictures
//! survive a reopen. The document never needs it: a file that is missing,
//! damaged, of a newer version or of another document leaves the numbers of
//! the document and nothing else. Each study's fields carry the stamp of
//! what they were computed from; they are used only for the solution with
//! the same stamp (`analysis_state::current_fields`).
//!
//! Layout: magic, version, length of a JSON header, the header, the arrays
//! it lists (32-bit, little endian), and a checksum of everything before
//! it. Values are fields for pictures; the exact numbers are in the
//! document.

#[path = "analysis_results_room.rs"]
mod room;
#[path = "analysis_results_solids.rs"]
mod solids;

pub use solids::{meshes_in, with_meshes, KeptMesh, MeshOf};

use crate::analysis::{FieldId, FieldValues, ItemId};
use crate::analysis_fields::{Fields, GoingOn, Skin, Step};
use glam::DVec3;
use kangal_kernel::stored::bytes::checksum;
use room::Beside;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The file extension, without the dot.
pub const EXTENSION: &str = crate::name::ending::RESULTS;
const MAGIC: &[u8; 8] = crate::name::mark::RESULTS;
pub const VERSION: u32 = 1;
/// Magic, version and length of the header.
const HEAD: usize = 16;
const SUM: usize = 8;

/// The fields of one study.
pub type Entry = (ItemId, String, Arc<Fields>);

/// Where the results of the document at `location` are.
pub fn location(document: &str) -> String {
    let own = format!(".{}", crate::analysis::EXTENSION);
    let stem = document.strip_suffix(own.as_str()).unwrap_or(document);
    format!("{stem}.{EXTENSION}")
}

#[derive(Serialize, Deserialize)]
struct Header {
    /// The permanent id of the document.
    document: String,
    /// The numbers of the arrays have 64 bits: only between two processes,
    /// never in a file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    whole: bool,
    meshes: Vec<MeshHeader>,
    studies: Vec<StudyHeader>,
}

#[derive(Serialize, Deserialize)]
struct MeshHeader {
    nodes: usize,
    triangles: usize,
    parabolic: bool,
    /// The faces of the solid the triangles lie on, in order: a face and how
    /// many triangles. Absent: not known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    faces: Vec<[u32; 2]>,
}

/// `faces` with equal neighbours counted.
fn runs(faces: &[u32]) -> Vec<[u32; 2]> {
    let mut out: Vec<[u32; 2]> = Vec::new();
    for f in faces {
        match out.last_mut().filter(|r| r[0] == *f) {
            Some(r) => r[1] += 1,
            None => out.push([*f, 1]),
        }
    }
    out
}

/// The faces of `runs`, when they are as many as there are `triangles`.
fn faces_of(runs: &[[u32; 2]], triangles: usize) -> Vec<u32> {
    let total: u64 = runs.iter().map(|r| u64::from(r[1])).sum();
    if total != triangles as u64 {
        return Vec::new();
    }
    let each = |r: &[u32; 2]| std::iter::repeat_n(r[0], r[1] as usize);
    runs.iter().flat_map(each).collect()
}

/// Rising numbers as rows: the first and how many.
fn rows(numbers: &[u32]) -> Vec<[u32; 2]> {
    let mut out: Vec<[u32; 2]> = Vec::new();
    for n in numbers {
        match out.last_mut().filter(|r| r[0] + r[1] == *n) {
            Some(r) => r[1] += 1,
            None => out.push([*n, 1]),
        }
    }
    out
}

/// The numbers in `rows`, which must rise and stay below `count`.
fn numbers(rows: &[[u32; 2]], count: usize) -> Result<Vec<u32>, &'static str> {
    let mut out = Vec::new();
    let mut from = 0;
    for &[first, many] in rows {
        let end = u64::from(first) + u64::from(many);
        if u64::from(first) < from || end > count as u64 {
            return Err("hidden triangles that are not there");
        }
        out.extend(first..end as u32);
        from = end;
    }
    Ok(out)
}

#[derive(Serialize, Deserialize)]
struct StudyHeader {
    study: ItemId,
    stamp: String,
    /// Index into `meshes`.
    mesh: usize,
    steps: Vec<StepHeader>,
}

#[derive(Serialize, Deserialize)]
struct StepHeader {
    /// Hz for a mode, 0 for a static case.
    at: f64,
    arrays: Vec<ArrayHeader>,
    /// The walls and the room of a flow.
    #[serde(default, skip_serializing_if = "Beside::is_empty")]
    beside: Beside,
    /// The triangles of the mesh that are not there in it: the first of a
    /// row and how many.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hidden: Vec<[u32; 2]>,
    /// The state a case can go on from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    going_on: Option<GoingOnHeader>,
}

#[derive(Serialize, Deserialize)]
struct GoingOnHeader {
    steps: usize,
    stamp: String,
    bytes: usize,
}

impl GoingOnHeader {
    fn of(step: &Step) -> Option<GoingOnHeader> {
        step.going_on.as_ref().map(|g| GoingOnHeader {
            steps: g.steps,
            stamp: g.stamp.clone(),
            bytes: g.state.len(),
        })
    }
}

/// An array of `components` values per node.
#[derive(Serialize, Deserialize)]
struct ArrayHeader {
    name: String,
    components: usize,
}

impl Header {
    /// The bytes of a number.
    fn width(&self) -> usize {
        match self.whole {
            true => 8,
            false => 4,
        }
    }
}

/// The arrays a step can have, with the numbers of components.
const DISPLACEMENT: (&str, usize) = ("displacement", 3);
const VON_MISES: (&str, usize) = ("von_mises", 1);
const STRESS: (&str, usize) = ("stress", 6);
const TEMPERATURE: (&str, usize) = ("temperature", 1);
const HEAT_FLUX: (&str, usize) = ("heat_flux", 3);
const VOLTAGE: (&str, usize) = ("voltage", 1);
const CURRENT: (&str, usize) = ("current_density", 3);
const LIFE: (&str, usize) = ("life", 1);
const DAMAGE: (&str, usize) = ("damage", 1);
const FATIGUE_SAFETY: (&str, usize) = ("fatigue_safety", 1);
const PLASTIC_STRAIN: (&str, usize) = ("plastic_strain", 1);
const FLOW_PRESSURE: (&str, usize) = ("flow_pressure", 1);
const WALL_SHEAR: (&str, usize) = ("wall_shear", 3);
const FILM: (&str, usize) = ("film", 1);
const CREEP_STRAIN: (&str, usize) = ("creep_strain", 1);
const CONTACT_PRESSURE: (&str, usize) = ("contact_pressure", 1);
const WORN_DEPTH: (&str, usize) = ("worn_depth", 1);
const RESERVE: (&str, usize) = ("strength_reserve", 1);
const FREE_STRAIN: (&str, usize) = ("free_strain", 1);

/// The arrays of `step` that are not empty, as they stand in the file: the
/// header names them and the values follow in the same order.
fn arrays(step: &Step) -> Vec<((&'static str, usize), Vec<f64>)> {
    let vectors = |all: &[DVec3]| all.iter().flat_map(DVec3::to_array).collect();
    let forms = step.forms.iter().map(|f| match f.along.is_empty() {
        true => ((f.of.0.id, 1), f.sizes.clone()),
        false => ((f.of.0.id, 3), vectors(&f.along)),
    });
    let mut out = vec![
        (DISPLACEMENT, vectors(&step.displacement)),
        (VON_MISES, step.von_mises.clone()),
        (STRESS, step.stress.iter().flatten().copied().collect()),
        (TEMPERATURE, step.temperature.clone()),
        (HEAT_FLUX, vectors(&step.flux)),
        (VOLTAGE, step.voltage.clone()),
        (CURRENT, vectors(&step.current)),
        (LIFE, step.life.clone()),
        (DAMAGE, step.damage.clone()),
        (FATIGUE_SAFETY, step.fatigue_safety.clone()),
        (PLASTIC_STRAIN, step.plastic_strain.clone()),
        (FLOW_PRESSURE, step.pressure.clone()),
        (WALL_SHEAR, vectors(&step.shear)),
        (FILM, step.film.clone()),
        (CREEP_STRAIN, step.creep_strain.clone()),
        (CONTACT_PRESSURE, step.contact_pressure.clone()),
        (WORN_DEPTH, step.worn_depth.clone()),
        (RESERVE, step.reserve.clone()),
        (FREE_STRAIN, step.free_strain.clone()),
    ];
    out.extend(forms);
    out.retain(|(_, values)| !values.is_empty());
    out
}

impl ArrayHeader {
    fn is(&self, (name, components): (&str, usize)) -> bool {
        self.name == name && self.components == components
    }
}

/// The bytes the walls and rooms of `header` take.
fn bytes_beside(header: &Header) -> Option<usize> {
    let steps = header.studies.iter().flat_map(|s| &s.steps);
    let sizes = steps.map(|s| s.beside.size(header.width()));
    sizes.reduce(|a, b| a?.checked_add(b?)).unwrap_or(Some(0))
}

/// The results file of document `id`.
pub fn encode(id: &str, entries: &[Entry]) -> Vec<u8> {
    encode_as(id, entries, false)
}

/// [`encode`] with every number as it is, for another process of this
/// program; [`decode`] reads it.
pub fn encode_whole(id: &str, entries: &[Entry]) -> Vec<u8> {
    encode_as(id, entries, true)
}

fn encode_as(id: &str, entries: &[Entry], whole: bool) -> Vec<u8> {
    // Studies on one mesh write it once.
    let mut skins: Vec<&Arc<Skin>> = Vec::new();
    let mut studies = Vec::new();
    for (study, stamp, fields) in entries {
        let same = |s: &&Arc<Skin>| Arc::ptr_eq(s, &fields.skin) || **s == fields.skin;
        let mesh = skins.iter().position(same).unwrap_or_else(|| {
            skins.push(&fields.skin);
            skins.len() - 1
        });
        let steps = fields.steps.iter().map(|s| StepHeader {
            at: s.at,
            hidden: rows(&s.hidden),
            arrays: (arrays(s).into_iter())
                .map(|((name, components), _)| ArrayHeader {
                    name: name.to_owned(),
                    components,
                })
                .collect(),
            beside: Beside::of(s),
            going_on: GoingOnHeader::of(s),
        });
        studies.push(StudyHeader {
            study: *study,
            stamp: stamp.clone(),
            mesh,
            steps: steps.collect(),
        });
    }
    let header = Header {
        document: id.to_owned(),
        whole,
        meshes: (skins.iter())
            .map(|s| MeshHeader {
                nodes: s.nodes.len(),
                triangles: s.triangles.len(),
                parabolic: s.parabolic,
                faces: runs(&s.faces),
            })
            .collect(),
        studies,
    };
    let header = serde_json::to_vec(&header).unwrap_or_default();

    let mut out = Vec::new();
    out.extend(MAGIC);
    out.extend(VERSION.to_le_bytes());
    out.extend((header.len() as u32).to_le_bytes());
    out.extend(header);
    for skin in &skins {
        put(&mut out, skin.nodes.iter().flat_map(DVec3::to_array), whole);
    }
    for n in skins.iter().flat_map(|s| s.triangles.iter().flatten()) {
        out.extend(n.to_le_bytes());
    }
    for step in entries.iter().flat_map(|e| &e.2.steps) {
        for (_, values) in arrays(step) {
            put(&mut out, values.into_iter(), whole);
        }
    }
    // A reader that does not know them finds what stands before them, and
    // from the end of the file what stands behind.
    let kept = entries.iter().flat_map(|e| &e.2.steps);
    for state in kept.filter_map(|s| s.going_on.as_ref()) {
        out.extend(&state.state);
    }
    for step in entries.iter().flat_map(|e| &e.2.steps) {
        room::write(&mut out, step, whole);
    }
    let sum = checksum(&out);
    out.extend(sum.to_le_bytes());
    out
}

fn put(out: &mut Vec<u8>, values: impl Iterator<Item = f64>, whole: bool) {
    match whole {
        true => values.for_each(|v| out.extend(v.to_le_bytes())),
        false => values.for_each(|v| out.extend((v as f32).to_le_bytes())),
    }
}

/// The version of the results file that begins with `bytes`; `None`: it is not
/// one.
pub fn version_of(bytes: &[u8]) -> Option<u32> {
    let version = bytes.strip_prefix(MAGIC)?.first_chunk::<4>()?;
    Some(u32::from_le_bytes(*version))
}

/// The entries of a results file of document `id`; else why it is not used
/// (for the log).
pub fn decode(bytes: &[u8], id: &str) -> Result<Vec<Entry>, &'static str> {
    if bytes.len() < HEAD + SUM || !bytes.starts_with(MAGIC) {
        return Err("not a results file");
    }
    let word = |at: usize| u32::from_le_bytes(std::array::from_fn(|i| bytes[at + i]));
    if word(8) > VERSION {
        return Err("written by a newer version");
    }
    if word(8) == 0 {
        return Err("of no version");
    }
    let (body, sum) = bytes.split_at(bytes.len() - SUM);
    if checksum(body).to_le_bytes() != sum {
        return Err("damaged");
    }
    let mut data = Data {
        left: &body[HEAD..],
        width: 4,
    };
    let header = data.take(word(12) as usize, 1)?;
    let header: Header =
        serde_json::from_slice(header).map_err(|_| "a header that cannot be read")?;
    if header.document != id {
        return Err("of another document");
    }
    data.width = header.width();
    let mut nodes_of = Vec::new();
    for m in &header.meshes {
        nodes_of.push(data.vectors(m.nodes)?);
    }
    let mut meshes: Vec<Arc<Skin>> = Vec::new();
    for (nodes, m) in nodes_of.into_iter().zip(&header.meshes) {
        let triangles: Vec<[u32; 3]> = (data.take(m.triangles, 12)?.chunks_exact(12))
            .map(|t| std::array::from_fn(|i| word_of(&t[4 * i..])))
            .collect();
        let known = |n: &u32| (*n as usize) < nodes.len();
        if !triangles.iter().flatten().all(known) {
            return Err("a triangle without its nodes");
        }
        meshes.push(Arc::new(Skin {
            nodes,
            triangles,
            parabolic: m.parabolic,
            faces: faces_of(&m.faces, m.triangles),
        }));
    }
    let beside = bytes_beside(&header).ok_or("too short")?;
    let mut out = Vec::new();
    // They stand after the values of all studies.
    let from = data.left.len().saturating_sub(beside);
    let mut behind = Data {
        left: &data.left[from..],
        ..data
    };
    // They follow the values of the last study.
    let mut waiting: Vec<([usize; 2], GoingOnHeader)> = Vec::new();
    for s in header.studies {
        let skin = meshes.get(s.mesh).ok_or("a study without its mesh")?;
        let count = skin.nodes.len();
        let mut steps = Vec::new();
        for step in s.steps {
            let mut read = Step {
                at: step.at,
                hidden: numbers(&step.hidden, skin.triangles.len())?,
                ..Step::default()
            };
            for a in &step.arrays {
                let is = |array| a.is(array);
                if is(DISPLACEMENT) {
                    read.displacement = data.vectors(count)?;
                } else if is(VON_MISES) {
                    read.von_mises = data.floats(count, 1)?.collect();
                } else if is(STRESS) {
                    let flat: Vec<f64> = data.floats(count, 6)?.collect();
                    let tensors = flat.chunks_exact(6);
                    read.stress = tensors.map(|c| std::array::from_fn(|i| c[i])).collect();
                } else if is(TEMPERATURE) {
                    read.temperature = data.floats(count, 1)?.collect();
                } else if is(LIFE) {
                    read.life = data.floats(count, 1)?.collect();
                } else if is(DAMAGE) {
                    read.damage = data.floats(count, 1)?.collect();
                } else if is(FATIGUE_SAFETY) {
                    read.fatigue_safety = data.floats(count, 1)?.collect();
                } else if is(PLASTIC_STRAIN) {
                    read.plastic_strain = data.floats(count, 1)?.collect();
                } else if is(FLOW_PRESSURE) {
                    read.pressure = data.floats(count, 1)?.collect();
                } else if is(FILM) {
                    read.film = data.floats(count, 1)?.collect();
                } else if is(WALL_SHEAR) {
                    read.shear = data.vectors(count)?;
                } else if is(HEAT_FLUX) {
                    read.flux = data.vectors(count)?;
                } else if is(VOLTAGE) {
                    read.voltage = data.floats(count, 1)?.collect();
                } else if is(CURRENT) {
                    read.current = data.vectors(count)?;
                } else if is(CREEP_STRAIN) {
                    read.creep_strain = data.floats(count, 1)?.collect();
                } else if is(CONTACT_PRESSURE) {
                    read.contact_pressure = data.floats(count, 1)?.collect();
                } else if is(WORN_DEPTH) {
                    read.worn_depth = data.floats(count, 1)?.collect();
                } else if is(RESERVE) {
                    read.reserve = data.floats(count, 1)?.collect();
                } else if is(FREE_STRAIN) {
                    read.free_strain = data.floats(count, 1)?.collect();
                } else if let Some(f) = FieldId::find(&a.name).filter(|_| a.components == 1) {
                    let sizes = data.floats(count, 1)?.collect();
                    read.forms.push(FieldValues::plain(f.0, sizes));
                } else if let Some(f) = FieldId::find(&a.name).filter(|_| a.components == 3) {
                    let along = data.vectors(count)?;
                    read.forms.push(FieldValues::directed(f.0, along));
                } else {
                    // An array this version does not know is stepped over.
                    let _unread = data.floats(count, a.components)?;
                }
            }
            step.beside.read(&mut behind, &mut read)?;
            waiting.extend(step.going_on.map(|g| ([out.len(), steps.len()], g)));
            steps.push(read);
        }
        let skin = skin.clone();
        out.push((s.study, s.stamp, Arc::new(Fields { skin, steps })));
    }
    for ([entry, step], g) in waiting {
        let state = data.take(g.bytes, 1)?.to_vec();
        let own: &mut Entry = &mut out[entry];
        if let Some(fields) = Arc::get_mut(&mut own.2) {
            fields.steps[step].going_on = Some(Arc::new(GoingOn {
                steps: g.steps,
                stamp: g.stamp,
                state,
            }));
        }
    }
    Ok(out)
}

fn word_of(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// What is left to read. Every length comes from the file: it is held
/// against what is there before anything is made of it.
struct Data<'a> {
    left: &'a [u8],
    /// The bytes of a number.
    width: usize,
}

impl<'a> Data<'a> {
    fn take(&mut self, count: usize, size: usize) -> Result<&'a [u8], &'static str> {
        let bytes = count.checked_mul(size).filter(|b| *b <= self.left.len());
        let (head, rest) = self.left.split_at(bytes.ok_or("too short")?);
        self.left = rest;
        Ok(head)
    }

    fn floats(
        &mut self,
        nodes: usize,
        components: usize,
    ) -> Result<impl Iterator<Item = f64> + 'a, &'static str> {
        let size = components.checked_mul(self.width).ok_or("too short")?;
        let bytes = self.take(nodes, size)?;
        let number = |b: &[u8]| match *b {
            [a, b, c, d] => f64::from(f32::from_le_bytes([a, b, c, d])),
            _ => f64::from_le_bytes(std::array::from_fn(|i| b[i])),
        };
        Ok(bytes.chunks_exact(self.width).map(number))
    }

    fn vectors(&mut self, count: usize) -> Result<Vec<DVec3>, &'static str> {
        let flat: Vec<f64> = self.floats(count, 3)?.collect();
        Ok(flat.chunks_exact(3).map(DVec3::from_slice).collect())
    }
}

#[cfg(test)]
#[path = "analysis_results_tests.rs"]
mod tests;
