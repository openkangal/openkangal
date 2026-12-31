// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds and loads a structure, on the lines of its slice. A slice knows
//! less than a solid: what it cannot say is refused by name instead of left out.

use super::{refuse, Section, SliceWay};
use crate::frequency::TONNE_PER_MM3;
use crate::structure::{BodyFace, FaceJoint, Floating, JointKind, Load, Restraint, Structure};
use crate::{Action, AnalysisError, Axes, Hold};
use glam::DVec3;
use kangal_fe::flat::{At, FlatBody, FlatCase, FlatLaw, FlatLoad};

/// Smaller parts of a direction are rounding.
const TINY: f64 = 1e-6;
/// A side this straight lies along one line.
const STRAIGHT: f64 = 1e-6;

type Done = Result<(), AnalysisError>;

/// Refuses what a slice cannot be: bodies that touch without holding, bolts,
/// carried masses and the like.
pub(super) fn check(structure: &Structure) -> Done {
    for j in &structure.joints {
        if matches!(&j.kind, JointKind::Connector(c) if c.ends[1].is_empty()) {
            return refuse(&j.name, "a support from a point needs the whole bodies");
        }
        let bonded = matches!(
            &j.kind,
            JointKind::Faces {
                behaviour: FaceJoint::Bonded,
                ..
            }
        );
        if !bonded {
            return refuse(
                &j.name,
                "a slice joins bodies that touch as one; anything else needs the whole bodies",
            );
        }
    }
    if !structure.masses.is_empty() {
        return refuse("the slice", "a carried mass needs the whole bodies");
    }
    if structure.floating != Floating::Refused {
        return refuse(
            "the slice",
            "a part that floats needs the whole bodies; hold the slice where it does not move",
        );
    }
    match structure.bodies.iter().find(|b| b.by_place.is_some()) {
        Some(b) => refuse(
            &b.name,
            "a material with directions, or one that follows the temperature, needs the whole body",
        ),
        None => Ok(()),
    }
}

pub(super) fn bodies(structure: &Structure) -> Result<Vec<FlatBody>, AnalysisError> {
    let of = |b: &crate::structure::Body| {
        let own = kangal_fe::Material {
            e: b.material.young,
            nu: b.material.poisson,
        };
        let Some(law) = FlatLaw::isotropic(own) else {
            return refuse(&b.name, "its elastic values belong to no material");
        };
        let mut out = FlatBody::new(law);
        out.density = b.density.map(|d| d * TONNE_PER_MM3);
        Ok(out)
    };
    structure.bodies.iter().map(of).collect()
}

/// The strain each body takes by the loads that warm it evenly.
pub(super) fn rises(structure: &Structure, loads: &[Load]) -> Result<Vec<f64>, AnalysisError> {
    let mut out = vec![0.0; structure.bodies.len()];
    for l in loads {
        let Load::Heat { rise, bodies } = l else {
            continue;
        };
        for (b, own) in structure.bodies.iter().enumerate() {
            if !bodies.is_empty() && !bodies.contains(&b) {
                continue;
            }
            let Some(expansion) = own.expansion else {
                return refuse(&own.name, "its thermal expansion is not known");
            };
            out[b] += rise * expansion;
        }
    }
    Ok(out)
}

/// The straight normal of a line, if it has one.
fn normal(section: &Section, name: &str) -> Option<[f64; 2]> {
    let mut first: Option<[f64; 2]> = None;
    for &(t, k) in section.mesh.sides.get(name)? {
        for p in section.mesh.triangle(t as usize).side(usize::from(k)) {
            let size = p.normal[0].hypot(p.normal[1]);
            let own = p.normal.map(|n| n / size);
            match first {
                None => first = Some(own),
                Some(f) if (f[0] * own[1] - f[1] * own[0]).abs() < STRAIGHT => {}
                Some(_) => return None,
            }
        }
    }
    first
}

