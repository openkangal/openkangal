// SPDX-License-Identifier: AGPL-3.0-or-later
//! Frames of beams: points, members between them with a section, supports and
//! loads (docs/design/shells-and-beams.md, "Doors"). No solid is needed; the
//! results are drawn on the sections swept along the members.

use super::answers::{reactions, Held};
use super::in_words;
use super::on_beams::{at_rest, factors, grounds, modes, still, strained};
use crate::compute::{check_material, start};
use crate::frequency::TONNE_PER_MM3;
use crate::structure::BucklingShape;
use crate::{AnalysisError, FrequencyResult, Material, Stage, StaticResult, Watch, MAX_MODES};
use glam::DVec3;
use kangal_shell::view::beam_skin;
use kangal_shell::{Bar, Beam, BeamForces, Hold, Load as Own, Model, Place, Ply};

pub use kangal_shell::{Profile, Section, Warp};

/// Stretches along a member its shape is drawn with.
const DRAWN: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    /// What it is called in messages.
    pub name: String,
    /// In [`Frame::points`].
    pub ends: [usize; 2],
    pub profile: Profile,
    pub material: Material,
    /// kg/m³; needed by the weight and by frequencies.
    pub density: Option<f64>,
    /// The way the height of the section points.
    pub up: DVec3,
    /// The centroid from the line between the ends, along the width and the
    /// height of the section, mm.
    pub offset: [f64; 2],
    /// What both ends do to the warping of an open section that twists.
    pub warp: [Warp; 2],
}

/// What holds a point: displacements (mm), then turns (radians) about the axes;
/// `None` is free.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Support {
    pub point: usize,
    pub values: [Option<f64>; 6],
}

impl Support {
    pub fn clamp(point: usize) -> Support {
        Support {
            point,
            values: [Some(0.0); 6],
        }
    }

