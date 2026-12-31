// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads and restraints of a single solid, looked at by hand: is it held,
//! do the forces cancel, is one of them lost beside the others, and does the
//! mean stress alone pass the yield strength.

use super::{Doubt, Mend, Weight, Words};
use crate::analysis::{Analysis, Held, Item, Load, Study, StudyKind};
use crate::analysis_axes::in_part;
use crate::analysis_bodies::is_structure;
use crate::analysis_case::{faces, narrow, restraints};
use crate::analysis_source::Source;
use crate::analysis_state::material;
use crate::build::Shape;
use crate::i18n::tr;
use crate::units::Quantity as Q;
use glam::DVec3;

/// Below this part of the largest one a load is nothing.
const TINY: f64 = 1e-6;
/// Sections looked at between load and restraint.
const SECTIONS: usize = 24;
/// The display triangles of a round part enclose a little less than the part.
const SURELY: f64 = 1.05;

pub(super) fn doubts(a: &Analysis, study: &Study, source: &Source, words: Words) -> Vec<Doubt> {
    let mut out: Vec<Doubt> = Vec::new();
    let lang = words.lang;
    if cancels(study) {
        out.push(Doubt {
            id: "loads_cancel",
            weight: Weight::Look,
            text: tr(lang, "doubt_cancel").to_owned(),
            mend: None,
        });
    }
    out.extend(tiny(study).into_iter().map(|l| Doubt {
        id: "tiny_load",
        weight: Weight::LikelyWrong,
        text: tr(lang, "doubt_tiny").replacen("{}", &l.name, 1),
        mend: Some(Mend::Item(l.id)),
    }));
    if is_structure(a) {
        return out;
    }
    let Some(solid) = source.solid(a.mesh_of(study).body) else {
        return out;
    };
    let held = study.kind.about().held == Held::Must && !study.is_let_free();
    // Where one cannot be read, Compute says why.
    if let Some(holds) = restraints(a, study, solid)
        .ok()
        .filter(|r| held && !r.is_empty())
    {
        let free = kangal_analysis::free_motions(&solid.solid, &holds);
        if free > 0 {
            out.push(Doubt {
                id: "not_held",
                weight: Weight::Stops,
                text: tr(lang, "ana_why_free").replace("{}", &free.to_string()),
                mend: study.restraints.first().map(|r| Mend::Item(r.id)),
            });
        }
    }
    let yields = material(a, study, source).map_or(0.0, |m| m.yield_strength);
    let stress = mean_stress(a, study, solid).filter(|s| yields > 0.0 && *s > SURELY * yields);
    if let Some(stress) = stress {
        let f = words.f;
        out.push(Doubt {
            id: "yields_by_hand",
            weight: Weight::LikelyWrong,
            text: tr(lang, "doubt_yields")
                .replacen("{}", &f.result(Q::Pressure, stress), 1)
                .replacen("{}", &f.result(Q::Pressure, yields), 1),
            mend: study.acting_loads().next().map(|l| Mend::Item(l.id)),
        });
    }
    out
}

/// The force of a load whose sum is known without a mesh, N.
fn force(l: &Load) -> Option<DVec3> {
    match l {
        Load::DistributedForce(f) | Load::Bearing(f) => Some(DVec3::from(*f)),
        // Along the directions of a face it is not known here.
        Load::Remote {
            force,
            moment,
            axes,
            ..
        } if *moment == [0.0; 3] => {
            let own = axes.directions()?.map(DVec3::from);
            Some(in_part(own, *force))
        }
        _ => None,
    }
}

/// Do all loads of `study` have a known force, and add up to nothing?
fn cancels(study: &Study) -> bool {
    let all: Option<Vec<DVec3>> = study.acting_loads().map(|l| force(&l.what)).collect();
    let Some(all) = all.filter(|a| a.len() > 1 && study.inputs.is_empty()) else {
        return false;
    };
    let size: f64 = all.iter().map(|f| f.length()).sum();
    size > 0.0 && all.iter().sum::<DVec3>().length() < TINY * size
}

