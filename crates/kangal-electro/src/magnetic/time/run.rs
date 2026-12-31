// SPDX-License-Identifier: AGPL-3.0-or-later
//! A course from the start to the end: steps as long as the field allows,
//! the way of the body found together with the force on it, and the ends of
//! its way.

use super::model::TimedModel;
use super::step::{Moment, Running, TimedField};
use crate::{ElectroError, SolveOptions, NEWTON};

/// Rounds between force and way in one step.
const ROUNDS: usize = 12;
/// They agree when the way changes by this part of the way of the step.
const AGREED: f64 = 1e-3;
/// mm; below it nothing has moved.
const STILL: f64 = 1e-9;
/// A step is made longer by this at most.
const GROWTH: f64 = 2.0;
/// Shorter than this part of the whole course no step gets.
const SHORTEST: f64 = 1e-9;
/// mm/s; slower than this a body does not come back from its end.
const RESTS: f64 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Motion {
    #[default]
    Still,
    /// mm/s, whatever that takes.
    Speed(f64),
    Free(Body),
}

/// A body that is free to move along its way, which is 0 where it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// kg.
    pub mass: f64,
    /// N along its way: weight, spring where it is drawn, all that stays.
    pub load: f64,
    /// N/mm, of a spring that pulls it back to where it is drawn.
    pub stiffness: f64,
    /// N s/mm.
    pub damping: f64,
    /// mm.
    pub ends: [f64; 2],
    /// The part of its speed it comes back from an end with.
    pub back: f64,
    /// mm/s.
    pub start: f64,
}

impl Body {
    /// N, without the field and the damper.
    fn load(&self, way: f64) -> f64 {
        self.load - self.stiffness * way
    }
}

/// s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Steps {
    Equal(f64),
    /// The first one after the start and after every jump, the longest, and
    /// how far a step may be off as a part of the largest change.
    Fitted {
        first: f64,
        longest: f64,
        within: f64,
    },
}

pub struct Asked<'a> {
    /// s.
    pub end: f64,
    pub steps: Steps,
    /// The value of each coil at a time, A or V: where it jumps, that before.
    pub values: &'a dyn Fn(f64) -> Vec<f64>,
    /// Where a value jumps or bends, s, by rising time.
    pub breaks: Vec<f64>,
    pub motion: Motion,
}

/// A moment of the course.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub t: f64,
    /// mm and mm/s.
    pub way: f64,
    pub speed: f64,
    /// N, of the field, along the way.
    pub force: f64,
    pub currents: Vec<f64>,
    pub linkages: Vec<f64>,
    /// W, of the currents in metal.
    pub heat: f64,
}

pub struct Ran {
    pub rows: Vec<Row>,
    /// J, of the currents in metal.
    pub heat: f64,
    /// s, when the body came to an end of its way, and how fast.
    pub hits: Vec<[f64; 2]>,
    /// The field at the last moment.
    pub last: TimedField,
    /// Why it ended before its time.
    pub ended: Option<String>,
}

/// Where the body is and how it moves.
#[derive(Clone, Copy)]
struct Place {
    way: f64,
    speed: f64,
    force: f64,
    /// At the lower end -1, at the upper 1, and it stays there.
    rests: f64,
}

