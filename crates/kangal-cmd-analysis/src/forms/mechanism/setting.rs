// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mechanism of a study as the engine takes it: its parts with their
//! masses, its joints and what the study says of each. Units: mm, s, t, so
//! that forces are in N and moments in N·mm.

use super::acting::{self, Acting};
use super::bent::Bent;
use crate::analysis::{Settings, MECHANISM};
use crate::analysis_mechanism::MechanismNow;
use crate::engines::{BodyOf, Job};
use crate::i18n::{tr, Lang};
use crate::kinematics::geometry::{Geometry, JointPlace};
use crate::kinematics::time_table::Between;
use crate::kinematics::{Drive as Limits, Joint as Made, JointKind as MadeKind, Motion};
use crate::measure::solid_mass_properties;
use glam::{DMat3, DVec3};
use kangal_analysis::AnalysisError;
use kangal_kernel::surface::Surface;
use kangal_motion::{
    Along, Body, Coupling, Drive, Effort, Friction, How, Joint, JointKind, JointSpring, Law, Model,
    Play, StartAt, Stop,
};
use std::f64::consts::{PI, TAU};

/// N·mm in a N·m.
pub(super) const MM: f64 = 1000.0;
/// kg/m³ in t/mm³.
const DENSITY: f64 = 1e-12;
/// mm/s² in the pull of the earth.
const EARTH: f64 = 9806.65;
/// About how long a stop is met, s: stops are as stiff as that asks for.
const MEETING: f64 = 2e-3;
/// Wear is typed in 1e-9 mm³ for each N and mm.
const WEAR: f64 = 1e-9;
/// A law is tried at so many times before the motion is computed.
const LOOKS: usize = 64;

/// A turn a minute, rad/s.
pub(super) fn per_second(turns: f64) -> f64 {
    turns * TAU / 60.0
}

pub(super) fn refuse(why: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

/// The mechanism of a study, ready to run.
pub(super) struct Asked<'a> {
    pub now: &'a MechanismNow,
    /// Its joints are those of the model, in the same order.
    pub geometry: &'a Geometry,
    pub model: Model,
    pub run: kangal_motion::Settings,
    pub acting: Acting,
    /// What wears: the joint, the radius and length of its pin, mm, and the
    /// volume for each force and way, mm³/(N·mm).
    pub wears: Vec<(usize, [f64; 2], f64)>,
    /// So many small swings about the place of rest are told.
    pub small: usize,
    pub notes: Vec<String>,
}

/// The mechanism the study is about.
fn chosen<'a>(job: &Job<'a>, s: &Settings) -> Result<&'a MechanismNow, AnalysisError> {
    let all = &job.source.mechanisms;
    let number = s.count("mechanism");
    let now = all.get(number.saturating_sub(1)).ok_or_else(|| {
        refuse(match all.len() {
            0 => "the analysed document has no mechanism: make its joints in the product first"
                .to_owned(),
            n => format!("the product has {n} mechanisms, there is no number {number}"),
        })
    })?;
    let name = &now.mechanism.name;
    if let Some((joint, why)) = now.broken.first() {
        let why = tr(Lang::default(), why);
        return Err(refuse(format!("{joint} of {name} does not work: {why}")));
    }
    let mut joints = now.mechanism.joints.iter();
    if let Some(j) = joints.find(|j| matches!(j.kind, MadeKind::Even { .. })) {
        return Err(refuse(format!(
            "{} of {name} is an even shaft joint, whose forces are not known here: \
             use a universal joint, or leave the mechanism to its simulation",
            j.name
        )));
    }
    let mut joints = now.mechanism.joints.iter();
    if let Some(j) = joints.find(|j| j.kind.on_curve()) {
        return Err(refuse(format!(
            "{} of {name} is a joint on a curve, whose forces are not known here: \
             leave the mechanism to its simulation",
            j.name
        )));
    }
    if let Some(why) = &now.law_fails {
        return Err(refuse(format!("a law of {name}: {why}")));
    }
    if !now.holds {
        return Err(refuse(format!(
            "the parts are not where the joints of {name} hold: update the product"
        )));
    }
    Ok(now)
}

