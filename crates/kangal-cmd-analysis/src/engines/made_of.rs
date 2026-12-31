// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the bodies of a study are made of beside their material: plies, bars inside,
//! coats (docs/design/composites.md, "Layers in a solid"; docs/design/directions.md,
//! "Bars inside"). They go into the stiffness of the bodies, and afterwards each is
//! told how near it is to its strength.

use super::by_place::{has_strength, least_reserve, MOST};
use super::plies::{criterion, left_out, without_strength, Laying};
use super::{elastic, Job};
use crate::analysis::{
    AnalysedBody, Filled, Item, Load, LoadForm, BARS_INSIDE, FACE_COAT, PLIES_IN_BODY,
};
use crate::analysis_bodies::{face_among, is_structure, taking};
use crate::analysis_case::faces;
use crate::material::Material;
use glam::DVec3;
use kangal_analysis::laid::{LaidSolid, Weakest};
use kangal_analysis::structure::{
    ByPlace, FaceCoat, Load as Acts, MaterialState, PliesOn, Rod, Structure, Warmth, Within,
};
use kangal_analysis::{AnalysisError, MaterialAxes, Meshed, StaticResult};
use std::borrow::Cow;
use std::f64::consts::PI;
use std::sync::Arc;

/// More plies of several directions than this in the elements are told.
const MIXED: f64 = 0.05;

fn refused<T>(name: &str, why: &str) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(format!("{name}: {why}")))
}

/// How near the bodies are to their strengths.
pub(super) struct MadeOf {
    /// At each node, where one strength does not hold for a whole body.
    pub(super) reserve: Option<Vec<f64>>,
    /// The least of all, with the bars.
    pub(super) least: Option<f64>,
    pub(super) notes: Vec<String>,
}

/// An item that says what a body is made of.
type Said<'a> = (&'a Item<Load>, Filled<LoadForm>);

/// The bars `item` stands for, with their names.
fn bars_of((item, form): &Said) -> Result<Vec<(String, Rod)>, AnalysisError> {
    if item.rows.len() < 2 {
        return refused(&item.name, "type the points of the bar, two at least");
    }
    let s = &form.settings;
    let step = ["step_x", "step_y", "step_z"].map(|id| s.get(id));
    let count = s.get("count").max(1.0) as usize;
    if count > 1 && step == [0.0; 3] {
        return refused(
            &item.name,
            "the bars have no distance: give the step a value",
        );
    }
    let bar = |n: usize| {
        let moved = |r: &Vec<f64>| std::array::from_fn(|k| r[k] + n as f64 * step[k]);
        let name = match count {
            1 => item.name.clone(),
            _ => format!("{}, bar {}", item.name, n + 1),
        };
        let rod = Rod {
            line: item.rows.iter().map(moved).collect(),
            area: 0.25 * PI * s.get("diameter").powi(2),
            young: s.get("young"),
        };
        (name, rod)
    };
    Ok((0..count).map(bar).collect())
}

/// The bodies `loads` warm as a whole.
fn warmed(loads: &[Acts], count: usize) -> Vec<bool> {
    let mut out = vec![false; count];
    for load in loads {
        let Acts::Heat { rise, bodies } = load else {
            continue;
        };
        for (b, warm) in out.iter_mut().enumerate() {
            *warm |= *rise != 0.0 && (bodies.is_empty() || bodies.contains(&b));
        }
    }
    out
}

/// The plies of `laying` on any mesh of their body.
fn on_meshes(laying: Laying) -> PliesOn {
    Arc::new(move |meshed: &Meshed| -> Result<LaidSolid, AnalysisError> {
        let mesh = meshed.mesh();
        let middle = |conn: &[u32]| {
            let sum: DVec3 = conn
                .iter()
                .map(|n| DVec3::from(mesh.nodes[*n as usize]))
                .sum();
            sum / conn.len() as f64
        };
        let centres: Vec<DVec3> = (mesh.elements())
            .map(|(_, ty, conn)| middle(&conn[..ty.corner_count()]))
            .collect();
        let (cells, notes) = laying.on(&centres)?;
        let above = |p: &[f64; 3]| {
            let p = DVec3::from(*p);
            let spot = laying.laid.skin.at(p, None);
            (p - spot.point).dot(spot.normal)
        };
        let heights = mesh.nodes.iter().map(above).collect();
        let materials = &laying.laid.materials;
        let mut made = LaidSolid::new(mesh, cells, heights, materials, &laying.around)?;
        made.notes = notes;
        Ok(made)
    })
}