/// The displacements along `x` and `y` that hold the points along `ways`, each
/// with the displacement given there. The error says why they cannot be.
fn moves(ways: &[([f64; 3], Option<f64>)]) -> Result<[Option<f64>; 2], &'static str> {
    let mut out = [None; 2];
    for (way, value) in ways {
        let Some(value) = value else { continue };
        if way[2].abs() > 1.0 - TINY {
            if *value != 0.0 {
                return Err("a slice does not move across its plane");
            }
            continue;
        }
        let Some(k) = (0..2).find(|k| way[*k].abs() > 1.0 - TINY) else {
            return Err("it holds a direction that is slanted in the slice");
        };
        out[k] = Some(if way[k] < 0.0 { -value } else { *value });
    }
    Ok(out)
}

/// The same for a round slice and directions that stand still: two across the
/// axis together hold it outwards, one alone would not be round.
fn moves_round(ways: &[([f64; 3], Option<f64>)]) -> Result<[Option<f64>; 2], &'static str> {
    let mut out = [None; 2];
    let mut across = Vec::new();
    for (way, value) in ways {
        let Some(value) = value else { continue };
        if way[1].abs() > 1.0 - TINY {
            out[1] = Some(if way[1] < 0.0 { -value } else { *value });
        } else if way[1].abs() < TINY {
            across.push(*value);
        } else {
            return Err("it holds a direction that is slanted to the axis");
        }
    }
    match across[..] {
        [] => {}
        [a, b] if a == 0.0 && b == 0.0 => out[0] = Some(0.0),
        _ => return Err("it holds one direction across the axis only, which is not round"),
    }
    Ok(out)
}

/// A line a restraint holds, and whether along `x` and along `y`.
pub(super) type HeldLine = (String, [bool; 2]);

/// Puts what `r` holds on the case. The lines it stands on.
pub(super) fn hold(
    section: &Section,
    r: &Restraint,
    way: SliceWay,
    case: &mut FlatCase,
) -> Result<Vec<HeldLine>, AnalysisError> {
    const NAME: &str = "a restraint";
    if !r.narrow.is_empty() {
        return refuse(
            NAME,
            "edges and corners cannot be held in a slice; hold faces",
        );
    }
    let (lines, missed) = section.lines(&r.faces);
    if !missed.is_empty() {
        ends(section, &r.hold, way)?;
    }
    let mut out = Vec::with_capacity(lines.len());
    for name in lines {
        let held = match r.hold {
            Hold::Clamp => [Some(0.0); 2],
            Hold::Slide => {
                let Some(n) = normal(section, &name) else {
                    return refuse(NAME, "a slice can only slide along a straight line");
                };
                let ways = [([n[0], n[1], 0.0], Some(0.0))];
                match moves(&ways) {
                    Ok(held) => held,
                    Err(why) => return refuse(NAME, why),
                }
            }
            Hold::Directions { axes, values } => directions(section, &name, axes, values)?,
            Hold::Elastic { .. } | Hold::Resting { .. } => {
                return refuse(NAME, "a bed of springs needs the whole bodies");
            }
            Hold::Carried => {
                return refuse(NAME, "motions out of another study need the whole bodies");
            }
        };
        if held != [None; 2] {
            case.holds.push(kangal_fe::flat::Hold {
                at: At::Line(name.clone()),
                moves: held,
            });
        }
        out.push((name, held.map(|h| h.is_some())));
    }
    Ok(out)
}

/// A hold on faces the plane does not meet: the ends of a long body, which
/// flat strain holds by itself.
fn ends(section: &Section, hold: &Hold, way: SliceWay) -> Done {
    let across = match hold {
        Hold::Slide => true,
        Hold::Directions { axes, values } => match axes.at(section.frame.origin) {
            Some(own) => own.iter().zip(values).all(|(a, v)| match v {
                None => true,
                Some(v) => *v == 0.0 && section.parts(*a)[2].abs() > 1.0 - TINY,
            }),
            None => false,
        },
        _ => false,
    };
    if across && way == SliceWay::FlatStrain {
        return Ok(());
    }
    refuse(
        "a restraint",
        "the slice does not meet one of its faces; only flat strain holds the ends of a long body, \
         and that by itself",
    )
}