/// The loads that are nothing beside the largest one of the same kind; one of
/// zero is told by itself.
fn tiny(study: &Study) -> Vec<&Item<Load>> {
    let size = |l: &Load| match l {
        Load::Pressure(p) => Some((0, p.abs())),
        Load::NormalForce(f) => Some((1, f.abs())),
        l => force(l).map(|f| (1, f.length())),
    };
    let mut most = [0.0f64; 2];
    let mut sizes = Vec::new();
    // One that differs from place to place is not told by its number.
    for load in study.acting_loads().filter(|l| l.varies.is_none()) {
        if let (None, Some((kind, size))) = (study.given_to(load.id), size(&load.what)) {
            most[kind] = most[kind].max(size);
            sizes.push((load, kind, size));
        }
    }
    sizes.retain(|(_, kind, size)| *size > 0.0 && *size < TINY * most[*kind]);
    sizes.into_iter().map(|(load, ..)| load).collect()
}

/// The largest mean stress square to a section between the one force of a
/// static study and what holds it, MPa. The whole force goes through every
/// such section, so the stress somewhere in it is at least that.
fn mean_stress(a: &Analysis, study: &Study, solid: &Shape) -> Option<f64> {
    if study.kind != StudyKind::Static || !study.inputs.is_empty() {
        return None;
    }
    let mut loads = study.acting_loads();
    let (load, None) = (loads.next()?, loads.next()) else {
        return None;
    };
    let force = force(&load.what).filter(|f| f.length() > 0.0)?;
    let along = force.normalize();
    // How far the faces of an item reach along the force; none with an edge
    // or a corner, which this does not follow.
    let reach = |items: Vec<Vec<usize>>| {
        let on: Vec<usize> = items.into_iter().flatten().collect();
        let own = solid.mesh.tris.iter();
        let own = own.filter(|t| on.contains(&(t.face as usize)));
        let places = own.flat_map(|t| t.p).map(|p| p.dot(along));
        places.fold(None, |r: Option<[f64; 2]>, p| {
            let [lo, hi] = r.unwrap_or([p, p]);
            Some([lo.min(p), hi.max(p)])
        })
    };
    let supports = a.with_groups(&load.supports, &load.groups);
    let mut holds = Vec::new();
    for r in &study.restraints {
        let own = a.with_groups(&r.supports, &r.groups);
        if !narrow(solid, &own).is_empty() {
            return None;
        }
        holds.push(faces(solid, &own));
    }
    if !narrow(solid, &supports).is_empty() {
        return None;
    }
    let pulled = reach(vec![faces(solid, &supports)])?;
    let held = reach(holds)?;
    let [from, to] = match (held[1] < pulled[0], pulled[1] < held[0]) {
        (true, _) => [held[1], pulled[0]],
        (_, true) => [pulled[1], held[0]],
        _ => return None,
    };
    let at = |i: usize| from + (to - from) * (i as f64 + 0.5) / SECTIONS as f64;
    let triangles = || solid.mesh.tris.iter().map(|t| t.p);
    let areas = (0..SECTIONS).map(|i| section_area(triangles(), along, at(i)));
    let least = areas.filter(|a| *a > 0.0).fold(f64::INFINITY, f64::min);
    least.is_finite().then(|| force.length() / least)
}

/// The area a closed surface cuts out of the plane `n . p = at`, mm².
pub(super) fn section_area(triangles: impl Iterator<Item = [DVec3; 3]>, n: DVec3, at: f64) -> f64 {
    let mut twice = 0.0;
    for t in triangles {
        let away = t.map(|p| p.dot(n) - at);
        let mut ends: Vec<DVec3> = Vec::new();
        for (i, k) in [(0, 1), (1, 2), (2, 0)] {
            // A corner in the plane counts as above it, so nothing is counted
            // twice.
            if (away[i] >= 0.0) != (away[k] >= 0.0) {
                let part = away[i] / (away[i] - away[k]);
                ends.push(t[i].lerp(t[k], part));
            }
        }
        let [p, q] = ends[..] else { continue };
        // Round the area with the inside on the left, seen against `n`.
        let outward = (t[1] - t[0]).cross(t[2] - t[0]);
        let own = p.cross(q).dot(n);
        twice += match (q - p).dot(n.cross(outward)) > 0.0 {
            true => own,
            false => -own,
        };
    }
    0.5 * twice
}
