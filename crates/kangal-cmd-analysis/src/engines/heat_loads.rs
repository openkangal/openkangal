// SPDX-License-Identifier: AGPL-3.0-or-later
//! The loads of a study of heat as what acts on the bodies of
//! `kangal_analysis::heat` (docs/design/heat.md, "In the window"), and the heat
//! that came through each of them.

use super::{boiling_walls, cooling_items, heat_more, heat_places, heat_walls, Job};
use crate::analysis::{HeatFlowValue, Item, ItemId, Load, Moving, Sees, Support, TEMPERATURE};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_state::edge_of;
use crate::build::Shape;
use crate::forms::bearing::heat_of;
use glam::DVec3;
use kangal_analysis::heat::{
    flat_face, surfaces_in_still_fluid, Amount, Coefficient, EnclosureFlow, FaceAction, Fluid,
    Friction, HeatCondition, HeatEnclosure, HeatSource, HeatStructure, Mirror, Rubbing, Spot,
    Strength,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::{AnalysisError, Meshed};

/// W to mW.
pub(super) const MILLI: f64 = 1e3;
/// W/m² to mW/mm².
pub(super) const PER_AREA: f64 = 1e-3;

/// The bodies the loads are on.
pub(super) struct Site<'a> {
    pub shapes: Vec<&'a Shape>,
    pub meshed: &'a [&'a Meshed],
    /// The whole faces among what a load stands on.
    pub faces: &'a dyn Fn(&[Support]) -> Vec<BodyFace>,
}

/// The loads each part of the structure stands for, in its order.
#[derive(Default)]
pub(super) struct Acting {
    pub conditions: Vec<ItemId>,
    pub sources: Vec<ItemId>,
    /// Of each enclosure, its radiating faces.
    enclosures: Vec<Vec<ItemId>>,
    /// With the number of the contact.
    pub frictions: Vec<(ItemId, usize)>,
    /// The liquids that boil on them.
    pub boiling: Vec<boiling_walls::Judged>,
    /// The cooling items and components told by numbers.
    pub items: Vec<cooling_items::Placed>,
    /// What is to be said about them.
    pub notes: Vec<String>,
}

pub(super) fn refused<T>(name: &str, why: &str) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(format!("{name}: {why}")))
}

/// The main value of `l`, over time when the study is and it has a table;
/// `turned` brings it into the units of the engine.
pub(super) fn amount(job: &Job, l: &Item<Load>, value: f64, turned: impl Fn(f64) -> f64) -> Amount {
    if l.over_time.is_empty() || !job.study.kind.about().over_time {
        return turned(value).into();
    }
    let points = l.over_time.iter().map(|p| [p[0], turned(p[1])]);
    Amount::Table(points.collect())
}

pub(super) fn kelvin(celsius: f64) -> f64 {
    celsius + ZERO_CELSIUS
}

/// What `l` does to its faces, when that is one thing for all of them.
fn action(job: &Job, l: &Item<Load>) -> Option<FaceAction> {
    let amount = |value, turned: fn(f64) -> f64| amount(job, l, value, turned);
    Some(match l.what {
        Load::FixedTemperature(t) => FaceAction::Temperature(amount(t, kelvin)),
        Load::HeatFlow(q) => match heat_of(job, l.id) {
            // That of a calculated bearing does not change with the time.
            Some(q) => FaceAction::Flow((q * MILLI).into()),
            None => FaceAction::Flow(amount(q, |q| q * MILLI)),
        },
        Load::HeatFlux(q) => FaceAction::Flux(amount(q, |q| q * PER_AREA)),
        Load::Convection {
            film,
            around,
            film_over_time,
        } => {
            let per_area = |film: f64| film * PER_AREA;
            let (film, around) = match film_over_time {
                true => (amount(film, per_area), kelvin(around).into()),
                false => (per_area(film).into(), amount(around, kelvin)),
            };
            FaceAction::Convection {
                film: Coefficient::OverTime(film),
                around,
            }
        }
        Load::Radiation {
            emissivity,
            around,
            sees: Sees::Surroundings,
        } => FaceAction::Radiation {
            emissivity: emissivity.into(),
            around: amount(around, kelvin),
        },
        _ => return None,
    })
}

