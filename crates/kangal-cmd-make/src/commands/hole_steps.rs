// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lists of steps for kinds of holes (docs/design/tool-paths.md, "Own steps"):
//! read from a text such as `Bolts = M8: centre 4, drill, tap; 8 plain: drill 5,
//! drill`, and laid over the holes as a row of tools.

use super::clamped::Bore;
use super::hole_stages::{self, head_tool, tap_tool, Head, Tool};
use kangal_paths::holes::tip;
use std::f64::consts::FRAC_PI_2;

/// The point of a centre drill, rad: a cone as deep as half as wide.
pub const POINT: f64 = FRAC_PI_2;
const NEAR: f64 = 1e-6;

/// Why there is no plan: the key of the sentence, and the piece it is about.
pub type Wrong = (&'static str, String);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Centre(f64),
    /// Narrower than the hole.
    Pilot(f64),
    /// As wide as the hole.
    Drill,
    Ream,
    Top,
    Tap,
}

/// What a hole must be for a list. All of them hold together.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Rule {
    /// From, to: the diameter it is drilled with.
    Wide(f64, f64),
    /// The diameter of its thread.
    Thread(f64),
    Threaded,
    /// Neither a thread nor a wider top.
    Plain,
    Through,
    Blind,
    Counterbore,
    Countersink,
    All,
}

impl Rule {
    fn read(word: &str) -> Option<Rule> {
        Some(match word.to_lowercase().as_str() {
            "thread" => Rule::Threaded,
            "plain" => Rule::Plain,
            "through" => Rule::Through,
            "blind" => Rule::Blind,
            "counterbore" => Rule::Counterbore,
            "countersink" => Rule::Countersink,
            "all" => Rule::All,
            word => match (word.strip_prefix('m'), word.split_once('-')) {
                (Some(d), _) => Rule::Thread(size(d)?),
                (_, Some((from, to))) => Rule::Wide(size(from)?, size(to)?),
                _ => Rule::Wide(size(word)?, size(word)?),
            },
        })
    }

    fn holds(&self, b: &Bore) -> bool {
        match *self {
            Rule::Wide(from, to) => b.diameter > from - NEAR && b.diameter < to + NEAR,
            Rule::Thread(d) => b.thread.is_some_and(|t| (t.diameter - d).abs() < NEAR),
            Rule::Threaded => b.thread.is_some(),
            Rule::Plain => b.thread.is_none() && b.head.is_none(),
            Rule::Through => b.through,
            Rule::Blind => !b.through,
            Rule::Counterbore => matches!(b.head, Some(Head::Bore { .. })),
            Rule::Countersink => matches!(b.head, Some(Head::Sink { .. } | Head::Drill { .. })),
            Rule::All => true,
        }
    }
}

fn size(word: &str) -> Option<f64> {
    let v: f64 = word.trim().parse().ok()?;
    (v.is_finite() && v > 0.0).then_some(v)
}

/// The steps for one kind of hole.
#[derive(Clone, Debug, PartialEq)]
pub struct Steps {
    pub name: String,
    rules: Vec<Rule>,
    steps: Vec<Step>,
}

impl Steps {
    fn read(text: &str) -> Result<Steps, Wrong> {
        let odd = |part: &str| ("err_dri_steps_text", part.trim().to_owned());
        let (kind, steps) = text.split_once(':').ok_or_else(|| odd(text))?;
        let (name, rule) = kind.split_once('=').unwrap_or((kind, kind));
        let words = rule.split_whitespace();
        let rules = words.map(|w| Rule::read(w).ok_or_else(|| odd(w)));
        let rules = rules.collect::<Result<Vec<_>, _>>()?;
        if rules.is_empty() {
            return Err(odd(text));
        }
        let steps = steps.split(',').map(|s| step(s).ok_or_else(|| odd(s)));
        let steps = steps.collect::<Result<Vec<_>, _>>()?;
        if !in_order(&steps) {
            return Err(("err_dri_steps_order", text.trim().to_owned()));
        }
        Ok(Steps {
            name: name.trim().to_owned(),
            rules,
            steps,
        })
    }

    fn fits(&self, b: &Bore) -> bool {
        self.rules.iter().all(|r| r.holds(b))
    }
}

fn step(text: &str) -> Option<Step> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    Some(match words[..] {
        ["centre" | "center", d] => Step::Centre(size(d)?),
        ["drill", d] => Step::Pilot(size(d)?),
        ["drill"] => Step::Drill,
        ["ream"] => Step::Ream,
        ["top"] => Step::Top,
        ["tap"] => Step::Tap,
        _ => return None,
    })
}

/// A list that would break a tool or leave the hole too narrow is refused: a
/// centre stands first, a reamer and a tap follow a drill, and one step makes
/// the hole as wide as it is told.
fn in_order(steps: &[Step]) -> bool {
    let (mut wide, mut begun) = (false, false);
    for (i, step) in steps.iter().enumerate() {
        let right = match step {
            Step::Centre(_) => i == 0,
            Step::Pilot(_) | Step::Drill => !wide,
            Step::Ream => !wide && begun,
            Step::Top => true,
            Step::Tap => wide,
        };
        if !right {
            return false;
        }
        begun |= matches!(step, Step::Pilot(_));
        wide |= matches!(step, Step::Drill | Step::Ream);
    }
    wide
}

