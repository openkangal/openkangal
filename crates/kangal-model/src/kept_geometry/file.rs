// SPDX-License-Identifier: AGPL-3.0-or-later
//! The results of one document as bytes (docs/format/kgeom.md): a head
//! with the version and the kernel they come from, the curves and surfaces,
//! the bodies, the results that name them, the display meshes, and a
//! checksum of all that.

use super::names::{read_body, write_body};
use super::{is_trusted, step, KeptStep, Results, FINGERPRINT};
use crate::body::Body;
use crate::build::{Form, Shape, ShapeData};
use crate::doc::FeatureId;
use crate::update::Key;
use kangal_kernel::parallel;
use kangal_kernel::stored::bytes::checksum;
use kangal_kernel::stored::pool::whole;
use kangal_kernel::stored::{mesh, sound, Damaged, Pool, PoolReader, Reader, Writer};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const MAGIC: &[u8; 8] = crate::name::mark::GEOMETRY;
/// The version written, and the only one read. An earlier program's file of it
/// opens as it was saved: the fingerprint says whose kernel made the results.
const VERSION: u32 = 1;
const SUM: usize = 8;

/// A record of its own, so that a value that cannot be kept spoils only
/// itself.
fn record(write: impl FnOnce(&mut Writer)) -> Option<Vec<u8>> {
    let mut w = Writer::default();
    write(&mut w);
    w.finish()
}

/// `None` when there is nothing to keep.
pub(super) fn encode(results: &Results) -> Option<Vec<u8>> {
    encode_as(results, FINGERPRINT)
}

fn encode_as(results: &Results, fingerprint: &str) -> Option<Vec<u8>> {
    let mut pool = Pool::default();
    let mut bodies: Vec<Vec<u8>> = Vec::new();
    // The place of every body by its address: `results` holds them all.
    let mut places: HashMap<*const Body, Option<usize>> = HashMap::new();
    let mut steps: Vec<Vec<u8>> = Vec::new();
    // The states of bodies that can be shown again.
    let mut states: HashSet<Key> = HashSet::new();
    for kept in &results.steps {
        if !step::can_be_kept(&kept.step) {
            continue;
        }
        for body in step::bodies(&kept.step) {
            places.entry(Arc::as_ptr(body)).or_insert_with(|| {
                // One that would not be used is not kept either.
                sound::body(&body.solid).ok()?;
                bodies.push(record(|w| write_body(w, &mut pool, body))?);
                Some(bodies.len() - 1)
            });
        }
        let place = |b: &Arc<Body>| places.get(&Arc::as_ptr(b)).copied().flatten();
        if step::bodies(&kept.step).any(|b| place(b).is_none()) {
            continue;
        }
        let written = record(|w| {
            w.u128(kept.key.0);
            w.f64(kept.ms);
            // 0: not known.
            w.number(kept.feature.map_or(0, |f| f.0.saturating_add(1)));
            w.flag(kept.earlier);
            step::write(w, &kept.step, &|b| place(b).unwrap_or_default());
        });
        if written.is_some() && step::result(&kept.step).is_some() {
            states.insert(kept.key);
        }
        steps.extend(written);
    }
    if steps.is_empty() {
        return None;
    }
    let shapes: Vec<Vec<u8>> = results
        .shapes
        .iter()
        // An imported mesh is in the document.
        .filter(|(key, shape)| states.contains(key) && !shape.is_mesh())
        .filter_map(|(key, shape)| {
            record(|w| {
                w.u128(key.0);
                w.number(shape.feature.0);
                mesh::write(w, &shape.mesh.lent());
            })
        })
        .collect();
    let mut w = Writer::default();
    w.raw(MAGIC);
    w.u32(VERSION);
    w.text(fingerprint);
    w.flag(results.state.is_some());
    w.raw(&results.state.unwrap_or_default().to_le_bytes());
    pool.write(&mut w);
    w.records(bodies.iter().map(Vec::as_slice));
    w.records(steps.iter().map(Vec::as_slice));
    w.records(shapes.iter().map(Vec::as_slice));
    let mut bytes = w.finish()?;
    let sum = checksum(&bytes);
    bytes.extend(sum.to_le_bytes());
    Some(bytes)
}

/// The results in `bytes`, or why they are not used.
pub(super) fn decode(bytes: &[u8]) -> Result<Results, &'static str> {
    if !bytes.starts_with(MAGIC) || bytes.len() < MAGIC.len() + SUM {
        return Err("not such a file");
    }
    let (body, sum) = bytes.split_at(bytes.len() - SUM);
    if checksum(body).to_le_bytes() != sum {
        return Err("damaged");
    }
    let mut r = Reader::new(&body[MAGIC.len()..]);
    if r.u32() != Ok(VERSION) {
        return Err("written by another version");
    }
    read(&mut r).map_err(|Damaged(why)| why)
}