/// The kind of a joint for the engine; none for what ties two others and for
/// what it does not know.
fn kind_of(kind: MadeKind) -> Option<JointKind> {
    Some(match kind {
        MadeKind::Revolute => JointKind::Revolute,
        MadeKind::Prismatic => JointKind::Prismatic,
        MadeKind::Cylindrical => JointKind::Cylindrical,
        MadeKind::Rigid => JointKind::Rigid,
        MadeKind::Spherical => JointKind::Spherical,
        MadeKind::Planar => JointKind::Planar,
        MadeKind::Universal => JointKind::Universal,
        MadeKind::Screw { pitch } => JointKind::Screw { pitch },
        MadeKind::Gear { .. }
        | MadeKind::Rack { .. }
        | MadeKind::Cable { .. }
        | MadeKind::Belt { .. }
        | MadeKind::PointCurve
        | MadeKind::Rolling { .. }
        | MadeKind::Even { .. } => return None,
    })
}

/// The motion of a joint that is driven, sprung and stopped.
pub(super) fn main_motion(j: &Made) -> Option<Along> {
    let own = j.command.map(|c| c.motion);
    let motion = own.or_else(|| j.kind.motions().first().copied())?;
    Some(along(motion))
}

fn along(motion: Motion) -> Along {
    match motion {
        Motion::Angle => Along::Turn,
        Motion::Length => Along::Slide,
    }
}

fn is_turn(along: Along) -> bool {
    along == Along::Turn
}

/// A mass with its centre and its inertia about it.
#[derive(Clone, Copy)]
struct Mass {
    size: f64,
    centre: DVec3,
    inertia: DMat3,
}

/// The inertia of a mass 1 at `r` about the origin.
fn away(r: DVec3) -> DMat3 {
    DMat3::from_diagonal(DVec3::splat(r.length_squared()))
        - DMat3::from_cols(r * r.x, r * r.y, r * r.z)
}

/// All of `parts` as one.
fn together(parts: &[Mass]) -> Mass {
    let size: f64 = parts.iter().map(|p| p.size).sum();
    if size <= 0.0 {
        // The default of a matrix is not 0.
        return Mass {
            size: 0.0,
            centre: DVec3::ZERO,
            inertia: DMat3::ZERO,
        };
    }
    let centre = parts.iter().map(|p| p.size * p.centre).sum::<DVec3>() / size;
    let mut inertia = DMat3::ZERO;
    for p in parts {
        inertia += p.inertia + away(p.centre - centre) * p.size;
    }
    Mass {
        size,
        centre,
        inertia,
    }
}

/// The parts of the mechanism that move as one, with the masses of their
/// solids; the first one stands still.
fn bodies(now: &MechanismNow, solids: &[BodyOf]) -> Result<Vec<Body>, AnalysisError> {
    let mut masses: Vec<Vec<Mass>> = vec![Vec::new(); now.names.len()];
    for b in solids {
        let Some(&group) = now.members.get(&b.solid.feature) else {
            continue;
        };
        if group == 0 {
            continue;
        }
        let density = b.material.as_ref().map_or(0.0, |m| m.density) * DENSITY;
        let measured = solid_mass_properties(&b.solid.solid)
            .ok_or_else(|| refuse(format!("the mass of {} cannot be measured", b.name)))?;
        masses[group].push(Mass {
            size: measured.volume * density,
            centre: measured.centroid,
            inertia: measured.inertia(density),
        });
    }
    let named = now.names.iter().zip(&masses).enumerate();
    named
        .map(|(i, (name, own))| {
            if i == 0 {
                return Ok(Body::ground(name.as_str()));
            }
            let all = together(own);
            if all.size <= 0.0 {
                return Err(refuse(format!(
                    "{name} moves but has no mass: take its bodies into the analysis"
                )));
            }
            Ok(Body::new(name.as_str(), all.size, all.centre, all.inertia))
        })
        .collect()
}

/// The smallest radius of the round faces that hold joint `place` on one of
/// its parts.
fn radius_of(now: &MechanismNow, place: &JointPlace, solids: &[BodyOf]) -> f64 {
    let radii = now.faces.iter().filter(|f| f.0 == place.joint);
    let radii = radii.filter_map(|(_, body, name)| {
        let solid = solids.iter().find(|b| b.solid.feature == *body)?.solid;
        let face = solid.faces.iter().position(|f| f == name)?;
        match &solid.solid.faces.get(face)?.surface {
            Surface::Cylinder(c) => Some(c.radius),
            Surface::Sphere(c) => Some(c.radius),
            _ => None,
        }
    });
    radii.reduce(f64::min).unwrap_or(0.0)
}

