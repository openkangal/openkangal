// SPDX-License-Identifier: AGPL-3.0-or-later
//! A moment of the motion as it is told: places, speeds, what each joint and
//! drive carries, and everything that acts on each body.

use crate::acceleration::Answer;
use crate::equation::Owner;
use crate::force::{Applied, By};
use crate::state::State;
use crate::system::{wrench, System};
use crate::{Along, BeltNow, Energy, How, Place, Speed};
use glam::DVec3;

/// What a joint does at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointNow {
    /// Its angle and its way, with their speeds; 0 for a motion without a
    /// value.
    pub values: [f64; 2],
    pub speeds: [f64; 2],
    /// What it does to its second body: along the directions of the joint
    /// (across, square to both, axis), which move with the first body.
    /// Without friction, drives, springs and stops.
    pub force: DVec3,
    /// About the joint's point.
    pub moment: DVec3,
    /// Which of the force's and the moment's components other joints could
    /// carry as well: rigid bodies do not decide them.
    pub undecided: [bool; 6],
}

/// What a drive does at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriveNow {
    pub value: f64,
    pub speed: f64,
    /// The force or torque it needs or gives.
    pub effort: f64,
    pub power: f64,
}

/// Everything at one time.
#[derive(Clone, Debug)]
pub struct Moment {
    pub time: f64,
    pub places: Vec<Place>,
    pub speeds: Vec<Speed>,
    pub accelerations: Vec<Speed>,
    pub joints: Vec<JointNow>,
    pub drives: Vec<DriveNow>,
    /// The force of each pair of wheels along its line of action, above 0
    /// where the first drives forwards.
    pub teeth: Vec<f64>,
    pub belts: Vec<BeltNow>,
    /// The push of each cam on its roller.
    pub cams: Vec<f64>,
    /// How far each shape of each body is out; none for one that does not
    /// bend.
    pub bent: Vec<Vec<f64>>,
    /// All forces on the bodies but their weight, in the directions of the
    /// space.
    pub applied: Vec<Applied>,
    pub energy: Energy,
}

/// Below this part of the largest a force counts as decided.
const DECIDED: f64 = 1e-6;

/// Which components of the forces of the joints other joints could take.
pub(crate) fn undecided(sys: &System, s: &State, a: &Answer) -> Vec<[bool; 6]> {
    let count = sys.model.joints.len();
    let mut out = vec![[false; 6]; count];
    for forces in a.held.undecided() {
        let all: Vec<[f64; 6]> = (0..count).map(|j| local(sys, s, a, &forces, j)).collect();
        // Moments are compared as forces across the mechanism.
        let size = |i: usize| if i < 3 { 1.0 } else { 1.0 / sys.size };
        let sizes = all.iter().flat_map(|c| (0..6).map(move |i| (c[i], i)));
        let largest = sizes.map(|(v, i)| (v * size(i)).abs()).fold(0.0, f64::max);
        for (own, c) in out.iter_mut().zip(&all) {
            for (i, (own, c)) in own.iter_mut().zip(c).enumerate() {
                *own |= (c * size(i)).abs() > DECIDED * largest;
            }
        }
    }
    out
}

/// What joint `j` carries under `forces`, in its own directions.
fn local(sys: &System, s: &State, a: &Answer, forces: &[f64], j: usize) -> [f64; 6] {
    let r = sys.rubbing(s, &a.held, forces, j);
    let f = &sys.fitted[j];
    let first = &s.places[f.bodies[0]];
    let in_frame = |v: DVec3| f.frame.map(|d| first.direction(d).dot(v));
    let ([a, b, c], [d, e, f]) = (in_frame(r.force), in_frame(r.moment));
    [a, b, c, d, e, f]
}