/// The lists of `text`, in its order. An empty text has none.
pub fn read(text: &str) -> Result<Vec<Steps>, Wrong> {
    let parts = text.split(';').filter(|p| !p.trim().is_empty());
    parts.map(Steps::read).collect()
}

/// The first list that fits `bore`.
pub fn list_of<'a>(lists: &'a [Steps], bore: &Bore) -> Option<&'a Steps> {
    lists.iter().find(|l| l.fits(bore))
}

/// The tool of a step, with its diameter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum With {
    Centre(f64),
    Drill(f64),
    Reamer(f64),
    After(Tool),
}

impl With {
    pub fn is(&self, other: &With) -> bool {
        match (self, other) {
            (With::Centre(a), With::Centre(b))
            | (With::Drill(a), With::Drill(b))
            | (With::Reamer(a), With::Reamer(b)) => (a - b).abs() < NEAR,
            (With::After(a), With::After(b)) => a.is(b),
            _ => false,
        }
    }
}

/// One tool and the holes it goes into, each with its depth below its top.
pub struct Stage<'a> {
    pub with: With,
    pub holes: Vec<(&'a Bore, f64)>,
}

/// How the window drills.
pub struct Ways<'a> {
    /// How deep a drill of a diameter goes in a hole.
    pub drive: &'a dyn Fn(&Bore, f64) -> f64,
    /// Of the tip of the drills, rad.
    pub tip: f64,
    /// Out below a hole that goes through.
    pub out: f64,
    /// Tops and threads of the holes no list fits.
    pub tops: bool,
    pub threads: bool,
}

/// The tools `steps` take in the hole `b`, with their depths.
fn tools(b: &Bore, steps: &[Step], ways: &Ways) -> Result<Vec<(With, f64)>, Wrong> {
    let mut out = Vec::new();
    let mut pilot: f64 = 0.0;
    for step in steps {
        out.push(match *step {
            Step::Centre(d) => {
                let deep = tip(d, POINT);
                if d > b.diameter + NEAR || deep > b.depth {
                    return Err((
                        "err_dri_steps_wide",
                        format!("centre {d}, {:.3}", b.diameter),
                    ));
                }
                (With::Centre(d), deep)
            }
            Step::Pilot(d) => {
                if d > b.diameter - NEAR {
                    return Err((
                        "err_dri_steps_wide",
                        format!("drill {d}, {:.3}", b.diameter),
                    ));
                }
                pilot = pilot.max(d);
                (With::Drill(d), (ways.drive)(b, d))
            }
            Step::Drill => (With::Drill(b.diameter), (ways.drive)(b, b.diameter)),
            // Flat at its end: only as deep as the drill before it is wide.
            Step::Ream => {
                let deep = (ways.drive)(b, pilot) - tip(pilot, ways.tip);
                (With::Reamer(b.diameter), deep)
            }
            Step::Top | Step::Tap => {
                let tool = match step {
                    Step::Top => b.head.map(head_tool),
                    _ => tap_tool(b),
                };
                let deep = tool.and_then(|t| Some((t, hole_stages::depth(b, &t, ways.out)?)));
                let (tool, deep) = deep.ok_or_else(|| {
                    let key = match step {
                        Step::Top => "err_dri_steps_top",
                        _ => "err_dri_steps_tap",
                    };
                    (key, format!("{:.3}", b.diameter))
                })?;
                (With::After(tool), deep)
            }
        });
    }
    Ok(out)
}

/// The tools for all of `bores`. A hole takes the first list that fits it, one
/// that fits none is made as without lists. A tool is taken once for all
/// holes where that keeps the steps of every hole in their order; nothing is
/// put in another order for the sake of time.
pub fn plan<'a>(bores: &[&'a Bore], lists: &[Steps], ways: &Ways) -> Result<Vec<Stage<'a>>, Wrong> {
    let mut out: Vec<Stage<'a>> = Vec::new();
    let of = |b: &Bore| lists.iter().position(|l| l.fits(b));
    let mut sorted: Vec<(usize, &'a Bore)> = Vec::new();
    for b in bores {
        sorted.push((of(b).unwrap_or(lists.len()), *b));
    }
    sorted.sort_by_key(|(list, _)| *list);
    for (list, b) in sorted {
        let taken = match lists.get(list) {
            Some(l) => tools(b, &l.steps, ways)?,
            None => {
                let mut usual = vec![Step::Drill];
                usual.extend((ways.tops && b.head.is_some()).then_some(Step::Top));
                usual.extend((ways.threads && tap_tool(b).is_some()).then_some(Step::Tap));
                tools(b, &usual, ways)?
            }
        };
        lay(&mut out, b, &taken);
    }
    Ok(out)
}