/// From `from` on by `way` in the time `within`, starting and ending without
/// speed and acceleration; then it stands.
fn eased(from: f64, way: f64, within: f64) -> Law {
    Law::new(move |t| {
        let s = (t / within).clamp(0.0, 1.0);
        let place = s * s * s * (10.0 + s * (6.0 * s - 15.0));
        let speed = 30.0 * s * s * (1.0 - s) * (1.0 - s);
        let faster = 60.0 * s * (1.0 - s) * (1.0 - 2.0 * s);
        [
            from + way * place,
            way * speed / within,
            way * faster / (within * within),
        ]
    })
}

/// A push of `size` that fades to nothing at speed `idle`; 0: it does not.
fn fading(size: f64, idle: f64) -> Effort {
    Effort::new(move |now| match idle > 0.0 {
        true => size * (1.0 - now.speed * size.signum() / idle),
        false => size,
    })
}

/// How joint `j`, which stands at `from`, is driven along `along`.
fn drive(
    now: &MechanismNow,
    j: &Made,
    s: &Settings,
    (along, from): (Along, f64),
    (end, notes): (f64, &mut Vec<String>),
) -> Result<Option<How>, AnalysisError> {
    let turns = is_turn(along);
    let of = |turn: &str, slide: &str| s.get(if turns { turn } else { slide });
    Ok(Some(match s.chosen("moves") {
        "free" => return Ok(None),
        "even" => How::Follows(Law::even(
            from,
            match turns {
                true => per_second(s.get("turn_speed")),
                false => s.get("slide_speed"),
            },
        )),
        "goes" => How::Follows(eased(from, of("turn_by", "slide_by"), s.get("within"))),
        "pushed" => How::Pushes(match turns {
            true => fading(MM * s.get("torque"), per_second(s.get("idle_turn"))),
            false => fading(s.get("force"), s.get("idle_slide")),
        }),
        _ if j.command.is_none() => return Ok(None),
        _ if j.table.as_ref().is_some_and(|t| t.over.is_some()) => {
            return Err(refuse(format!(
                "{} goes by a table over another joint, which is not known here: give it a \
                 table over time, or leave the mechanism to its simulation",
                j.name
            )))
        }
        _ if now.table_of(j.id).is_some() => {
            if j.table
                .as_ref()
                .is_some_and(|t| t.between == Between::Steady)
            {
                notes.push(format!(
                    "the table of {} goes through its rows without going beyond them: its \
                     acceleration jumps there, and so do the forces",
                    j.name
                ));
            }
            How::Follows(now.table_of(j.id).unwrap_or_else(|| Law::still(from)))
        }
        _ => match now.law_of(j.id) {
            Some(law) => {
                let at = |k: usize| end * k as f64 / LOOKS as f64;
                if let Some(k) = (0..=LOOKS).find(|k| !law(at(*k)).is_finite()) {
                    let why = format!("the law of {} gives no number at {:.4} s", j.name, at(k));
                    return Err(refuse(why));
                }
                How::Follows(Law::of_values(law, end))
            }
            None => {
                notes.push(format!(
                    "the command of {} has no law: it is held where it is",
                    j.name
                ));
                How::Follows(Law::still(from))
            }
        },
    }))
}