impl Job<'_> {
    /// What the study, and the one whose state it is about, say of their bodies.
    fn said(&self) -> Vec<Said<'_>> {
        let studies = [Some(self.study), self.loaded()];
        let loads = studies.into_iter().flatten().flat_map(|s| &s.loads);
        loads
            .filter(|l| l.what.is_of_body())
            .filter_map(|l| match l.what {
                Load::Form(f) => Some((l, f)),
                _ => None,
            })
            .collect()
    }

    /// The bodies and the faces of them `item` stands on.
    fn faces_of(&self, item: &Item<Load>) -> Result<Vec<(usize, usize)>, AnalysisError> {
        let supports = self.a.with_groups(&item.supports, &item.groups);
        let out: Vec<(usize, usize)> = if is_structure(self.a) {
            let on = taking(self.a, self.source);
            supports.iter().filter_map(|s| face_among(&on, s)).collect()
        } else {
            let own = self.bodies()?;
            let own = own.first().map(|b| faces(b.solid, &supports));
            own.into_iter().flatten().map(|f| (0, f)).collect()
        };
        match out.is_empty() && !supports.is_empty() {
            true => refused(&item.name, "it is on no face of a body that takes part"),
            false => Ok(out),
        }
    }

    /// The bodies whose plies `item` stands for: those of its faces, else all with a
    /// layup.
    fn with_plies(&self, item: &Item<Load>) -> Result<Vec<usize>, AnalysisError> {
        let mut out: Vec<usize> = self.faces_of(item)?.into_iter().map(|f| f.0).collect();
        out.sort_unstable();
        out.dedup();
        if out.is_empty() {
            let bodies = self.bodies()?;
            let laid = |b: &usize| self.source.layup(bodies[*b].solid.feature).is_some();
            out = (0..bodies.len()).filter(laid).collect();
        }
        match out.is_empty() {
            true => refused(&item.name, "no body here has a Layup with a solid"),
            false => Ok(out),
        }
    }

    /// The body the bars of `item` are in.
    fn with_bars(&self, item: &Item<Load>) -> Result<usize, AnalysisError> {
        let on = self.faces_of(item)?;
        match on.first() {
            Some((body, _)) if on.iter().all(|f| f.0 == *body) => Ok(*body),
            None if self.bodies()?.len() == 1 => Ok(0),
            _ => refused(&item.name, "click a face of the one body the bars are in"),
        }
    }

    /// Gives the bodies of `structure` their materials by the place, and what else
    /// they are made of. See [`Job::place_materials`].
    pub(crate) fn place(
        &self,
        structure: &mut Structure,
        from: &[Arc<Meshed>],
        materials: &[Cow<Material>],
        loads: &mut Vec<Acts>,
    ) -> Result<(), AnalysisError> {
        let count = structure.bodies.len();
        let warm = warmed(loads, count);
        self.place_materials(structure, from, materials, loads)?;
        let said = self.said();
        let Some((first, _)) = said.first() else {
            return Ok(());
        };
        if self.temperatures().is_some() {
            return refused(
                &first.name,
                "with the temperatures of a study of heat this is not known yet: leave one of \
                 them out",
            );
        }
        if materials.len() != count {
            return Err(AnalysisError::BadInput("the materials"));
        }
        let cold = |b: usize, item: &Item<Load>, why: &str| match warm.get(b) {
            Some(false) => Ok(()),
            _ => refused(&item.name, why),
        };
        let states = self.own_states();
        for (item, form) in said.iter().filter(|s| s.1.of.id == PLIES_IN_BODY.id) {
            for b in self.with_plies(item)? {
                cold(
                    b,
                    item,
                    "a temperature warms the body as one stuff: switch it off and say here how \
                     much warmer the plies are than when they were cured",
                )?;
                let body = &mut structure.bodies[b];
                if body.by_place.as_ref().is_some_and(|l| l.has_plies()) {
                    return refused(&item.name, "the plies of the body are said twice");
                }
                let own = states.get(b).copied().flatten();
                if own.is_some_and(AnalysedBody::has_own_state) {
                    return refused(
                        &item.name,
                        "the body is stiffer by the place, has a stress before the loads or holes from a \
                         scan, which is not known of plies: leave one of them out",
                    );
                }
                let bodies = self.bodies()?;
                let laid = self.source.layup(bodies[b].solid.feature);
                let Some(laid) = laid else {
                    return refused(&item.name, "the body has no Layup with a solid");
                };
                let plies = on_meshes(Laying::new(laid, &form.settings)?);
                body.by_place = Some(Arc::new(ByPlace::of_plies(plies, self.stands_at())));
            }
        }
        let mut within = vec![Within::default(); count];
        for own in &said {
            let (item, form) = own;
            let on: Vec<usize> = if form.of.id == BARS_INSIDE.id {
                let b = self.with_bars(item)?;
                within[b].bars.extend(bars_of(own)?);
                vec![b]
            } else if form.of.id == FACE_COAT.id {
                let faces = self.faces_of(item)?;
                for b in 0..count {
                    let own: Vec<usize> = faces.iter().filter(|f| f.0 == b).map(|f| f.1).collect();
                    if !own.is_empty() {
                        within[b].coats.push(FaceCoat {
                            faces: own,
                            thickness: form.settings.get("thickness"),
                            young: form.settings.get("young"),
                            poisson: form.settings.get("poisson"),
                        });
                    }
                }
                faces.into_iter().map(|f| f.0).collect()
            } else {
                continue;
            };
            if self.loaded().is_some() {
                return refused(
                    &item.name,
                    "what the loads leave in bars and coats is not known to a study about a loaded \
                     state: switch it off there",
                );
            }
            for b in on {
                cold(
                    b,
                    item,
                    "how it grows with the warmth of the body is not known",
                )?;
            }
        }
        let still = self.stands_at();
        for ((body, own), m) in structure.bodies.iter_mut().zip(within).zip(materials) {
            if own == Within::default() {
                continue;
            }
            let base = match &body.by_place {
                Some(law) => (**law).clone(),
                None => {
                    let even = elastic(m);
                    if even.keeps_volume() {
                        return refused(
                            &body.name,
                            "its material keeps its volume: bars and coats are not known in it",
                        );
                    }
                    let state = move |_: f64| -> Result<MaterialState, String> {
                        Ok(MaterialState::alike(even, 0.0))
                    };
                    ByPlace::new(
                        MaterialAxes::default(),
                        Arc::new(state),
                        Warmth::Even(still),
                    )
                }
            };
            body.by_place = Some(Arc::new(base.with(own)));
        }
        Ok(())
    }

    /// How near the plies and bars are to their strengths under `field`, on the
    /// meshes `on`. `reserve`: what is known of the bodies without them.
    pub(super) fn judge_made_of(
        &self,
        structure: &Structure,
        materials: &[Cow<Material>],
        on: &[&Meshed],
        field: &StaticResult,
        reserve: Option<Vec<f64>>,
    ) -> Result<MadeOf, AnalysisError> {
        let said = self.said();
        if said.is_empty() {
            return Ok(MadeOf {
                least: reserve.as_deref().and_then(least_reserve),
                reserve,
                notes: Vec::new(),
            });
        }
        let unknown = match reserve {
            Some(_) => Vec::new(),
            None => (structure.bodies.iter().zip(materials).enumerate())
                .filter(|(_, (_, m))| !is_known(m))
                .map(|(b, (body, _))| (b, body.name.clone()))
                .collect(),
        };
        let mut all = reserve.unwrap_or_else(|| by_strength(materials, on, &field.von_mises));
        let mut starts = vec![0];
        for m in on {
            starts.push(starts[starts.len() - 1] + m.nodes());
        }
        if all.len() != starts[on.len()] || field.displacement.len() != all.len() {
            return Err(AnalysisError::BadInput("the nodes of the bodies"));
        }
        let moved: Vec<Vec<f64>> = (starts.windows(2))
            .map(|w| {
                let own = field.displacement[w[0]..w[1]].iter();
                own.flat_map(|u| u.to_array()).collect()
            })
            .collect();
        let mut notes = Vec::new();
        let mut laid = Vec::new();
        for (item, form) in said.iter().filter(|s| s.1.of.id == PLIES_IN_BODY.id) {
            for b in self.with_plies(item)? {
                let law = structure.bodies.get(b).and_then(|b| b.by_place.as_ref());
                let plies = law.map(|l| l.plies(on[b])).transpose()?.flatten();
                let plies = plies.ok_or(AnalysisError::BadInput("the plies of a body"))?;
                let mesh = on[b].mesh();
                let found = plies.reserves(mesh, &moved[b], criterion(&form.settings))?;
                let own = &mut all[starts[b]..starts[b + 1]];
                own.fill(MOST);
                laid.push(b);
                let mut first: Option<(DVec3, Weakest)> = None;
                for ((_, ty, conn), w) in mesh.elements().zip(found) {
                    let Some(w) = w else { continue };
                    for n in conn {
                        let node = &mut own[*n as usize];
                        *node = node.min(w.reserve.factor);
                    }
                    if first.is_none_or(|(_, f)| w.reserve.factor < f.reserve.factor) {
                        let corners = &conn[..ty.corner_count()];
                        let sum: DVec3 = corners
                            .iter()
                            .map(|n| DVec3::from(mesh.nodes[*n as usize]))
                            .sum();
                        first = Some((sum / corners.len() as f64, w));
                    }
                }
                notes.extend(plies.notes.iter().cloned());
                notes.extend(self.told_of_plies(item, b, &plies, first)?);
            }
        }
        let mut least = least_reserve(&all);
        let mut bars_before = vec![0; on.len()];
        let mut along: Vec<Option<Vec<_>>> = vec![None; on.len()];
        for own in said.iter().filter(|s| s.1.of.id == BARS_INSIDE.id) {
            let b = self.with_bars(own.0)?;
            let law = structure.bodies.get(b).and_then(|b| b.by_place.as_ref());
            let law = law.ok_or(AnalysisError::BadInput("the bars of a body"))?;
            if along[b].is_none() {
                along[b] = Some(law.along_bars(on[b], &moved[b])?);
            }
            let bars = bars_of(own)?;
            let first = bars_before[b];
            bars_before[b] += bars.len();
            let mut hardest: Option<(f64, DVec3, &str)> = None;
            let strains = along[b].iter().flatten().skip(first);
            for ((name, rod), strains) in bars.iter().zip(strains) {
                for (_, at, strain) in strains {
                    let stress = rod.young * strain;
                    if hardest.is_none_or(|h| stress.abs() > h.0.abs()) {
                        hardest = Some((stress, *at, name.as_str()));
                    }
                }
            }
            let Some((stress, at, name)) = hardest else {
                continue;
            };
            let strength = own.1.settings.get("strength");
            let mut text = format!(
                "{name} carries up to {stress:.4} MPa, near ({:.1}, {:.1}, {:.1}) mm",
                at.x, at.y, at.z
            );
            if strength > 0.0 && stress != 0.0 {
                let reserve = strength / stress.abs();
                text += &format!(": {reserve:.3} times that is its strength");
                least = Some(least.map_or(reserve, |l| l.min(reserve)));
            } else if strength <= 0.0 {
                text += "; no strength is given, so it is not judged";
            }
            notes.push(text);
        }
        let unknown = unknown.into_iter().filter(|(b, _)| !laid.contains(b));
        let unknown: Vec<String> = unknown.map(|(_, name)| name).collect();
        if !unknown.is_empty() {
            notes.push(format!(
                "not judged, since its material has no yield strength: {}",
                unknown.join(", ")
            ));
        }
        Ok(MadeOf {
            reserve: Some(all),
            least,
            notes,
        })
    }

    /// What a user should know of the plies of body `b`.
    fn told_of_plies(
        &self,
        item: &Item<Load>,
        b: usize,
        plies: &LaidSolid,
        first: Option<(DVec3, Weakest)>,
    ) -> Result<Vec<String>, AnalysisError> {
        let bodies = self.bodies()?;
        let laid = self.source.layup(bodies[b].solid.feature);
        let laid = laid.and_then(|l| l.laid.as_ref().ok());
        let laid = laid.ok_or(AnalysisError::BadInput("the plies of a body"))?;
        let name = &item.name;
        let mut out = Vec::new();
        out.push(match first {
            Some((at, w)) => {
                let ply = w.ply.and_then(|n| laid.names.get(n));
                format!(
                    "{name}: {}, {} is the weakest of its plies, near ({:.1}, {:.1}, {:.1}) mm; it \
                     gives way at {:.3} times the stress there, that of the cure with it",
                    ply.map_or("a ply", String::as_str),
                    w.reserve.mode,
                    at.x,
                    at.y,
                    at.z,
                    w.reserve.factor
                )
            }
            None => format!("{name}: no ply is judged: nothing pulls, or no strength is known"),
        });
        let mut open = without_strength(laid);
        let more = left_out(laid).into_iter();
        open.extend(more.map(|(of, what)| format!("{what} of {of}")));
        if !open.is_empty() {
            out.push(format!(
                "{name}: not judged, since a strength is missing: {}",
                open.join(", ")
            ));
        }
        let mixed = plies.mixed();
        if mixed > MIXED {
            out.push(format!(
                "{name}: {:.0} % of the elements hold plies of several directions. Pulled they are \
                 right, but how such an element bends does not know the order of its plies: take \
                 smaller elements, or a Thin Part case",
                100.0 * mixed
            ));
        }
        Ok(out)
    }
}