/// Puts the hole `b` with its tools into the row `out`.
fn lay<'a>(out: &mut Vec<Stage<'a>>, b: &'a Bore, taken: &[(With, f64)]) {
    let mut from = 0;
    for (i, (with, deep)) in taken.iter().enumerate() {
        let at = |out: &[Stage], with: &With| {
            let found = out[from..].iter().position(|s| s.with.is(with));
            found.map(|k| from + k)
        };
        let k = at(out, with).unwrap_or_else(|| {
            // Before what follows it in this hole, so that this is found again.
            let later = taken[i + 1..].iter().filter_map(|(w, _)| at(out, w));
            let k = later.min().unwrap_or(out.len());
            let (with, holes) = (*with, Vec::new());
            out.insert(k, Stage { with, holes });
            k
        });
        out[k].holes.push((b, *deep));
        from = k + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::super::hole_stages::Thread;
    use super::*;
    use glam::DVec3;

    fn bore(diameter: f64, thread: Option<f64>) -> Bore {
        Bore {
            top: DVec3::ZERO,
            diameter,
            depth: 20.0,
            through: false,
            head: None,
            thread: thread.map(|diameter| Thread {
                diameter,
                pitch: 1.25,
                depth: Some(15.0),
                left: false,
            }),
        }
    }

    fn planned<'a>(bores: &[&'a Bore], text: &str) -> Result<Vec<Stage<'a>>, Wrong> {
        let tip = 118f64.to_radians();
        let ways = Ways {
            drive: &|b, d| b.depth + 0.5 * d / (0.5 * tip).tan(),
            tip,
            out: 1.0,
            tops: true,
            threads: true,
        };
        plan(bores, &read(text)?, &ways)
    }

    #[test]
    fn the_first_list_that_fits_is_taken() {
        let lists = read("Bolts = M8 blind: drill, tap; 7-9: drill 5, drill; all: drill").unwrap();
        let name = |b: &Bore| list_of(&lists, b).map(|l| l.name.clone());
        assert_eq!(name(&bore(6.8, Some(8.0))).as_deref(), Some("Bolts"));
        assert_eq!(name(&bore(8.0, None)).as_deref(), Some("7-9"));
        assert_eq!(name(&bore(12.0, None)).as_deref(), Some("all"));
        let lists = read("8 plain through: drill").unwrap();
        assert!(list_of(&lists, &bore(8.0, None)).is_none(), "a blind one");
    }

    #[test]
    fn a_tool_is_shared_only_where_the_steps_stay_in_order() {
        let (plain, thread) = (bore(8.0, None), bore(6.8, Some(8.0)));
        let row = |text: &str| {
            let stages = planned(&[&plain, &thread], text).unwrap();
            let all = stages.iter().map(|s| (s.with, s.holes.len()));
            all.collect::<Vec<_>>()
        };
        let tap = With::After(Tool::Tap {
            diameter: 8.0,
            pitch: 1.25,
        });
        // The drill of 5 is common to both, the hole no list fits comes last.
        assert_eq!(
            row("M8: centre 3, drill 5, drill, tap; 8: drill 5, drill"),
            [
                (With::Centre(3.0), 1),
                (With::Drill(5.0), 2),
                (With::Drill(6.8), 1),
                (tap, 1),
                (With::Drill(8.0), 1),
            ]
        );
        assert_eq!(
            row("8: centre 3, drill"),
            [
                (With::Centre(3.0), 1),
                (With::Drill(8.0), 1),
                (With::Drill(6.8), 1),
                (tap, 1),
            ]
        );
        // Turned round between two holes: the first drill is taken twice.
        let twice = row("8: drill 5, drill 3, drill; M8: drill 3, drill 5, drill, tap");
        let fives = twice.iter().filter(|(w, _)| *w == With::Drill(5.0));
        assert_eq!(fives.count(), 2, "{twice:?}");
    }

    #[test]
    fn a_reamer_ends_where_the_drill_is_wide() {
        let b = bore(8.0, None);
        let stages = planned(&[&b], "8: centre 4, drill 7.8, ream").unwrap();
        let deep: Vec<f64> = stages.iter().map(|s| s.holes[0].1).collect();
        assert!((deep[0] - 2.0).abs() < 1e-9);
        assert!((deep[2] - 20.0).abs() < 1e-9, "{deep:?}");
    }

    #[test]
    fn what_cannot_be_made_is_refused() {
        let (plain, thread) = (bore(8.0, None), bore(6.8, Some(8.0)));
        let why = |text: &str| planned(&[&plain, &thread], text).err().map(|w| w.0);
        assert_eq!(why("8 drill"), Some("err_dri_steps_text"));
        assert_eq!(why("8: mill"), Some("err_dri_steps_text"));
        assert_eq!(why("big: drill"), Some("err_dri_steps_text"));
        assert_eq!(why("8: drill 5"), Some("err_dri_steps_order"));
        assert_eq!(why("M8: tap, drill"), Some("err_dri_steps_order"));
        assert_eq!(why("8: ream"), Some("err_dri_steps_order"));
        assert_eq!(why("8: drill 9, drill"), Some("err_dri_steps_wide"));
        assert_eq!(why("8: drill, tap"), Some("err_dri_steps_tap"));
        assert_eq!(why("8: drill, top"), Some("err_dri_steps_top"));
        assert_eq!(why(""), None);
    }
}