impl<'a> Asked<'a> {
    pub(super) fn of(job: &Job<'a>, solids: &[BodyOf]) -> Result<Asked<'a>, AnalysisError> {
        const NONE: AnalysisError = AnalysisError::BadInput("the settings of the mechanism");
        let own = job.study.kind.form().filter(|f| f.of.id == MECHANISM.id);
        let s = own.ok_or(NONE)?.settings;
        let now = chosen(job, &s)?;
        let geometry = now
            .geometry
            .as_ref()
            .ok_or_else(|| refuse(format!("{} has no parts", now.mechanism.name)))?;
        if let Some(j) = geometry.unplaced.first().and_then(|id| now.joint(*id)) {
            let why = format!("the constraints of {} do not tell where it is", j.name);
            return Err(refuse(why));
        }
        let mut model = Model {
            bodies: bodies(now, solids)?,
            gravity: match s.chosen("down") {
                "-z" => -DVec3::Z,
                "-y" => -DVec3::Y,
                "-x" => -DVec3::X,
                "z" => DVec3::Z,
                "y" => DVec3::Y,
                "x" => DVec3::X,
                _ => DVec3::ZERO,
            } * EARTH,
            ..Model::default()
        };
        let mut asked = Asked {
            now,
            geometry,
            run: kangal_motion::Settings {
                time: s.get("time"),
                kept: s.count("kept"),
                accuracy: match s.chosen("accuracy") {
                    "quick" => 1e-6,
                    "fine" => 1e-10,
                    _ => 1e-8,
                },
                from_rest: s.is_on("rest"),
                ..kangal_motion::Settings::default()
            },
            model: Model::default(),
            acting: Acting::default(),
            wears: Vec::new(),
            small: s.count("small"),
            notes: Vec::new(),
        };
        let bent = Bent::add(job, (now, solids), &mut model)?;
        if !bent.is_empty() {
            if asked.run.from_rest {
                return Err(refuse(
                    "a mechanism whose parts bend is not started at rest: switch that off",
                ));
            }
            asked.notes.push(
                "pictures show parts that bend stiff, as their frame goes: how far their places \
                 are off is in a chart"
                    .into(),
            );
        }
        for place in &geometry.joints {
            asked.joint(job, (solids, &bent), place, &mut model)?;
        }
        asked.couple(&mut model);
        asked.acting = acting::add(job, (now, solids, &bent), &mut model)?;
        asked.model = model;
        Ok(asked)
    }

    /// Adds the joint at `place` with all the study says of it.
    fn joint(
        &mut self,
        job: &Job,
        (solids, bent): (&[BodyOf], &Bent),
        place: &JointPlace,
        model: &mut Model,
    ) -> Result<(), AnalysisError> {
        const GONE: AnalysisError = AnalysisError::BadInput("a joint");
        let j = self.now.joint(place.joint).ok_or(GONE)?;
        let kind = kind_of(j.kind).ok_or(GONE)?;
        let list = MECHANISM.list.as_ref().ok_or(GONE)?;
        let s = list.settings_of(&job.study.entries, &j.id.to_string());
        let number = model.joints.len();
        let bodies = bent.of_joint(job, self.now, (place, j.name.as_str()))?;
        let mut joint = Joint::new(j.name.as_str(), kind, bodies, place.at, place.axis);
        joint.across = place.across;
        joint.values = place.values;
        let turns_only = main_motion(j).is_none() && kind != JointKind::Rigid;
        let damping = match turns_only {
            true => MM * s.get("damping_turn"),
            false => 0.0,
        };
        let coefficient = match kind {
            JointKind::Rigid => 0.0,
            _ => s.get("coefficient"),
        };
        let play = if Play::fits(kind) { s.get("play") } else { 0.0 };
        let radius = match s.get("radius") {
            r if r > 0.0 => r,
            _ => radius_of(self.now, place, solids),
        };
        if play > 0.0 {
            if radius <= 0.0 {
                let why = "has play and no round face to take its radius from: type one";
                return Err(refuse(format!("{} {why}", j.name)));
            }
            if damping > 0.0 {
                self.notes.push(format!(
                    "{} has play: its damping is left out, the wall of the hole rubs",
                    j.name
                ));
            }
            joint.play = Some(Play {
                clearance: play,
                radius,
                stiffness: s.get("play_stiffness"),
                bounce: s.get("play_bounce"),
                friction: coefficient,
            });
        } else if coefficient > 0.0 || damping > 0.0 {
            let slides = matches!(kind, JointKind::Prismatic | JointKind::Planar);
            if coefficient > 0.0 && radius == 0.0 && !slides {
                self.notes.push(format!(
                    "{} has no round face to take its radius from: type one, without it \
                     friction takes nothing",
                    j.name
                ));
            }
            joint.friction = Some(Friction {
                coefficient,
                radius,
                length: s.get("length"),
                drag: 0.0,
                damping,
            });
        }
        let wears = s.get("wear");
        if wears > 0.0 && joint.has(Along::Turn) {
            let length = s.get("length");
            if radius <= 0.0 || length <= 0.0 {
                let why = "wears: type the radius of its pin and the length of its bearing";
                return Err(refuse(format!("{} {why}", j.name)));
            }
            self.wears.push((number, [radius, length], WEAR * wears));
        }
        model.joints.push(joint);

        let Some(along) = main_motion(j) else {
            return Ok(());
        };
        let turns = is_turn(along);
        let from = place.values[usize::from(!turns)];
        let end = self.run.time;
        let how = drive(self.now, j, &s, (along, from), (end, &mut self.notes))?;
        let follows = matches!(how, Some(How::Follows(_)));
        model.drives.extend(how.map(|how| Drive {
            name: j.name.clone(),
            joint: number,
            along,
            how,
        }));
        let (stiffness, damping) = match turns {
            true => (MM * s.get("spring_turn"), MM * s.get("damping_turn")),
            false => (s.get("spring_slide"), s.get("damping_slide")),
        };
        if stiffness > 0.0 || damping > 0.0 {
            model.joint_springs.push(JointSpring {
                name: j.name.clone(),
                joint: number,
                along,
                stiffness,
                damping,
                free_at: from,
            });
        }
        let speed = match turns {
            true => per_second(s.get("start_turn")),
            false => s.get("start_slide"),
        };
        if speed != 0.0 && !follows {
            model.start.push(StartAt {
                joint: number,
                along,
                value: None,
                speed: Some(speed),
            });
        }
        // One that is driven goes where it is told.
        let open = |d: &&Limits| !follows || self::along(d.motion) != along;
        let stops = j.stops.iter().filter(open).map(|d| Stop {
            name: j.name.clone(),
            joint: number,
            along: self::along(d.motion),
            lower: d.lower,
            upper: d.upper,
            stiffness: stop_stiffness(model, place.at, d.motion),
            bounce: s.get("bounce"),
        });
        let stops: Vec<Stop> = stops.collect();
        model.stops.extend(stops);
        Ok(())
    }

    /// The gears, racks and cables.
    fn couple(&self, model: &mut Model) {
        let number = |id| self.geometry.joints.iter().position(|p| p.joint == id);
        let tie = |c: &crate::kinematics::geometry::Couple| {
            Some(Coupling {
                name: self.now.joint(c.joint)?.name.clone(),
                first: (number(c.first.0)?, along(c.first.1)),
                second: (number(c.second.0)?, along(c.second.1)),
                ratio: c.ratio,
            })
        };
        let ties = self.geometry.couples.iter().filter_map(tie);
        model.couplings.extend(ties);
    }
}

/// So stiff that everything that moves would leave a stop at `at` after
/// about [`MEETING`].
fn stop_stiffness(model: &Model, at: DVec3, motion: Motion) -> f64 {
    let moving = model.bodies.iter().filter(|b| !b.fixed);
    let own = |b: &Body| match motion {
        Motion::Length => b.mass,
        Motion::Angle => b.mass * b.centre.distance_squared(at) + b.inertia.x_axis.x,
    };
    moving.map(own).sum::<f64>() * (PI / MEETING).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bar in two halves weighs and turns like the whole one.
    #[test]
    fn halves_together_are_the_whole() {
        let bar = |length: f64, middle: f64| {
            let square = length * length / 12.0;
            Mass {
                size: length,
                centre: DVec3::X * middle,
                inertia: DMat3::from_diagonal(DVec3::new(0.0, square, square) * length),
            }
        };
        let all = together(&[bar(5.0, 2.5), bar(5.0, 7.5)]);
        let whole = bar(10.0, 5.0);
        assert!((all.size - 10.0).abs() < 1e-12 && all.centre.distance(whole.centre) < 1e-12);
        assert!((all.inertia.y_axis.y - whole.inertia.y_axis.y).abs() < 1e-9);
        assert!((all.inertia.z_axis.z - whole.inertia.z_axis.z).abs() < 1e-9);
    }

    #[test]
    fn an_eased_way_starts_and_ends_at_rest() {
        let law = eased(1.0, 4.0, 2.0);
        assert_eq!(law.at(0.0), [1.0, 0.0, 0.0]);
        assert_eq!(law.at(2.0), [5.0, 0.0, 0.0]);
        assert_eq!(law.at(3.0), [5.0, 0.0, 0.0]);
        let [half, fast, even] = law.at(1.0);
        assert!((half - 3.0).abs() < 1e-12 && even.abs() < 1e-12);
        // 15/8 of the mean speed in the middle.
        assert!((fast - 1.875 * 2.0).abs() < 1e-12);
    }

    #[test]
    fn a_motor_pushes_less_the_faster_it_runs() {
        let motor = fading(-6.0, 30.0);
        let at = |speed| {
            motor.at(kangal_motion::Now {
                speed,
                ..Default::default()
            })
        };
        assert!((at(0.0) + 6.0).abs() < 1e-12);
        assert!((at(-15.0) + 3.0).abs() < 1e-12);
        assert!(at(-30.0).abs() < 1e-12);
    }
}
