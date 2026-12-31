// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bent sheet: a bracket that is bent open at its inner bend, and what the
//! bending did to the sheet.

use crate::{doubts, output, value, Against, Formula, Given, Input, Proposed, Unit, YOUNG};
use kangal_base::workshop::bent;

const RADIUS: Input = value(
    "radius",
    "Inside bend radius",
    Unit::Length,
    3.0,
    Proposed::Usual,
);
const THICK: Input = value("thick", "Thickness", Unit::Length, 3.0, Proposed::Shortest);
const FACTOR: Input = value(
    "k",
    "K factor of the bend",
    Unit::Number,
    0.42,
    Proposed::Usual,
);
const YIELD: Input = value(
    "yield",
    "Yield strength",
    Unit::Stress,
    235.0,
    Proposed::Yield,
);

fn bracket(g: &Given) -> Vec<f64> {
    let (arm, holes) = (g.get("arm"), g.get("holes"));
    // What lies further from the screws does not help.
    let width = g.get("width").min(holes + 2.0 * arm);
    let wall = bent::wall(g.get("radius"), g.get("thick"), g.get("k"));
    let stress = 6.0 * g.get("force") * arm / (width * wall * wall);
    vec![width, wall, stress, g.get("yield") / stress]
}

fn bend(g: &Given) -> Vec<f64> {
    let (radius, thick, k) = (g.get("radius"), g.get("thick"), g.get("k"));
    let skin = bent::stretch(radius, thick, k, thick);
    let left = bent::springback(radius, thick, g.get("yield"), g.get("young"));
    let Some(ratio) = left.filter(|r| *r > 0.0) else {
        return Vec::new();
    };
    let after = radius / ratio;
    let turned = g.get("angle") * (radius + 0.5 * thick) / (after + 0.5 * thick);
    vec![
        100.0 * skin,
        bent::equal_strain(skin),
        bent::wall(radius, thick, k),
        after,
        turned,
    ]
}

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "bracket",
        name: "Bracket of bent sheet, at its inner bend",
        written: "stress = 6 F arm / (b t1^2);  t1: the wall in the bend, sqrt(R^2 + 2 t (R + K t)) - R;  b: its width, at most the distance of the holes and 2 arm",
        source: "Beam theory; the wall in the bend and the width that carries worked out here",
        assumes: &[
            "The leg on the ground is held right beside the bend",
            "The bend is taken as straight: the higher stress inside a tight curve is not in it",
            "Before a mesh: no check by a code",
        ],
        inputs: &[
            value("force", "Force on the bracket", Unit::Force, 200.0, Proposed::Force),
            value("arm", "From the bend to the force", Unit::Length, 40.0, Proposed::Usual),
            value("width", "Width of the bracket", Unit::Length, 60.0, Proposed::Middle),
            value("holes", "Distance of the outer holes", Unit::Length, 40.0, Proposed::Usual).or_zero(),
            THICK,
            RADIUS,
            FACTOR,
            YIELD,
        ],
        outputs: &[
            output("Width that carries", Unit::Length, Against::Nothing),
            output("Wall in the bend", Unit::Length, Against::Nothing),
            output("Stress in the bend", Unit::Stress, Against::VonMises),
            output("Safety factor", Unit::Number, Against::Nothing),
        ],
        usual_difference: 25.0,
        compute: bracket,
        broken: |g| {
            doubts(&[
                (g.get("k") > 0.5, "A K factor above 0.5 is no bend of one sheet"),
                (
                    g.get("radius") < 2.0 * g.get("thick"),
                    "The bend is tight: inside it the stress is higher than this",
                ),
            ])
        },
    },
    Formula {
        id: "sheet_bend",
        name: "Bend of a sheet: skin, wall and springback",
        written: "stretch outside = (1 - K) t / (R + K t);  equal strain = 2 / sqrt(3) ln(1 + e);  springback: R / R' = 4 x^3 - 3 x + 1,  x = R Y / (E t)",
        source: "ME317 lecture 7, Sheet Metal Forming, Rose-Hulman Institute of Technology; springback and wall worked out here",
        assumes: &[
            "Wide sheet: its width stays; a narrow strip and its edges crack earlier",
            "Springback: pure bending of a metal that does not harden: a first guess",
        ],
        inputs: &[
            RADIUS,
            THICK,
            FACTOR,
            value("angle", "Angle turned in the press", Unit::Angle, std::f64::consts::FRAC_PI_2, Proposed::Usual),
            YIELD,
            YOUNG,
        ],
        outputs: &[
            output("Stretch of the outer skin, %", Unit::Number, Against::Nothing),
            output("Equal plastic strain there", Unit::Number, Against::Nothing),
            output("Wall in the bend", Unit::Length, Against::Nothing),
            output("Inside radius when let go", Unit::Length, Against::Nothing),
            output("Angle that is left", Unit::Angle, Against::Nothing),
        ],
        usual_difference: 20.0,
        compute: bend,
        broken: |g| {
            doubts(&[
                (g.get("k") > 0.5, "A K factor above 0.5 is no bend of one sheet"),
            ])
        },
    },
];

#[cfg(test)]
mod tests {
    use crate::tests::{near, solved};

    #[test]
    fn a_bend_and_a_bracket_worked_out_by_hand() {
        let bend = [
            ("radius", 20.0),
            ("thick", 2.0),
            ("k", 0.5),
            ("yield", 250.0),
        ];
        let out = solved("sheet_bend", &bend);
        near(out[0], 100.0 / 21.0, 1e-9);
        near(out[2], 2.0, 1e-9);
        near(out[3], 20.0 / 0.964_29, 1e-4);
        // The middle fibre keeps its length: 21 x 90 degrees over the new radius.
        near(
            out[4],
            std::f64::consts::FRAC_PI_2 * 21.0 / (20.0 / 0.964_29 + 1.0),
            1e-4,
        );

        let own = [("k", 0.5), ("width", 100.0), ("holes", 10.0)];
        let out = solved("bracket", &own);
        near(out[0], 90.0, 1e-9);
        near(out[2], 6.0 * 200.0 * 40.0 / (90.0 * 9.0), 1e-9);
    }
}
