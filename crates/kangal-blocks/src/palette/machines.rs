// SPDX-License-Identifier: AGPL-3.0-or-later
//! What turns and what slides, in rad/s and N m, m/s and N.

use super::{boxed, hard_stop, spring, Joints, Made, Setting, Sort, Takes, Usual};
use crate::joints::{
    BrushMotor, Damper, Friction, Ground, InductionMotor, Meter, Push, Ratio, Road, SoftStop,
    Speed, Stored,
};
use crate::part::{Domain, Part};
use crate::BlockError;
use kangal_artisan::node::Group;
use Domain::{Sliding, Turning};
use Usual::Number;

fn made<P: Part + 'static>(part: Result<P, BlockError>) -> Made {
    part.map(|p| Box::new(p) as Box<dyn Part>)
}

const FRICTION: &[(&str, &str)] = &[
    (
        "through",
        "What goes through it from the first to the second",
    ),
    ("heat", "The heat it makes, W"),
];
const STOP: &[(&str, &str)] = &[
    ("way", "Where it is"),
    (
        "push",
        "What the end pushes with, in the direction of the way",
    ),
];
const SPRING: &[(&str, &str)] = &[
    ("pull", "What it pulls the two together with"),
    ("stretched", "How far it is stretched"),
];
const STARTS: &str = "Its speed at the start";

fn friction(of: Domain, g: &super::Given) -> Made {
    let holds = g.number("holds")?;
    match holds >= 1.0 {
        true => boxed(Friction { of: [of; 2], holds }),
        false => g.wrong("it holds at least as much at rest as while it slides"),
    }
}

fn soft_stop(of: Domain, g: &super::Given) -> Made {
    let ends = [g.number("low")?, g.number("high")?];
    let start = g.number("start")?;
    if !(ends[0] < ends[1] && (ends[0]..=ends[1]).contains(&start)) {
        return g.wrong("its start lies between its two ends");
    }
    boxed(SoftStop {
        of: [of; 2],
        ends,
        stiffness: g.above_0("stiffness")?,
        damping: g.not_below_0("damping")?,
        start,
    })
}

fn ratio(g: &super::Given, of: fn(f64) -> Ratio) -> Made {
    match g.number("ratio")? {
        0.0 => g.wrong("its ratio is not 0"),
        r => boxed(of(r)),
    }
}