fn directions(
    section: &Section,
    name: &str,
    axes: Axes,
    values: [Option<f64>; 3],
) -> Result<[Option<f64>; 2], AnalysisError> {
    const NAME: &str = "a restraint";
    let nodes = section.mesh.line_nodes(name).unwrap_or_default();
    let mut found: Option<[Option<f64>; 2]> = None;
    let same_axis = match axes {
        Axes::Around { point, direction } => {
            let along = direction.normalize_or_zero();
            let arm = section.parts(point - section.frame.origin);
            let on = arm[0].hypot(arm[2]) < TINY * section.mesh.size();
            on && section.parts(along)[1].abs() > 1.0 - TINY
        }
        _ => false,
    };
    if section.is_round() && matches!(axes, Axes::Around { .. }) && !same_axis {
        return refuse(NAME, "its axis is not that of the round slice");
    }
    for n in nodes {
        // On its axis a cylinder has no directions; its neighbours say them.
        let Some(own) = axes.at(section.place(section.mesh.nodes[n as usize])) else {
            continue;
        };
        let ways: Vec<_> = (own.iter().map(|a| section.parts(*a)))
            .zip(values)
            .collect();
        let held = match section.is_round() && !same_axis {
            true => moves_round(&ways),
            false => moves(&ways),
        };
        let held = match held {
            Ok(held) => held,
            Err(why) => return refuse(NAME, why),
        };
        if found.is_some_and(|f| f != held) {
            return refuse(
                NAME,
                "it holds another direction at each place of the slice",
            );
        }
        found = Some(held);
    }
    Ok(found.unwrap_or_default())
}

/// A vector of the slice that must not go across it, and in a round one only
/// along the axis.
fn within(section: &Section, name: &str, v: DVec3) -> Result<[f64; 2], AnalysisError> {
    let [x, y, z] = section.parts(v);
    let tiny = TINY * v.length();
    if section.is_round() {
        if x.hypot(z) > tiny {
            return refuse(
                name,
                "it goes across the axis of a round slice; only the whole body can take that",
            );
        }
        return Ok([0.0, y]);
    }
    if z.abs() > tiny {
        return refuse(name, "it goes across the plane of the slice");
    }
    Ok([x, y])
}

fn on_lines(
    section: &Section,
    name: &str,
    faces: &[BodyFace],
) -> Result<Vec<String>, AnalysisError> {
    let (lines, missed) = section.lines(faces);
    match missed.is_empty() && !lines.is_empty() {
        true => Ok(lines),
        false => refuse(name, "the slice does not meet one of its faces"),
    }
}

/// Puts `l` on the case; warmth is [`rises`].
pub(super) fn load(section: &Section, l: &Load, case: &mut FlatCase) -> Done {
    match l {
        Load::Faces { action, faces } => on_faces(section, *action, faces, case),
        Load::Gravity { pull } => {
            let pull = within(section, "the weight", *pull)?;
            case.loads.push(FlatLoad::Weight(pull));
            Ok(())
        }
        Load::Spin {
            point,
            direction,
            speed,
            spin_up,
        } => {
            const NAME: &str = "the rotation";
            if *spin_up != 0.0 {
                return refuse(NAME, "a slice does not take a growing speed");
            }
            let along = section.parts(direction.normalize_or_zero());
            let own = section.parts(*point - section.frame.origin);
            let about = match section.is_round() {
                true => {
                    let on = own[0].hypot(own[2]) < TINY * section.mesh.size();
                    if along[1].abs() < 1.0 - TINY || !on {
                        return refuse(NAME, "its axis is not that of the round slice");
                    }
                    [0.0; 2]
                }
                false if along[2].abs() < 1.0 - TINY => {
                    return refuse(NAME, "its axis does not stand square to the slice");
                }
                false => [own[0], own[1]],
            };
            case.loads.push(FlatLoad::Turning {
                about,
                speed: *speed,
            });
            Ok(())
        }
        Load::Heat { .. } => Ok(()),
        Load::Turning { .. }
        | Load::Warmed { .. }
        | Load::Points { .. }
        | Load::Pressed(_)
        | Load::Spread(_)
        | Load::Edges(_)
         | Load::Carried { .. }
         | Load::Opened { .. }
         | Load::Room(_) => refuse(
            "a load",
            "a slice takes pressures, forces on faces, weight, one rotation of all bodies and heat; \
             this one needs the whole bodies",
        ),
    }
}

