// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the checks of finished skins find and draw
//! (docs/design/judge-skins.md). The numbers come from
//! `kangal_kernel::judge`.

use super::skin_check_heights::heights;
use super::skin_check_rows::value_text;
use super::surface_analysis::{BLUE, GREEN, RED};
use crate::build::Shape;
use crate::command::{number_text, Cx, Overlay};
use crate::doc::{FeatureId, Reference};
use crate::skin_check::LightKind;
use crate::surface_check::{CheckKind, SurfaceCheck};
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Tri;
use kangal_kernel::judge::apart::{distances, Distances, Other};
use kangal_kernel::judge::cuts::{cut, CutPlace};
use kangal_kernel::judge::light::{light_lines, Lamps, Light};
use kangal_kernel::judge::rules::{judge, Fault, Rule, Verdict};
use std::collections::HashSet;
use std::sync::Arc;

const GREY: [u8; 3] = [150, 150, 150];

/// What a check looks at, resolved in the model.
#[derive(Clone)]
pub(super) struct Setup {
    pub(super) shapes: Vec<Shape>,
    against: Vec<Shape>,
    pub(super) way: Option<DVec3>,
    /// A plane picked for the cuts, where the middle one lies, or for heights,
    /// where they are 0.
    pub(super) through: Option<DVec3>,
    lamp: Option<DVec3>,
    eye: Option<DVec3>,
}

impl Setup {
    pub fn of(cx: &Cx, x: &SurfaceCheck) -> Result<Setup, &'static str> {
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        let (doc, built) = (&cx.doc, &cx.build);
        let shapes = |all: &[FeatureId]| -> Vec<Shape> {
            (all.iter())
                .filter_map(|&f| built.shape(f).cloned())
                .collect()
        };
        let point = |r: &Option<Reference>| -> Result<Option<DVec3>, &'static str> {
            (r.as_ref())
                .map(|r| crate::wireframe::point(doc, built, &body, r).map_err(|f| f.key))
                .transpose()
        };
        let way = (x.direction.as_ref())
            .map(|r| {
                crate::gsd_surface::direction(doc, built, &body, FeatureId(0), r).map_err(|f| f.key)
            })
            .transpose()?;
        let plane = |r: &Reference| crate::wireframe::plane(doc, built, &body, r).ok();
        Ok(Setup {
            shapes: shapes(&x.elements),
            against: shapes(&x.skin.against),
            way: way.map(|d| if x.reversed { -d } else { d }),
            through: (x.direction.as_ref()).and_then(plane).map(|p| p.origin),
            lamp: point(&x.skin.lamp)?,
            eye: point(&x.skin.eye)?,
        })
    }

    pub fn same(&self, other: &Setup) -> bool {
        let one = |a: &[Shape], b: &[Shape]| {
            a.len() == b.len() && a.iter().zip(b).all(|p| Shape::ptr_eq(p.0, p.1))
        };
        one(&self.shapes, &other.shapes)
            && one(&self.against, &other.against)
            && (self.way, self.through) == (other.way, other.through)
            && (self.lamp, self.eye) == (other.lamp, other.eye)
    }

    /// The middle of what is looked at, and its size.
    fn room(&self) -> (DVec3, f64) {
        let corners = (self.shapes.iter()).flat_map(|s| s.mesh.tris.iter().flat_map(|t| t.p));
        let (lo, hi) = corners.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        });
        if lo.x > hi.x {
            return (DVec3::ZERO, 1.0);
        }
        (0.5 * (lo + hi), (hi - lo).length().max(1.0))
    }
}

/// What a distance analysis tells.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Told {
    pub least: Option<f64>,
    pub most: Option<f64>,
    pub largest: Option<f64>,
    pub bound: f64,
    /// Percent of the area.
    pub beyond: f64,
}

#[derive(Default)]
pub(super) struct Found {
    /// Why there is nothing (an i18n key).
    pub refusal: Option<&'static str>,
    pub(super) overlay: Overlay,
    pub told: Option<Told>,
    /// Lines of light, cuts or heights that meet the skins.
    pub lines: usize,
    /// The least radius of the cuts.
    pub radius: Option<f64>,
    pub verdicts: Vec<Verdict>,
    /// The faults of all rules in the order of the list.
    pub faults: Vec<(Rule, Fault)>,
}

impl Found {
    pub fn refused(key: &'static str) -> Found {
        Found {
            refusal: Some(key),
            ..Found::default()
        }
    }