pub(super) const TURNING: &[Sort] = &[
    Sort {
        id: "time.inertia@1",
        title: "Inertia",
        summary: "A rotor, a wheel, whatever takes time to come to speed.",
        group: Group::Machines,
        takes: &[],
        gives: &[],
        joints: Joints::One(Turning),
        options: &[
            Setting("inertia", Number(0.01), "Moment of inertia, kg m2"),
            Setting("start", Number(0.0), STARTS),
        ],
        make: |g| boxed(Stored::new(Turning, g.above_0("inertia")?, g.number("start")?)),
    },
    Sort {
        id: "time.shaft_spring@1",
        title: "Torsion Spring",
        summary: "A shaft that twists.",
        group: Group::Machines,
        takes: &[],
        gives: SPRING,
        joints: Joints::Two(Turning, Turning),
        options: &[
            Setting("stiffness", Number(1000.0), "N m for each rad"),
            Setting("stretched", Number(0.0), "Twisted at the start, rad"),
        ],
        make: |g| spring(Turning, g),
    },
    Sort {
        id: "time.shaft_damper@1",
        title: "Turning Damper",
        summary: "Holds back in proportion to the speed between its shafts: a bearing with oil, a torque converter.",
        group: Group::Machines,
        takes: &[],
        gives: &[("through", "The torque that goes through it, N m")],
        joints: Joints::Two(Turning, Turning),
        options: &[Setting("damping", Number(0.1), "N m for each rad/s")],
        make: |g| {
            boxed(Damper {
                of: [Turning; 2],
                size: g.not_below_0("damping")?,
            })
        },
    },
    Sort {
        id: "time.clutch@1",
        title: "Clutch or Brake",
        summary: "Dry friction between two shafts: it slips, or sticks and turns them as one. With a frame at one side it is a brake.",
        group: Group::Machines,
        takes: &[Takes("torque", None, "What it transfers while it slips, N m; 0: open")],
        gives: FRICTION,
        joints: Joints::Two(Turning, Turning),
        options: &[Setting("holds", Number(1.0), "At rest it holds so many times that")],
        make: |g| friction(Turning, g),
    },
    Sort {
        id: "time.shaft_soft_stop@1",
        title: "Turning Stop, Soft",
        summary: "Two shafts that turn freely against each other between two ends: play, a coupling with claws.",
        group: Group::Machines,
        takes: &[],
        gives: STOP,
        joints: Joints::Two(Turning, Turning),
        options: &[
            Setting("low", Number(-0.1), "The lower end, rad"),
            Setting("high", Number(0.1), "The upper end, rad"),
            Setting("stiffness", Number(10000.0), "Beyond an end, N m for each rad"),
            Setting("damping", Number(1.0), "Beyond an end, N m for each rad/s"),
            Setting("start", Number(0.0), "Where it begins, rad"),
        ],
        make: |g| soft_stop(Turning, g),
    },
    Sort {
        id: "time.shaft_stop@1",
        title: "Turning Stop, Hard",
        summary: "A shaft between two fixed ends it bounces off.",
        group: Group::Machines,
        takes: &[],
        gives: STOP,
        joints: Joints::One(Turning),
        options: &[
            Setting("low", Number(-1.0), "The lower end, rad"),
            Setting("high", Number(1.0), "The upper end, rad"),
            Setting("gives_back", Number(0.5), "The share of the speed that comes back, 0 to 1"),
            Setting("rests_below", Number(0.01), "It stays at the end below this speed, rad/s"),
            Setting("start", Number(0.0), "Where it begins, rad"),
        ],
        make: |g| hard_stop(Turning, g),
    },
    Sort {
        id: "time.gear@1",
        title: "Gear",
        summary: "The first shaft turns so many times as fast as the second, without loss.",
        group: Group::Machines,
        takes: &[],
        gives: &[],
        joints: Joints::Two(Turning, Turning),
        options: &[Setting("ratio", Number(3.0), "Below 0: they turn against each other")],
        make: |g| ratio(g, Ratio::gear),
    },
    Sort {
        id: "time.rack@1",
        title: "Rack or Wheel on the Ground",
        summary: "What turns moves what slides.",
        group: Group::Machines,
        takes: &[],
        gives: &[],
        joints: Joints::Two(Turning, Sliding),
        options: &[Setting(
            "way",
            Number(0.05),
            "How far it moves for a rad, m: the radius of the wheel; of a screw its lead divided by 2 pi",
        )],
        make: |g| made(Ratio::rack(g.number("way")?)),
    },
    Sort {
        id: "time.shaft_frame@1",
        title: "Frame of a Shaft",
        summary: "A shaft that never turns.",
        group: Group::Machines,
        takes: &[],
        gives: &[],
        joints: Joints::One(Turning),
        options: &[],
        make: |_| boxed(Ground([Turning])),
    },
    Sort {
        id: "time.torque@1",
        title: "Torque",
        summary: "Turns a shaft with a torque.",
        group: Group::Machines,
        takes: &[Takes("torque", None, "N m; below 0 it holds back")],
        gives: &[],
        joints: Joints::One(Turning),
        options: &[],
        make: |_| boxed(Push([Turning])),
    },
    Sort {
        id: "time.shaft_speed@1",
        title: "Given Speed of a Shaft",
        summary: "Turns a shaft at a speed, whatever that takes.",
        group: Group::Machines,
        takes: &[Takes("speed", None, "rad/s")],
        gives: &[],
        joints: Joints::One(Turning),
        options: &[],
        make: |_| {
            boxed(Speed {
                of: [Turning],
                plus: 0.0,
            })
        },
    },
    Sort {
        id: "time.shaft_meter@1",
        title: "Speed of a Shaft",
        summary: "Tells how fast a shaft turns and how far it has turned.",
        group: Group::Machines,
        takes: &[],
        gives: &[("speed", "rad/s"), ("angle", "Turned since the start, rad")],
        joints: Joints::One(Turning),
        options: &[Setting("start", Number(0.0), "The angle at the start, rad")],
        make: |g| meter(Turning, g),
    },
    Sort {
        id: "time.brush_motor@1",
        title: "Brush Motor",
        summary: "A motor on direct current with its rotor.",
        group: Group::Machines,
        takes: &[Takes("voltage", None, "V")],
        gives: &[
            ("current", "A"),
            ("torque", "In the gap, N m"),
            ("heat", "In the winding, W"),
        ],
        joints: Joints::One(Turning),
        options: &[
            Setting("resistance", Number(1.0), "Of the winding, ohm"),
            Setting("inductance", Number(0.001), "Of the winding, H"),
            Setting("constant", Number(0.05), "Torque for each A, N m; the same number in V s for the voltage"),
            Setting("inertia", Number(0.0001), "Of the rotor, kg m2"),
        ],
        make: |g| {
            let [r, l] = [g.number("resistance")?, g.number("inductance")?];
            made(BrushMotor::new(r, l, g.number("constant")?, g.number("inertia")?))
        },
    },
    Sort {
        id: "time.induction_motor@1",
        title: "Induction Motor",
        summary: "A motor on three phases with a cage, by the numbers of its circuit for one phase. Without the wave of the slots and without saturation.",
        group: Group::Machines,
        takes: &[
            Takes("voltage", None, "Between two lines, V effective"),
            Takes("hz", None, "Its frequency, Hz"),
        ],
        gives: &[
            ("current", "Largest value of the current of a phase, A"),
            ("torque", "In the gap, N m"),
            ("heat", "In the windings and the cage, W"),
        ],
        joints: Joints::One(Turning),
        options: &[
            Setting("pairs", Number(2.0), "Pairs of poles"),
            Setting("stator_resistance", Number(0.1), "Of a phase, ohm"),
            Setting("rotor_resistance", Number(0.1), "Seen from the stator, ohm"),
            Setting("stator_leakage", Number(0.001), "H"),
            Setting("rotor_leakage", Number(0.001), "Seen from the stator, H"),
            Setting("magnetising", Number(0.03), "H"),
            Setting("inertia", Number(0.05), "Of the rotor, kg m2"),
        ],
        make: |g| {
            let pairs = g.number("pairs")?;
            if pairs.fract() != 0.0 || !(1.0..=1000.0).contains(&pairs) {
                return g.wrong("pairs is a whole number from 1 on");
            }
            let resistance = [g.number("stator_resistance")?, g.number("rotor_resistance")?];
            let leaks = [g.number("stator_leakage")?, g.number("rotor_leakage")?];
            let (both, inertia) = (g.number("magnetising")?, g.number("inertia")?);
            made(InductionMotor::new(pairs as u32, resistance, leaks, both, inertia))
        },
    },
];

