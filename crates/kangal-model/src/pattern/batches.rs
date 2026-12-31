// SPDX-License-Identifier: AGPL-3.0-or-later
//! The instances of a pattern applied several at a time
//! (docs/design/features.md §13, "Batches"): those that are surely apart go
//! into one boolean, whose result is that of one boolean per instance.

use super::grow::CopyTools;
use super::{copy_of, CopyAt, Object, What};
use crate::body::{self, Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use crate::effect::{self, Copies};
use glam::DVec3;
use kangal_kernel::boolean::regions::Region;
use kangal_kernel::boolean::Operation;
use kangal_kernel::brep::{Curve, Solid, Surface};
use std::cell::OnceCell;

thread_local! {
    static BATCHING: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Whether patterns on this thread apply disjoint instances in batches (the
/// default) or every instance by its own boolean. For tests, which compare
/// the two: the results must be the same solid with the same names.
#[doc(hidden)]
pub fn set_batching(on: bool) {
    BATCHING.with(|b| b.set(on));
}

/// Whether they are applied in batches on this thread ([`set_batching`]).
pub(super) fn on() -> bool {
    BATCHING.with(|b| b.get())
}

/// The instance operations of a pattern in the order the sequential path
/// applies them: every copy, and in each copy every object in turn. `None`
/// when a tool cannot be made (the sequential path reports it in its
/// place) or a dress-up is among the objects (it needs the body as each
/// copy leaves it: the sequential path).
fn operations(
    doc: &Document,
    built: &Build,
    object: &Object,
    tools: &CopyTools,
    feature: FeatureId,
    copies: &[CopyAt],
    input: &Body,
) -> Option<Vec<(Operation, Body)>> {
    let mut ops = Vec::new();
    for c in copies {
        match object {
            Object::Solid => ops.push((
                Operation::Unite,
                copy_of(input, feature, c.number, &c.transform),
            )),
            Object::Features(pieces) => {
                for (index, piece) in pieces.iter().enumerate() {
                    let What::Tool { tool, adds } = &piece.what else {
                        return None;
                    };
                    let copy = tools
                        .at(doc, built, (index, piece), tool, feature, c, input)
                        .ok()?;
                    let op = if *adds {
                        Operation::Unite
                    } else {
                        Operation::Subtract
                    };
                    ops.push((op, copy));
                }
            }
        }
    }
    Some(ops)
}

/// A box that surely holds `solid`, grown so that solids that touch, or
/// come within the kernel's tolerances of each other, have boxes that meet.
/// Plane, cylinder and cone faces lie within the hull of their edges (every
/// point is on a ruling between two boundary points); spheres and tori are
/// covered whole; a free-form face may bulge out of it ([`bulges`]). Each
/// edge is sampled, and grown by what its curve can bulge between samples:
/// nothing for a line, the sagitta for a circle, the whole ellipse's box for
/// an ellipse, a twentieth of the sampled box's diagonal for a marched
/// intersection curve.
fn safe_box(solid: &Solid) -> Option<(DVec3, DVec3)> {
    const STEPS: u32 = 16;
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    let mut grow = |a: DVec3, b: DVec3| {
        lo = lo.min(a);
        hi = hi.max(b);
    };
    for v in &solid.vertices {
        grow(*v, *v);
    }
    for e in &solid.edges {
        let samples: Vec<DVec3> = (0..=STEPS)
            .map(|k| e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / f64::from(STEPS)))
            .collect();
        let (slo, shi) = samples
            .iter()
            .fold((samples[0], samples[0]), |(l, h), p| (l.min(*p), h.max(*p)));
        let m = match &e.curve {
            Curve::Line(_) => 0.0,
            Curve::Circle(c) => {
                let half = ((e.t1 - e.t0).abs() / f64::from(STEPS) / 2.0).min(std::f64::consts::PI);
                c.radius * (1.0 - half.cos())
            }
            Curve::Ellipse(el) => {
                let reach = DVec3::new(
                    (el.a * el.x.x).hypot(el.b * el.y.x),
                    (el.a * el.x.y).hypot(el.b * el.y.y),
                    (el.a * el.x.z).hypot(el.b * el.y.z),
                );
                grow(el.center - reach, el.center + reach);
                0.0
            }
            Curve::Intersection(_) => 0.05 * (shi - slo).length(),
            // The curve lies in the box of its control points.
            Curve::Bspline(b) => {
                let (lo, hi) = b.hull_box();
                grow(lo, hi);
                0.0
            }
            // The curve lies in the box of its control points.
            Curve::Spline(s) => {
                let (lo2, hi2) = s.bounds2();
                for (x, y) in [
                    (lo2.x, lo2.y),
                    (lo2.x, hi2.y),
                    (hi2.x, lo2.y),
                    (hi2.x, hi2.y),
                ] {
                    let p = s.lift(glam::DVec2::new(x, y));
                    grow(p, p);
                }
                0.0
            }
        };
        grow(slo - DVec3::splat(m), shi + DVec3::splat(m));
    }
    for f in &solid.faces {
        let reach = match f.surface {
            Surface::Sphere(s) => Some((s.frame.origin, s.radius)),
            Surface::Torus(t) => Some((t.frame.origin, t.major + t.minor)),
            _ => None,
        };
        if let Some((c, r)) = reach {
            grow(c - DVec3::splat(r), c + DVec3::splat(r));
        }
    }
    if !(lo.is_finite() && hi.is_finite()) {
        return None;
    }
    let m = DVec3::splat(1e-6 * (hi - lo).length() + 1e-3);
    Some((lo - m, hi + m))
}

fn boxes_meet(a: &(DVec3, DVec3), b: &(DVec3, DVec3)) -> bool {
    a.0.cmple(b.1).all() && b.0.cmple(a.1).all()
}

/// Has the solid faces that may reach beyond the hull of their edges (and
/// are not covered whole by [`safe_box`])?
fn bulges(solid: &Solid) -> bool {
    solid.faces.iter().any(|f| {
        matches!(
            f.surface,
            Surface::Bspline(_) | Surface::Sweep(_) | Surface::Extrusion(_)
        )
    })
}

/// Which of the tools may meet: first by their boxes, then, where these
/// meet, by their skins (the boxes of helical slots side by side meet, the
/// slots do not). A skin is covered when it is first asked about.
struct Tools<'a> {
    solids: Vec<&'a Solid>,
    boxes: Vec<(DVec3, DVec3)>,
    regions: Vec<OnceCell<Option<Region<'a>>>>,
}

impl<'a> Tools<'a> {
    /// `None` when a box cannot be made.
    fn new(solids: Vec<&'a Solid>) -> Option<Tools<'a>> {
        let regions = solids.iter().map(|_| OnceCell::new()).collect();
        let mut tools = Tools {
            boxes: Vec::new(),
            solids,
            regions,
        };
        tools.boxes = (0..tools.solids.len())
            .map(|k| match bulges(tools.solids[k]) {
                true => tools.region(k).map(Region::bounds),
                false => safe_box(tools.solids[k]),
            })
            .collect::<Option<_>>()?;
        Some(tools)
    }

    fn region(&self, k: usize) -> Option<&Region<'a>> {
        self.regions[k]
            .get_or_init(|| Region::new(self.solids[k]))
            .as_ref()
    }

    /// May the tools `j` and `k` meet? Any doubt is a yes.
    fn meet(&self, j: usize, k: usize) -> bool {
        boxes_meet(&self.boxes[j], &self.boxes[k])
            && match (self.region(j), self.region(k)) {
                (Some(a), Some(b)) => !a.apart(b),
                _ => true,
            }
    }
}

/// Groups the operations into batches that give the sequential result:
/// operation `k` goes into the first batch of its kind after the last batch
/// holding an operation it may meet (it commutes with every operation in
/// between: their regions are apart), or a new batch at the end. The tools
/// of one batch are therefore apart from each other, and the batch is one
/// boolean with all of them side by side as one tool. `None` when a box
/// cannot be made.
fn batches(ops: &[(Operation, &Solid)]) -> Option<Vec<Vec<usize>>> {
    let tools = Tools::new(ops.iter().map(|o| o.1).collect())?;
    let mut out: Vec<(Operation, Vec<usize>)> = Vec::new();
    for (k, (op, _)) in ops.iter().enumerate() {
        let after = out
            .iter()
            .rposition(|(_, members)| members.iter().any(|&j| tools.meet(j, k)))
            .map_or(0, |b| b + 1);
        match out[after..].iter_mut().find(|(o, _)| o == op) {
            Some((_, members)) => members.push(k),
            None => out.push((*op, vec![k])),
        }
    }
    Some(out.into_iter().map(|(_, m)| m).collect())
}

/// The pattern applied batch by batch (`batches`): `None` when a tool, a
/// box or a boolean fails or leaves no material, so that the caller takes
/// the sequential path and reports what it reports.
pub(super) fn batched(
    doc: &Document,
    built: &Build,
    object: &Object,
    tools: &CopyTools,
    feature: FeatureId,
    copies: &[CopyAt],
    input: &Body,
) -> Option<(Body, Option<Failure>)> {
    let ops = operations(doc, built, object, tools, feature, copies, input)?;
    let solids: Vec<(Operation, &Solid)> = ops.iter().map(|(op, b)| (*op, &b.solid)).collect();
    let groups = batches(&solids)?;
    let mut out = input.clone();
    let mut worked = Copies::default();
    let mut meet = |out: &Body, tool: &Body, op, members: &[usize]| {
        let (body, effect) = effect::combine(doc, op, out, tool).ok()??;
        let each = members.iter().map(|&k| &ops[k].1);
        let each = each.filter_map(|b| Some((effect::number_of(b)?, &b.solid)));
        worked.met(out, tool, &effect, each);
        Some(body)
    };
    let count = groups.len();
    let mut k = 0;
    while k < count {
        crate::progress::part(k, count);
        let op = ops[groups[k][0]].0;
        // Copies that reach into each other and all add: they become one
        // body before they meet the part, which is then cut once only.
        let run = (groups[k..].iter())
            .take_while(|g| ops[g[0]].0 == op)
            .count();
        if op == Operation::Unite && run >= CHAIN {
            let mut members: Vec<usize> = groups[k..k + run].concat();
            members.sort_unstable();
            let whole = united(doc, &ops, &members);
            let with_part = whole.and_then(|tool| meet(&out, &tool, op, &members));
            if let Some(body) = with_part {
                out = body;
                k += run;
                continue;
            }
        }
        out = meet(&out, &beside(&ops, &groups[k]), op, &groups[k])?;
        k += 1;
    }
    let note = worked.note(copies.len());
    Some((out, note))
}

/// So many batches that add, one after the other, are united on their own
/// first.
const CHAIN: usize = 3;

/// The tools `group` side by side as one.
fn beside(ops: &[(Operation, Body)], group: &[usize]) -> Body {
    if let [one] = group[..] {
        return ops[one].1.clone();
    }
    let parts: Vec<&Solid> = group.iter().map(|&k| &ops[k].1.solid).collect();
    // Face indices of each part follow those of the parts before.
    let mut merged = Vec::new();
    let mut offset = 0;
    for &k in group {
        let part = &ops[k].1;
        merged.extend(part.merged.iter().map(|(f, n)| (f + offset, *n)));
        offset += part.faces.len();
    }
    Body {
        solid: Solid::side_by_side(&parts),
        faces: (group.iter())
            .flat_map(|&k| ops[k].1.faces.iter().copied())
            .collect(),
        merged,
        lone: Vec::new(),
    }
}

/// The union of the tools `members` (rising), neighbours first, so that no
/// operand grows with the count before it must. A face that several share
/// takes the name it has in the first of them, as when they are added one by
/// one. `None` when one of the unions fails: two copies may touch where only
/// the part between them makes a solid of both.
fn united(doc: &Document, ops: &[(Operation, Body)], members: &[usize]) -> Option<Body> {
    if let [one] = members[..] {
        return Some(ops[one].1.clone());
    }
    let (a, b) = members.split_at(members.len() / 2);
    let (a, b) = (united(doc, ops, a)?, united(doc, ops, b)?);
    body::combine(doc, Operation::Unite, &a, &b).ok()?
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::{make_box, make_cone, make_cylinder, make_sphere, make_torus};

    /// Every point of a fine tessellation (points on the faces) lies in the
    /// box: tilted cylinders, cones, spheres, tori, and arcs cut short by a
    /// boolean.
    #[test]
    fn instance_boxes_hold_their_solids() {
        let mut solids: Vec<Solid> = Vec::new();
        for (k, z) in [
            DVec3::Z,
            DVec3::new(1.0, 1.0, 0.3),
            DVec3::new(-0.2, 0.7, 0.4),
        ]
        .into_iter()
        .enumerate()
        {
            let f = Frame::new(DVec3::new(k as f64, 2.0, -3.0), z, DVec3::X).unwrap();
            solids.push(make_cylinder(&f, 4.0, 10.0).unwrap());
            solids.push(make_cone(&f, 4.0, 1.0, 6.0).unwrap());
            solids.push(make_sphere(&f, 3.0).unwrap());
            solids.push(make_torus(&f, 5.0, 1.5).unwrap());
            let cut = make_box(&f, 6.0, 6.0, 6.0).unwrap();
            let at = f.origin + f.x * 6.0 + f.y * 3.0 - f.z * 2.0;
            let tool = make_cylinder(&Frame::new(at, f.z, f.x).unwrap(), 2.0, 10.0).unwrap();
            match kangal_kernel::boolean::subtract(&cut, &tool) {
                Ok(kangal_kernel::boolean::BooleanResult::Solid { solid, .. }) => {
                    solids.push(solid)
                }
                other => panic!("cut {k}: {other:?}"),
            }
        }
        assert!(solids.len() >= 15);
        for (i, s) in solids.iter().enumerate() {
            let (lo, hi) = safe_box(s).unwrap();
            let mesh = kangal_kernel::tess::tessellate_with(s, 512);
            for t in &mesh.tris {
                for p in t.p {
                    assert!(
                        p.cmpge(lo).all() && p.cmple(hi).all(),
                        "solid {i}: {p} outside {lo} .. {hi}"
                    );
                }
            }
        }
    }

    fn cube(x: f64) -> Solid {
        let f = Frame::new(DVec3::new(x, 0.0, 0.0), DVec3::Z, DVec3::X).unwrap();
        make_box(&f, 10.0, 10.0, 10.0).unwrap()
    }

    /// Tools apart share a batch; a tool that meets an earlier one waits for
    /// it; touching counts as meeting.
    #[test]
    fn batches_keep_the_order_of_tools_that_meet() {
        let s: Vec<Solid> = [0.0, 20.0, 40.0, 50.0, 25.0, 100.0]
            .into_iter()
            .map(cube)
            .collect();
        use Operation::{Subtract as S, Unite as U};
        let ops: Vec<(Operation, &Solid)> = vec![
            (S, &s[0]),
            (S, &s[1]),
            (S, &s[2]),
            (S, &s[3]),
            (S, &s[4]),
            (U, &s[5]),
        ];
        // 50 touches 40; 25 overlaps 20; 100 is apart from all, but adds.
        assert_eq!(
            batches(&ops).unwrap(),
            vec![vec![0, 1, 2], vec![3, 4], vec![5]]
        );
        // A removal apart from an addition moves before it; one that meets
        // it stays after it.
        let ops: Vec<(Operation, &Solid)> = vec![(S, &s[1]), (U, &s[4]), (S, &s[0]), (S, &s[1])];
        assert_eq!(batches(&ops).unwrap(), vec![vec![0, 2], vec![1], vec![3]]);
    }
}