/// Refuses the loads and results that need the mesh of a solid, for a study on
/// a slice.
pub(super) fn need_plain(job: &Job) -> Result<(), AnalysisError> {
    if let Some(f) = job.fed.iter().find(|f| f.input.what != TEMPERATURE) {
        let from = job.a.study(f.input.from).map_or("", |s| s.name.as_str());
        return refused(from, "what comes from it needs the whole bodies");
    }
    let plain = |l: &Item<Load>| {
        let known = action(job, l).is_some() || matches!(l.what, Load::HeatSource(_));
        known && l.varies.is_none()
    };
    match job.study.loads.iter().find(|l| !plain(l)) {
        Some(l) => refused(
            &l.name,
            "a slice takes temperatures, heat flows and films, the same everywhere on an edge, and \
             radiation to the surroundings; this one needs the whole bodies",
        ),
        None => Ok(()),
    }
}

/// Puts the loads of the study on `structure`, whose bodies and contacts are
/// there. Voltages and currents are not among them (heat_current.rs).
pub(super) fn act(
    job: &Job,
    site: &Site,
    structure: &mut HeatStructure,
) -> Result<Acting, AnalysisError> {
    let mut out = Acting::default();
    for l in &job.study.loads {
        let supports = job.a.with_groups(&l.supports, &l.groups);
        let faces = (site.faces)(&supports);
        if heat_more::act(job, site, l, &faces, structure, &mut out)?
            || cooling_items::act(job, site, l, &faces, structure, &mut out)?
        {
            continue;
        }
        let mut on = |faces, action| {
            out.conditions.push(l.id);
            structure.conditions.push(HeatCondition {
                name: l.name.clone(),
                faces,
                action,
            });
        };
        if let Some(action) = heat_places::action(job, site, l, &faces)? {
            on(faces, action);
            continue;
        }
        if let Some(action) = action(job, l) {
            on(faces, action);
            continue;
        }
        if let Some((action, judged)) = boiling_walls::action(l, &faces)? {
            on(faces, action);
            out.boiling.push(judged);
            continue;
        }
        if let Some((action, note)) = heat_walls::action(job, site, l, &faces)? {
            on(faces, action);
            out.notes.extend(note);
            continue;
        }
        match l.what {
            Load::StillAir { around, up } => {
                let around = amount(job, l, around, kelvin);
                for (faces, surface) in still(site, &l.name, &faces, up.into())? {
                    let action = FaceAction::NaturalConvection {
                        surface,
                        fluid: Fluid::air(),
                        around: around.clone(),
                    };
                    on(faces, action);
                }
            }
            Load::MovingHeat(m) => {
                on(faces, FaceAction::Spot(spot(site, &l.name, &m, &supports)?));
            }
            Load::HeatSource(q) => {
                let mut bodies: Vec<usize> = faces.iter().map(|f| f.body).collect();
                bodies.sort_unstable();
                bodies.dedup();
                out.sources.push(l.id);
                structure.sources.push(HeatSource {
                    name: l.name.clone(),
                    bodies,
                    strength: Strength::Total(amount(job, l, q, |q| q * MILLI)),
                });
            }
            Load::FrictionHeat(q) => {
                let contact = out.rubs(structure, l, &faces)?;
                structure.frictions.push(Friction {
                    name: l.name.clone(),
                    contact,
                    heat: Rubbing::Total(amount(job, l, q, |q| q * MILLI)),
                });
            }
            _ => {}
        }
    }
    let mirrors = mirrors(job, site)?;
    for sees in [Sees::EachOther, Sees::Closed] {
        let found = enclosure(job, site, sees)?;
        if let Some((mut enclosure, items)) = found {
            enclosure.mirrors.clone_from(&mirrors);
            structure.enclosures.push(enclosure);
            out.enclosures.push(items);
        }
    }
    heat_more::lay(structure)?;
    Ok(out)
}

type StillFaces = Vec<(Vec<BodyFace>, kangal_analysis::heat::Surface)>;

/// The surfaces the air meets, body by body.
fn still(
    site: &Site,
    name: &str,
    faces: &[BodyFace],
    up: DVec3,
) -> Result<StillFaces, AnalysisError> {
    let mut out = Vec::new();
    for (body, (shape, meshed)) in site.shapes.iter().zip(site.meshed).enumerate() {
        let own: Vec<BodyFace> = faces.iter().filter(|f| f.body == body).copied().collect();
        if own.is_empty() {
            continue;
        }
        let Some(found) = surfaces_in_still_fluid(&shape.solid, meshed, &own, up) else {
            return refused(name, "one of its faces is not on the mesh");
        };
        out.extend(found);
    }
    Ok(out)
}

