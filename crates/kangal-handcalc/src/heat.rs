// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat through walls, along fins, out of balls and into thick bodies. The
//! formulas themselves are in `kangal_heat::hand`. Temperatures are absolute.

use crate::{choice, doubts, output, value, Against, Formula, Given, Input, Proposed, Unit};
use kangal_heat::hand::{fin, through, Fin, HalfSpace, LumpedBody, Shell, Side};
use std::f64::consts::PI;

/// W/(m²·K) in mW/(mm²·K), and J/(kg·K) times kg/m³ in mJ/(mm³·K).
const FILM: f64 = 1e-3;
const CAPACITY: f64 = 1e-6;
/// mW in a W.
const MILLI: f64 = 1e3;

const CONDUCTIVITY: Input = value(
    "conductivity",
    "Conductivity, W/(m K)",
    Unit::Number,
    50.0,
    Proposed::Conductivity,
);
const HEAT_CAPACITY: Input = value(
    "capacity",
    "Heat capacity, J/(kg K)",
    Unit::Number,
    460.0,
    Proposed::HeatCapacity,
);
const AROUND: Input = value(
    "around",
    "Temperature around it",
    Unit::Temperature,
    293.15,
    Proposed::Usual,
);
const WARM: Input = value(
    "warm",
    "Temperature of the warm side",
    Unit::Temperature,
    373.15,
    Proposed::Usual,
);
const COOLED: Input = value(
    "film",
    "Film on the cooled side",
    Unit::HeatTransfer,
    10.0,
    Proposed::Usual,
);
const SECONDS: Input = value("time", "After, s", Unit::Number, 60.0, Proposed::Usual);
const DENSITY: Input = crate::DENSITY;

fn wall(g: &Given) -> Vec<f64> {
    let (inner, outer) = (g.get("inner") / 2.0, g.get("outer") / 2.0);
    let shell = match g.choice("kind") {
        0 => Shell::Wall {
            thickness: g.get("thickness"),
            area: g.get("area"),
        },
        _ if inner >= outer => return Vec::new(),
        1 => Shell::Cylinder {
            inner,
            outer,
            length: g.get("length"),
        },
        _ => Shell::Sphere { inner, outer },
    };
    let cooled = Side::Fluid {
        film: FILM * g.get("film"),
        around: g.get("around"),
    };
    let found = through(
        shell,
        g.get("conductivity"),
        [Side::Held(g.get("warm")), cooled],
    );
    vec![found.surfaces[1], found.heat / MILLI]
}

fn cooled_fin(g: &Given) -> Vec<f64> {
    let (wide, thick) = (g.get("width"), g.get("thickness"));
    let (section, outline) = match g.choice("kind") {
        0 => (wide * thick, 2.0 * (wide + thick)),
        _ => {
            let d = g.get("diameter");
            (PI / 4.0 * d * d, PI * d)
        }
    };
    let found = fin(&Fin {
        length: g.get("length"),
        section,
        outline,
        conductivity: g.get("conductivity"),
        film: FILM * g.get("film"),
        root: g.get("warm"),
        around: g.get("around"),
    });
    vec![found.tip, found.heat / MILLI, 100.0 * found.efficiency]
}

/// Half the thickness of a plate, or the radius.
fn reach(g: &Given) -> f64 {
    g.get("thick") / 2.0
}

/// Volume over surface of a plate, a rod, a ball.
fn depth(g: &Given) -> f64 {
    reach(g) / [1.0, 2.0, 3.0][g.choice("kind").min(2)]
}

fn capacity(g: &Given) -> f64 {
    CAPACITY * g.get("density") * g.get("capacity")
}

fn lumped(g: &Given) -> LumpedBody {
    LumpedBody {
        volume: depth(g),
        surface: 1.0,
        capacity: capacity(g),
        conductivity: g.get("conductivity"),
        film: FILM * g.get("film"),
        start: g.get("start"),
        around: g.get("around"),
    }
}

/// A plate or ball that cools: the part of the first difference left in the
/// middle and at the surface, by the series (H. S. Carslaw, J. C. Jaeger).
/// `biot` with half the thickness or the radius, `time` over `reach² / a`.
fn series(is_ball: bool, biot: f64, time: f64) -> [f64; 2] {
    let mut out = [0.0; 2];
    for n in 0..60 {
        let from = f64::from(n) * PI;
        // Plate: z tan z = Bi; ball: 1 - z cot z = Bi. Both rise in between.
        let (mut low, mut high) = match is_ball {
            false => (from, from + 0.5 * PI),
            true => (from, from + PI),
        };
        for _ in 0..80 {
            let z = 0.5 * (low + high);
            let more = match is_ball {
                false => z * z.sin() - biot * z.cos(),
                true => (1.0 - biot) * z.sin() - z * z.cos(),
            };
            // The sign turns with every branch.
            let more = if n % 2 == 1 { -more } else { more };
            match more > 0.0 {
                true => high = z,
                false => low = z,
            }
        }
        let z = 0.5 * (low + high);
        let fades = (-z * z * time).exp();
        let (size, at) = match is_ball {
            false => (4.0 * z.sin() / (2.0 * z + (2.0 * z).sin()), z.cos()),
            true => (
                4.0 * (z.sin() - z * z.cos()) / (2.0 * z - (2.0 * z).sin()),
                z.sin() / z,
            ),
        };
        out[0] += size * fades;
        out[1] += size * fades * at;
        if fades < 1e-16 {
            break;
        }
    }
    out
}