    /// Held in place and free to turn.
    pub fn pin(point: usize) -> Support {
        let (held, free) = (Some(0.0), None);
        Support {
            point,
            values: [held, held, held, free, free, free],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FrameLoad {
    /// N and N·mm at a point.
    Point {
        point: usize,
        force: DVec3,
        moment: DVec3,
    },
    /// N/mm all along a member.
    Along { member: usize, force: DVec3 },
    /// The weight of every member; `pull` in mm/s², the way it falls.
    Gravity { pull: DVec3 },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub points: Vec<DVec3>,
    pub members: Vec<Member>,
    pub supports: Vec<Support>,
}

/// What a member carries.
#[derive(Clone, Debug)]
pub struct MemberResult {
    pub forces: BeamForces,
    pub section: Section,
    /// The largest von Mises stress on the outline of the section, MPa, with
    /// the shear of torque and forces across, and where along the member (0
    /// to 1).
    pub most: f64,
    pub at: f64,
}

#[derive(Clone, Debug)]
pub struct FrameResult {
    /// On the skin of the members. Its stress is that along the members;
    /// [`MemberResult::most`] has the shear in it.
    pub field: StaticResult,
    /// The member of each node.
    pub members_of: Vec<u32>,
    /// In the order of the members.
    pub members: Vec<MemberResult>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct FrameBuckling {
    pub nodes: Vec<DVec3>,
    pub skin: Vec<[u32; 3]>,
    /// By rising factor.
    pub factors: Vec<BucklingShape>,
    /// `false`: fewer than asked for were found though there may be more.
    pub complete: bool,
    pub notes: Vec<String>,
}

fn named(name: &str, e: impl std::fmt::Display) -> AnalysisError {
    AnalysisError::Condition(format!("{name}: {e}"))
}

/// The members, each cut into `pieces`; a piece follows the other.
fn model(frame: &Frame, pieces: usize, weighs: bool) -> Result<Model, AnalysisError> {
    if frame.members.is_empty() {
        return Err(AnalysisError::BadInput("the frame has no member"));
    }
    let count = frame.points.len();
    let there = frame.supports.iter().all(|s| s.point < count)
        && (frame.members.iter()).all(|m| m.ends.iter().all(|e| *e < count));
    if !there {
        return Err(AnalysisError::BadInput("a point of the frame"));
    }
    let mut out = Model {
        points: frame.points.clone(),
        ..Model::default()
    };
    for (n, m) in frame.members.iter().enumerate() {
        check_material(m.material).map_err(|e| named(&m.name, e))?;
        let density = match m.density {
            Some(d) => d,
            None if weighs => return Err(named(&m.name, "its density is needed")),
            None => 0.0,
        };
        let ply = Ply::even(
            m.material.young,
            m.material.poisson,
            density * TONNE_PER_MM3,
        );
        let section = m.profile.section().map_err(|e| named(&m.name, e))?;
        out.bars.push(Bar::new(section, &ply));
        let [a, b] = m.ends.map(|e| frame.points[e]);
        let mut last = m.ends[0] as u32;
        for k in 1..=pieces {
            let next = if k == pieces {
                m.ends[1] as u32
            } else {
                out.points.push(a.lerp(b, k as f64 / pieces as f64));
                out.points.len() as u32 - 1
            };
            out.beams.push(Beam {
                ends: [last, next],
                bar: n,
                up: m.up,
                offset: m.offset,
                warp: [
                    if k == 1 { m.warp[0] } else { Warp::On },
                    if k == pieces { m.warp[1] } else { Warp::On },
                ],
            });
            last = next;
        }
    }
    for s in &frame.supports {
        for (unknown, value) in s.values.iter().enumerate() {
            if let Some(value) = *value {
                out.holds.push(Hold {
                    place: Place::Point(s.point as u32),
                    unknown,
                    value,
                });
            }
        }
    }
    Ok(out)
}

fn loads(frame: &Frame, all: &[FrameLoad], pieces: usize) -> Result<Vec<Own>, AnalysisError> {
    let mut out = Vec::new();
    for load in all {
        match *load {
            FrameLoad::Point {
                point,
                force,
                moment,
            } if point < frame.points.len() => out.push(Own::Force {
                place: Place::Point(point as u32),
                force,
                moment,
            }),
            FrameLoad::Along { member, force } if member < frame.members.len() => {
                let own = member * pieces..(member + 1) * pieces;
                out.extend(own.map(|beam| Own::OnBeam { beam, force }));
            }
            FrameLoad::Gravity { pull } => out.push(Own::Gravity(pull)),
            _ => return Err(AnalysisError::BadInput("a load of the frame")),
        }
    }
    Ok(out)
}

/// Solves a frame at rest. A member is one beam, which is exact.
pub fn compute_frame(
    frame: &Frame,
    all: &[FrameLoad],
    watch: &mut Watch,
) -> Result<FrameResult, AnalysisError> {
    let weighs = all.iter().any(|l| matches!(l, FrameLoad::Gravity { .. }));
    let model = model(frame, 1, weighs)?;
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let mut found = model
        .rest(&[loads(frame, all, 1)?], &stopped)
        .map_err(in_words)?;
    let rest = found.remove(0);
    start(watch, Stage::Stress)?;
    let verdict = model.judge(&rest).map_err(in_words)?;
    let skin = beam_skin(&model, rest.values(), &rest.beams, DRAWN).map_err(in_words)?;
    let of_support = |s: &Support| {
        let mut held = Held::default();
        let grip = held.grips.entry(Place::Point(s.point as u32)).or_default();
        let values = s.values.iter().enumerate();
        let stops = values.filter(|(_, value)| value.is_some());
        stops.for_each(|(unknown, _)| grip.hold(unknown));
        vec![held]
    };
    let held: Vec<Vec<Held>> = frame.supports.iter().map(of_support).collect();
    let answers = reactions(&model, &rest, &held)?;
    let members =
        rest.beams.iter().zip(&model.bars).map(|(forces, bar)| {
            // The moment is a parabola: its ends and places between are enough.
            let places = (0..=20).map(|k| f64::from(k) / 20.0);
            let (at, most) = places.map(|t| (t, forces.von_mises(&bar.section, t))).fold(
                (0.0, 0.0),
                |best, own| if own.1 > best.1 { own } else { best },
            );
            MemberResult {
                forces: *forces,
                section: bar.section.clone(),
                most,
                at,
            }
        });
    Ok(FrameResult {
        members: members.collect(),
        notes: verdict.remarks.iter().map(|r| r.to_string()).collect(),
        field: at_rest(&model, &rest, &skin, answers),
        members_of: skin.beams,
    })
}

pub(super) fn counted(count: usize) -> Result<(), AnalysisError> {
    if (1..=MAX_MODES).contains(&count) {
        return Ok(());
    }
    Err(AnalysisError::BadInput("the number of modes"))
}

/// Beams per member for shapes that bow between its ends: two for each half
/// wave that may lie on one member, four at least.
fn pieces(count: usize) -> usize {
    (2 * count).clamp(4, 16)
}

/// The lowest `count` frequencies of a held frame.
pub fn compute_frame_modes(
    frame: &Frame,
    count: usize,
    watch: &mut Watch,
) -> Result<FrequencyResult, AnalysisError> {
    counted(count)?;
    let model = model(frame, pieces(count), true)?;
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let found = model.vibrate(count, &stopped).map_err(in_words)?;
    let skin = still(&model, 1)?;
    Ok(FrequencyResult {
        modes: modes(&model, &found, 1)?,
        nodes: skin.points,
        skin: skin.triangles,
        elements: model.beams.len(),
        mass: 1000.0 * found.mass,
        free: 0,
    })
}

/// The lowest `count` factors on the loads at which the frame buckles.
pub fn compute_frame_buckling(
    frame: &Frame,
    all: &[FrameLoad],
    count: usize,
    watch: &mut Watch,
) -> Result<FrameBuckling, AnalysisError> {
    counted(count)?;
    let weighs = all.iter().any(|l| matches!(l, FrameLoad::Gravity { .. }));
    let cut = pieces(count);
    let model = model(frame, cut, weighs)?;
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let found = model
        .buckle(&loads(frame, all, cut)?, count, &stopped)
        .map_err(in_words)?;
    let found = strained(found)?;
    let skin = still(&model, 1)?;
    Ok(FrameBuckling {
        nodes: skin.points,
        skin: skin.triangles,
        factors: factors(&model, &found, 1)?,
        complete: found.complete,
        notes: grounds(&model),
    })
}
