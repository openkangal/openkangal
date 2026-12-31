// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pairs side by side (docs/design/shape-compare.md, "A pair"): faces
//! first, which settle all that did not change, then the exact material of
//! what did, each pair with its own time limit.

use super::pairs::pairs;
use super::{faces, Body, Comparison, FacesOnly, Pieces, Row, Side, Status, TRACE};
use crate::build::{Form, Shape, ShapeData};
use crate::doc::FeatureId;
use crate::naming::{FaceName, Role};
use crate::progress;
use crate::sketch::ElementId;
use glam::DVec3;
use kangal_kernel::boolean::{self, BooleanError, BooleanResult};
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::measure::solid_properties;
use kangal_kernel::transform::Transform;
use kangal_kernel::{interrupt, parallel, tess};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long the material of one of several pairs may take. A pair alone
/// takes as long as it needs; Cancel stops it.
const PAIR_LIMIT: Duration = Duration::from_secs(60);

/// Compares two sides. `None`: the operation running on this thread
/// (`progress`) was cancelled.
pub fn compare(old: &Side, new: &Side) -> Option<Comparison> {
    let seen = |all: &[Body], k: Option<usize>| k.is_some_and(|k| !all[k].hidden);
    let (shown, hidden): (Vec<_>, Vec<_>) = pairs(&old.bodies, &new.bodies)
        .into_iter()
        .partition(|(a, b)| seen(&old.bodies, *a) || seen(&new.bodies, *b));
    let of = |k: usize| {
        let (a, b) = shown[k];
        (a.map(|i| &old.bodies[i]), b.map(|j| &new.bodies[j]))
    };
    // The largest first: what takes longest does not start last.
    let size = |b: Option<&Body>| b.map_or(0, |b| b.shape.solid.faces.len());
    let mut order: Vec<usize> = (0..shown.len()).collect();
    order.sort_by_key(|&k| (std::cmp::Reverse(size(of(k).0) * size(of(k).1)), k));
    let operation = progress::current();
    let limit = (shown.len() > 1).then_some(PAIR_LIMIT);
    let ended = Mutex::new(0);
    let mut rows = parallel::map_in_order(&order, |k| {
        let (a, b) = of(k);
        let name = b.or(a).map_or("", |x| x.name.as_str());
        let report = |more: usize| {
            if let Some(p) = &operation {
                let mut n = ended.lock().unwrap_or_else(|e| e.into_inner());
                *n += more;
                p.step("progress_compare", name, *n, shown.len());
            }
        };
        report(0);
        let _check = interrupt::install(check(limit, operation.clone()));
        let row = match (a, b) {
            (Some(a), Some(b)) => both_sides(a, b),
            (a, b) => one_side(a, b),
        };
        report(1);
        row
    });
    if operation.is_some_and(|p| p.cancelled()) {
        return None;
    }
    rows.sort_by_key(|r| r.status == Status::Same);
    let notes = [old, new].into_iter().flat_map(|side| {
        let title = &side.title;
        side.notes.iter().map(move |n| format!("{title}: {n}"))
    });
    Some(Comparison {
        old_title: old.title.clone(),
        new_title: new.title.clone(),
        rows,
        hidden: hidden.len(),
        notes: notes.collect(),
    })
}

/// A body only one of the sides has.
fn one_side(old: Option<&Body>, new: Option<&Body>) -> Row {
    let faces = |b: Option<&Body>| b.map_or(0, |b| b.shape.solid.faces.len());
    Row {
        name: new.or(old).map_or(String::new(), |b| b.name.clone()),
        status: match new {
            Some(_) => Status::Added,
            None => Status::Missing,
        },
        old: old.map(|b| b.shape.clone()),
        new: new.map(|b| b.shape.clone()),
        shift: 0.0,
        changed_old: vec![true; faces(old)],
        changed_new: vec![true; faces(new)],
        pieces: None,
        faces_only: None,
    }
}

/// What takes a body from its place in the older side to that in the newer;
/// `None`: it is where it was.
fn motion(old: &Body, new: &Body) -> Option<Transform> {
    let by = old.at.inverse().then(&new.at);
    let still = Transform::identity();
    let turned = by.rot.to_cols_array().into_iter();
    let turned = turned.zip(still.rot.to_cols_array());
    // A turn moves what is far from the origin: 1e-9 is a micrometre in a
    // kilometre.
    let rests =
        by.translation.length() <= 1e-6 && turned.clone().all(|(a, b)| (a - b).abs() < 1e-9);
    (!rests).then_some(by)
}

/// `shape` moved by `t`.
pub(crate) fn moved(shape: &Shape, t: &Transform) -> Shape {
    let solid = shape.solid.transformed(t);
    Shape::new(ShapeData {
        feature: shape.feature,
        solid,
        mesh: shape.mesh.placed(t),
        faces: shape.faces.clone(),
        merged: shape.merged.clone(),
        lone: shape.lone.clone(),
        moved: Some(shape.moved.map_or(*t, |own| own.then(t))),
        index: shape.index.placed(t),
        from: Some(shape.moved_from(t)),
    })
}

/// A piece of material as a shape. Its faces are named by their number only:
/// it is looked at, never picked.
pub(super) fn made(solid: Solid, feature: FeatureId) -> Shape {
    let mesh = tess::tessellate(&solid);
    let form = Form::new(mesh, &solid.vertices);
    let name = |k| FaceName::new(feature, Role::Side, ElementId(0), k as u32);
    Shape::new(ShapeData {
        feature,
        faces: (0..solid.faces.len()).map(name).collect(),
        solid,
        mesh: form.mesh(),
        merged: Vec::new(),
        lone: Vec::new(),
        moved: None,
        index: form.index(),
        from: None,
    })
}

