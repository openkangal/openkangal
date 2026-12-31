// SPDX-License-Identifier: AGPL-3.0-or-later
//! The force of a cut, how far a thin wall and a long tool give way under it,
//! and the vice that holds against it.

use crate::{
    choice, doubts, output, value, Against, Formula, Given, Proposed, Unit, POISSON, YOUNG,
};
use kangal_base::workshop::cutting::{self, CUTS, STRIP, STRIP_AT_END};

/// The names of [`CUTS`], and one more.
const METALS: &[&str] = &[
    CUTS[0].name,
    CUTS[1].name,
    CUTS[2].name,
    CUTS[3].name,
    CUTS[4].name,
    CUTS[5].name,
    CUTS[6].name,
    "Another one, by its number",
];

fn cut(g: &Given) -> Vec<f64> {
    let (number, exponent) = match CUTS.get(g.choice("metal")) {
        Some(c) => (c.number, c.exponent),
        None => (g.get("number"), cutting::USUAL_EXPONENT),
    };
    let force = g.get("worn") * cutting::force(number, exponent, g.get("deep"), g.get("chip"));
    let across = g.get("share") * force;
    let strip = match g.choice("place") {
        0 => STRIP,
        _ => STRIP_AT_END,
    };
    let height = g.get("height");
    let elastic = [g.get("young"), g.get("poisson")];
    let wall = cutting::wall_gives(across, height, g.get("thick"), elastic, strip * height);
    let core = cutting::CORE * g.get("tool");
    let tool = cutting::tool_gives(across, g.get("out"), core, g.get("tool_young"));
    vec![force, wall, tool, wall + tool]
}

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "cut",
        name: "Thin wall and long tool under a cut",
        written: "F = kc1 h^(1 - mc) b;  wall held at its foot: w = F H^3 / (3 D s),  D = E t^3 / (12 (1 - nu^2)), s = 2 H far from its ends, H at one;  tool: w = 64 F L^3 / (3 pi E (0.8 d)^4)",
        source: "Kienzle's formula with the table of en.wikipedia.org/wiki/Cutting_force_(machining); the strip from a Fourier sum along an endless plate, worked out here",
        assumes: &[
            "The cutting numbers are averages, 30 percent to either side; alloys of aluminium in use take more than the pure one",
            "The wall is held at its foot only, the tool in a stiff holder",
            "Nothing shakes: chatter comes earlier in a slack wall",
        ],
        inputs: &[
            choice("metal", "Metal that is cut", METALS),
            value("number", "Its cutting number kc1", Unit::Stress, 800.0, Proposed::Usual).only("metal", &[7]),
            value("deep", "Width of the chip", Unit::Length, 5.0, Proposed::Usual),
            value("chip", "Thickness of the chip", Unit::Length, 0.05, Proposed::Usual),
            value("worn", "More with a worn edge, times", Unit::Number, 1.3, Proposed::Usual),
            value("share", "Of it across the wall, times", Unit::Number, 0.5, Proposed::Usual),
            value("height", "Height of the wall", Unit::Length, 30.0, Proposed::Usual),
            value("thick", "Thickness of the wall", Unit::Length, 2.0, Proposed::Shortest),
            choice("place", "The cut is", &["Far from the ends of the wall", "At an end of it"]),
            YOUNG,
            POISSON,
            value("tool", "Diameter of the tool", Unit::Length, 10.0, Proposed::Usual),
            value("out", "It stands out by", Unit::Length, 40.0, Proposed::Usual),
            value("tool_young", "Young's modulus of the tool", Unit::Stress, 600_000.0, Proposed::Usual),
        ],
        outputs: &[
            output("Force of the cut", Unit::Force, Against::Nothing),
            output("The wall gives way by", Unit::Length, Against::Nothing),
            output("The tool gives way by", Unit::Length, Against::Nothing),
            output("Both together", Unit::Length, Against::Nothing),
        ],
        usual_difference: 40.0,
        compute: cut,
        broken: |g| {
            doubts(&[(
                g.get("height") < 5.0 * g.get("thick"),
                "The wall is thick for its height: it gives way by shear as well",
            )])
        },
    },
    Formula {
        id: "vice",
        name: "Force of a vice against a cut",
        written: "N = doubt F / (2 mu),  both jaws rubbing",
        source: "Friction, worked out here",
        assumes: &[
            "The cut pushes along the jaws",
            "Friction and doubt are yours: no source is given for the usual ones",
        ],
        inputs: &[
            value("force", "Force along the jaws", Unit::Force, 800.0, Proposed::Usual),
            value("friction", "Friction of the jaws", Unit::Number, 0.2, Proposed::Usual),
            value("doubt", "Held so many times over", Unit::Number, 2.0, Proposed::Usual),
        ],
        outputs: &[output("The vice presses with", Unit::Force, Against::Nothing)],
        usual_difference: 50.0,
        compute: |g| vec![cutting::vice(g.get("force"), g.get("friction"), g.get("doubt"))],
        broken: |_| Vec::new(),
    },
];

#[cfg(test)]
mod tests {
    use crate::tests::{near, solved};

    #[test]
    fn a_wall_of_aluminium_and_a_tool() {
        let own = [
            ("metal", 5.0),
            ("worn", 1.0),
            ("young", 70_000.0),
            ("out", 60.0),
        ];
        let out = solved("cut", &own);
        near(out[0], 185.04, 1e-4);
        near(out[1], 0.270, 0.01);
        let tool = 0.024_45 * 0.5 * out[0] / 100.0 / 0.8_f64.powi(4);
        near(out[2], tool, 1e-3);
        near(out[3], out[1] + out[2], 1e-12);
        near(solved("vice", &[])[0], 4000.0, 1e-12);
    }
}
