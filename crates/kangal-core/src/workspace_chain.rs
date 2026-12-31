// SPDX-License-Identifier: AGPL-3.0-or-later
//! The workspace side of a tolerance chain in space (docs/design/tolerance-chain.md,
//! "In space"): copies of the parts of a product with one size at a time smaller and
//! larger, and where the faces go that the chain runs through. The open documents do
//! not change.

use super::design_trial::{free_params, with_changes, DesignChange};
use super::*;
use crate::asm_constraint::{element_of_sub, Element, ElementRef};
use crate::asm_datum::ElementName;
use crate::chain_bridge::{Found, Order, PartSize};
use crate::doc::Document;
use crate::i18n::{tr, Lang};
use crate::middle_sizes::{toleranced, Toleranced};
use crate::params::{ParamKind, ParamRef};
use kangal_kernel::transform::Transform;

/// The least change of a size, mm or rad: below it the rounding of the kernel shows.
const LEAST_STEP: f64 = 1e-4;
/// No more sizes of a part than these are tried.
const MOST: usize = 150;
/// Elements nearer than this to where they were have not moved.
const STILL: f64 = 1e-9;

/// How far a size is changed to either side.
fn step(t: &Toleranced) -> f64 {
    t.upper.abs().max(t.lower.abs()).max(LEAST_STEP)
}

/// An instance of a part, with what of it the chain goes through.
struct Instance {
    name: String,
    at: Transform,
    elements: Vec<ElementRef>,
}

impl Workspace {
    /// Tries the sizes a dialog asked for.
    pub(super) fn apply_chain(&mut self) {
        let mut each = self.docs.iter_mut().enumerate();
        let order = each.find_map(|(i, e)| Some((i, e.session.cx.chain.order.take()?)));
        let Some((i, order)) = order else {
            return;
        };
        let found = self.try_sizes(i, &order);
        let s = &mut self.docs[i].session;
        s.cx.chain.found = Some(std::sync::Arc::new(found));
        s.sync_active();
        s.generation += 1;
    }

    fn try_sizes(&self, i: usize, order: &Order) -> Found {
        let lang = self.holder().lang;
        let mut out = Found::default();
        let parts = self.instances(i, &order.elements);
        for (k, (part, instances)) in parts.iter().enumerate() {
            let doc = &self.docs[*part].session.cx.doc;
            let mut trials = sizes_of(doc, order.general);
            if trials.len() > MOST {
                let said = tr(lang, "chain_too_many").replacen("{}", &doc.state.name, 1);
                out.left.push(said.replacen("{}", &MOST.to_string(), 1));
                trials.truncate(MOST);
            }
            let mut copy = Session::new();
            copy.load_with_snapshot(doc.without_history(), None);
            for (n, t) in trials.iter().enumerate() {
                if crate::progress::cancelled() {
                    out.left.push(tr(lang, "chain_stopped").to_owned());
                    return out;
                }
                if let Some(p) = crate::progress::current() {
                    let part = format!("{} ({}/{})", doc.state.name, k + 1, parts.len());
                    p.step("progress_chain", &part, n, trials.len());
                }
                let label = doc.param_label(&t.parameter);
                match tried(doc, &mut copy, t, instances, lang) {
                    Ok(moved) => {
                        let named = |(instance, elements): (&Instance, _)| PartSize {
                            name: format!("{}\\{label}", instance.name),
                            kind: t.kind,
                            nominal: t.nominal,
                            upper: t.upper,
                            lower: t.lower,
                            class: t.class.clone(),
                            step: step(t),
                            elements,
                        };
                        let any = |s: &PartSize| s.elements.iter().any(|e| !e.is_empty());
                        let all = instances.iter().zip(moved).map(named);
                        out.sizes.extend(all.filter(any));
                    }
                    Err(why) => out.left.push(format!("{}\\{label}: {why}", doc.state.name)),
                }
            }
        }
        out
    }

    /// The parts `elements` of product `i` are in, by their documents.
    fn instances(&self, i: usize, elements: &[ElementRef]) -> Vec<(usize, Vec<Instance>)> {
        let mut parts: Vec<(usize, Vec<Instance>)> = Vec::new();
        for e in elements {
            let of = |o: &&assembly::Origin| {
                o.path.split_first() == Some((&e.component, e.path.as_slice()))
            };
            let Some(origin) = self.docs[i].session.assembly.origins.iter().find(of) else {
                continue;
            };
            let Some(part) = self.index_permanent(&origin.part) else {
                continue;
            };
            let at = match parts.iter().position(|(own, _)| *own == part) {
                Some(at) => at,
                None => {
                    parts.push((part, Vec::new()));
                    parts.len() - 1
                }
            };
            let instances = &mut parts[at].1;
            match instances.iter_mut().find(|n| n.name == origin.name) {
                Some(n) if !n.elements.contains(e) => n.elements.push(e.clone()),
                Some(_) => {}
                None => instances.push(Instance {
                    name: origin.name.clone(),
                    at: origin.at,
                    elements: vec![e.clone()],
                }),
            }
        }
        parts
    }
}

