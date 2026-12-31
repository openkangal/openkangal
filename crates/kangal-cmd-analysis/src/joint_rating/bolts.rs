// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bolts of a static case, judged (docs/design/fastening.md, "Bolts").

use super::plates::{plate_of, Hole};
use super::strong::{Strong, WARM};
use super::{judged, Rating};
use crate::analysis::{Behaviour, BoltValues, JointValue, Tightened};
use crate::analysis_bolts::material_of_bolt;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::bolt_tightening::BoltTightening;
use glam::DVec3;
use kangal_analysis::fastening::bolt::{
    judge_bolt, BoltCase, Clamped, Engagement, Loads, Preload, Strengths, Thread, Tightening,
};
use kangal_analysis::fastening::{bending_at, bolt_loads, Verdict};
use kangal_analysis::structure::{Bolt, JointKind, JointResult};
use kangal_matdata::ROOM_TEMPERATURE;

/// Said with every judged bolt: what its factors rest on
/// (docs/design/fastening.md).
const GUIDE_VALUES: &str =
    "How far the preload scatters and what swing the thread stands are guide values of VDI 2230";

/// In a thread, and between parts whose friction is not given.
const FRICTION: f64 = 0.12;
/// The hole over the shank of a bolt.
const HOLE: f64 = 1.1;

