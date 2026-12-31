// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Weld Roots of the study: what each mm of a seam carries, out of the
//! forces of the welds between bodies or typed
//! (docs/design/weld-fatigue.md, "Roots").

use super::outcome::{Found, Line, Node};
use super::why;
use crate::analysis::{Behaviour, Item, JointDetail, JointValue, Load, Settings, WeldForm};
use crate::analysis::{WeldPieceValue, WELD_ROOT};
use crate::engines::{Fed, Job};
use crate::joint_rating::rough_bending;
use glam::DVec3;
use kangal_analysis::fatigue::weld::{Along, Carried, Root};
use kangal_analysis::fatigue::FatigueError;
use kangal_analysis::AnalysisError;

/// The class of a root, MPa: EN 1993-1-9, table 8.5, detail 3.
const CLASS: f64 = 36.0;

/// The class typed or chosen for a root, MPa.
pub(super) fn class(root: &Settings) -> f64 {
    match root.chosen("class") {
        "own" => root.get("own_class"),
        _ => CLASS,
    }
}

/// A seam to judge: its places with the way it runs there, and what they
/// carry under each case.
struct Seam {
    name: String,
    throat: f64,
    /// mm.
    length: f64,
    /// The place, mm from the start and along the seam.
    places: Vec<(DVec3, f64, DVec3)>,
    /// For each place, one for each case.
    carried: Vec<Vec<Carried>>,
}

/// What one line of a weld between bodies carries.
#[derive(Clone, Copy)]
struct Solved<'a> {
    /// In the list of the connections that are welds, from 1.
    number: usize,
    name: &'a str,
    form: WeldForm,
    joint: &'a JointValue,
    pieces: &'a [WeldPieceValue],
}

/// The welds of the case with what they carry.
fn welds<'a>(job: &'a Job, of: &'a Fed) -> Vec<Solved<'a>> {
    let mut out = Vec::new();
    let mut number = 0;
    for c in &job.a.connections {
        let Behaviour::Weld(w) = c.behaviour else {
            continue;
        };
        number += 1;
        for joint in of.solution.joints.iter().filter(|j| j.connection == c.id) {
            if let Some(JointDetail::Weld { pieces, .. }) = &joint.detail {
                out.push(Solved {
                    number,
                    name: &c.name,
                    form: w.form,
                    joint,
                    pieces,
                });
            }
        }
    }
    out
}

/// The way the seam runs at each of its pieces, from the ones beside.
fn ways(pieces: &[WeldPieceValue]) -> Option<Vec<DVec3>> {
    let at = |i: usize| DVec3::from(pieces[i].at);
    let last = pieces.len().checked_sub(1).filter(|n| *n > 0)?;
    let way = |i: usize| (at((i + 1).min(last)) - at(i.saturating_sub(1))).try_normalize();
    (0..=last).map(way).collect()
}

/// The throat typed, or that of the connection.
fn throat(root: &Settings, form: WeldForm, name: &str) -> Result<f64, AnalysisError> {
    let typed = root.get("throat");
    let own = match form {
        _ if typed > 0.0 => Some(typed),
        WeldForm::Fillet { throat } => Some(throat),
        WeldForm::Butt { throat } => throat,
        WeldForm::Spots { .. } => None,
    };
    own.ok_or_else(|| {
        why(format!(
            "{name} is as thick as its plate, so it has no root: type the throat that carries if it is not welded through"
        ))
    })
}

