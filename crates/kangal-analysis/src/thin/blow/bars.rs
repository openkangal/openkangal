// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars and ropes in a blow (docs/design/walls-in-a-blow.md, "Bars and ropes").
//! Their lines, joints and supports are those of the model of beams every study of
//! bars has; here they are cut into pieces for the engine.

use super::stands::Stands;
use super::{refuse, BlowAsked};
use crate::frequency::TONNE_PER_MM3;
use crate::thin::bars::{axes, bars_and_ropes, BarPart};
use crate::thin::several::Weld;
use crate::AnalysisError;
use glam::DVec3;
use kangal_impact::{Bar, BarSection};
use kangal_shell::{Link, Place, Section};
use std::collections::BTreeMap;

/// Pieces of a bar at least.
const PIECES: f64 = 16.0;
/// Rows a section is cut in at least, and parts in the longest of them.
const ROWS: f64 = 16.0;

/// A point of a bar: the number of the bar among them, and that of the point.
pub(super) type On = (usize, u32);

/// How a bar is drawn: its section at each of its points.
#[derive(Clone)]
pub(super) struct Lined {
    pub points: Vec<DVec3>,
    /// The section's `y` and `z` at each point.
    pub axes: Vec<[DVec3; 2]>,
    pub outline: Vec<Vec<[f64; 2]>>,
}

#[derive(Default)]
pub(super) struct Bars {
    /// With where they are drawn, in the order of the parts.
    pub bars: Vec<(Bar, Lined)>,
    /// Points that go along with others.
    pub leads: BTreeMap<On, On>,
    /// What holds the ways of a point.
    pub moves: Vec<(On, DVec3)>,
    pub notes: Vec<String>,
}

impl Bars {
    /// The point that leads this one: itself when none does.
    pub fn root(&self, on: On) -> On {
        self.leads.get(&on).copied().unwrap_or(on)
    }
}

/// The area inside a closed line, negative when it goes round clockwise.
fn area(line: &[[f64; 2]]) -> f64 {
    let next = line.iter().cycle().skip(1);
    let each = line.iter().zip(next);
    0.5 * each.map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum::<f64>()
}