fn on_faces(section: &Section, action: Action, faces: &[BodyFace], case: &mut FlatCase) -> Done {
    let traction = |lines: Vec<String>, force: [f64; 2], case: &mut FlatCase| {
        let of = |line| FlatLoad::Traction { line, force };
        case.loads.extend(lines.into_iter().map(of));
    };
    let pressure = |lines: Vec<String>, pressure: f64, case: &mut FlatCase| {
        let of = |line| FlatLoad::Pressure { line, pressure };
        case.loads.extend(lines.into_iter().map(of));
    };
    match action {
        Action::Pressure(p) => {
            let lines = on_lines(section, "a pressure", faces)?;
            pressure(lines, p, case);
        }
        Action::NormalForce(force) => {
            let lines = on_lines(section, "a force square to its faces", faces)?;
            let area = section.area(&lines);
            pressure(lines, force / area, case);
        }
        Action::Force(force) => {
            let own = within(section, "a force", force)?;
            let lines = on_lines(section, "a force", faces)?;
            let area = section.area(&lines);
            traction(lines, own.map(|f| f / area), case);
        }
        Action::Along {
            pressure,
            along,
            projected: false,
        } => {
            let own = within(section, "a force per area", along.normalize_or_zero())?;
            let lines = on_lines(section, "a force per area", faces)?;
            traction(lines, own.map(|f| f * pressure), case);
        }
        Action::Along { .. }
        | Action::Remote { .. }
        | Action::Bearing { .. }
        | Action::Liquid { .. }
        | Action::Gravity { .. }
        | Action::Spin { .. }
        | Action::Heat { .. } => {
            return refuse(
                "a load",
                "a force away from its faces, on a bearing, of a liquid or of a wind needs the \
                 whole bodies",
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hold_goes_along_the_axes_of_the_slice_or_is_refused() {
        let free = [None; 2];
        let ways = |v: [Option<f64>; 3]| {
            vec![
                ([0.0, 0.0, 1.0], v[0]),
                ([-1.0, 0.0, 0.0], v[1]),
                ([0.0, 1.0, 0.0], v[2]),
            ]
        };
        assert_eq!(moves(&ways([Some(0.0), None, None])), Ok(free));
        assert_eq!(
            moves(&ways([None, Some(0.2), None])),
            Ok([Some(-0.2), None])
        );
        assert!(moves(&ways([Some(0.1), None, None])).is_err());
        assert!(moves(&[([0.6, 0.8, 0.0], Some(0.0))]).is_err());
        assert_eq!(moves(&[([0.6, 0.8, 0.0], None)]), Ok(free));
    }

    #[test]
    fn a_round_slice_is_held_outwards_by_two_directions_together() {
        let ways = |x, y, z| {
            vec![
                ([1.0, 0.0, 0.0], x),
                ([0.0, 1.0, 0.0], y),
                ([0.0, 0.0, 1.0], z),
            ]
        };
        let still = Some(0.0);
        assert_eq!(moves_round(&ways(still, None, still)), Ok([still, None]));
        assert_eq!(
            moves_round(&ways(None, Some(0.1), None)),
            Ok([None, Some(0.1)])
        );
        assert!(moves_round(&ways(still, still, None)).is_err());
    }
}