    /// The drawing; of a list the fault `chosen` has its value beside it, or
    /// with `None` the worst one of every rule.
    pub fn drawn(&self, kind: CheckKind, chosen: Option<usize>) -> Overlay {
        let mut out = self.overlay.clone();
        if kind != CheckKind::List {
            return out;
        }
        out.points.extend(self.faults.iter().map(|f| f.1.at));
        let named: Vec<&(Rule, Fault)> = match chosen {
            Some(k) => self.faults.get(k).into_iter().collect(),
            None => (self.verdicts.iter())
                .filter_map(|v| self.faults.iter().find(|f| f.0 == v.rule))
                .collect(),
        };
        let label = |f: &&(Rule, Fault)| (f.1.at, value_text(f.0, f.1.value));
        out.labels.extend(named.iter().map(label));
        out
    }
}

/// Runs the check.
pub(super) fn read(x: &SurfaceCheck, setup: &Setup) -> Found {
    if setup.shapes.is_empty() {
        return Found::default();
    }
    match x.kind {
        CheckKind::Distance => distance(x, setup),
        CheckKind::Light => light(x, setup),
        CheckKind::Cuts => cuts(x, setup),
        CheckKind::List => list(x, setup),
        CheckKind::Heights => heights(x, setup),
        CheckKind::Draft | CheckKind::Curvature | CheckKind::Connect => Found::default(),
    }
}

/// Several shapes as one, with their triangles.
fn together(shapes: &[Shape]) -> (Solid, Vec<Tri>) {
    let parts: Vec<&Solid> = shapes.iter().map(|s| &s.solid).collect();
    let mut tris: Vec<Tri> = Vec::new();
    let mut before = 0;
    for shape in shapes {
        tris.extend(shape.mesh.tris.iter().map(|t| Tri {
            p: t.p,
            normal: t.normal,
            face: t.face + before,
        }));
        before += shape.solid.faces.len() as u32;
    }
    (Solid::side_by_side(&parts), tris)
}

/// Draws the distances `d` of the skin `of` with the triangles `tris`.
fn draw_distances(x: &SurfaceCheck, of: &Solid, tris: &[Tri], d: &Distances, out: &mut Overlay) {
    let allowed = x.skin.allowed;
    let colour = |v: Option<f64>| match v {
        None => GREY,
        Some(v) if v > allowed => RED,
        Some(v) if v < -allowed => BLUE,
        Some(_) => GREEN,
    };
    let shaded = Arc::make_mut(&mut out.shaded);
    shaded.extend((tris.iter().zip(&d.corners)).map(|(t, v)| (t.p, v.map(colour))));
    if x.skin.spike_scale > 0.0 {
        let mut done = HashSet::new();
        for (tri, values) in tris.iter().zip(&d.corners) {
            let face = &of.faces[tri.face as usize];
            for (&p, &v) in tri.p.iter().zip(values) {
                let Some(value) = v else { continue };
                let at = (p * 1e4).round().to_array().map(|c| c as i64);
                if done.insert((tri.face, at)) {
                    let n = face.normal(face.surface.project(p));
                    let end = p + n * (value * x.skin.spike_scale);
                    out.coloured.push(([p, end], colour(v)));
                }
            }
        }
    }
    for place in [d.least, d.most].into_iter().flatten() {
        let text = format!("{} mm", number_text(place.signed, 4));
        out.points.push(place.at);
        out.labels.push((place.at, text));
    }
}

fn distance(x: &SurfaceCheck, setup: &Setup) -> Found {
    let mut found = Found::default();
    if setup.against.is_empty() {
        return found;
    }
    let a = together(&setup.shapes);
    let b = together(&setup.against);
    let mut both = Vec::new();
    for (of, to) in [(&a, &b), (&b, &a)] {
        let Ok(other) = Other::new(&to.0, x.skin.reach) else {
            return Found::refused("err_sk_distance");
        };
        let d = distances(&of.0, &of.1, &other, &to.1, true);
        draw_distances(x, &of.0, &of.1, &d, &mut found.overlay);
        both.push(d);
        if !x.skin.both_ways {
            break;
        }
    }
    let over = |v: fn(&Distances) -> f64| both.iter().map(v).fold(0.0, f64::max);
    found.told = Some(Told {
        // The side is that of the skin compared with.
        least: both[0].least.map(|l| l.signed),
        most: both[0].most.map(|l| l.signed),
        largest: (both.iter())
            .filter_map(|d| d.largest.map(|l| l.signed.abs()))
            .reduce(f64::max),
        bound: over(|d| d.bound),
        beyond: 100.0 * over(|d| d.beyond),
    });
    found
}

