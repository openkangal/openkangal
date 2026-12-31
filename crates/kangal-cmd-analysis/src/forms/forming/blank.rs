// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blank Estimate: the finished faces laid flat in one step.

use super::outcome::{judge_necking, limit_lines};
use super::place::{picked, refused, Frame, Net};
use super::shell::{both, largest, smallest, Drawn};
use super::{failed, metal, settings, usual_size, SAG, STAGES};
use crate::analysis::{
    FieldValues, FormCell, FormValues, SolvedBody, Study, Values, Weight, BLANK_ESTIMATE,
    BLANK_NECKING, BLANK_THICKNESS, BLANK_THINNING,
};
use crate::analysis_fields::{Fields, Step};
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use glam::DVec3;
use kangal_analysis::Watch;
use kangal_forming::{flatten, limits, Flattened, YieldLaw};
use std::sync::Arc;

pub(super) struct BlankEngine;

/// The middle of a sheet whose outside is `net`. At an edge between faces
/// the way in is longer, up to three times.
fn middle(net: &Net, thickness: f64) -> Vec<DVec3> {
    let mut sum = vec![DVec3::ZERO; net.points.len()];
    let normals: Vec<DVec3> = (net.triangles.iter())
        .map(|t| {
            let [a, b, c] = t.map(|n| net.points[n as usize]);
            (b - a).cross(c - a).normalize_or_zero()
        })
        .collect();
    let corner = |t: &[u32; 3], n: u32| {
        let k = t.iter().position(|m| *m == n).unwrap_or(0);
        let [a, b, c] = [0, 1, 2].map(|i| net.points[t[(k + i) % 3] as usize]);
        (b - a).angle_between(c - a)
    };
    for (t, normal) in net.triangles.iter().zip(&normals) {
        t.iter()
            .for_each(|n| sum[*n as usize] += corner(t, *n) * *normal);
    }
    let own: Vec<DVec3> = sum.iter().map(|n| n.normalize_or_zero()).collect();
    let mut least = vec![1.0f64; own.len()];
    for (t, normal) in net.triangles.iter().zip(&normals) {
        for n in t {
            let k = *n as usize;
            least[k] = least[k].min(own[k].dot(*normal));
        }
    }
    let way = own.iter().zip(least).zip(&net.points);
    way.map(|((n, c), p)| *p - 0.5 * thickness / c.max(1.0 / 3.0) * *n)
        .collect()
}

/// Size of the smallest rectangle around the outline whose one side lies
/// along a side of its hull; the longer one first.
fn around(outline: &[[f64; 2]]) -> [f64; 2] {
    let next = outline.iter().skip(1).chain(outline.first());
    let sizes = outline.iter().zip(next).filter_map(|(a, b)| {
        let (x, y) = (b[0] - a[0], b[1] - a[1]);
        let long = x.hypot(y);
        if long <= 0.0 {
            return None;
        }
        let across = |u: f64, v: f64| {
            let all = || outline.iter().map(|p| p[0] * u + p[1] * v);
            largest(all()) - smallest(all())
        };
        let (x, y) = (x / long, y / long);
        let [p, q] = [across(x, y), across(-y, x)];
        Some([p.max(q), p.min(q)])
    });
    sizes
        .min_by(|a, b| (a[0] * a[1]).total_cmp(&(b[0] * b[1])))
        .unwrap_or([0.0; 2])
}

/// A row for every point of every edge: 0 is the outer one.
fn outline_rows(flat: &Flattened) -> Vec<Vec<FormCell>> {
    let edges = flat.outline.iter().enumerate();
    let rows = edges.flat_map(|(k, edge)| {
        edge.iter().map(move |n| {
            let [x, y] = flat.points[*n as usize];
            [k as f64, x, y].map(FormCell::from).into()
        })
    });
    rows.collect()
}