/// The contact whose sides `faces` lie on.
fn rubbed(
    structure: &HeatStructure,
    name: &str,
    faces: &[BodyFace],
) -> Result<usize, AnalysisError> {
    let all = |c: &kangal_analysis::heat::HeatContact| {
        let on = |f: &BodyFace| c.first.contains(f) || c.second.contains(f);
        !faces.is_empty() && faces.iter().all(on)
    };
    match structure.contacts.iter().position(all) {
        Some(i) => Ok(i),
        None => refused(
            name,
            "no connection that passes heat lies on its faces; connect them to those of the other body first",
        ),
    }
}

/// The planes of symmetry, each once.
fn mirrors(job: &Job, site: &Site) -> Result<Vec<Mirror>, AnalysisError> {
    let mut out: Vec<Mirror> = Vec::new();
    for l in &job.study.loads {
        if l.what != Load::HeatSymmetry {
            continue;
        }
        for f in (site.faces)(&job.a.with_groups(&l.supports, &l.groups)) {
            let solid = &site.shapes[f.body].solid;
            let flat = flat_face(solid, site.meshed[f.body], f.face);
            let Some((point, outward)) = flat else {
                return refused(&l.name, "a plane of symmetry needs flat faces");
            };
            let known = |m: &Mirror| {
                let normal = DVec3::from(m.normal);
                normal.dot(-outward) > 1.0 - 1e-9
                    && (point - DVec3::from(m.point)).dot(normal).abs() < 1e-6
            };
            if !out.iter().any(known) {
                out.push(Mirror {
                    point: point.into(),
                    normal: (-outward).into(),
                });
            }
        }
    }
    Ok(out)
}

/// The faces that see each other in this way, as one space, with their loads.
fn enclosure(
    job: &Job,
    site: &Site,
    way: Sees,
) -> Result<Option<(HeatEnclosure, Vec<ItemId>)>, AnalysisError> {
    let mut faces = Vec::new();
    let mut items = Vec::new();
    let mut names: Vec<&str> = Vec::new();
    let mut around: Option<Amount> = None;
    for l in &job.study.loads {
        let Load::Radiation {
            emissivity,
            around: own,
            sees,
        } = l.what
        else {
            continue;
        };
        if sees != way {
            continue;
        }
        let own = amount(job, l, own, kelvin);
        if way == Sees::EachOther && around.as_ref().is_some_and(|a| *a != own) {
            return refused(
                &l.name,
                "faces that see each other need the same temperature around",
            );
        }
        around = Some(own);
        let on = (site.faces)(&job.a.with_groups(&l.supports, &l.groups));
        faces.push((on, emissivity.into()));
        items.push(l.id);
        names.push(&l.name);
    }
    if faces.is_empty() {
        return Ok(None);
    }
    let made = HeatEnclosure {
        name: names.join(", "),
        faces,
        surroundings: around.filter(|_| way == Sees::EachOther),
        mirrors: Vec::new(),
    };
    Ok(Some((made, items)))
}

/// The moving heat `m`: along the edges among `supports`, or straight.
fn spot(site: &Site, name: &str, m: &Moving, supports: &[Support]) -> Result<Spot, AnalysisError> {
    let mut lines = Vec::new();
    for s in supports.iter().filter(|s| s.edge.is_some()) {
        let mut shapes = site.shapes.iter();
        let Some(line) = shapes.find_map(|shape| Some(line_of(shape, edge_of(shape, s)?))) else {
            return refused(name, "an edge of its way is no longer there");
        };
        lines.push(line);
    }
    let way = match lines.is_empty() {
        true => vec![DVec3::from(m.from), DVec3::from(m.to)],
        false => match chained(lines) {
            Some(way) => way,
            None => return refused(name, "the edges of its way do not follow each other"),
        },
    };
    let mut path = vec![(m.begins, way[0].to_array())];
    let mut at = m.begins;
    for w in way.windows(2) {
        let step = w[0].distance(w[1]) / m.speed;
        // Points that lie on each other would stop the clock.
        if step > 1e-9 * (1.0 + at) {
            at += step;
            path.push((at, w[1].to_array()));
        }
    }
    if path.len() < 2 {
        return refused(
            name,
            "its way has no length: pick edges, or type two points",
        );
    }
    let power = m.power * MILLI;
    Ok(Spot {
        power: Amount::Table(vec![
            [m.begins, 0.0],
            [m.begins, power],
            [at, power],
            [at, 0.0],
        ]),
        path,
        radius: m.radius,
    })
}

