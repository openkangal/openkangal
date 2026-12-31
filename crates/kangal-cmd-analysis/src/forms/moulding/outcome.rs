// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the filling gave, as the numbers, tables and pictures of the study.

use super::packed::After;
use super::Asked;
use crate::analysis::{FieldValues, FormCell, FormValues, ItemId, Values, Weight, MOULDING};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{on_faces, Computed, Job, Parts};
use glam::DVec3;
use kangal_analysis::structure::skin_of;
use kangal_analysis::Meshed;
use kangal_field::TET_EDGES;
use kangal_mould::{AirEnd, Cavity, Filling};
use std::f64::consts::PI;
use std::sync::Arc;

/// Of the volume in thick lumps: from here on it is said.
const BULKY: f64 = 0.1;
/// Fronts nearer to head on than this leave a clear line, rad.
const HEAD_ON: f64 = 0.75 * PI;
/// K: more warmth from shearing than this is reported.
const WARMED: f64 = 20.0;
/// mm: a deeper mark is seen on a smooth face.
const SEEN: f64 = 0.02;

pub(super) struct Filled {
    pub(super) cavity: Cavity,
    pub(super) filling: Filling,
    /// rad at each node.
    pub(super) meets: Vec<f64>,
    pub(super) ends: Vec<AirEnd>,
    /// Gates of fewer nodes than show their width.
    pub(super) narrow: Vec<String>,
    pub(super) plastic: String,
    /// Is each body a part, and not a runner?
    pub(super) parts: Vec<bool>,
    pub(super) after: After,
}

/// The values of the corners at all nodes of the meshes, body after body.
pub(super) fn to_all(meshed: &[&Meshed], own: &[f64]) -> Vec<f64> {
    let mut out = own.to_vec();
    let mut first = 0;
    for mesh in meshed.iter().map(|m| m.mesh()) {
        for block in &mesh.blocks {
            for e in 0..block.len() {
                let c = block.element(e);
                // In the middle of an edge, between its two corners.
                for (n, (a, b)) in c.iter().skip(4).zip(TET_EDGES) {
                    let at = |i: usize| own[first + c[i] as usize];
                    out[first + *n as usize] = 0.5 * (at(a) + at(b));
                }
            }
        }
        first += mesh.nodes.len();
    }
    out
}

struct Numbers<'a> {
    asked: &'a Asked,
    of: &'a Filled,
}