/// `each` hears the part of the course that is done; `false` ends it.
pub fn run(
    model: &TimedModel,
    asked: &Asked,
    options: SolveOptions,
    each: &mut dyn FnMut(f64) -> bool,
) -> Result<Ran, ElectroError> {
    check(model, asked)?;
    let mut running = Running::new(model, options)?;
    let (first, longest) = match asked.steps {
        Steps::Equal(h) => (h, h),
        Steps::Fitted { first, longest, .. } => (first.min(longest), longest),
    };
    let shortest = SHORTEST * asked.end;
    let mut place = Place {
        way: 0.0,
        speed: match asked.motion {
            Motion::Still => 0.0,
            Motion::Speed(v) => v,
            Motion::Free(b) => b.start,
        },
        force: 0.0,
        rests: 0.0,
    };
    let none = vec![0.0; model.coils.len()];
    if model.stretch.is_some() {
        // What pulls at the start is that of the magnets alone.
        let still = running.after(shortest, &none, 0.0)?;
        place.force = still.force;
    }
    if let Motion::Free(b) = asked.motion {
        settle(&b, &mut place);
    }
    let mut out = Ran {
        rows: vec![Row {
            speed: place.speed,
            force: place.force,
            currents: none,
            linkages: running.linkages().to_vec(),
            ..Row::default()
        }],
        heat: 0.0,
        hits: Vec::new(),
        last: TimedField::default(),
        ended: None,
    };
    let mut breaks = asked.breaks.iter().copied().filter(|b| *b > 0.0).peekable();
    let mut h = first;
    let mut last = Moment::default();
    while running.time() < asked.end - shortest {
        let t = running.time();
        if !each(t / asked.end) {
            return Err(ElectroError::Stopped);
        }
        while breaks.next_if(|b| *b <= t + shortest).is_some() {}
        let next = breaks.peek().copied().unwrap_or(asked.end).min(asked.end);
        // No tiny step is left over before a break.
        let left = next - t;
        let mut own = match left {
            left if h >= left * (1.0 - 1e-9) => left,
            left if h > 0.5 * left && !matches!(asked.steps, Steps::Equal(_)) => 0.5 * left,
            _ => h,
        };
        let (moment, after, hit) = loop {
            if own < shortest {
                return Err(ElectroError::Solve(format!(
                    "the steps in time became too short at {t:.6} s"
                )));
            }
            let Some((moment, after)) = one(&mut running, asked, &place, own)? else {
                own *= 0.5;
                continue;
            };
            if let Steps::Fitted { within, .. } = asked.steps {
                if let Some(off) = moment.error.filter(|off| *off > 2.0 * within) {
                    own *= (0.8 * (within / off).cbrt()).max(0.2);
                    continue;
                }
            }
            let ends = match asked.motion {
                Motion::Free(b) if place.rests == 0.0 => b.ends,
                _ => [f64::NEG_INFINITY, f64::INFINITY],
            };
            let end = match after.way {
                w if w < ends[0] => ends[0],
                w if w > ends[1] => ends[1],
                _ => break (moment, after, None),
            };
            let (beyond, way) = (after.way - end, after.way - place.way);
            if beyond.abs() <= AGREED * (ends[1] - ends[0]) || own <= 2.0 * shortest {
                break (moment, after, Some(end));
            }
            // As if it went evenly; a little beyond, so that it does get there.
            own *= (1.0 - beyond / way).clamp(0.05, 0.98) + 1e-4;
        };
        if let Some(why) = beyond_reach(model, &after) {
            let why = format!("{why} at {t:.6} s");
            if out.rows.len() == 1 {
                return Err(ElectroError::NoWay(why));
            }
            out.ended = Some(why);
            break;
        }
        running.accept(&moment);
        out.heat += own * moment.heat;
        place = after;
        out.rows.push(Row {
            t: moment.t,
            way: place.way,
            speed: place.speed,
            force: place.force,
            currents: moment.currents.clone(),
            linkages: moment.linkages.clone(),
            heat: moment.heat,
        });
        let error = moment.error;
        last = moment;
        let is_break = left - own <= shortest && next < asked.end;
        if let (Some(end), Motion::Free(b)) = (hit, asked.motion) {
            out.hits.push([last.t, place.speed]);
            place.way = end;
            place.speed = -b.back * place.speed;
            if place.speed.abs() < RESTS {
                (place.speed, place.rests) = (0.0, if end == b.ends[0] { -1.0 } else { 1.0 });
            }
        }
        if let Motion::Free(b) = asked.motion {
            settle(&b, &mut place);
        }
        // A blow jumps too: the flux changes otherwise from there on.
        if is_break || hit.is_some() {
            running.jump();
            h = first;
        } else if let Steps::Fitted { within, .. } = asked.steps {
            let part = error.map_or(GROWTH, |e| 0.9 * (within / e.max(1e-12)).cbrt());
            h = longest.min(own * part.clamp(0.3, GROWTH));
        }
    }
    out.last = running.field(&last)?;
    Ok(out)
}