fn meter(of: Domain, g: &super::Given) -> Made {
    boxed(Meter {
        of: [of],
        plus: 0.0,
        start: g.number("start")?,
    })
}

pub(super) const SLIDING: &[Sort] = &[
    Sort {
        id: "time.mass@1",
        title: "Mass",
        summary: "What takes time to come to speed along a line.",
        group: Group::Machines,
        takes: &[],
        gives: &[],
        joints: Joints::One(Sliding),
        options: &[
            Setting("mass", Number(1.0), "kg"),
            Setting("start", Number(0.0), STARTS),
        ],
        make: |g| boxed(Stored::new(Sliding, g.above_0("mass")?, g.number("start")?)),
    },
    Sort {
        id: "time.spring@1",
        title: "Spring",
        summary: "Pulls two rods together the further they went apart.",
        group: Group::Machines,
        takes: &[],
        gives: SPRING,
        joints: Joints::Two(Sliding, Sliding),
        options: &[
            Setting("stiffness", Number(1000.0), "N for each m"),
            Setting("stretched", Number(0.0), "At the start, m"),
        ],
        make: |g| spring(Sliding, g),
    },
    Sort {
        id: "time.damper@1",
        title: "Damper",
        summary: "Holds back in proportion to the speed between its rods.",
        group: Group::Machines,
        takes: &[],
        gives: &[("through", "The force that goes through it, N")],
        joints: Joints::Two(Sliding, Sliding),
        options: &[Setting("damping", Number(10.0), "N for each m/s")],
        make: |g| {
            boxed(Damper {
                of: [Sliding; 2],
                size: g.not_below_0("damping")?,
            })
        },
    },
    Sort {
        id: "time.road@1",
        title: "Air and Slope",
        summary: "What holds back a vehicle on its road besides rolling, which is Dry Friction to a Frame.",
        group: Group::Machines,
        takes: &[
            Takes("slope", Some(0.0), "Uphill above 0, \u{b0}"),
            Takes("wind", Some(0.0), "From ahead, m/s"),
        ],
        gives: &[("force", "What it holds back with, N")],
        joints: Joints::One(Sliding),
        options: &[
            Setting("mass", Number(1500.0), "Of the vehicle, for the slope, kg"),
            Setting("area", Number(0.65), "Area from ahead times its drag number, m2"),
            Setting("air", Number(1.2), "Density of the air, kg/m3"),
        ],
        make: |g| {
            let (mass, area) = (g.number("mass")?, g.number("area")?);
            boxed(Road::new(mass, area, g.number("air")?)?)
        },
    },
    Sort {
        id: "time.friction@1",
        title: "Dry Friction",
        summary: "Two things that rub: they slide, or stick and move as one.",
        group: Group::Machines,
        takes: &[Takes("force", None, "What it holds back with while it slides, N")],
        gives: FRICTION,
        joints: Joints::Two(Sliding, Sliding),
        options: &[Setting("holds", Number(1.0), "At rest it holds so many times that")],
        make: |g| friction(Sliding, g),
    },
    Sort {
        id: "time.soft_stop@1",
        title: "Stop, Soft",
        summary: "Two rods that move freely against each other between two ends with a spring and a damper.",
        group: Group::Machines,
        takes: &[],
        gives: STOP,
        joints: Joints::Two(Sliding, Sliding),
        options: &[
            Setting("low", Number(-0.1), "The lower end, m"),
            Setting("high", Number(0.1), "The upper end, m"),
            Setting("stiffness", Number(100000.0), "Beyond an end, N for each m"),
            Setting("damping", Number(100.0), "Beyond an end, N for each m/s"),
            Setting("start", Number(0.0), "Where it begins, m"),
        ],
        make: |g| soft_stop(Sliding, g),
    },
    Sort {
        id: "time.stop@1",
        title: "Stop, Hard",
        summary: "A rod between two fixed ends it bounces off: a ball on the floor.",
        group: Group::Machines,
        takes: &[],
        gives: STOP,
        joints: Joints::One(Sliding),
        options: &[
            Setting("low", Number(0.0), "The lower end, m"),
            Setting("high", Number(10.0), "The upper end, m"),
            Setting("gives_back", Number(0.5), "The share of the speed that comes back, 0 to 1"),
            Setting("rests_below", Number(0.01), "It stays at the end below this speed, m/s"),
            Setting("start", Number(1.0), "Where it begins, m"),
        ],
        make: |g| hard_stop(Sliding, g),
    },
    Sort {
        id: "time.lever@1",
        title: "Lever",
        summary: "The first rod moves so many times as fast as the second, without loss.",
        group: Group::Machines,
        takes: &[],
        gives: &[],
        joints: Joints::Two(Sliding, Sliding),
        options: &[Setting("ratio", Number(2.0), "Below 0: they move against each other")],
        make: |g| ratio(g, Ratio::lever),
    },
    Sort {
        id: "time.frame@1",
        title: "Frame",
        summary: "A point that never moves.",
        group: Group::Machines,
        takes: &[],
        gives: &[],
        joints: Joints::One(Sliding),
        options: &[],
        make: |_| boxed(Ground([Sliding])),
    },
    Sort {
        id: "time.force@1",
        title: "Force",
        summary: "Pushes a rod.",
        group: Group::Machines,
        takes: &[Takes("force", None, "N; below 0 it holds back")],
        gives: &[],
        joints: Joints::One(Sliding),
        options: &[],
        make: |_| boxed(Push([Sliding])),
    },
    Sort {
        id: "time.speed@1",
        title: "Given Speed",
        summary: "Moves a rod at a speed, whatever that takes.",
        group: Group::Machines,
        takes: &[Takes("speed", None, "m/s")],
        gives: &[],
        joints: Joints::One(Sliding),
        options: &[],
        make: |_| {
            boxed(Speed {
                of: [Sliding],
                plus: 0.0,
            })
        },
    },
    Sort {
        id: "time.meter@1",
        title: "Speed and Way",
        summary: "Tells how fast a rod moves and how far it has come.",
        group: Group::Machines,
        takes: &[],
        gives: &[("speed", "m/s"), ("way", "Moved since the start, m")],
        joints: Joints::One(Sliding),
        options: &[Setting("start", Number(0.0), "The way at the start, m")],
        make: |g| meter(Sliding, g),
    },
];