/// The sizes of part `doc` that are not exact: those with a tolerance of their own,
/// and with `general` every other free length.
fn sizes_of(doc: &Document, general: Option<f64>) -> Vec<Toleranced> {
    let mut out = toleranced(doc);
    let Some(half) = general else {
        return out;
    };
    let own: Vec<ParamRef> = out.iter().map(|t| t.parameter.clone()).collect();
    let others = free_params(doc).into_iter().filter(|r| {
        r.kind == ParamKind::Length && r.value.abs() > half && !own.contains(&r.target)
    });
    out.extend(others.map(|r| Toleranced {
        parameter: r.target,
        kind: r.kind,
        nominal: r.value,
        upper: half,
        lower: -half,
        class: String::new(),
    }));
    out
}

type Moved = [Vec<(ElementRef, Element)>; 2];

/// Where the elements of each instance go with size `t` smaller and larger, those
/// that move; or in words why the part cannot be made so.
fn tried(
    doc: &Document,
    copy: &mut Session,
    t: &Toleranced,
    instances: &[Instance],
    lang: Lang,
) -> Result<Vec<Moved>, String> {
    let mut out: Vec<Moved> = instances.iter().map(|_| Moved::default()).collect();
    let mut places: Vec<Vec<Element>> = Vec::new();
    for side in [0.0, -1.0, 1.0] {
        let change = DesignChange {
            document: doc.meta.id.clone(),
            parameter: t.parameter.clone(),
            value: t.nominal + side * step(t),
        };
        let next = with_changes(doc, &[change]).map_err(|e| e.text(lang))?;
        if copy.cx.doc.state != next.state {
            copy.cx.doc.state = next.state;
            copy.refresh();
        }
        let build = &copy.cx.build;
        if build.interrupted || build.timed_out {
            return Err(tr(lang, "chain_stopped").to_owned());
        }
        if let Some((id, _)) = build.errors.iter().find(|(id, _)| build.failed(*id)) {
            return Err(build.error_text(lang, *id).unwrap_or_default());
        }
        for instance in instances {
            let one = |e: &ElementRef| element_in(copy, &e.name).map(|own| own.moved(&instance.at));
            let all: Option<Vec<Element>> = instance.elements.iter().map(one).collect();
            places.push(all.ok_or_else(|| tr(lang, "chain_face_gone").to_owned())?);
        }
    }
    let (still, others) = places.split_at(instances.len());
    let (low, high) = others.split_at(instances.len());
    for (k, instance) in instances.iter().enumerate() {
        for (n, e) in instance.elements.iter().enumerate() {
            let (now, two) = (&still[k][n], [&low[k][n], &high[k][n]]);
            if two.iter().all(|other| same(now, other)) {
                continue;
            }
            for (list, other) in out[k].iter_mut().zip(two) {
                list.push((e.clone(), beside(now, other)));
            }
        }
    }
    Ok(out)
}

/// The element of the part itself.
fn element_in(s: &Session, name: &ElementName) -> Option<Element> {
    match name {
        ElementName::Topology(name) => {
            let mut shapes = s.cx.build.shapes.iter();
            shapes.find_map(|shape| element_of_sub(shape, shape.resolve(name).ok()?))
        }
        ElementName::Datum { datum } => {
            let mut all = crate::asm_datum::Data::new();
            let at = Transform::identity();
            crate::asm_datum::collect(&s.cx.doc, &s.cx.build, 0, &at, &mut all);
            all.into_iter()
                .find(|(_, d, _)| d == datum)
                .map(|(.., e)| e)
        }
    }
}

/// `other`, told by the place on it nearest to that of `now`: a plane made from another
/// corner is the same plane.
fn beside(now: &Element, other: &Element) -> Element {
    use Element as E;
    let (E::Plane { origin: was, .. }
    | E::Line { origin: was, .. }
    | E::Cylinder { origin: was, .. }) = *now
    else {
        return *other;
    };
    let mut out = *other;
    match &mut out {
        E::Plane { origin, normal } => {
            let n = normal.normalize_or_zero();
            *origin = was + n * n.dot(*origin - was);
        }
        E::Line { origin, dir } | E::Cylinder { origin, dir, .. } => {
            let d = dir.normalize_or_zero();
            *origin += d * d.dot(was - *origin);
        }
        _ => {}
    }
    out
}

/// Is `b` the plane, line or point that `a` is? Where on it its origin lies does not
/// matter: a plane may be made from another corner.
fn same(a: &Element, b: &Element) -> bool {
    use Element as E;
    let near = |v: glam::DVec3| v.length() < STILL;
    let on = |n: glam::DVec3, m: glam::DVec3| near(n.normalize_or_zero() - m.normalize_or_zero());
    let across = |v: glam::DVec3, d: glam::DVec3| near(v - d * (v.dot(d) / d.length_squared()));
    match (*a, *b) {
        (
            E::Plane { origin, normal },
            E::Plane {
                origin: o,
                normal: n,
            },
        ) => on(normal, n) && (o - origin).dot(n.normalize_or_zero()).abs() < STILL,
        (E::Line { origin, dir }, E::Line { origin: o, dir: d }) => {
            on(dir, d) && across(o - origin, d)
        }
        (
            E::Cylinder {
                origin,
                dir,
                radius,
            },
            E::Cylinder {
                origin: o,
                dir: d,
                radius: r,
            },
        ) => on(dir, d) && across(o - origin, d) && (r - radius).abs() < STILL,
        (E::Point(p), E::Point(q)) => near(p - q),
        _ => a == b,
    }
}