/// The seams of the welds of the case, all of them or the one numbered.
fn of_welds(
    job: &Job,
    fed: &Fed,
    second: Option<&Fed>,
    (load, root): (&Item<Load>, &Settings),
    found: &mut Found,
) -> Result<Vec<Seam>, AnalysisError> {
    let wanted = root.count("weld");
    let all = welds(job, fed);
    let mut own = all.clone();
    own.retain(|w| !matches!(w.form, WeldForm::Spots { .. }) && [0, w.number].contains(&wanted));
    if own.is_empty() {
        let mut names: Vec<String> = all
            .iter()
            .map(|w| format!("{} {}", w.number, w.name))
            .collect();
        names.dedup();
        return Err(why(match names.is_empty() {
            true => format!(
                "{}: the case that goes in has no forces of welds. They come from a Connection of the kind Weld between bodies; for a weld that is drawn, type the forces",
                load.name
            ),
            false => format!(
                "{}: choose a seam by its number among the welds that were computed: {}. Spots have no root",
                load.name,
                names.join(", ")
            ),
        }));
    }
    let others = second.map(|s| welds(job, s));
    let mut out = Vec::new();
    for (i, w) in own.iter().enumerate() {
        let Solved {
            number,
            name,
            pieces,
            ..
        } = *w;
        let lines = own.iter().filter(|o| o.number == number).count();
        let line = own[..i].iter().filter(|o| o.number == number).count();
        let called = match lines {
            1 => format!("{}, {name}", load.name),
            _ => format!("{}, {name}, line {}", load.name, line + 1),
        };
        let ways = ways(pieces).ok_or_else(|| {
            why(format!(
                "{called} is a single piece: make the mesh finer there"
            ))
        })?;
        let throat = throat(root, w.form, name)?;
        let of = |f: f64, p: &WeldPieceValue| Carried {
            force: f * DVec3::from(p.force),
            bending: f * p.bending,
        };
        let mut carried: Vec<Vec<Carried>> = (pieces.iter())
            .map(|p| vec![of(fed.input.factor, p)])
            .collect();
        if let (Some(second), Some(others)) = (second, &others) {
            let same = others.iter().filter(|o| o.number == number).nth(line);
            let same = same.filter(|o| {
                let near = |(a, b): (&WeldPieceValue, &WeldPieceValue)| {
                    DVec3::from(a.at).distance(b.at.into()) <= 1e-6 * (1.0 + a.length)
                };
                o.pieces.len() == pieces.len() && o.pieces.iter().zip(pieces).all(near)
            });
            let same = same.ok_or_else(|| {
                why(format!(
                    "{called} has other pieces in the second case: give both cases the same mesh"
                ))
            })?;
            for (to, p) in carried.iter_mut().zip(same.pieces) {
                to.push(of(second.input.factor, p));
            }
        }
        if let Some(JointDetail::Weld { averaged_over, .. }) = &w.joint.detail {
            found
                .rough
                .extend(rough_bending(*averaged_over, throat).map(|t| format!("{called}: {t}")));
        }
        let mut at = 0.0;
        let places = pieces.iter().zip(ways).map(|(p, way)| {
            at += p.length;
            (DVec3::from(p.at), at - 0.5 * p.length, way)
        });
        out.push(Seam {
            name: called,
            throat,
            length: pieces.iter().map(|p| p.length).sum(),
            places: places.collect(),
            carried,
        });
    }
    Ok(out)
}

/// A seam whose forces are typed: a mm of the plate, carried by its seams.
fn typed(
    load: &Item<Load>,
    root: &Settings,
    (sides, two_cases): (usize, bool),
) -> Result<Seam, AnalysisError> {
    if two_cases {
        return Err(why(format!(
            "{}: forces that are typed belong to one case: leave out the second one, or use the forces of a weld",
            load.name
        )));
    }
    if root.get("throat") <= 0.0 {
        return Err(why(format!("{} has no throat: type it", load.name)));
    }
    let each = 1.0 / sides as f64;
    let force = each * DVec3::new(root.get("along"), 0.0, root.get("across"));
    let one = Carried {
        force,
        bending: 0.0,
    };
    Ok(Seam {
        name: load.name.clone(),
        throat: root.get("throat"),
        length: 0.0,
        places: vec![(DVec3::ZERO, 0.0, DVec3::X)],
        carried: vec![vec![one]],
    })
}

/// Judges the Weld Root `load` and puts its seams into `found`.
pub(super) fn judge(
    job: &Job,
    (fed, second): (&Fed, Option<&Fed>),
    (load, root): (&Item<Load>, &Settings),
    along: &Along,
    found: &mut Found,
) -> Result<(), AnalysisError> {
    debug_assert!(load.what.is_form(WELD_ROOT.id));
    let sides = match root.chosen("sides") {
        "one" => 1,
        _ => 2,
    };
    let is_typed = root.chosen("carries") == "typed";
    let seams = match is_typed {
        true => vec![typed(load, root, (sides, second.is_some()))?],
        false => of_welds(job, fed, second, (load, root), found)?,
    };
    found.typed_forces |= is_typed;
    found.one_sided |= sides == 1;
    let share = root.get("through");
    for seam in seams {
        let failed = |e: FatigueError| why(format!("{}: {e}", seam.name));
        let own = Root {
            throat: seam.throat,
            sides,
            through: (share > 0.0).then(|| (share, root.get("plate"))),
        };
        let mut nodes = Vec::with_capacity(seam.places.len());
        for (i, ((at, way, runs), carried)) in seam.places.iter().zip(&seam.carried).enumerate() {
            let read = own.stresses((i as u32, *way), *runs, carried);
            let (toe, stress) = read.map_err(failed)?;
            nodes.push(Node {
                toe,
                judged: along.judge(&toe, &stress).map_err(failed)?,
                stress,
                at: (!is_typed).then_some(*at),
            });
        }
        found
            .lines
            .push(Line::of_root(seam.name, nodes, seam.length));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(at: [f64; 3]) -> WeldPieceValue {
        WeldPieceValue {
            at,
            length: 5.0,
            force: [0.0, 0.0, 100.0],
            bending: 0.0,
            used: None,
        }
    }

    #[test]
    fn a_seam_runs_from_piece_to_piece() {
        let line = [0.0, 5.0, 10.0].map(|y| piece([1.0, y, 2.0]));
        assert_eq!(ways(&line).unwrap(), [DVec3::Y; 3]);
        assert!(ways(&line[..1]).is_none());
        // Round a corner it goes half way at the corner.
        let bent = [[0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [5.0, 5.0, 0.0]].map(piece);
        let half = DVec3::new(1.0, 1.0, 0.0).normalize();
        assert!((ways(&bent).unwrap()[1] - half).length() < 1e-12);
    }
}
