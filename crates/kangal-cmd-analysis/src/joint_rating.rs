// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the connections of a static case carry, judged by the rules of
//! `kangal-fasten` where there are rules (docs/design/analysis-bodies.md,
//! "Welds and connectors in the window"; docs/design/fastening.md): seams,
//! spots and bolts. A connection that cannot be judged says why.

mod bolts;
mod lap;
mod plates;
mod strong;
mod warm;

use crate::analysis::{
    Analysis, Behaviour, Demand, DemandOf, ItemId, JointCondition, JointDetail, JointValue, Study,
    WeldPieceValue, WeldValues,
};
use crate::analysis_bodies::{material_of_body, taking, Taking};
use crate::analysis_case::MM;
use crate::analysis_source::Source;
use crate::analysis_structure::StructureCase;
use crate::engines::Job;
use crate::welds::lines::{sheets, SideOf};
use glam::DVec3;
use kangal_analysis::fastening::weld::{
    judge_seam, seam_life, Seam, SeamClasses, SeamKind, Spot, SpotSheet,
};
use kangal_analysis::fastening::{seam_forces, spot_forces, worst, Measure, Verdict};
use kangal_analysis::fatigue::Loading;
use kangal_analysis::structure::{
    Fastened, JointKind, JointResult, JointState, Structure, StructureResult, Weld, WeldResult,
    WeldShape,
};
use strong::{rule_for, Strong};
use warm::Warm;

/// How much is used at each place, the demands at the worst one, and remarks.
type Judging = (Vec<f64>, Vec<Verdict>, Vec<String>);
/// Bending of a spot below this part of the strength of its sheet is not worth
/// a word.
const PEEL_COUNTS: f64 = 0.05;

struct Rating<'a> {
    a: &'a Analysis,
    study: &'a Study,
    source: &'a Source,
    on: Vec<Taking<'a>>,
    structure: &'a Structure<'a>,
    connections: &'a [ItemId],
    /// Of each joint; empty where only some were told.
    joints: &'a [JointResult],
    warm: Warm,
}

/// What each joint of `case` carries in `r`, judged.
pub(crate) fn joint_values(
    job: &Job,
    case: &StructureCase,
    r: &StructureResult,
) -> Vec<JointValue> {
    let rating = Rating {
        a: job.a,
        study: job.study,
        source: job.source,
        on: taking(job.a, job.source),
        structure: &case.structure,
        connections: &case.connections,
        joints: &r.joints,
        warm: Warm::of(job),
    };
    let all: Vec<_> = r.joints.iter().copied().enumerate().collect();
    let mut out = rating.values(&all, &r.fastened);
    for (k, value) in out.iter_mut().enumerate() {
        rating.bolt(k, value);
    }
    out
}

/// What some joints of a case in steps `carried`, by their numbers. Welds are
/// judged; bolts are not, since what is left between their parts is not told.
pub(crate) fn fastener_values(
    job: &Job,
    (structure, connections): (&Structure, &[ItemId]),
    carried: &[(usize, JointResult)],
    fastened: &Fastened,
) -> Vec<JointValue> {
    let rating = Rating {
        a: job.a,
        study: job.study,
        source: job.source,
        on: taking(job.a, job.source),
        structure,
        connections,
        joints: &[],
        warm: Warm::of(job),
    };
    let mut out = rating.values(carried, fastened);
    for value in &mut out {
        let what = job.a.connection(value.connection).map(|c| c.behaviour);
        if matches!(what, Some(Behaviour::Bolt(_))) {
            value.remarks.push(
                "Not judged: a bolt is judged in a Static study, where its preload is known apart from the loads"
                    .to_owned(),
            );
        }
    }
    out
}

fn plain(connection: ItemId, j: &JointResult) -> JointValue {
    JointValue {
        connection,
        at: j.at.into(),
        force: j.force.into(),
        moment: (j.moment / MM).into(),
        area: j.area,
        pressure: j.pressure,
        gap: j.gap,
        tension: j.tension,
        state: match j.state {
            JointState::Holding => JointCondition::Holding,
            JointState::Sliding => JointCondition::Sliding,
            JointState::PartlyOpen => JointCondition::PartlyOpen,
            JointState::Open => JointCondition::Open,
        },
        detail: None,
        demands: Vec::new(),
        remarks: Vec::new(),
    }
}

fn demand(v: &Verdict) -> Demand {
    Demand {
        what: v.what.to_owned(),
        acting: v.acting,
        allowed: v.allowed,
        of: match v.of {
            Measure::Stress => DemandOf::Stress,
            Measure::Force => DemandOf::Force,
            Measure::Share => DemandOf::Share,
        },
    }
}

