// SPDX-License-Identifier: AGPL-3.0-or-later
//! The life of one body, place by place, also where its places are not
//! equally warm, and what can be drawn of its worst place
//! (docs/design/study-kinds.md, "Fatigue").

use crate::analysis::{CycleCount, FatigueValues, LONGEST, SAFEST};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::progress;
use kangal_analysis::fatigue::{
    compute, counted, judge_quality, sensitivity, worst_meeting, FatigueCase, FatigueError,
    Loading, Measure, Note, Overload, Quality, Strength, Verdict, WorstMeeting,
};
use kangal_post::von_mises;
use std::collections::BTreeMap;

/// K: places this near each other count at the temperature of the hottest.
const STEP: f64 = 10.0;
/// Groups of places alike in temperature at most.
const GROUPS: f64 = 64.0;
/// Rows of the table of cycles at most.
const ROWS: usize = 40;
/// Points of the life over the loads.
const POINTS: usize = 25;

/// How the stresses of a body come and go, and what is asked.
pub(super) struct Loaded<'a> {
    pub cases: Vec<&'a [[f64; 6]]>,
    pub constant: Option<&'a [[f64; 6]]>,
    pub loading: Loading,
    pub scale: f64,
    pub measure: Measure,
    pub overload: Overload,
    pub wanted: f64,
}

/// One place by itself, with what the material stands there.
#[derive(Clone)]
pub(super) struct Place {
    pub node: usize,
    pub kelvin: f64,
    pub life: f64,
    pub damage: f64,
    pub safety: f64,
    cases: Vec<[f64; 6]>,
    constant: Option<[f64; 6]>,
    strength: Strength,
}

/// One value for each node, and the worst of them.
pub(super) struct Lives {
    pub life: Vec<f64>,
    pub damage: Vec<f64>,
    pub safety: Vec<f64>,
    /// Of the places that are judged; none when the body has no such place.
    pub worst: Option<Place>,
    /// The lowest safety of the others, with the life there.
    pub outside: Option<[f64; 2]>,
    /// Of the judged places the one with the shortest life: with mean stresses or
    /// temperatures that differ it need not be the one of least safety.
    pub soonest: Option<(usize, f64)>,
    pub notes: Vec<Note>,
}