/// Is it known when `m` yields?
fn is_known(m: &Material) -> bool {
    has_strength(&m.full_data()) && m.yield_strength > 0.0
}

/// The reserve of bodies with one strength each; one without any is not judged.
fn by_strength(materials: &[Cow<Material>], on: &[&Meshed], von_mises: &[f64]) -> Vec<f64> {
    let mut out = Vec::with_capacity(von_mises.len());
    for (m, mesh) in materials.iter().zip(on) {
        let strength = m.yield_strength;
        let known = is_known(m);
        let own = von_mises.iter().skip(out.len()).take(mesh.nodes());
        let of = |s: &f64| match known {
            true => strength / s.max(strength / MOST),
            false => MOST,
        };
        let own: Vec<f64> = own.map(of).collect();
        out.extend(own);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bars(rows: Vec<Vec<f64>>, count: f64) -> Item<Load> {
        let mut form = Filled::usual(&BARS_INSIDE);
        form.settings = form.settings.with("count", count).unwrap();
        Item {
            id: 3,
            name: "Reinforcing Bars.1".into(),
            supports: Vec::new(),
            groups: Vec::new(),
            what: Load::Form(form),
            over_time: Vec::new(),
            rows,
            varies: None,
        }
    }

    fn rods(item: &Item<Load>) -> Result<Vec<(String, Rod)>, AnalysisError> {
        let Load::Form(form) = item.what else {
            panic!("a described load");
        };
        bars_of(&(item, form))
    }

    #[test]
    fn copies_of_a_bar_lie_a_step_apart() {
        let points = vec![vec![0.0, 5.0, 5.0], vec![90.0, 5.0, 5.0]];
        let all = rods(&bars(points.clone(), 3.0)).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[2].0, "Reinforcing Bars.1, bar 3");
        // The usual step is 100 mm along x, the usual bar 10 mm thick.
        assert_eq!(all[2].1.line, [[200.0, 5.0, 5.0], [290.0, 5.0, 5.0]]);
        assert!((all[0].1.area - 78.539_816).abs() < 1e-5);
        assert!(rods(&bars(points[..1].to_vec(), 1.0)).is_err());
    }

    #[test]
    fn a_warming_of_all_bodies_is_one_of_each() {
        let heat = |rise, bodies| Acts::Heat { rise, bodies };
        assert_eq!(warmed(&[heat(5.0, vec![])], 2), [true, true]);
        assert_eq!(warmed(&[heat(5.0, vec![1])], 2), [false, true]);
        assert_eq!(warmed(&[heat(0.0, vec![])], 1), [false]);
    }
}