fn cools(g: &Given) -> Vec<f64> {
    let (start, around, time) = (g.get("start"), g.get("around"), g.get("time"));
    let even = lumped(g);
    let [middle, surface] = match g.choice("kind") {
        // A rod has no series here: its temperature is taken as even.
        1 => [even.at(time); 2],
        kind => {
            let far = reach(g);
            let biot = FILM * g.get("film") * far / g.get("conductivity");
            let spread = g.get("conductivity") / capacity(g) * time / (far * far);
            series(kind == 2, biot, spread).map(|part| around + (start - around) * part)
        }
    };
    vec![middle, surface, even.at(time), even.time_constant()]
}

fn thick(g: &Given) -> Vec<f64> {
    let body = HalfSpace {
        conductivity: g.get("conductivity"),
        capacity: capacity(g),
        start: g.get("start"),
        surface: g.get("surface"),
    };
    let time = g.get("time");
    vec![body.at(g.get("depth"), time), body.taken_up(time)]
}

const START: Input = value(
    "start",
    "Temperature at the start",
    Unit::Temperature,
    373.15,
    Proposed::Usual,
);

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "heat_wall",
        name: "Heat through a wall, tube or ball",
        written: "Q = (T1 - T0) / (R + 1 / (h A));  wall: R = t / (k A);  tube: R = ln(D / d) / (2 pi k L);  ball: R = (1 / d - 1 / D) / (2 pi k)",
        source: "J. H. Lienhard IV and V, A Heat Transfer Textbook, chapter 2",
        assumes: &[
            "Steady, and heat goes one way: straight through, or outwards",
            "The warm side has one temperature, the other side one film",
        ],
        inputs: &[
            choice("kind", "Kind", &["Flat wall", "Tube, warm inside", "Hollow ball, warm inside"]),
            value("thickness", "Thickness", Unit::Length, 10.0, Proposed::Shortest).only("kind", &[0]),
            value("area", "Area", Unit::Area, 10_000.0, Proposed::Usual).only("kind", &[0]),
            value("inner", "Inner diameter", Unit::Length, 20.0, Proposed::Bore).only("kind", &[1, 2]),
            value("outer", "Outer diameter", Unit::Length, 40.0, Proposed::Outside).only("kind", &[1, 2]),
            value("length", "Length", Unit::Length, 100.0, Proposed::Longest).only("kind", &[1]),
            CONDUCTIVITY,
            WARM,
            COOLED,
            AROUND,
        ],
        outputs: &[
            output("Temperature of the cooled side", Unit::Temperature, Against::LowestTemperature),
            output("Heat that goes through", Unit::Power, Against::Nothing),
        ],
        usual_difference: 1.0,
        compute: wall,
        broken: |g| {
            doubts(&[(
                g.get("warm") <= g.get("around"),
                "The warm side is the colder one: the study then has it as its lowest temperature",
            )])
        },
    },
    Formula {
        id: "heat_fin",
        name: "Cooled fin or pin",
        written: "m = sqrt(h P / (k A));  Q = sqrt(h P k A) dT (sinh mL + H cosh mL) / (cosh mL + H sinh mL), H = h / (m k)",
        source: "J. H. Lienhard IV and V, A Heat Transfer Textbook, chapter 4",
        assumes: &[
            "The fin is so thin that its temperature is even across it",
            "Its root has one temperature, all of the rest one film",
        ],
        inputs: &[
            choice("kind", "Kind", &["Flat fin", "Round pin"]),
            value("length", "Length from the root", Unit::Length, 50.0, Proposed::Longest),
            value("width", "Width", Unit::Length, 40.0, Proposed::Middle).only("kind", &[0]),
            value("thickness", "Thickness", Unit::Length, 3.0, Proposed::Shortest).only("kind", &[0]),
            value("diameter", "Diameter", Unit::Length, 6.0, Proposed::Outside).only("kind", &[1]),
            CONDUCTIVITY,
            WARM,
            COOLED,
            AROUND,
        ],
        outputs: &[
            output("Temperature of its tip", Unit::Temperature, Against::LowestTemperature),
            output("Heat out of the root", Unit::Power, Against::Nothing),
            output("Efficiency, %", Unit::Number, Against::Nothing),
        ],
        usual_difference: 1.0,
        compute: cooled_fin,
        broken: |g| {
            let thick = match g.choice("kind") {
                0 => g.get("thickness"),
                _ => g.get("diameter"),
            };
            let across = FILM * g.get("film") * thick / 2.0 / g.get("conductivity");
            doubts(&[(across > 0.1, "The fin is too thick or conducts too badly to be even across")])
        },
    },
    Formula {
        id: "heat_cools",
        name: "Plate, rod or ball that cools",
        written: "even: T = T0 + (T1 - T0) exp(-t / tau), tau = rho c V / (h A);  plate and ball also by the series over z tan z = Bi and 1 - z cot z = Bi",
        source: "H. S. Carslaw and J. C. Jaeger, Conduction of Heat in Solids, 1959, sections 3.11 and 9.4",
        assumes: &[
            "It is warm all through at the start, and one film acts all around",
            "A plate is wide and a rod long against its thickness",
        ],
        inputs: &[
            choice("kind", "Kind", &["Plate, cooled on both sides", "Rod", "Ball"]),
            value("thick", "Thickness or diameter", Unit::Length, 20.0, Proposed::Shortest),
            CONDUCTIVITY,
            DENSITY,
            HEAT_CAPACITY,
            START,
            COOLED,
            AROUND,
            SECONDS,
        ],
        outputs: &[
            output("Temperature in the middle", Unit::Temperature, Against::Nothing),
            output("Temperature at the surface", Unit::Temperature, Against::Nothing),
            output("If it were even all through", Unit::Temperature, Against::Nothing),
            output("Time constant, s", Unit::Number, Against::Nothing),
        ],
        usual_difference: 2.0,
        compute: cools,
        broken: |g| {
            doubts(&[(
                g.choice("kind") == 1 && lumped(g).biot() > 0.1,
                "The rod is too thick or conducts too badly to be even inside",
            )])
        },
    },
    Formula {
        id: "heat_half_space",
        name: "Thick body, sudden surface temperature",
        written: "T = T1 + (Ts - T1) erfc(x / (2 sqrt(a t)));  taken up: 2 (Ts - T1) sqrt(k rho c t / pi)",
        source: "H. S. Carslaw and J. C. Jaeger, Conduction of Heat in Solids, 1959, section 2.5",
        assumes: &[
            "The far side has not felt anything yet",
            "The surface takes its new temperature at once",
        ],
        inputs: &[
            value("depth", "Depth below the surface", Unit::Length, 5.0, Proposed::Usual).or_zero(),
            value("body", "Thickness of the body", Unit::Length, 100.0, Proposed::Shortest),
            CONDUCTIVITY,
            DENSITY,
            HEAT_CAPACITY,
            START,
            value("surface", "New temperature of the surface", Unit::Temperature, 293.15, Proposed::Usual),
            SECONDS,
        ],
        outputs: &[
            output("Temperature at the depth", Unit::Temperature, Against::Nothing),
            output("Heat taken up, mJ/mm2", Unit::Number, Against::Nothing),
        ],
        usual_difference: 2.0,
        compute: thick,
        broken: |g| {
            let felt = 4.0 * (g.get("conductivity") / capacity(g) * g.get("time")).sqrt();
            doubts(&[(felt > g.get("body"), "By this time the far side feels it")])
        },
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// First terms and roots of the table of Carslaw and Jaeger: a plate of
    /// Bi = 1 has z = 0.8603 and starts with 1.1191; a ball of Bi = 1 has
    /// z = π/2 and 1.2732.
    #[test]
    fn the_series_has_its_known_first_terms() {
        for (is_ball, root, size) in [(false, 0.8603, 1.1191), (true, 0.5 * PI, 1.2732)] {
            let [middle, _] = series(is_ball, 1.0, 1.0);
            let first = size * f64::exp(-root * root);
            assert!((middle / first - 1.0).abs() < 1e-3, "{middle} {first}");
            // Nothing has cooled yet.
            let [middle, _] = series(is_ball, 1.0, 1e-3);
            assert!((middle - 1.0).abs() < 1e-3, "{middle}");
        }
    }

    /// Thin or well conducting: the series is the law of the even body.
    #[test]
    fn a_small_body_is_even() {
        for (is_ball, depth) in [(false, 1.0), (true, 3.0)] {
            let (biot, time) = (1e-3, 400.0);
            let [middle, surface] = series(is_ball, biot, time);
            let even = (-depth * biot * time).exp();
            assert!((middle / even - 1.0).abs() < 1e-3, "{middle} {even}");
            assert!((surface / even - 1.0).abs() < 1e-3);
        }
    }
}