/// Pieces of a curved edge.
const PIECES: usize = 64;

/// Edge `edge` of `shape` as points.
fn line_of(shape: &Shape, edge: usize) -> Vec<DVec3> {
    use kangal_kernel::curve::Curve;
    let e = &shape.solid.edges[edge];
    let pieces = if matches!(e.curve, Curve::Line(_)) {
        1
    } else {
        PIECES
    };
    let at = |i: usize| e.eval(e.t0 + (e.t1 - e.t0) * i as f64 / pieces as f64);
    (0..=pieces).map(at).collect()
}

/// `lines` one after the other in their order, each turned so that it goes
/// on where the last one ended; `None` when one does not.
pub(super) fn chained(mut lines: Vec<Vec<DVec3>>) -> Option<Vec<DVec3>> {
    /// mm
    const NEAR: f64 = 1e-3;
    let ends = |l: &[DVec3]| Some([*l.first()?, *l.last()?]);
    if let [first, second, ..] = lines.as_mut_slice() {
        let next = ends(second)?;
        let meets = |p: DVec3| next.iter().any(|q| p.distance(*q) < NEAR);
        // The first one runs towards the second.
        let [start, end] = ends(first)?;
        if !meets(end) && meets(start) {
            first.reverse();
        }
    }
    let mut out: Vec<DVec3> = Vec::new();
    for mut line in lines {
        if let Some(last) = out.last().copied() {
            let [start, end] = ends(&line)?;
            if last.distance(start) >= NEAR {
                if last.distance(end) >= NEAR {
                    return None;
                }
                line.reverse();
            }
            line.remove(0);
        }
        out.extend(line);
    }
    Some(out)
}

/// The heat (mW or mJ) through every part of the structure.
pub(super) struct Passed<'a> {
    pub conditions: &'a [f64],
    pub sources: &'a [f64],
    pub enclosures: &'a [EnclosureFlow],
    /// Made in each contact.
    pub made: Vec<f64>,
}

impl Acting {
    /// The contact `l` rubs in, which has no other friction heat.
    pub(super) fn rubs(
        &mut self,
        structure: &HeatStructure,
        l: &Item<Load>,
        faces: &[BodyFace],
    ) -> Result<usize, AnalysisError> {
        let contact = rubbed(structure, &l.name, faces)?;
        if self.frictions.iter().any(|f| f.1 == contact) {
            return refused(&l.name, "its connection has another friction heat");
        }
        self.frictions.push((l.id, contact));
        Ok(contact)
    }

    /// The heat each load brought in, in the order of the study, as the
    /// document keeps it.
    pub(super) fn flows(&self, job: &Job, heat: &Passed) -> Vec<HeatFlowValue> {
        let mut all: Vec<(ItemId, f64)> = Vec::new();
        let mut take = |items: &[ItemId], heat: &[f64]| {
            all.extend(items.iter().copied().zip(heat.iter().copied()));
        };
        take(&self.conditions, heat.conditions);
        take(&self.sources, heat.sources);
        for (items, flow) in self.enclosures.iter().zip(heat.enclosures) {
            take(items, &flow.faces);
        }
        for (item, contact) in &self.frictions {
            take(&[*item], &[heat.made.get(*contact).copied().unwrap_or(0.0)]);
        }
        let of = |l: &Item<Load>| {
            let own = || all.iter().filter(|a| a.0 == l.id);
            own().next()?;
            let heat = own().map(|a| a.1).sum::<f64>() / MILLI;
            Some(HeatFlowValue { item: l.id, heat })
        };
        job.study.loads.iter().filter_map(of).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_picked_in_order_are_one_way() {
        let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
        // Each edge has a sense of its own; the order picked is the way.
        let way = chained(vec![
            vec![p(1.0, 0.0), p(0.0, 0.0)],
            vec![p(1.0, 1.0), p(1.0, 0.0)],
            vec![p(1.0, 1.0), p(0.0, 1.0)],
        ]);
        let corners = [p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)];
        assert_eq!(way, Some(corners.to_vec()));
        let apart = vec![
            vec![p(0.0, 0.0), p(1.0, 0.0)],
            vec![p(5.0, 0.0), p(6.0, 0.0)],
        ];
        assert_eq!(chained(apart), None);
    }
}