impl OnBodies for BlankEngine {
    fn stages(&self, _study: &Study) -> usize {
        STAGES
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = settings(job.study)?;
        let faces = picked(job, bodies, BLANK_ESTIMATE.loads[0].id);
        let [own] = &faces[..] else {
            return Err(refused(
                "pick the faces of one side of the formed sheet, on one body",
            ));
        };
        let body = &bodies[own.body];
        let material = body.material.as_deref();
        let material = material.ok_or_else(|| refused("the formed part has no material"))?;
        let thick = s.get("thickness");
        let (metal, note) = metal(material, YieldLaw::even(), job.kelvin())?;
        let given = s.get("size");
        let area = Net::drawn(body, &own.faces).area();
        let size = if given > 0.0 { given } else { usual_size(area) };
        let net = Net::of(bodies, &faces, [size, SAG * thick], watch.stopped)?;
        let points = middle(&net, thick);
        let axis = match s.chosen("axis") {
            "x" => DVec3::X,
            "y" => DVec3::Y,
            _ => DVec3::Z,
        };
        let lowest = smallest(points.iter().map(|p| p.dot(axis)));
        let centre = net.middle();
        let frame = Frame::new(centre + (lowest - centre.dot(axis)) * axis, axis, 0.0);
        let shape: Vec<[f64; 3]> = points.iter().map(|p| frame.within(*p)).collect();
        let stopped = watch.stopped;
        let mut go_on = |done: f64| !stopped() && job.telling.part(done, STAGES);
        let mean_r = s.get("r");
        let flat = flatten(&shape, &net.triangles, thick, &metal, mean_r, &mut go_on);
        let flat = flat.map_err(failed)?;

        let given = s.get("limit");
        let limit = if given > 0.0 { given } else { metal.necking() };
        let strains = flat.major.iter().zip(&flat.minor);
        let used: Vec<f64> = strains.map(|(a, b)| limits::used(limit, *a, *b)).collect();
        let outer: Vec<[f64; 2]> = (flat.outline[0].iter())
            .map(|n| flat.points[*n as usize])
            .collect();
        let [length, width] = around(&outer);
        let necking = largest(used.iter().copied());
        let mut values = FormValues::of(&BLANK_ESTIMATE)
            .number("area", flat.area)
            .number("length", length)
            .number("width", width)
            .number("thinnest", smallest(flat.thickness.iter().copied()))
            .number("necking", necking)
            .table("outline", outline_rows(&flat))
            .chart("limits", limit_lines(limit, &flat.major, &flat.minor));
        values = judge_necking(values, necking, limit, given > 0.0).say(
            Weight::Note,
            "One step from flat to finished, without friction, bending and blank holder: good \
             for the size of the blank and a first look at the thickness. A Forming study says \
             whether the part can be drawn.",
        );
        if !flat.settled {
            values = values.say(
                Weight::Warning,
                "The estimate did not settle: the outline may still move. A larger element size \
                 helps.",
            );
        }

        let sheet = Drawn {
            frame: &frame,
            triangles: &net.triangles,
        };
        let skin = sheet.skin(&shape, &flat.thickness);
        let thinning: Vec<f64> = flat.thickness.iter().map(|t| 1.0 - t / thick).collect();
        let forms = vec![
            FieldValues::plain(&BLANK_THICKNESS, both(&flat.thickness)),
            FieldValues::plain(&BLANK_THINNING, both(&thinning)),
            FieldValues::plain(&BLANK_NECKING, both(&used)),
        ];
        let laid: Vec<[f64; 3]> = flat.points.iter().map(|p| [p[0], p[1], 0.0]).collect();
        let even = vec![thick; laid.len()];
        let step = |at: f64, points: &[[f64; 3]], thickness: &[f64]| Step {
            at,
            displacement: sheet.moved(&skin, points, thickness),
            forms: forms.clone(),
            ..Step::default()
        };
        let steps = vec![step(0.0, &shape, &flat.thickness), step(1.0, &laid, &even)];
        let solved = body.id.map(|body| SolvedBody {
            body,
            nodes: [0, skin.nodes.len()],
            skin: [0, skin.triangles.len()],
        });
        Ok(Computed {
            values: Values::Form(values),
            elements: net.triangles.len(),
            meshes: Vec::new(),
            parts: Parts {
                bodies: solved.into_iter().collect(),
                joints: Vec::new(),
                notes: note.into_iter().collect(),
            },
            fields: Fields {
                skin: Arc::new(skin),
                steps,
            },
        })
    }
}