fn light(x: &SurfaceCheck, setup: &Setup) -> Found {
    let mut found = Found::default();
    let (middle, size) = setup.room();
    let light = match x.skin.light {
        LightKind::Isophotes => Light::Isophotes {
            to: setup.way.unwrap_or(DVec3::Z),
            step: x.skin.step_angle,
        },
        LightKind::Highlight | LightKind::Reflection => {
            let along = setup.way.unwrap_or(DVec3::X);
            let at = setup.lamp.unwrap_or(middle + DVec3::Z * size);
            // The lamps lie side by side as seen from the skins.
            let side = along.cross(at - middle).try_normalize();
            let side = side.unwrap_or_else(|| along.any_orthonormal_vector());
            let lamps = Lamps {
                at,
                along,
                step: side * x.skin.spacing,
                count: x.skin.count as usize,
            };
            let eye = setup.eye.unwrap_or(middle + DVec3::Z * (5.0 * size));
            match x.skin.light {
                LightKind::Reflection => Light::Reflection { lamps, eye },
                _ => Light::Highlight(lamps),
            }
        }
    };
    let mut seen = HashSet::new();
    for shape in &setup.shapes {
        for piece in light_lines(&shape.solid, &shape.mesh.tris, &light, None) {
            seen.insert(piece.line);
            // Neighbours are told apart.
            let colour = if piece.line % 2 == 0 { BLUE } else { RED };
            found.overlay.coloured.push((piece.ends, colour));
        }
    }
    found.lines = seen.len();
    found
}

/// Places read of a cut for every tooth, so that it is drawn round.
const FINE: usize = 4;

fn cuts(x: &SurfaceCheck, setup: &Setup) -> Found {
    let mut found = Found::default();
    let normal = setup.way.unwrap_or(DVec3::Z);
    let at = setup.through.unwrap_or_else(|| setup.room().0);
    let count = x.skin.count.max(1);
    let teeth = x.comb_density.clamp(2, 1000) as usize;
    let tip = |p: &CutPlace| Some(p.at - p.side * (p.bend? * x.skin.bend_scale));
    let mut bend = 0.0_f64;
    for k in 0..count {
        let off = x.skin.offset + (k as f64 - 0.5 * (count - 1) as f64) * x.skin.spacing;
        let mut met = false;
        for shape in &setup.shapes {
            let o = at + normal * off;
            for run in cut(&shape.solid, &shape.mesh.tris, o, normal, FINE * teeth) {
                met = true;
                let coloured = &mut found.overlay.coloured;
                coloured.extend(run.windows(2).map(|w| ([w[0].at, w[1].at], GREEN)));
                let mut before: Option<DVec3> = None;
                for p in run.iter().step_by(FINE) {
                    let end = tip(p);
                    if let Some(end) = end {
                        coloured.push(([p.at, end], BLUE));
                        coloured.extend(before.map(|b| ([b, end], RED)));
                    }
                    before = end;
                }
                let bends = run.iter().filter_map(|p| p.bend);
                bend = bends.map(f64::abs).fold(bend, f64::max);
            }
        }
        found.lines += usize::from(met);
    }
    found.radius = (bend > 1e-9).then(|| 1.0 / bend);
    found
}

/// Edges of two skins this near, times the gap allowed, are a joint.
const NEAR: f64 = 10.0;

fn list(x: &SurfaceCheck, setup: &Setup) -> Found {
    let mut found = Found::default();
    let skins: Vec<(&Solid, &[Tri])> = (setup.shapes.iter())
        .map(|s| (&s.solid, s.mesh.tris.as_slice()))
        .collect();
    let rules: Vec<(Rule, f64)> = (x.skin.rules.iter())
        .map(|r| (r.rule.kernel(), r.limit))
        .collect();
    let gap = (rules.iter().find(|r| r.0 == Rule::Gap)).map_or(0.01, |r| r.1);
    found.verdicts = judge(&skins, &rules, (NEAR * gap).max(0.1));
    found.faults = (found.verdicts.iter())
        .flat_map(|v| v.faults.iter().map(|f| (v.rule, *f)))
        .collect();
    found
}
