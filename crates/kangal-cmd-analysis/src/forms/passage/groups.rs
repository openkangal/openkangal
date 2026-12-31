// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which bodies belong to which row of blades, and which of their faces blow.

use super::asked;
use crate::analysis::{Item, Load, Settings, BLOWING, PASSAGE};
use crate::engines::{faces, BodyOf, Job};
use kangal_analysis::flow::{Blown, Holes, RingBlow, RingCase};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::AnalysisError;

/// A row of blades with what stands still around it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Group {
    pub blades: u32,
    /// Its speed over that of the study.
    pub part: f64,
    /// By their number in the study.
    pub bodies: Vec<usize>,
    pub still: Vec<bool>,
}

fn refused(why: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

fn on(job: &Job, load: &Item<Load>, bodies: &[BodyOf]) -> Vec<BodyFace> {
    faces(bodies, &job.a.with_groups(&load.supports, &load.groups))
}

/// The loads of the study made from the form `id`, with their settings.
fn made_of<'a>(job: &Job<'a>, id: &'a str) -> impl Iterator<Item = (&'a Item<Load>, Settings)> {
    job.study.loads.iter().filter_map(move |l| match &l.what {
        Load::Form(f) if f.of.id == id => Some((l, f.settings)),
        _ => None,
    })
}

/// A row for every Blade Row, and one of the study's own with what no one names.
pub(super) fn groups(
    job: &Job,
    s: &Settings,
    bodies: &[BodyOf],
) -> Result<Vec<Group>, AnalysisError> {
    let mut still = vec![false; bodies.len()];
    for (l, _) in made_of(job, PASSAGE.loads[0].id) {
        on(job, l, bodies).iter().for_each(|f| still[f.body] = true);
    }
    let mut rows: Vec<(String, u32, f64)> = Vec::new();
    let mut of: Vec<Option<usize>> = vec![None; bodies.len()];
    for (l, own) in made_of(job, PASSAGE.loads[1].id) {
        let marked = on(job, l, bodies);
        if marked.is_empty() {
            return Err(refused(format!("{} has no blades", l.name)));
        }
        let row = rows.len();
        for f in marked {
            let body = bodies[f.body].name;
            if still[f.body] {
                let why = "is marked as a still body around the rows and as a row";
                return Err(refused(format!(
                    "{body} {why}: vanes that stand are a row with the speed 0"
                )));
            }
            if let Some(other) = of[f.body].replace(row).filter(|o| *o != row) {
                let other = &rows[other].0;
                return Err(refused(format!(
                    "{body} belongs to {other} and to {}: a body is in one row only",
                    l.name
                )));
            }
        }
        rows.push((l.name.clone(), own.count("blades") as u32, own.get("part")));
    }
    Ok(sorted(&rows, s.count("blades") as u32, &of, &still))
}

/// `of`: the row each body is named for.
fn sorted(
    rows: &[(String, u32, f64)],
    blades: u32,
    of: &[Option<usize>],
    still: &[bool],
) -> Vec<Group> {
    let group = |row: Option<usize>, blades: u32, part: f64| {
        let all = (0..of.len()).filter(|b| still[*b] || of[*b] == row);
        let all: Vec<usize> = all.collect();
        Group {
            blades,
            part,
            still: all.iter().map(|b| still[*b]).collect(),
            bodies: all,
        }
    };
    let mut out: Vec<Group> = Vec::new();
    let own = group(None, blades, 1.0);
    // With every body named the study has no row of its own.
    if rows.is_empty() || own.still.contains(&false) {
        out.push(own);
    }
    let named = rows.iter().enumerate();
    out.extend(named.map(|(i, r)| group(Some(i), r.1, r.2)));
    out
}

/// Pa in a MPa.
const MPA: f64 = 1e6;