fn read(r: &mut Reader) -> Result<Results, Damaged> {
    // Results of another kernel are what was saved: they are used, and
    // known as such.
    let of_earlier = !is_trusted(r.text()?);
    let known = r.flag()?;
    let mut state = [0; 8];
    for byte in &mut state {
        *byte = r.u8()?;
    }
    let state = known.then_some(u64::from_le_bytes(state));
    let pool = PoolReader::read(r)?;
    let records = r.records()?;
    let bodies: Vec<Arc<Body>> = each(&records, |r| read_body(r, &pool).map(Arc::new))?;
    // Anybody can write a file with a right sum. What rests on a body that
    // does not hold together is left out, and so computed.
    let found = parallel::map(bodies.len(), |i| sound::body(&bodies[i].solid).err());
    let unsound: HashMap<*const Body, Damaged> = (bodies.iter().zip(found))
        .filter_map(|(b, why)| Some((Arc::as_ptr(b), why?)))
        .collect();
    let mut steps = each(&r.records()?, |r| {
        let (key, ms) = (Key(r.u128()?), r.f64()?);
        if ms < 0.0 {
            return Err(Damaged("a time below 0"));
        }
        let feature = r.number()?.checked_sub(1).map(FeatureId);
        let earlier = r.flag()? || of_earlier;
        Ok(KeptStep {
            key,
            step: step::read(r, &bodies, earlier)?,
            ms,
            feature,
            earlier,
        })
    })?;
    let mut odd = None;
    let mut left_out: HashSet<Key> = HashSet::new();
    steps.retain(|s| {
        let why = step::bodies(&s.step).find_map(|b| unsound.get(&Arc::as_ptr(b)));
        if let Some(Damaged(why)) = why {
            odd = odd.or(Some(*why));
            left_out.insert(s.key);
        }
        why.is_none()
    });
    let states: HashMap<Key, &Arc<Body>> = steps
        .iter()
        .filter_map(|s| Some((s.key, step::result(&s.step)?)))
        .collect();
    // A body is shown as its last feature left it; the shape of one whose
    // last feature failed is made again.
    let shapes = each(&r.records()?, |r| {
        let (key, feature) = (Key(r.u128()?), FeatureId(r.number()?));
        let Some(body) = states.get(&key) else {
            // Its record is not read to its end: nobody wants it.
            r.skip();
            return match left_out.contains(&key) {
                true => Ok(None),
                false => Err(Damaged("a shape of no body")),
            };
        };
        let solid = &body.solid;
        let mesh = mesh::read(r, solid.faces.len(), solid.edges.len())?;
        if !sound::is_mesh_of(&mesh, solid) {
            // The body is drawn anew.
            return Ok(None);
        }
        let form = Form::new(mesh, &solid.vertices);
        Ok(Some((
            key,
            Shape::new(ShapeData {
                feature,
                solid: solid.clone(),
                mesh: form.mesh(),
                faces: body.faces.clone(),
                merged: body.merged.clone(),
                lone: body.lone.clone(),
                moved: None,
                index: form.index(),
                from: None,
            }),
        )))
    })?;
    r.end()?;
    Ok(Results {
        steps,
        shapes: shapes.into_iter().flatten().collect(),
        state,
        odd,
    })
}

/// `bytes` as a program with another kernel, whose features have other
/// content keys, would have written them (tests).
#[doc(hidden)]
pub fn of_another_program(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut results = decode(bytes).ok()?;
    let steps = results.steps.iter_mut().map(|s| &mut s.key);
    let shapes = results.shapes.iter_mut().map(|s| &mut s.0);
    steps.chain(shapes).for_each(|key| key.0 ^= 0x5a5a);
    encode_as(&results, "another kernel")
}

/// Every record read, on all threads.
fn each<T: Send>(
    records: &[&[u8]],
    read: impl Fn(&mut Reader) -> Result<T, Damaged> + Sync,
) -> Result<Vec<T>, Damaged> {
    parallel::map(records.len(), |i| whole(records[i], &read))
        .into_iter()
        .collect()
}

#[cfg(test)]
#[path = "sample_tests.rs"]
mod sample_tests;
#[cfg(test)]
#[path = "file_tests.rs"]
mod tests;