fn both_sides(old: &Body, new: &Body) -> Row {
    let by = motion(old, new);
    let here = match &by {
        Some(t) => moved(&old.shape, t),
        None => old.shape.clone(),
    };
    let shift = by.map_or(0.0, |t| {
        let middle = old.shape.mesh.bounds().map(|(lo, hi)| (lo + hi) / 2.0);
        let middle = middle.unwrap_or(DVec3::ZERO);
        t.point(middle).distance(middle)
    });
    let (b, kinds) = (&new.shape, [here.solid.kind(), new.shape.solid.kind()]);
    let mut row = Row {
        name: new.name.clone(),
        status: Status::Same,
        old: Some(old.shape.clone()),
        new: Some(b.clone()),
        shift,
        changed_old: vec![false; here.solid.faces.len()],
        changed_new: vec![false; b.solid.faces.len()],
        pieces: None,
        faces_only: None,
    };
    let meshes = [here.is_mesh(), b.is_mesh()];
    let lines = |s: &Shape| s.solid.faces.is_empty() && !s.is_mesh();
    let differs = if Shape::ptr_eq(&here, b) {
        false
    } else if meshes == [true, true] {
        !faces::same_mesh(&here.mesh, &b.mesh)
    } else if lines(&here) && lines(b) {
        !faces::same_lines(&here.solid, &b.solid)
    } else if kinds[0] != kinds[1] || meshes[0] != meshes[1] {
        row.changed_old.fill(true);
        row.changed_new.fill(true);
        true
    } else if here.solid == b.solid {
        false
    } else {
        let found = faces::changed((&here.solid, &here.mesh), (&b.solid, &b.mesh));
        (row.changed_old, row.changed_new) = found;
        row.changed_old.contains(&true) || row.changed_new.contains(&true)
    };
    let mut material = differs;
    if differs {
        let solids = kinds == [Some(BodyKind::Solid); 2] && meshes == [false, false];
        match solids.then(|| pieces(&here, b)) {
            None => row.faces_only = Some(FacesOnly::NoSolid),
            Some(Err(why)) => row.faces_only = Some(why),
            // The same material, its faces divided in another way.
            Some(Ok(p)) if p.removed <= TRACE && p.added <= TRACE => material = false,
            Some(Ok(p)) => row.pieces = Some(p),
        }
    }
    row.status = match (material, by.is_some()) {
        (false, false) => Status::Same,
        (true, false) => Status::Changed,
        (false, true) => Status::Moved,
        (true, true) => Status::MovedAndChanged,
    };
    row
}

/// Are `old` and `new`, two solids in one frame, the same material, however
/// their faces are divided? What cannot be told apart in the usual time is
/// not said to be the same.
pub fn same_material(old: &Solid, new: &Solid) -> bool {
    if old == new {
        return true;
    }
    let _check = interrupt::install(check(Some(PAIR_LIMIT), progress::current()));
    let [a, b] = [old, new].map(|s| made(s.clone(), FeatureId(0)));
    let (gone, come) = faces::changed((&a.solid, &a.mesh), (&b.solid, &b.mesh));
    if !gone.contains(&true) && !come.contains(&true) {
        return true;
    }
    pieces(&a, &b).is_ok_and(|p| p.removed <= TRACE && p.added <= TRACE)
}

/// The material of `old` and `new`, both solids at one place, told apart.
fn pieces(old: &Shape, new: &Shape) -> Result<Pieces, FacesOnly> {
    type Operation = fn(&Solid, &Solid) -> Result<BooleanResult, BooleanError>;
    let piece = |of: Operation, a: &Shape, b: &Shape| {
        let made_of = of(&a.solid, &b.solid);
        // What a stopped operation returns means nothing.
        if interrupt::stopped() {
            return Err(FacesOnly::Slow);
        }
        let solid = match made_of {
            Ok(BooleanResult::Solid { solid, .. }) => solid,
            Ok(BooleanResult::Empty) => return Ok(None),
            Err(_) => return Err(FacesOnly::Refused),
        };
        let volume = solid_properties(&solid).ok_or(FacesOnly::Refused)?.volume;
        Ok((volume > TRACE).then(|| (made(solid, new.feature), volume)))
    };
    let only_old = piece(boolean::subtract, old, new)?;
    let only_new = piece(boolean::subtract, new, old)?;
    let both = piece(boolean::intersect, new, old)?;
    let volume = |p: &Option<(Shape, f64)>| p.as_ref().map_or(0.0, |p| p.1);
    Ok(Pieces {
        removed: volume(&only_old),
        added: volume(&only_new),
        only_old: only_old.map(|p| p.0),
        only_new: only_new.map(|p| p.0),
        both: both.map(|p| p.0),
    })
}

/// What stops a pair: Cancel of the operation, or its time limit.
fn check(
    limit: Option<Duration>,
    operation: Option<Arc<progress::Progress>>,
) -> Option<interrupt::Check> {
    let late = deadline(limit);
    if late.is_none() && operation.is_none() {
        return None;
    }
    Some(Arc::new(move || {
        operation.as_ref().is_some_and(|p| p.cancelled()) || late.as_ref().is_some_and(|f| f())
    }))
}

#[cfg(not(target_arch = "wasm32"))]
fn deadline(limit: Option<Duration>) -> Option<impl Fn() -> bool + Send + Sync> {
    let end = std::time::Instant::now().checked_add(limit?)?;
    Some(move || std::time::Instant::now() >= end)
}

/// The web build has no clock here: its pairs run to their end.
#[cfg(target_arch = "wasm32")]
fn deadline(_: Option<Duration>) -> Option<fn() -> bool> {
    None
}