impl Loaded<'_> {
    fn case<'c>(
        &self,
        fields: Vec<&'c [[f64; 6]]>,
        constant: Option<&'c [[f64; 6]]>,
        strength: Strength,
    ) -> FatigueCase<'c> {
        FatigueCase {
            measure: self.measure,
            constant,
            scale: self.scale,
            wanted: self.wanted,
            overload: self.overload,
            ..FatigueCase::combined(fields, self.loading.clone(), strength)
        }
    }

    /// The whole body with one strength.
    pub fn even(&self, strength: Strength) -> FatigueCase<'_> {
        self.case(self.cases.clone(), self.constant, strength)
    }

    /// The lives at `warm` K at each node, with what `strength` says of a
    /// temperature. Without `judged` every node counts for the verdict.
    pub fn lives(
        &self,
        warm: &[f64],
        judged: Option<&[bool]>,
        strength: &dyn Fn(f64) -> Result<Strength, FatigueError>,
    ) -> Result<Lives, FatigueError> {
        let count = warm.len();
        let counts = |node: usize| judged.is_none_or(|j| j[node]);
        let mut worst: Option<Place> = None;
        let mut outside: Option<[f64; 2]> = None;
        let mut notes = Vec::new();
        let [mut life, mut damage, mut safety] = [(); 3].map(|()| vec![0.0; count]);
        for (kelvin, nodes) in alike(warm) {
            let own = strength(kelvin)?;
            let of = |all: &[[f64; 6]]| nodes.iter().map(|&i| all[i]).collect::<Vec<_>>();
            let cases: Vec<_> = self.cases.iter().map(|c| of(c)).collect();
            let constant = self.constant.map(of);
            let fields = cases.iter().map(Vec::as_slice).collect();
            let case = self.case(fields, constant.as_deref(), own.clone());
            let r = compute(&case, &mut |_| !progress::cancelled())?;
            for (i, &node) in nodes.iter().enumerate() {
                (life[node], damage[node], safety[node]) = (r.life[i], r.damage[i], r.safety[i]);
            }
            notes.extend(r.notes);
            let least = |here: bool| {
                let all = (0..nodes.len()).filter(|&i| counts(nodes[i]) == here);
                all.min_by(|&a, &b| {
                    let by_safety = r.safety[a].total_cmp(&r.safety[b]);
                    by_safety.then(r.damage[b].total_cmp(&r.damage[a]))
                })
            };
            if let Some(i) = least(false) {
                if outside.is_none_or(|o| r.safety[i] < o[0]) {
                    outside = Some([r.safety[i], r.life[i]]);
                }
            }
            let Some(i) = least(true) else {
                continue;
            };
            let worse = |old: &Place| (r.safety[i], -r.damage[i]) < (old.safety, -old.damage);
            if worst.as_ref().is_none_or(worse) {
                worst = Some(Place {
                    node: nodes[i],
                    kelvin,
                    life: r.life[i],
                    damage: r.damage[i],
                    safety: r.safety[i],
                    cases: cases.iter().map(|c| c[i]).collect(),
                    constant: constant.as_ref().map(|c| c[i]),
                    strength: own,
                });
            }
        }
        let judged = life.iter().copied().enumerate().filter(|l| counts(l.0));
        let soonest = judged.min_by(|a, b| a.1.total_cmp(&b.1));
        Ok(Lives {
            life,
            damage,
            safety,
            worst,
            outside,
            soonest,
            notes: joined(notes),
        })
    }

    /// The place `p` by itself, with `loading`.
    fn alone<'c>(&self, p: &'c Place, loading: Loading) -> FatigueCase<'c> {
        let fields = p.cases.iter().map(std::slice::from_ref).collect();
        let constant = p.constant.as_ref().map(std::slice::from_ref);
        FatigueCase {
            loading,
            ..self.case(fields, constant, p.strength.clone())
        }
    }

    /// `p` with other stresses.
    pub fn with_stress(
        &self,
        p: &Place,
        cases: Vec<[f64; 6]>,
        constant: Option<[f64; 6]>,
    ) -> Place {
        Place {
            cases,
            constant,
            ..p.clone()
        }
    }

    /// The life at `p` by the stresses it holds.
    pub fn life_of(&self, p: &Place) -> Option<f64> {
        let case = self.alone(p, self.loading.clone());
        let r = compute(&case, &mut |_| true).ok()?;
        Some(r.life[0])
    }

    /// The part of the stress of `peak` that counts at `p`, by the case that
    /// loads it the most.
    pub fn support(&self, p: &Place, peak: &Place) -> f64 {
        let sizes = peak.cases.iter().map(von_mises).enumerate();
        let (most, size) = sizes.fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
        match size > 0.0 {
            true => von_mises(&p.cases[most]) / size,
            false => 1.0,
        }
    }

    /// The damage at `p` with another loading.
    pub fn damage_by(&self, p: &Place, loading: &Loading) -> Option<f64> {
        let case = self.alone(p, loading.clone());
        Some(compute(&case, &mut |_| true).ok()?.damage[0])
    }

    /// The events whose meeting does the most at `p`.
    pub fn meeting(&self, p: &Place) -> Option<WorstMeeting> {
        worst_meeting(&self.alone(p, self.loading.clone()), 0).ok()?
    }

    /// What the file keeps of place `p` at the point `at`, with stresses that
    /// may be off by `error` percent.
    pub fn told(&self, p: &Place, at: [f64; 3], error: Option<f64>, hot: bool) -> FatigueValues {
        let case = self.alone(p, self.loading.clone());
        let judged = error.and_then(|e| quality(&case, e));
        FatigueValues {
            life: finite(p.life),
            damage: p.damage,
            safety: p.safety.min(SAFEST),
            at,
            shortest: judged.and_then(|q| finite(q.shortest)),
            longest: judged.and_then(|q| finite(q.longest)),
            uncertain: judged.is_some_and(|q| q.verdict == Verdict::Uncertain),
            over_load: over_load(&case, p.safety),
            cycles: self.cycles(&case),
            turns: None,
            temperature: hot.then_some(p.kelvin - ZERO_CELSIUS),
        }
    }

    /// The cycles of a loading that has more than one, where a fixed stress
    /// counts: a searched plane has a history for each direction.
    fn cycles(&self, case: &FatigueCase) -> Vec<CycleCount> {
        let has_more = matches!(
            self.loading,
            Loading::History(_) | Loading::Blocks(_) | Loading::Events(..)
        );
        if !has_more {
            return Vec::new();
        }
        let all = counted(case, 0, ROWS).unwrap_or_default();
        let row = |c: &kangal_analysis::fatigue::Counted| CycleCount {
            range: c.range,
            mean: c.mean,
            count: c.count,
            share: c.share.filter(|s| s.is_finite()),
        };
        all.iter().map(row).collect()
    }
}