/// The holes the wall blows through; `None`: it does so evenly.
fn holes(name: &str, s: &Settings) -> Option<Holes> {
    let part = |id: &str| 0.01 * s.get(id);
    (s.chosen("through") == "holes").then(|| Holes {
        name: name.to_owned(),
        first: [part("along_first"), part("height_first")],
        last: [part("along_last"), part("height_last")],
        count: s.count("count") as u32,
        diameter: s.get("diameter"),
        angle: s.get("angle"),
        turn: s.get("turn"),
    })
}

/// What each row of `groups` blows in.
fn blows(
    job: &Job,
    bodies: &[BodyOf],
    groups: &[Group],
) -> Result<Vec<Vec<RingBlow>>, AnalysisError> {
    let mut out = vec![Vec::new(); groups.len()];
    for (l, s) in made_of(job, BLOWING.id) {
        let holes = holes(&l.name, &s);
        if holes.is_none() && s.get("share") > 0.0 {
            let why = "a gas that is pressed together carries no substance: set the share to 0";
            return Err(refused(format!("{}: {why}", l.name)));
        }
        let all = on(job, l, bodies);
        let amount = match (&holes, s.chosen("fed"), s.chosen("as")) {
            (Some(_), "pressure", _) => Blown::From {
                pressure: MPA * s.get("from"),
                part: s.get("part"),
            },
            (None, _, "speed") => Blown::Speed(s.get("speed")),
            _ => Blown::Mass(s.get("mass")),
        };
        let mut met = 0;
        for (g, to) in groups.iter().zip(&mut out) {
            let own = all.iter().filter_map(|f| {
                let body = g.bodies.iter().position(|b| *b == f.body)?;
                Some(BodyFace { body, ..*f })
            });
            let faces: Vec<BodyFace> = own.collect();
            if faces.is_empty() {
                continue;
            }
            met += 1;
            to.push(RingBlow {
                faces,
                amount,
                temperature: s.get("temperature"),
                holes: holes.clone(),
            });
        }
        if met > 1 && matches!(amount, Blown::Mass(_)) {
            return Err(refused(format!(
                "{} blows into several rows of blades: how its mass flow is shared among them is \
                 not known. Say it as a speed or a pressure, or add a wall for each row",
                l.name
            )));
        }
    }
    Ok(out)
}

/// A case for each row.
pub(super) fn cases<'a>(
    job: &Job,
    s: &Settings,
    bodies: &[BodyOf<'a>],
    groups: &[Group],
) -> Result<Vec<RingCase<'a>>, AnalysisError> {
    let blows = blows(job, bodies, groups)?;
    let mut out = Vec::with_capacity(groups.len());
    for (g, blows) in groups.iter().zip(blows) {
        let solids = g.bodies.iter().map(|b| &bodies[*b].solid.solid).collect();
        let mut case = asked::case(s, solids, g.still.clone())?;
        case.blades = g.blades;
        case.speed *= g.part;
        match &mut case.pressed {
            Some(gas) => gas.blows = blows,
            None if blows.is_empty() => {}
            None => {
                return Err(refused(
                    "walls blow only into a gas that is pressed together here: choose it as the \
                     fluid, or remove the Blowing Wall",
                ))
            }
        }
        out.push(case);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_housing_goes_round_every_row() {
        let rows = [("Blade Row.1".to_owned(), 11, 0.0)];
        // A wheel, vanes, a housing.
        let of = [None, Some(0), None];
        let all = sorted(&rows, 7, &of, &[false, false, true]);
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].blades, &all[0].bodies[..]), (7, &[0, 2][..]));
        assert_eq!((all[1].part, &all[1].bodies[..]), (0.0, &[1, 2][..]));
        assert_eq!(all[1].still, [false, true]);
        // All named: no row is left for the study itself.
        assert_eq!(sorted(&rows, 7, &[Some(0)], &[false]).len(), 1);
        // Without rows the study keeps its own, whatever is in it.
        assert_eq!(sorted(&[], 7, &[None], &[true]).len(), 1);
    }
}