/// What joint `j` carries and how it stands.
pub(crate) fn joint_now(
    sys: &System,
    s: &State,
    a: &Answer,
    j: usize,
    undecided: [bool; 6],
) -> JointNow {
    let c = local(sys, s, a, &a.forces, j);
    let mut out = JointNow {
        values: [0.0; 2],
        speeds: [0.0; 2],
        force: DVec3::new(c[0], c[1], c[2]),
        moment: DVec3::new(c[3], c[4], c[5]),
        undecided,
    };
    // The wall of a hole with play pushes in the place of equations.
    let f = &sys.fitted[j];
    let wall =
        (a.gathered.applied.iter()).filter(|p| p.by == By::Joint(j) && p.body == f.bodies[1]);
    for p in wall {
        let arm = p.at - sys.at(s, j)[1];
        let own = |v: DVec3| {
            let first = &s.places[f.bodies[0]];
            DVec3::from_array(f.frame.map(|d| first.direction(d).dot(v)))
        };
        out.force += own(p.force);
        out.moment += own(arm.cross(p.force));
    }
    for (i, along) in [Along::Turn, Along::Slide].into_iter().enumerate() {
        if sys.model.joints[j].has(along) {
            [out.values[i], out.speeds[i]] = sys.now(s, j, along);
        }
    }
    out
}

/// What drive `i` does.
pub(crate) fn drive_now(sys: &System, s: &State, a: &Answer, i: usize, t: f64) -> DriveNow {
    let d = &sys.model.drives[i];
    let [value, speed] = sys.now(s, d.joint, d.along);
    let effort = match &d.how {
        How::Pushes(e) => e.at(crate::Now {
            time: t,
            value,
            speed,
        }),
        How::Follows(_) => (sys.equations.iter().zip(&a.forces))
            .find(|(e, _)| e.owner == Owner::Drive(i))
            .map_or(0.0, |(_, f)| *f),
    };
    DriveNow {
        value,
        speed,
        effort,
        power: effort * speed,
    }
}

impl Moment {
    pub(crate) fn of(sys: &System, s: &State, t: f64, a: &Answer, sums: [f64; 2]) -> Moment {
        let open = undecided(sys, s, a);
        let mut applied = a.gathered.applied.clone();
        // The equations: at their joints, or at the centre of the body.
        let mut owners: Vec<Owner> = sys.equations.iter().map(|e| e.owner).collect();
        owners.dedup();
        for owner in owners {
            let (by, places) = match owner {
                Owner::Joint(j) => (By::Joint(j), vec![j]),
                Owner::Coupling(i) => {
                    let c = &sys.model.couplings[i];
                    (By::Coupling(i), vec![c.first.0, c.second.0])
                }
                Owner::Drive(i) => (By::Drive(i), vec![sys.model.drives[i].joint]),
                Owner::Cam(i) => {
                    let (point, _) = sys.rims[i].at(&s.places);
                    for body in sys.model.cams[i].bodies {
                        let [force, _] =
                            wrench(&sys.equations, &a.held.slopes, &a.forces, owner, body);
                        applied.push(Applied {
                            by: By::Cam(i),
                            body,
                            at: point,
                            force,
                            moment: DVec3::ZERO,
                        });
                    }
                    continue;
                }
                Owner::Start => continue,
            };
            let mut seen: Vec<usize> = Vec::new();
            for j in places {
                let point = sys.at(s, j)[1];
                for body in sys.fitted[j].bodies {
                    if seen.contains(&body) {
                        continue;
                    }
                    seen.push(body);
                    let [force, about_centre] =
                        wrench(&sys.equations, &a.held.slopes, &a.forces, owner, body);
                    let arm = point - s.places[body].at;
                    applied.push(Applied {
                        by,
                        body,
                        at: point,
                        force,
                        moment: about_centre - arm.cross(force),
                    });
                }
            }
        }
        Moment {
            time: t,
            places: s.places.clone(),
            speeds: s.speeds.clone(),
            accelerations: a.accelerations.clone(),
            joints: (open.into_iter().enumerate())
                .map(|(j, open)| joint_now(sys, s, a, j, open))
                .collect(),
            drives: (0..sys.model.drives.len())
                .map(|i| drive_now(sys, s, a, i, t))
                .collect(),
            teeth: a.gathered.teeth.clone(),
            belts: a.gathered.belts.clone(),
            cams: a.gathered.cams.clone(),
            bent: (sys.model.bodies.iter().zip(&sys.first))
                .map(|(b, first)| {
                    let count = b.bends.as_ref().map_or(0, |k| k.count());
                    s.bent[*first..first + count].to_vec()
                })
                .collect(),
            applied,
            energy: Energy::of(sys, s, a, sums),
        }
    }
}