fn quality(case: &FatigueCase, percent: f64) -> Option<Quality> {
    let r = compute(case, &mut |_| true).ok()?;
    judge_quality(case, &r, percent / 100.0).ok()
}

/// A number the file can hold: absent when it is endless.
fn finite(life: f64) -> Option<f64> {
    (life < LONGEST).then_some(life)
}

/// The life with so many times the loads, from half of them to twice as many,
/// further where the `safety` asks for it. Endless ones are left out.
fn over_load(case: &FatigueCase, safety: f64) -> Vec<[f64; 2]> {
    let to = safety.clamp(0.05, 20.0);
    let (first, last) = (f64::min(0.5, 0.8 * to), f64::max(2.0, 1.25 * to));
    let step = (last / first).powf(1.0 / (POINTS - 1) as f64);
    let factors: Vec<f64> = (0..POINTS).map(|i| first * step.powi(i as i32)).collect();
    let all = sensitivity(case, 0, &factors).unwrap_or_default();
    let lives = all.iter().filter(|s| s.life > 0.0 && s.life < LONGEST);
    lives.map(|s| [s.factor, s.life]).collect()
}

/// The places of about one temperature, with the highest of each group: hot
/// metal stands less.
fn alike(warm: &[f64]) -> Vec<(f64, Vec<usize>)> {
    let lowest = warm.iter().copied().fold(f64::INFINITY, f64::min);
    let highest = warm.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let step = STEP.max((highest - lowest) / GROUPS);
    let mut groups: BTreeMap<i64, (f64, Vec<usize>)> = BTreeMap::new();
    for (i, &k) in warm.iter().enumerate() {
        let group = ((k - lowest) / step).floor() as i64;
        let own = groups.entry(group).or_insert((k, Vec::new()));
        own.0 = own.0.max(k);
        own.1.push(i);
    }
    groups.into_values().collect()
}