impl Numbers<'_> {
    fn there(&self) -> impl Iterator<Item = usize> + '_ {
        let f = &self.of.filling;
        let own = (0..f.arrival.len()).filter(|n| f.arrival[*n].is_finite());
        own.filter(|n| self.of.cavity.thickness_at(*n) > 0.0)
    }

    /// Of all parts or of all runners, mm³.
    fn volume(&self, parts: bool) -> f64 {
        let c = &self.of.cavity;
        let own = c.bodies.iter().zip(&self.of.parts);
        let own = own.filter(|b| *b.1 == parts);
        own.map(|b| c.volume_of(b.0.clone())).sum()
    }

    /// The state of the machine at `time`.
    fn row(&self, time: f64) -> Vec<FormCell> {
        let all = &self.of.filling.moments;
        let at = all.partition_point(|m| m.at < time).min(all.len() - 1);
        let m = all[at];
        vec![
            FormCell::from(time),
            FormCell::from(m.full),
            FormCell::from(m.pressure),
            FormCell::from(m.force),
        ]
    }

    fn air(&self) -> Vec<Vec<FormCell>> {
        let row = |e: &AirEnd| {
            let name = match e.shut_in {
                true => "caught inside a wall",
                false => "at an edge",
            };
            let mut out = vec![FormCell::from(name.to_owned())];
            out.extend(e.at.to_array().map(FormCell::from));
            out.push(FormCell::from(e.time));
            out
        };
        self.of.ends.iter().map(row).collect()
    }

    fn values(&self) -> FormValues {
        let f = &self.of.filling;
        let c = &self.of.cavity;
        let coldest = self.there().map(|n| f.front[n]);
        // Of the parts alone; what is in the runners is told by itself.
        let of_parts = c.bodies.iter().zip(&self.of.parts).filter(|b| *b.1);
        let of_parts = of_parts.flat_map(|b| b.0.clone());
        let walls = of_parts.map(|n| c.thickness_at(n)).filter(|h| *h > 0.0);
        let thinnest = walls.clone().fold(f64::INFINITY, f64::min);
        let caught = self.of.ends.iter().filter(|e| e.shut_in).count();
        let course = |of: fn(&kangal_mould::Moment) -> f64| {
            let points = f.moments.iter().map(|m| [m.at, of(m)]).collect();
            vec![(self.of.plastic.clone(), points)]
        };
        let mut out = FormValues::of(&MOULDING)
            .number("time", f.time())
            .number("full", f.full)
            .number("pressure", f.most_pressure())
            .number("force", f.most_force())
            .number("coldest", coldest.fold(f64::INFINITY, f64::min))
            .number("caught", caught as f64)
            .number("volume", self.volume(true))
            .number("runners", self.volume(false))
            .number("thinnest", thinnest)
            .number("thickest", kangal_field::largest(walls))
            .table("states", f.states.iter().map(|s| self.row(s.0)).collect())
            .table("air", self.air())
            .chart("pressure", course(|m| m.pressure))
            .chart("force", course(|m| m.force))
            .first_shown(f.states.len() - 1);
        if let Some(p) = &self.of.after.packed {
            // g in kg.
            out = out
                .number("mass", 1e-3 * p.mass)
                .number("sink", self.deepest(&p.sinks));
            if p.time.is_finite() {
                out = out.number("firm", p.time);
            }
            if let Some(t) = p.gate_frozen {
                out = out.number("gate_frozen", t);
            }
        }
        if let Some(smaller) = self.smaller() {
            let of_parts = self.of.after.warped.iter().zip(&self.of.parts);
            let of_parts = of_parts.filter(|w| *w.1).flat_map(|w| &w.0.left);
            let most = kangal_field::largest(of_parts.map(|u| u.length()));
            out = out.number("warp", most).number("smaller", smaller);
        }
        for (weight, text) in self.said() {
            out = out.say(weight, text);
        }
        out
    }

    fn said(&self) -> Vec<(Weight, String)> {
        let f = &self.of.filling;
        let c = &self.of.cavity;
        let mut out = Vec::new();
        if f.is_full() {
            out.push((Weight::Good, "The part fills.".to_owned()));
        } else {
            let text = format!(
                "{:.1} % of the part stays empty: the melt freezes or the pressure is not enough. \
                 Fill faster, use a warmer melt or mould, a thicker wall, or another gate.",
                100.0 * (1.0 - f.full)
            );
            out.push((Weight::Critical, text));
        }
        if f.ran_out {
            let text = format!(
                "At {:.0} MPa the machine could not keep the flow: the filling took {:.2} s \
                 instead of {:.2} s.",
                self.asked.most,
                f.time(),
                self.asked.time
            );
            out.push((Weight::Warning, text));
        }
        let caught = self.of.ends.iter().filter(|e| e.shut_in).count();
        if caught > 0 {
            let text = format!(
                "Air is caught inside a wall in {caught} places (see the table): no gap of the \
                 mould is near. Move the gate, change the wall, or let the air out there by a pin."
            );
            out.push((Weight::Warning, text));
        }
        let met: Vec<usize> = self.there().filter(|n| self.of.meets[*n] > 0.0).collect();
        if !met.is_empty() {
            let most = kangal_field::largest(met.iter().map(|n| self.of.meets[*n]));
            let coldest = met
                .iter()
                .map(|n| f.front[*n])
                .fold(f64::INFINITY, f64::min);
            let kind = match most >= HEAD_ON {
                true => "head on",
                false => "side by side",
            };
            let text = format!(
                "Fronts meet {kind}, with the melt at {:.0} \u{b0}C or more there: the line is \
                 weaker than the wall and can be seen. Keep it away from loads.",
                coldest - 273.15
            );
            out.push((Weight::Note, text));
        }
        let warmest = kangal_field::largest(self.there().map(|n| f.front[n].max(f.mean[n])));
        if warmest > self.asked.melt + WARMED {
            let text = format!(
                "Shearing warms the melt by {:.0} K: compare it with what the plastic bears, or \
                 fill more slowly.",
                warmest - self.asked.melt
            );
            out.push((Weight::Warning, text));
        }
        let bulky = c.bulky();
        if bulky > BULKY {
            let text = format!(
                "{:.0} % of the volume is too thick for its length: there the melt does not flow \
                 as between two walls, and pressure and times are rough.",
                100.0 * bulky
            );
            out.push((Weight::Warning, text));
        }
        for name in &self.of.narrow {
            let text = format!(
                "{name} is narrower than the mesh is fine: the pressure close to it is rough. \
                 Give its faces smaller elements."
            );
            out.push((Weight::Warning, text));
        }
        if self.of.parts.iter().all(|p| *p) {
            let text = "Computed without the runners before the gates, so the machine needs more \
                        pressure than this.";
            out.push((Weight::Note, text.to_owned()));
        }
        self.said_after(&mut out);
        out.push((Weight::Note, LEFT_OUT.to_owned()));
        out
    }
}