/// Keeps `demands` with what is to be said of them.
fn judged(to: &mut JointValue, demands: &[Verdict], remarks: Vec<String>) {
    // A number that cannot be written into a file says nothing.
    let sound = demands
        .iter()
        .filter(|v| v.acting.is_finite() && v.allowed.is_finite());
    to.demands.extend(sound.map(demand));
    to.remarks.extend(remarks);
}

fn pieces(w: &WeldResult, used: &[f64]) -> Vec<WeldPieceValue> {
    let of = |(i, p): (usize, &kangal_analysis::structure::WeldPiece)| WeldPieceValue {
        at: p.at.into(),
        length: p.length,
        force: p.force.into(),
        bending: p.bending,
        used: used.get(i).copied().filter(|u| u.is_finite()),
    };
    w.pieces.iter().enumerate().map(of).collect()
}

impl Rating<'_> {
    /// The values of the joints `carried`, with what passes along them.
    fn values(&self, carried: &[(usize, JointResult)], fastened: &Fastened) -> Vec<JointValue> {
        let named = carried
            .iter()
            .filter_map(|(k, joint)| Some((*k, plain(*self.connections.get(*k)?, joint))));
        let mut out: Vec<(usize, JointValue)> = named.collect();
        let mut of = |joint: usize, tell: &mut dyn FnMut(&mut JointValue)| {
            let own = out.iter_mut().find(|v| v.0 == joint);
            own.into_iter().for_each(|v| tell(&mut v.1));
        };
        for c in &fastened.connectors {
            let turned =
                |v: [f64; 6]| std::array::from_fn(|k| if k < 3 { v[k] } else { v[k] / MM });
            of(c.joint, &mut |to| {
                to.detail = Some(JointDetail::Motion {
                    axes: c.axes.map(Into::into),
                    motion: c.motion,
                    force: turned(c.force),
                });
                to.remarks.push(
                    "Its forces are told; whether its pin, key or bearing carries them is not judged"
                        .to_owned(),
                );
            });
        }
        for g in &fastened.glue {
            of(g.joint, &mut |to| {
                to.detail = Some(JointDetail::Glue {
                    holds: g.holds,
                    gone: g.gone,
                    used: g.used,
                });
            });
        }
        for w in &fastened.welds {
            of(w.joint, &mut |to| self.weld(w, to));
        }
        out.into_iter().map(|v| v.1).collect()
    }

    /// The strengths of a body as warm as it is at `places`, and what is to be
    /// said of them.
    fn strong(&self, body: usize, places: &[DVec3]) -> Option<(Strong, Option<String>)> {
        let entry = self.on.get(body)?.entry;
        let own = material_of_body(self.a, self.study, self.source, entry)?;
        let kelvin = self.warm.at(Some(entry.id), places);
        Some(Strong::at(&own, kelvin, &entry.name))
    }

    /// The least of both bodies of a joint.
    fn weaker(&self, bodies: [usize; 2], places: &[DVec3]) -> Option<(Strong, Vec<String>)> {
        let (first, said) = self.strong(bodies[0], places)?;
        let (second, also) = self.strong(bodies[1], places)?;
        let mut words: Vec<String> = said.into_iter().chain(also).collect();
        words.dedup();
        Some((first.weaker(second), words))
    }

    fn weld(&self, w: &WeldResult, to: &mut JointValue) {
        let JointKind::Weld(weld) = &self.structure.joints[w.joint].kind else {
            return;
        };
        let bodies = [0, 1].map(|i| weld.ends[i][0].body);
        let places: Vec<DVec3> = w.pieces.iter().map(|p| p.at).collect();
        let (weaker, warm) = self.weaker(bodies, &places).unzip();
        let judging = match (weaker, &weld.shape) {
            (None, _) => Err("Not judged: a part has no material".to_owned()),
            (Some(s), WeldShape::Fillet { throat, .. }) => {
                self.seam(w, to.connection, (SeamKind::Fillet, *throat), s)
            }
            (Some(s), WeldShape::Butt { throat, .. }) => {
                self.seam(w, to.connection, (SeamKind::Butt, *throat), s)
            }
            (Some(s), WeldShape::Spots { diameter, .. }) => self.spots(w, weld, *diameter, s),
        };
        let used = match judging {
            Ok((used, demands, remarks)) => {
                judged(to, &demands, remarks);
                to.remarks.extend(warm.unwrap_or_default());
                used
            }
            Err(why) => {
                to.remarks.push(why);
                Vec::new()
            }
        };
        to.detail = Some(JointDetail::Weld {
            pieces: pieces(w, &used),
            averaged_over: w.averaged_over,
        });
    }

    fn seam(
        &self,
        w: &WeldResult,
        connection: ItemId,
        (kind, throat): (SeamKind, f64),
        strong: Strong,
    ) -> Result<Judging, String> {
        let words = |e: kangal_analysis::fastening::FastenError| format!("Not judged: {e}");
        let (rule, how) = rule_for(strong)?;
        let (at, length) = seam_forces(w).map_err(words)?;
        let got = judge_seam(&Seam { kind, throat }, length, &at, &rule).map_err(words)?;
        let mut demands = got.demands;
        let mut remarks = got.notes;
        remarks.insert(0, how);
        let what = self.a.connection(connection).map(|c| c.behaviour);
        if let Some(Behaviour::Weld(WeldValues {
            repeats: Some(repeats),
            ..
        })) = what
        {
            let classes = SeamClasses::default();
            let life = seam_life(&got.throats, &classes, &Loading::ZeroToMax, repeats);
            match life {
                Ok(life) => {
                    let damage = life.damage[life.place];
                    demands.push(Verdict::share("Life of the seam", damage, 1.0));
                    remarks.push(format!(
                        "Life: the loads come and go {repeats:.0} times, a seam not welded through cracks from its root (classes 36 and 80 of EN 1993-1-9, without a safety factor)"
                    ));
                }
                Err(e) => remarks.push(format!("Its life is not judged: {e}")),
            }
        }
        remarks.extend(rough_bending(w.averaged_over, throat));
        Ok((got.utilisation, demands, remarks))
    }

    fn spots(
        &self,
        w: &WeldResult,
        weld: &Weld,
        diameter: f64,
        strong: Strong,
    ) -> Result<Judging, String> {
        let tensile = strong
            .tensile
            .ok_or("Not judged: a sheet has no tensile strength")?;
        let sides = [0, 1].map(|i| {
            let shape = self.on[weld.ends[i][0].body].solid;
            SideOf {
                solid: &shape.solid,
                mesh: &shape.mesh,
                faces: weld.ends[i].iter().map(|f| f.face).collect(),
            }
        });
        let mut used: Vec<f64> = Vec::new();
        let mut most: Vec<Verdict> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        let spot = Spot { diameter };
        for (piece, forces) in w.pieces.iter().zip(spot_forces(w)) {
            let [thin, thick] = sheets(&sides, piece.at)
                .ok_or("Not judged: the thickness of its sheets cannot be measured")?;
            let sheet = SpotSheet {
                thin,
                thick,
                tensile,
            };
            for note in spot.notes(&sheet, &forces) {
                if !notes.contains(&note) {
                    notes.push(note);
                }
            }
            let demands = spot.judge(&sheet, &forces, 1.25);
            let demands = demands.map_err(|e| format!("Not judged: {e}"))?;
            let own = worst(&demands).map_or(0.0, Verdict::utilisation);
            if used.iter().all(|u| own > *u) {
                most = demands;
            }
            used.push(own);
        }
        let how = format!(
            "{} spots of {diameter:.1} mm, judged after EN 1993-1-3; the worst one is given. The end of the sheet beyond them and its section between them are not judged",
            w.pieces.len()
        );
        // A moment that peels the sheets from each other is in no rule.
        let bent = kangal_field::largest(w.pieces.iter().map(|p| p.bending));
        if bent.is_nan() {
            return Err("Not judged: the bending of a spot is no number".into());
        }
        let stress = 32.0 * bent / (std::f64::consts::PI * diameter.powi(3));
        if stress > PEEL_COUNTS * tensile {
            notes.push(format!(
                "A spot is also bent by up to {:.2} N m, {stress:.0} MPa at the edge of its nugget: no rule for that is known here, and it is not in what is used",
                bent / 1000.0
            ));
        }
        let places: Vec<DVec3> = w.pieces.iter().map(|p| p.at).collect();
        notes.insert(0, how);
        notes.extend(spot.spacing_note(&places));
        Ok((used, most, notes))
    }
}

/// Said when the elements beside a seam are too large for its bending. In a
/// series of meshes elements up to 1.25 throats kept the bending within a
/// sixth of what it settles at, larger ones did not (mesh-connections.md,
/// "The mesh beside a seam"); the average along the seam goes over two
/// elements.
pub(crate) fn rough_bending(averaged_over: Option<f64>, throat: f64) -> Option<String> {
    let element = averaged_over? / 2.0;
    (element > 1.25 * throat).then(|| {
        format!(
            "The bending of the seam is rough: the elements beside it are {element:.1} mm large, its throat {throat:.1} mm. Switch on Small Elements Beside It in the weld, or give the faces there a smaller local size, and compute again"
        )
    })
}

#[cfg(test)]
#[path = "joint_rating_tests.rs"]
mod tests;