/// Each kind of note once, with the nodes of all groups together.
fn joined(notes: Vec<Note>) -> Vec<Note> {
    let mut out: Vec<Note> = Vec::new();
    for note in notes {
        let same = |o: &&mut Note| std::mem::discriminant(&**o) == std::mem::discriminant(&note);
        match (out.iter_mut().find(same), note) {
            (None, note) => out.push(note),
            (Some(Note::SmallCyclesFree(all)), Note::SmallCyclesFree(n))
            | (Some(Note::Yielding(all)), Note::Yielding(n))
            | (Some(Note::AboveCurve(all)), Note::AboveCurve(n))
            | (Some(Note::AboveTensile(all)), Note::AboveTensile(n))
            | (Some(Note::Broken(all)), Note::Broken(n)) => *all += n,
            (
                Some(Note::PushOrPull {
                    nodes: all,
                    safety: least,
                    life: there,
                }),
                Note::PushOrPull {
                    nodes,
                    safety,
                    life,
                },
            ) => {
                *all += nodes;
                if safety < *least {
                    (*least, *there) = (safety, life);
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_analysis::fatigue::{SnCurve, StressLife};

    fn stands(limit: f64) -> Strength {
        let curve = SnCurve::slope(limit, 1e6, 10.0, Some(-1.0)).unwrap();
        Strength::Stress(StressLife::new(curve, Some(3.0 * limit), None))
    }

    fn pull(s: f64) -> [f64; 6] {
        [s, 0.0, 0.0, 0.0, 0.0, 0.0]
    }

    fn reversed(cases: Vec<&[[f64; 6]]>) -> Loaded<'_> {
        Loaded {
            cases,
            constant: None,
            loading: Loading::Reversed,
            scale: 1.0,
            measure: Measure::SignedVonMises,
            overload: Overload::Loads,
            wanted: 1e6,
        }
    }

    /// The place with the smaller stress is worse where the material is weak
    /// by its heat; `N = 1e6 (limit / s)^10` with the limit of each place.
    #[test]
    fn a_hot_place_lives_as_its_own_curve_says() {
        let field = [pull(300.0), pull(250.0), pull(250.0)];
        let warm = [300.0, 900.0, 901.0];
        let limit = |k: f64| if k > 600.0 { 150.0 } else { 270.0 };
        let loaded = reversed(vec![&field[..]]);
        let r = (loaded.lives(&warm, None, &|k| Ok(stands(limit(k))))).unwrap();
        let worst = r.worst.as_ref().unwrap();
        assert!(r.outside.is_none());
        for (i, k) in warm.iter().enumerate() {
            let by_hand = 1e6 * (limit(*k) / field[i][0]).powi(10);
            assert!((r.life[i] / by_hand - 1.0).abs() < 1e-9, "{}", r.life[i]);
        }
        assert_eq!((worst.node, worst.kelvin), (1, 901.0));
        assert!((worst.safety - 0.6).abs() < 1e-9);
        let told = loaded.told(worst, [0.0; 3], Some(5.0), true);
        assert_eq!(told.temperature, Some(901.0 - ZERO_CELSIUS));
        assert!(told.shortest < told.life && told.life < told.longest);
        // The line falls ten decades in life for one in load.
        let [a, b] = [told.over_load[2], told.over_load[8]];
        let slope = (a[1] / b[1]).log10() / (b[0] / a[0]).log10();
        assert!((slope - 10.0).abs() < 1e-6, "{slope}");
    }

    /// Limits 270 and 150 at 1e6 repeats, lives that fall with the tenth and the third
    /// power: 450 gives the safety 0.6 and 6047 repeats, 300 the safety 0.5 and 125000.
    #[test]
    fn the_shortest_life_is_found_beside_the_least_safety() {
        let field = [pull(450.0), pull(300.0), pull(10.0)];
        let loaded = reversed(vec![&field[..]]);
        let stands = |k: f64| -> Result<Strength, FatigueError> {
            let (limit, power) = if k > 600.0 {
                (150.0, 3.0)
            } else {
                (270.0, 10.0)
            };
            let curve = SnCurve::slope(limit, 1e6, power, Some(-1.0)).unwrap();
            Ok(Strength::Stress(StressLife::new(curve, Some(1000.0), None)))
        };
        let warm = [300.0, 900.0, 300.0];
        let r = loaded.lives(&warm, None, &stands).unwrap();
        let worst = r.worst.unwrap();
        assert_eq!(worst.node, 1);
        assert!(
            (worst.life / 125_000.0 - 1.0).abs() < 1e-9,
            "{}",
            worst.life
        );
        let (node, life) = r.soonest.unwrap();
        assert_eq!(node, 0);
        assert!(
            (life / (1e6 * 0.6f64.powi(10)) - 1.0).abs() < 1e-9,
            "{life}"
        );
        // A place that is left out is not named.
        let judged = [false, true, true];
        let r = loaded.lives(&warm, Some(&judged), &stands).unwrap();
        assert_eq!(r.soonest.unwrap().0, 1);
    }

    /// The verdict goes by the places that are judged; the lowest safety of
    /// the others is told beside it.
    #[test]
    fn a_place_left_out_is_told_and_does_not_decide() {
        let field = [pull(300.0), pull(250.0), pull(200.0)];
        let loaded = reversed(vec![&field[..]]);
        let of = |judged: &[bool]| {
            loaded
                .lives(&[293.0; 3], Some(judged), &|_| Ok(stands(270.0)))
                .unwrap()
        };
        let r = of(&[false, true, true]);
        assert_eq!(r.worst.unwrap().node, 1);
        let [safety, life] = r.outside.unwrap();
        assert!((safety - 0.9).abs() < 1e-9);
        assert!((life / (1e6 * 0.9f64.powi(10)) - 1.0).abs() < 1e-9);
        assert!(of(&[false; 3]).worst.is_none());
    }

    #[test]
    fn places_are_grouped_by_their_heat_and_none_is_lost() {
        assert_eq!(alike(&[293.0; 4]), [(293.0, vec![0, 1, 2, 3])]);
        let warm: Vec<f64> = (0..5000).map(|i| 300.0 + 0.2 * f64::from(i)).collect();
        let all = alike(&warm);
        assert!(all.len() <= 65);
        assert_eq!(all.iter().map(|g| g.1.len()).sum::<usize>(), 5000);
        for (hottest, nodes) in &all {
            assert!(nodes.iter().all(|&i| warm[i] <= *hottest));
            assert!(nodes.iter().all(|&i| warm[i] > *hottest - 16.0));
        }
    }

    #[test]
    fn notes_of_several_groups_are_counted_together() {
        let all = vec![
            Note::Yielding(2),
            Note::CurveGoesOn,
            Note::Yielding(3),
            Note::CurveGoesOn,
        ];
        assert_eq!(joined(all), [Note::Yielding(5), Note::CurveGoesOn]);
    }
}