impl Rating<'_> {
    /// Judges joint `k` when it is a bolt.
    pub(super) fn bolt(&self, k: usize, to: &mut JointValue) {
        let JointKind::Bolt(bolt) = &self.structure.joints[k].kind else {
            return;
        };
        let what = self.a.connection(to.connection).map(|c| c.behaviour);
        let Some(Behaviour::Bolt(values)) = what else {
            return;
        };
        match self.judge_bolt(k, bolt, &values) {
            Ok((demands, remarks)) => judged(to, &demands, remarks),
            Err(why) => to.remarks.push(why),
        }
    }

    fn judge_bolt(
        &self,
        k: usize,
        bolt: &Bolt,
        values: &BoltValues,
    ) -> Result<(Vec<Verdict>, Vec<String>), String> {
        let words = |e: kangal_analysis::fastening::FastenError| format!("Not judged: {e}");
        let preload = bolt.preload.filter(|p| *p > 0.0);
        let preload = preload.ok_or("Not judged: the bolt is not tightened")?;
        let thread = Thread::coarse(bolt.diameter)
            .ok_or("Not judged: there is no coarse thread of this diameter")?;
        let bodies = [0, 1].map(|i| bolt.ends[i][0].body);
        let (weaker, warm) = self
            .weaker(bodies, &bolt.axis)
            .ok_or("Not judged: a part has no material")?;
        if weaker.yielding <= 0.0 {
            return Err("Not judged: its parts have no strength".to_owned());
        }
        let mut remarks = Vec::new();
        let strengths = self.strengths(k, (bolt, values), &mut remarks)?;
        let (loads, friction) = self.loads(k, bolt, &mut remarks).map_err(words)?;
        let engaged = match values.engaged {
            Some(length) => {
                let far = self.strong(bodies[1], &bolt.axis);
                let far = far.and_then(|s| s.0.tensile);
                let tensile = far.ok_or("Not judged: the part with the thread has no strength")?;
                Some(Engagement { length, tensile })
            }
            None => None,
        };
        let tightening = match values.tightened {
            Tightened::Torque => Tightening::TorqueEstimated,
            Tightened::TorqueMeasured => Tightening::Torque,
            Tightened::Yield => Tightening::Yield,
            Tightened::Length => Tightening::Length,
            Tightened::Impact => Tightening::Impact,
        };
        let (holes, missing) = self.holes(bolt);
        let row = self.row(k, bolt, &holes);
        let carried = loads.unwrap_or_else(|| self.alone(k, bolt, preload));
        let got = judge_bolt(&BoltCase {
            thread,
            strengths,
            preload: Preload {
                middle: preload,
                tightening,
                settled: 0.0,
            },
            friction: FRICTION,
            clamped: Clamped {
                head: 2.0 * bolt.bearing[0],
                hole: HOLE * bolt.diameter,
                // It stands more before it gives way; this is on the safe
                // side.
                bearing: weaker.yielding,
                friction: friction.unwrap_or(FRICTION),
                // Only faces between its parts tell what is left between them.
                faces: usize::from(loads.is_some()),
            },
            engaged,
            plates: holes.map(|h| h.map(|h| h.plate)),
            row,
            loads: carried,
        })
        .map_err(words)?;
        remarks.extend(got.notes);
        remarks.extend(warm);
        // Only a shank that carries shear leans on its holes.
        if carried.shear > 0.0 && !got.held {
            remarks.extend(missing);
        }
        remarks.push(format!(
            "The largest preload is {:.1} times the least one by the way it is tightened; what the surfaces lose as they settle is not counted",
            tightening.scatter()
        ));
        remarks.push(GUIDE_VALUES.to_owned());
        Ok((got.demands, remarks))
    }

    /// The parts about the shank, for their holes, and what is not known.
    fn holes(&self, bolt: &Bolt) -> ([Option<Hole>; 2], Option<String>) {
        let mut missing = Vec::new();
        let found = [0, 1].map(|i| {
            let body = bolt.ends[i][0].body;
            let on = self.on.get(body)?;
            let strong = self.strong(body, &bolt.axis)?.0;
            let own = plate_of(on.solid, bolt.axis, bolt.diameter, strong);
            own.map_err(|why| missing.push(format!("{} {why}", on.entry.name)))
                .ok()
        });
        let missing = (!missing.is_empty()).then(|| {
            format!(
                "The edge of the hole a shank leans on is not judged on both sides: {}",
                missing.join(", ")
            )
        });
        (found, missing)
    }

    /// Of the property class the preload was chosen by, else of the material
    /// of the bolt.
    fn strengths(
        &self,
        k: usize,
        (bolt, values): (&Bolt, &BoltValues),
        remarks: &mut Vec<String>,
    ) -> Result<Strengths, String> {
        // It is as warm as what it goes through.
        let kelvin = self.warm.at(None, &bolt.axis);
        let c = self.a.connection(self.connections[k]);
        let known = BoltTightening::of(Some(self.source), c);
        if let Some(class) = known.class(values) {
            remarks.push(match class.doubt {
                "" => format!("Judged as a bolt of class {}", class.name),
                doubt => format!("Judged as a bolt of class {} ({doubt})", class.name),
            });
            // The softer classes are named by the rules themselves.
            if class.proof.is_none() && class.tensile >= 800.0 {
                remarks.push(
                    "The swing its thread stands is known for hardened bolts, not for stainless ones"
                        .to_owned(),
                );
            }
            if kelvin > ROOM_TEMPERATURE + WARM {
                remarks.push(format!(
                    "The bolt is at {:.0} \u{b0}C. Its class tells its strength at room temperature only: judged with that, which can be more than it has",
                    kelvin - ZERO_CELSIUS
                ));
            }
            return Ok(Strengths {
                yielding: class.yielding,
                tensile: class.tensile,
                // Its name is that strength in hundreds, or in tens as A2-70.
                counted: 100.0 * (class.tensile / 100.0).floor(),
                sheared: Strengths::sheared_of(class.name),
            });
        }
        let own = c.and_then(|c| material_of_bolt(self.a, self.study, self.source, c));
        let own = own.ok_or("Not judged: the bolt has no material")?;
        let (strong, warm) = Strong::at(&own, kelvin, "The bolt");
        let tensile = strong.tensile.filter(|_| strong.yielding > 0.0);
        let tensile = tensile.ok_or(
            "Not judged: the material of the bolt has no strength; choose its property class",
        )?;
        remarks.push(match c.is_some_and(|c| c.bolt.is_some()) {
            true => format!("Judged with the strength of its material, {}", own.name),
            false => format!(
                "Of what it is made is not known: judged with the strength of the part under its head, {}. Choose its property class",
                own.name
            ),
        });
        remarks.extend(warm);
        Ok(Strengths {
            yielding: strong.yielding,
            tensile,
            counted: tensile,
            sheared: Strengths::sheared_of(""),
        })
    }

    /// The moment that bends bolt `k` at its worse end, N·mm.
    fn bending(&self, k: usize, bolt: &Bolt) -> f64 {
        let along = (bolt.axis[1] - bolt.axis[0]).normalize_or_zero();
        let at = bolt.axis.map(|p| bending_at(&self.joints[k], p, along));
        at[0].max(at[1])
    }

    /// What is known of a bolt from itself alone.
    fn alone(&self, k: usize, bolt: &Bolt, preload: f64) -> Loads {
        let own = &self.joints[k];
        let along = (bolt.axis[1] - bolt.axis[0]).normalize_or_zero();
        Loads {
            tension: [own.tension.unwrap_or(preload) - preload, 0.0],
            unclamped: 0.0,
            shear: own.force.reject_from(along).length(),
            bending: self.bending(k, bolt),
            kept: 0.0,
        }
    }

    /// The loads of bolt `k` from the faces its two parts press on each
    /// other with, and the friction of these faces when it is given; `None`:
    /// there are no such faces.
    fn loads(
        &self,
        k: usize,
        bolt: &Bolt,
        remarks: &mut Vec<String>,
    ) -> Result<(Option<Loads>, Option<f64>), kangal_analysis::fastening::FastenError> {
        let joints = &self.structure.joints;
        let bodies = [0, 1].map(|i| bolt.ends[i][0].body);
        // The bolts that press the same two parts together.
        let mut own = (0, Vec::new(), Vec::new());
        let mut faces: Option<JointResult> = None;
        let mut friction = None;
        for (i, joint) in joints.iter().enumerate() {
            let result = self.joints[i];
            match &joint.kind {
                JointKind::Bolt(b) => {
                    let mut pair = [0, 1].map(|i| b.ends[i][0].body);
                    let mut mine = bodies;
                    pair.sort_unstable();
                    mine.sort_unstable();
                    if pair != mine {
                        continue;
                    }
                    if i == k {
                        own.0 = own.1.len();
                    }
                    own.1.push(result);
                    own.2.push(b.preload.unwrap_or(0.0));
                }
                JointKind::Faces { first, second, .. } => {
                    let pair = [first[0].body, second[0].body];
                    let sign = match pair {
                        p if p == bodies => 1.0,
                        p if p == [bodies[1], bodies[0]] => -1.0,
                        _ => continue,
                    };
                    let force = sign * result.force;
                    let sum = faces.get_or_insert(JointResult {
                        force: DVec3::ZERO,
                        ..result
                    });
                    sum.force += force;
                    let c = self.a.connection(self.connections[i]);
                    if let Some(Behaviour::Friction(mu)) = c.map(|c| c.behaviour) {
                        friction = Some(friction.map_or(mu, |f: f64| f.min(mu)));
                    }
                }
                _ => {}
            }
        }
        let Some(faces) = faces else {
            remarks.push(
                "No faces join its two parts: whether they slip or come apart is not judged"
                    .to_owned(),
            );
            return Ok((None, friction));
        };
        if own.1.len() > 1 {
            remarks.push(format!(
                "The loads of the joint are shared evenly by its {} bolts; one that is loaded at one side needs a closer look",
                own.1.len()
            ));
        }
        if friction.is_none() {
            remarks.push(format!(
                "The friction between its parts is taken as {FRICTION}"
            ));
        }
        let along = bolt.axis[1] - bolt.axis[0];
        let all = bolt_loads(&faces, &own.1, &own.2, along)?;
        Ok((
            all.get(own.0).map(|l| Loads {
                bending: self.bending(k, bolt),
                ..*l
            }),
            friction,
        ))
    }
}
