// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sources, control and what looks at a value.

use super::{boxed, Joints, Made, Setting, Sort, Takes, Usual, LOOK, MARK};
use crate::part::Part;
use crate::signals::{
    Bent, Compare, Controller, Course, Delay, Hold, Logic, Pulses, Relay, SampledController,
    Sensor, Sine, Step, Switch, Through, Transfer, Weighted,
};
use kangal_artisan::node::Group;
use Usual::{Number, Text};

const VALUE: &[(&str, &str)] = &[("value", "The number it gives")];
const YES_NO: &[(&str, &str)] = &[("value", "1: yes, 0: no")];

/// `part` as it is asked for in a table of sorts.
fn made<P: Part + 'static>(part: Result<P, crate::BlockError>) -> Made {
    part.map(|p| Box::new(p) as Box<dyn Part>)
}

pub(super) const SORTS: &[Sort] = &[
    Sort {
        id: "time.constant@1",
        title: "Constant",
        summary: "One number all the time.",
        group: Group::Input,
        takes: &[],
        gives: VALUE,
        joints: Joints::None,
        options: &[Setting("value", Number(1.0), "The number")],
        make: |g| {
            boxed(Weighted {
                weights: Vec::new(),
                plus: g.number("value")?,
            })
        },
    },
    Sort {
        id: "time.step@1",
        title: "Step",
        summary: "One number until a moment, another one from then on.",
        group: Group::Input,
        takes: &[],
        gives: VALUE,
        joints: Joints::None,
        options: &[
            Setting("at", Number(0.0), "The moment, s"),
            Setting("before", Number(0.0), "The number before it"),
            Setting("after", Number(1.0), "The number after it"),
        ],
        make: |g| {
            boxed(Step {
                at: g.number("at")?,
                before: g.number("before")?,
                after: g.number("after")?,
            })
        },
    },
    Sort {
        id: "time.sine@1",
        title: "Sine",
        summary: "Swings about a mean.",
        group: Group::Input,
        takes: &[],
        gives: VALUE,
        joints: Joints::None,
        options: &[
            Setting("mean", Number(0.0), "The number it swings about"),
            Setting("size", Number(1.0), "How far it goes to each side"),
            Setting("hz", Number(1.0), "Swings in a second"),
            Setting("phase", Number(0.0), "Where it begins, in degrees"),
        ],
        make: |g| {
            boxed(Sine {
                mean: g.number("mean")?,
                size: g.number("size")?,
                hz: g.number("hz")?,
                phase: g.number("phase")?.to_radians(),
            })
        },
    },
    Sort {
        id: "time.pulses@1",
        title: "Pulses",
        summary: "Up for a share of each period and down for the rest.",
        group: Group::Input,
        takes: &[],
        gives: VALUE,
        joints: Joints::None,
        options: &[
            Setting("low", Number(0.0), "The number when down"),
            Setting("high", Number(1.0), "The number when up"),
            Setting("period", Number(1.0), "From one rise to the next, s"),
            Setting("share", Number(0.5), "The part of the period it is up, between 0 and 1"),
        ],
        make: |g| {
            let (low, high) = (g.number("low")?, g.number("high")?);
            made(Pulses::new(low, high, g.number("period")?, g.number("share")?))
        },
    },
    Sort {
        id: "time.course@1",
        title: "Table over Time",
        summary: "Goes straight from one row of a table to the next; two rows at one time are a jump.",
        group: Group::Input,
        takes: &[],
        gives: VALUE,
        joints: Joints::None,
        options: &[Setting(
            "rows",
            Text("0 0; 1 1"),
            "Pairs of time in s and value: 0 0; 1 5; 1 8",
        )],
        make: |g| made(Course::new(g.rows("rows")?)),
    },
    Sort {
        id: "time.controller@1",
        title: "Controller",
        summary: "Brings what is measured to what is wished: a part in proportion, one that adds up, one that goes by the slope. At a limit of its output the sum does not run away.",
        group: Group::Control,
        takes: &[
            Takes("wish", None, "What it should be"),
            Takes("measured", None, "What it is"),
        ],
        gives: &[("output", "What it gives to the machine")],
        joints: Joints::None,
        options: &[
            Setting("gain", Number(1.0), "Output for each unit that is missing"),
            Setting("integral_time", Number(1.0), "Time after which the sum gives as much as the gain, s; 0: no sum"),
            Setting("slope_time", Number(0.0), "Time of the part that goes by the slope, s; 0: none"),
            Setting("wish_share", Number(1.0), "The share of the wish in the part in proportion, 0 to 1"),
            Setting("low", Number(-1e6), "The least it can give"),
            Setting("high", Number(1e6), "The most it can give"),
            Setting("beat", Number(0.0), "It reads and gives at each beat of so many s; 0: all the time"),
        ],
        make: |g| {
            let sum = g.not_below_0("integral_time")?;
            let sum = if sum == 0.0 { f64::INFINITY } else { sum };
            let limits = [g.number("low")?, g.number("high")?];
            let own = Controller::new(g.number("gain")?, sum, g.number("slope_time")?, limits)?;
            let own = Controller {
                weight: g.number("wish_share")?,
                ..own
            };
            match g.not_below_0("beat")? {
                beat if beat > 0.0 => made(SampledController::new(own, beat)),
                _ => boxed(own),
            }
        },
    },
    Sort {
        id: "time.relay@1",
        title: "Relay",
        summary: "On above one value, off below a lower one, and as it was between them.",
        group: Group::Control,
        takes: &[Takes("input", None, "What it switches by")],
        gives: VALUE,
        joints: Joints::None,
        options: &[
            Setting("off_below", Number(-0.1), "It goes off below this"),
            Setting("on_above", Number(0.1), "It goes on above this"),
            Setting("off", Number(0.0), "What it gives when off"),
            Setting("on", Number(1.0), "What it gives when on"),
            Setting("begins", Text("off"), "Is it on or off at the start"),
        ],
        make: |g| {
            let on = g.one_of("begins", &[("off", false), ("on", true)])?;
            let gives = [g.number("off")?, g.number("on")?];
            made(Relay::new(g.number("off_below")?, g.number("on_above")?, gives, on))
        },
    },
    Sort {
        id: "time.compare@1",
        title: "Is Above",
        summary: "Yes while a is above b.",
        group: Group::Control,
        takes: &[
            Takes("a", None, "The first number"),
            Takes("b", Some(0.0), "The second number"),
        ],
        gives: YES_NO,
        joints: Joints::None,
        options: &[],
        make: |_| boxed(Compare),
    },
    Sort {
        id: "time.logic@1",
        title: "And, Or",
        summary: "Puts two yes or no together; above a half is yes.",
        group: Group::Control,
        takes: &[
            Takes("a", None, "The first yes or no"),
            Takes("b", None, "The second yes or no"),
        ],
        gives: YES_NO,
        joints: Joints::None,
        options: &[Setting("kind", Text("and"), "and: both, or: one at least")],
        make: |g| boxed(g.one_of("kind", &[("and", Logic::And), ("or", Logic::Or)])?),
    },
    Sort {
        id: "time.not@1",
        title: "Not",
        summary: "Turns yes into no and no into yes.",
        group: Group::Control,
        takes: &[Takes("a", None, "A yes or no")],
        gives: YES_NO,
        joints: Joints::None,
        options: &[],
        make: |_| boxed(Logic::Not),
    },
    Sort {
        id: "time.switch@1",
        title: "Switch",
        summary: "Lets one of two numbers through.",
        group: Group::Control,
        takes: &[
            Takes("a", None, "Goes through while it is on"),
            Takes("b", None, "Goes through while it is off"),
            Takes("on", None, "On above the value set"),
        ],
        gives: VALUE,
        joints: Joints::None,
        options: &[Setting("at", Number(0.5), "On above this")],
        make: |g| boxed(Switch { at: g.number("at")? }),
    },
    Sort {
        id: "time.hold@1",
        title: "Sample and Hold",
        summary: "Reads its input at each beat and gives that until the next.",
        group: Group::Control,
        takes: &[Takes("input", None, "What it reads")],
        gives: VALUE,
        joints: Joints::None,
        options: &[Setting("beat", Number(0.01), "From one reading to the next, s")],
        make: |g| made(Hold::new(g.number("beat")?)),
    },
    Sort {
        id: "time.delay@1",
        title: "Delay",
        summary: "The input as it was a while ago.",
        group: Group::Control,
        takes: &[Takes("input", None, "What comes later")],
        gives: VALUE,
        joints: Joints::None,
        options: &[
            Setting("by", Number(0.1), "How much later, s"),
            Setting("before", Number(0.0), "What it gives until the first value is through"),
        ],
        make: |g| made(Delay::new(g.number("by")?, g.number("before")?)),
    },
    Sort {
        id: "time.transfer@1",
        title: "Transfer Function",
        summary: "A quotient of two polynomials in s, from rest.",
        group: Group::Control,
        takes: &[Takes("input", None, "What goes in")],
        gives: VALUE,
        joints: Joints::None,
        options: &[
            Setting("over", Text("1"), "The upper line from the highest power of s down: 2 1 is 2 s + 1"),
            Setting("under", Text("1 1"), "The lower line in the same way"),
        ],
        make: |g| made(Transfer::new(&g.list("over")?, &g.list("under")?)),
    },
    Sort {
        id: "time.lag@1",
        title: "Lag",
        summary: "Follows its input with a delay of the first order.",
        group: Group::Control,
        takes: &[Takes("input", None, "What it follows")],
        gives: VALUE,
        joints: Joints::None,
        options: &[Setting("time", Number(0.1), "After this time 63 % of a step is through, s")],
        make: |g| made(Transfer::lag(g.number("time")?)),
    },
    Sort {
        id: "time.slope@1",
        title: "Slope",
        summary: "How fast its input changes, smoothed.",
        group: Group::Control,
        takes: &[Takes("input", None, "What changes")],
        gives: &[("value", "Change in a second")],
        joints: Joints::None,
        options: &[Setting("smoothed", Number(0.01), "The time it is smoothed over, s")],
        make: |g| made(Transfer::slope(g.number("smoothed")?)),
    },
    Sort {
        id: "time.sensor@1",
        title: "Sensor",
        summary: "A value as a sensor tells it: late, a little off, with noise and in steps.",
        group: Group::Control,
        takes: &[Takes("input", None, "What is so")],
        gives: &[("value", "What it tells")],
        joints: Joints::None,
        options: &[
            Setting("lag", Number(0.0), "How late it follows, s"),
            Setting("offset", Number(0.0), "What it tells too much"),
            Setting("drift", Number(0.0), "How the offset grows in a second"),
            Setting("noise", Number(0.0), "Standard deviation of its noise; needs a beat"),
            Setting("step", Number(0.0), "The smallest step it can tell, 0: any; needs a beat"),
            Setting("beat", Number(0.0), "It reads every so many s; 0: all the time"),
            Setting("seed", Number(1.0), "Another number, another noise"),
        ],
        make: |g| {
            let own = Sensor {
                lag: g.number("lag")?,
                offset: g.number("offset")?,
                drift: g.number("drift")?,
                noise: g.number("noise")?,
                step: g.number("step")?,
                every: g.number("beat")?,
                seed: g.number("seed")?.abs() as u64,
            };
            made(own.check())
        },
    },
    Sort {
        id: "time.limit@1",
        title: "Limit",
        summary: "Keeps a number between two others.",
        group: Group::Control,
        takes: &[Takes("input", None, "What is kept within them")],
        gives: VALUE,
        joints: Joints::None,
        options: &[
            Setting("low", Number(-1.0), "The lower limit"),
            Setting("high", Number(1.0), "The upper limit"),
        ],
        make: |g| made(Bent::limit(g.number("low")?, g.number("high")?)),
    },
    Sort {
        id: "time.dead_band@1",
        title: "Dead Band",
        summary: "Nothing near 0, and beyond it what is left.",
        group: Group::Control,
        takes: &[Takes("input", None, "What goes in")],
        gives: VALUE,
        joints: Joints::None,
        options: &[Setting("band", Number(0.1), "How far it is dead to each side")],
        make: |g| made(Bent::dead_band(g.number("band")?)),
    },
    Sort {
        id: LOOK,
        title: "Look At",
        summary: "Draws what goes into it over time. Its name is that of the line.",
        group: Group::Output,
        takes: &[Takes("input", None, "What is drawn")],
        gives: &[("value", "The same")],
        joints: Joints::None,
        options: &[],
        make: |_| boxed(Through { mark: false }),
    },
    Sort {
        id: MARK,
        title: "Loop Cut",
        summary: "Lets its input through. The gain and the phase of the loop are looked at as if it were cut here.",
        group: Group::Output,
        takes: &[Takes("input", None, "What comes round")],
        gives: &[("value", "The same")],
        joints: Joints::None,
        options: &[],
        make: |_| boxed(Through { mark: true }),
    },
];