fn check(model: &TimedModel, asked: &Asked) -> Result<(), ElectroError> {
    let bad = |what: &str| Err(ElectroError::BadValue(what.into()));
    let positive = |v: f64| v > 0.0 && v.is_finite();
    let steps = match asked.steps {
        Steps::Equal(h) => positive(h),
        Steps::Fitted {
            first,
            longest,
            within,
        } => positive(first) && positive(longest) && positive(within),
    };
    if !positive(asked.end) || !steps {
        return bad("the time of the course");
    }
    if (asked.motion == Motion::Still) != model.stretch.is_none() {
        return bad("a way without a body that moves");
    }
    if let Motion::Free(b) = asked.motion {
        let all = [b.load, b.stiffness, b.damping, b.start];
        let good = positive(b.mass)
            && all.iter().all(|v| v.is_finite())
            && b.stiffness >= 0.0
            && b.damping >= 0.0
            && (0.0..1.0).contains(&b.back)
            && b.ends[0] <= 0.0
            && b.ends[1] >= 0.0
            && b.ends[0] < b.ends[1];
        if !good {
            return bad("the body that moves");
        }
    }
    Ok(())
}

/// At an end it stays while it is pressed there, else it is free.
fn settle(b: &Body, place: &mut Place) {
    let pull = place.force + b.load(place.way);
    if place.rests == 0.0 && place.speed == 0.0 {
        let at = |end: f64| (place.way - end).abs() <= STILL;
        if at(b.ends[0]) && pull < 0.0 {
            place.rests = -1.0;
        } else if at(b.ends[1]) && pull > 0.0 {
            place.rests = 1.0;
        }
    }
    if place.rests * pull < 0.0 {
        place.rests = 0.0;
    }
}

fn beyond_reach(model: &TimedModel, place: &Place) -> Option<String> {
    let [low, high] = model.stretch?.range();
    let is_in = (low..=high).contains(&place.way);
    (!is_in).then(|| {
        format!(
            "the body gets {:.4} mm from where it is drawn, and the mesh of the room can follow \
             it from {low:.4} to {high:.4} mm only: the course ends",
            place.way
        )
    })
}

/// One step of field and body together; none when they do not agree.
fn one(
    running: &mut Running,
    asked: &Asked,
    from: &Place,
    h: f64,
) -> Result<Option<(Moment, Place)>, ElectroError> {
    let values = (asked.values)(running.time() + h);
    // Where the room cannot follow, the course ends after this step.
    let [low, high] = running.reach();
    let still = |moment: &Moment, way: f64, speed: f64| Place {
        way,
        speed,
        force: moment.force,
        rests: from.rests,
    };
    let b = match asked.motion {
        Motion::Free(b) if from.rests == 0.0 => b,
        Motion::Speed(v) => {
            let way = from.way + v * h;
            let moment = running.after(h, &values, way.clamp(low, high))?;
            let place = still(&moment, way, v);
            return Ok(Some((moment, place)));
        }
        _ => {
            let moment = running.after(h, &values, from.way)?;
            let place = still(&moment, from.way, 0.0);
            return Ok(Some((moment, place)));
        }
    };
    // mm/s² for each N.
    let gain = NEWTON / b.mass;
    let push = |force: f64, way: f64, speed: f64| force + b.load(way) - b.damping * speed;
    let first = push(from.force, from.way, from.speed);
    let mut way = from.way + h * from.speed + 0.5 * h * h * gain * first;
    for _ in 0..ROUNDS {
        // Beyond the end only the way there is asked for, not the field.
        let placed = way.clamp(b.ends[0], b.ends[1]).clamp(low, high);
        let moment = running.after(h, &values, placed)?;
        // Spring and damper at the end of the step are solved for.
        let half = 0.5 * h * gain;
        let known = from.speed + half * (first + moment.force + b.load(from.way))
            - half * b.stiffness * 0.5 * h * from.speed;
        let speed = known / (1.0 + half * (b.damping + 0.5 * h * b.stiffness));
        let next = from.way + 0.5 * h * (from.speed + speed);
        let agreed = (next - way).abs() <= STILL + AGREED * (next - from.way).abs();
        way = next;
        if agreed {
            let place = still(&moment, way, speed);
            return Ok(Some((moment, place)));
        }
    }
    Ok(None)
}