/// A section in small parts, in its principal axes. They have its area and second
/// moments exactly.
fn parts(section: &Section) -> Vec<[f64; 3]> {
    let points = || section.outline.iter().flatten();
    let mut heights: Vec<f64> = points().map(|p| p[1]).collect();
    heights.sort_by(f64::total_cmp);
    let (Some(low), Some(high)) = (heights.first(), heights.last()) else {
        return Vec::new();
    };
    let row = (high - low) / ROWS;
    let near = 1e-6 * (high - low);
    heights.dedup_by(|a, b| *a - *b < near);
    let mut raw: Vec<[f64; 3]> = Vec::new();
    for w in heights.windows(2) {
        let count = ((w[1] - w[0]) / row).ceil().max(1.0) as usize;
        let step = (w[1] - w[0]) / count as f64;
        for k in 0..count {
            let z = w[0] + (k as f64 + 0.5) * step;
            let mut cuts: Vec<f64> = Vec::new();
            for line in &section.outline {
                let next = line.iter().cycle().skip(1);
                for (a, b) in line.iter().zip(next) {
                    if (a[1] > z) != (b[1] > z) {
                        cuts.push(a[0] + (z - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                    }
                }
            }
            cuts.sort_by(f64::total_cmp);
            for ends in cuts.chunks_exact(2) {
                let wide = ends[1] - ends[0];
                let count = (wide / row).ceil().max(1.0) as usize;
                let own = wide / count as f64;
                raw.extend((0..count).map(|n| [ends[0] + (n as f64 + 0.5) * own, z, own * step]));
            }
        }
    }
    let whole: f64 = raw.iter().map(|p| p[2]).sum();
    let mean = |k: usize| raw.iter().map(|p| p[2] * p[k]).sum::<f64>() / whole;
    let middle = [mean(0), mean(1)];
    let (sin, cos) = section.angle.sin_cos();
    let scaled = section.area / whole;
    let mut out: Vec<[f64; 3]> = (raw.iter())
        .map(|p| {
            let (y, z) = (p[0] - middle[0], p[1] - middle[1]);
            [cos * y + sin * z, cos * z - sin * y, p[2] * scaled]
        })
        .collect();
    // What is left of the product of both goes by a shear, then each axis gets its
    // own second moment.
    let sum = |out: &[[f64; 3]], a: usize, b: usize| -> f64 {
        out.iter().map(|p| p[2] * p[a] * p[b]).sum()
    };
    let slant = sum(&out, 0, 1) / sum(&out, 0, 0);
    out.iter_mut().for_each(|p| p[1] -= slant * p[0]);
    for k in [0, 1] {
        let more = (section.second[k] / sum(&out, k, k)).sqrt();
        out.iter_mut().for_each(|p| p[k] *= more);
    }
    out
}

fn section_of(section: &Section) -> BarSection {
    let outer = section.outline.first().map_or(0.0, |l| area(l).abs());
    BarSection {
        parts: parts(section),
        shear: section.shear_area,
        twist: section.twist,
        twist_modulus: section.twist_modulus,
        radius: (outer / std::f64::consts::PI).sqrt(),
    }
}

/// The bars among `parts`, whose numbers there are `of`, for the engine.
pub(super) fn bars(
    own: &[BarPart],
    (of, welds): (&[usize], &[Weld]),
    asked: &BlowAsked,
) -> Result<Bars, AnalysisError> {
    if own.is_empty() {
        return Ok(Bars::default());
    }
    let is_rope = |k: usize| asked.ropes.get(of[k]).copied().unwrap_or(false);
    let ropes: Vec<bool> = (0..own.len()).map(is_rope).collect();
    let built = bars_and_ropes(own, welds, &ropes)?;
    let model = built.model;
    let stands = Stands::of(&model)?;
    let mut out = Bars {
        notes: built.notes,
        ..Bars::default()
    };
    // Where the points of the model are.
    let mut on: Vec<Option<On>> = vec![None; model.points.len()];
    for (k, (part, beams)) in own.iter().zip(built.beams).enumerate() {
        let all = &model.beams[beams];
        let sections = all.iter().map(|b| &model.bars[b.bar].section);
        let Some(section) = sections.clone().next() else {
            return Err(AnalysisError::BadInput("a bar without beams"));
        };
        if sections
            .clone()
            .any(|s| (s.area - section.area).abs() > 0.01 * section.area)
        {
            return refuse(format!(
                "{}: its section changes along it, which is not followed in a blow: take it as a \
                 solid",
                part.name
            ));
        }
        if section.warping > 0.0 && !ropes[k] {
            out.notes.push(format!(
                "{}: how its open section warps when it is twisted, and that a push beside its \
                 shear centre twists it, is left out",
                part.name
            ));
        }
        let at = |p: u32| model.points[p as usize];
        let long: f64 = all
            .iter()
            .map(|b| at(b.ends[0]).distance(at(b.ends[1])))
            .sum();
        let (sin, cos) = section.angle.sin_cos();
        let mut line = Lined {
            points: Vec::new(),
            axes: Vec::new(),
            outline: section.outline.clone(),
        };
        let mut ups = Vec::new();
        for beam in all {
            let [a, b] = beam.ends.map(at);
            let [y, z] = axes((b - a).normalize_or_zero(), beam.up);
            if line.points.is_empty() {
                on[beam.ends[0] as usize] = Some((k, 0));
                line.points.push(a);
                line.axes.push([y, z]);
            }
            let count = (a.distance(b) / long * PIECES - 1e-6).ceil().max(1.0) as usize;
            for n in 1..=count {
                line.points.push(a.lerp(b, n as f64 / count as f64));
                line.axes.push([y, z]);
                ups.push((cos * y + sin * z).to_array());
            }
            on[beam.ends[1] as usize] = Some((k, line.points.len() as u32 - 1));
        }
        let yields = asked.yields[of[k]].clone();
        if yields.as_ref().is_some_and(|h| h.kinematic != 0.0) {
            out.notes.push(super::study::falls_back(part.name));
        }
        let law = super::study::law(part.material, yields.map(|h| h.moving(0.0)));
        let points: Vec<[f64; 3]> = line.points.iter().map(DVec3::to_array).collect();
        let mut bar = Bar::new(
            part.name,
            (points, [0.0; 3]),
            section_of(section),
            law,
            part.density * TONNE_PER_MM3,
        );
        bar.up = ups;
        bar.rope = ropes[k];
        out.bars.push((bar, line));
    }
    let at = |p: u32| on.get(p as usize).copied().flatten();
    // Which points are one; a bar leads before a rope does.
    let mut over: BTreeMap<On, On> = BTreeMap::new();
    let first = |over: &BTreeMap<On, On>, mut p: On| {
        while let Some(next) = over.get(&p) {
            p = *next;
        }
        p
    };
    for link in &model.links {
        let Link::Follow {
            place: Place::Point(p),
            of,
        } = link
        else {
            continue;
        };
        let (Some(p), Some(q)) = (at(*p), of.first().and_then(|o| at(o.0))) else {
            return Err(AnalysisError::BadInput("the joints of the bars"));
        };
        let (p, q) = (first(&over, p), first(&over, q));
        if p != q {
            let (goes, leads) = if ropes[q.0] && !ropes[p.0] {
                (q, p)
            } else {
                (p, q)
            };
            over.insert(goes, leads);
        }
    }
    out.leads = over.keys().map(|p| (*p, first(&over, *p))).collect();
    // What holds a point holds the one that leads it.
    for (place, directions) in &stands.moves {
        if let Some(p) = point(*place).and_then(at) {
            let root = out.root(p);
            out.moves.extend(directions.iter().map(|d| (root, *d)));
        }
    }
    for (p, directions) in &stands.turns {
        if let Some(p) = at(*p) {
            let (bar, node) = out.root(p);
            let own = &mut out.bars[bar].0;
            if !own.rope {
                own.still
                    .extend(directions.iter().map(|d| (node, d.to_array())));
            }
        }
    }
    Ok(out)
}

fn point(place: Place) -> Option<u32> {
    match place {
        Place::Point(p) => Some(p),
        Place::Solid { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_shell::Profile;

    /// The parts have the moments of the section, and bend it plastic as it is: a
    /// flat bar with `b h² / 4`, a tube with `(D³ - d³) / 6`.
    #[test]
    fn parts_are_the_section() {
        let flat = Profile::Bar {
            height: 20.0,
            width: 8.0,
        };
        let tube = Profile::Tube {
            diameter: 50.0,
            wall: 1.5,
        };
        for (profile, want) in [
            (flat, 8.0 * 400.0 / 4.0),
            (tube, (50f64.powi(3) - 47f64.powi(3)) / 6.0),
        ] {
            let section = profile.section().unwrap();
            let own = parts(&section);
            let sum = |of: &dyn Fn(&[f64; 3]) -> f64| own.iter().map(of).sum::<f64>();
            assert!((sum(&|p| p[2]) - section.area).abs() < 1e-9 * section.area);
            assert!(own.iter().all(|p| p[2] > 0.0));
            for k in [0, 1] {
                let second = sum(&|p| p[2] * p[k] * p[k]);
                assert!((second - section.second[k]).abs() < 1e-9 * second);
            }
            // The larger one of both ways.
            let bent = [0, 1].map(|k| sum(&|p| p[2] * p[k].abs()));
            let most = f64::max(bent[0], bent[1]);
            assert!((most - want).abs() < 0.02 * want, "{most} {want}");
        }
    }
}