impl Numbers<'_> {
    /// By how much the parts are evenly smaller, their mean.
    fn smaller(&self) -> Option<f64> {
        let own = self.of.after.warped.iter().zip(&self.of.parts);
        let own: Vec<f64> = own.filter(|w| *w.1).map(|w| w.0.smaller).collect();
        (!own.is_empty()).then(|| own.iter().sum::<f64>() / own.len() as f64)
    }

    /// The largest of `sinks` on the parts: a mark on a runner is no harm.
    fn deepest(&self, sinks: &[f64]) -> f64 {
        let own = self.of.cavity.bodies.iter().zip(&self.of.parts);
        let own = own.filter(|b| *b.1).flat_map(|b| b.0.clone());
        kangal_field::largest(own.map(|n| sinks[n]))
    }

    fn said_after(&self, out: &mut Vec<(Weight, String)>) {
        let after = &self.of.after;
        for text in &after.missing {
            out.push((Weight::Warning, text.clone()));
        }
        let (Some(p), Some(asked)) = (&after.packed, &self.asked.packs) else {
            return;
        };
        let end = self.of.filling.time() + asked.time;
        match p.gate_frozen {
            Some(t) => out.push((
                Weight::Good,
                format!("The gates are frozen after {t:.1} s: pressing longer does nothing."),
            )),
            None => out.push((
                Weight::Warning,
                format!(
                    "The gates are still open when the pressure goes after {end:.1} s: melt can \
                     come back out. Hold it longer."
                ),
            )),
        }
        if let Some(smaller) = self.smaller() {
            let text = format!(
                "Make the mould {:.2} % larger; the warping shown is what that does not make good.",
                100.0 * smaller
            );
            out.push((Weight::Note, text));
        }
        if !p.time.is_finite() {
            let text = "The thickest wall did not get firm in the time that was computed: the \
                        mould is hardly colder than what counts as firm.";
            out.push((Weight::Critical, text.to_owned()));
        }
        let deepest = self.deepest(&p.sinks);
        if deepest > SEEN {
            let text = format!(
                "Sink marks up to about {deepest:.2} mm, where the wall is thicker than beside it. \
                 Hold a higher pressure, or make ribs thinner than two thirds of their wall."
            );
            out.push((Weight::Warning, text));
        }
        out.push((Weight::Note, AFTER.to_owned()));
    }
}

const AFTER: &str =
    "Shrinkage is taken the same in every direction and both sides are cooled alike: \
     warping from a mould that is warmer on one side, from fibres and from crystals along the flow \
     is not in it. The depth of a sink mark is an estimate.";

const LEFT_OUT: &str = "The melt keeps its volume while it fills; its weight, its inertia and the \
     direction fibres take are left out. The viscosity is that of the one grade the material names.";

/// The pictures and numbers of the filled part.
pub(super) fn computed(
    job: &Job,
    asked: &Asked,
    of: &Filled,
    meshed: &[&Meshed],
    ids: &[ItemId],
) -> Computed {
    let drawn = skin_of(meshed);
    let whole = |own: &[f64]| to_all(meshed, own);
    let f = &of.filling;
    let arrival = whole(&f.arrival);
    let end = f.time();
    // What stays empty is not drawn, so its number only must not disturb.
    let known: Vec<f64> = arrival.iter().map(|t| t.min(end)).collect();
    let mut fixed = vec![known, Vec::new()];
    for own in [&of.meets, &f.front, &f.frozen, &of.cavity.thickness()] {
        fixed.push(whole(own));
    }
    if let Some(p) = &of.after.packed {
        // What is not firm by then shows the last moment that was computed.
        let last = p.pressures.last().map_or(end, |m| m[0]);
        let firm: Vec<f64> = p.firm.iter().map(|t| t.min(last)).collect();
        for own in [&p.shrinks, &p.sinks, &firm] {
            fixed.push(whole(own));
        }
    }
    let last = f.states.len() - 1;
    let full = f.is_full();
    let step = |(n, (time, pressure)): (usize, &(f64, Vec<f64>))| {
        let all = n == last && full;
        let empty = |t: &[u32; 3]| t.iter().any(|n| arrival[*n as usize] > *time);
        let hidden = (0u32..).zip(&drawn.triangles);
        let hidden = hidden.filter(|(_, t)| !all && empty(t));
        // The highest pressures stand at the switch-over, not at the end.
        let pressure = whole(if n == last { &f.pressure } else { pressure });
        let values = |(k, own): (usize, &Vec<f64>)| {
            let own = if k == 1 {
                pressure.clone()
            } else {
                own.clone()
            };
            FieldValues::plain(MOULDING.fields[k], own)
        };
        Step {
            at: *time,
            hidden: hidden.map(|(n, _)| n).collect(),
            forms: fixed.iter().enumerate().map(values).collect(),
            ..Step::default()
        }
    };
    let mut steps: Vec<Step> = f.states.iter().enumerate().map(step).collect();
    let left: Vec<DVec3> = (of.after.warped.iter())
        .flat_map(|w| w.left.iter().copied())
        .collect();
    if !left.is_empty() {
        // Only the part that is cold has it: the last picture.
        for s in &mut steps {
            s.displacement = vec![DVec3::ZERO; left.len()];
        }
        if let Some(s) = steps.last_mut() {
            s.displacement = left;
        }
    }
    let skin = Skin {
        nodes: drawn.nodes,
        triangles: drawn.triangles.clone(),
        parabolic: job.parabolic(),
        faces: Vec::new(),
    };
    let fields = Fields {
        skin: Arc::new(skin),
        steps,
    };
    Computed {
        values: Values::Form(Numbers { asked, of }.values()),
        elements: meshed.iter().map(|m| m.elements()).sum(),
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(ids, &drawn.bodies),
            joints: Vec::new(),
            notes: Vec::new(),
        },
        fields: on_faces(fields, meshed),
    }
}
