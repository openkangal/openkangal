// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bright sheet between two wide plates: it hides them from each other and
//! finds its own temperature.

use crate::assembly::on;
use crate::geometry::{rectangle, Part};
use crate::heat::{celsius, mean_at, run_of, HeatCase};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::heat::{FaceAction, HeatEnclosure, HeatMaterial, Mirror, ZERO_CELSIUS};

const WIDE: f64 = 20.0;
/// Where the plates and the sheet begin and end.
const HEIGHTS: [[f64; 2]; 3] = [[0.0, 2.0], [7.0, 8.0], [13.0, 15.0]];
const PLATE: f64 = 0.8;
const SHEET: f64 = 0.1;
const HOT: f64 = 900.0;
const COLD: f64 = 100.0;
/// mW/(mm² K⁴)
const SIGMA: f64 = 5.670_374_419e-11;

/// The heat (mW) and the temperature of the sheet, °C. Equal gaps, so the
/// fourth power of its temperature is the mean of the others.
fn by_hand() -> [f64; 2] {
    let [a, b] = [HOT, COLD].map(|t| (t + ZERO_CELSIUS).powi(4));
    let hinder = 2.0 * (1.0 / PLATE + 1.0 / SHEET - 1.0);
    let sheet = (0.5 * (a + b)).powf(0.25) - ZERO_CELSIUS;
    [WIDE * WIDE * SIGMA * (a - b) / hinder, sheet]
}

pub fn problem() -> Problem {
    let [heat, sheet] = by_hand();
    Problem {
        id: "shield-between-plates",
        title: "Shield between wide plates",
        physics: Physics::Thermal,
        about: "A hot and a cold plate with a loose bright sheet between them, all without end to the sides; nothing but radiation joins them.",
        source: Source::ClosedForm("exchange of grey plates in a row"),
        inputs: vec![
            Input::new("emissivity of the plates", PLATE, ""),
            Input::new("emissivity of the sheet", SHEET, ""),
            Input::new("temperature of the hot plate", HOT, "°C"),
            Input::new("temperature of the cold plate", COLD, "°C"),
        ],
        checks: vec![
            Check::exact("heat on 400 mm²", "W", 1e-3 * heat, 0.005),
            Check::exact("temperature of the sheet", "°C", sheet, 0.002),
        ],
        status: Status::Solved(Method {
            sizes: &[8.0, 5.0, 3.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let square = rectangle(WIDE, WIDE);
    let parts: Vec<Part> = (HEIGHTS.iter())
        .map(|[a, b]| Part::slab(&square, *a, *b))
        .collect::<Result<_, _>>()?;
    let mut c = HeatCase::default();
    for p in &parts {
        c.body(p, HeatMaterial::new(200.0), size)?;
    }
    c.act(0, &[parts[0].end()?], FaceAction::Temperature(celsius(HOT)));
    c.act(
        2,
        &[parts[2].start()?],
        FaceAction::Temperature(celsius(COLD)),
    );
    let mirror = |point, normal| Mirror { point, normal };
    c.structure.enclosures.push(HeatEnclosure {
        name: "Gaps".into(),
        faces: vec![
            (
                vec![on(0, parts[0].end()?), on(2, parts[2].start()?)],
                PLATE.into(),
            ),
            (
                vec![on(1, parts[1].start()?), on(1, parts[1].end()?)],
                SHEET.into(),
            ),
        ],
        surroundings: None,
        mirrors: vec![
            mirror([0.0; 3], [1.0, 0.0, 0.0]),
            mirror([WIDE, 0.0, 0.0], [-1.0, 0.0, 0.0]),
            mirror([0.0; 3], [0.0, 1.0, 0.0]),
            mirror([0.0, WIDE, 0.0], [0.0, -1.0, 0.0]),
        ],
    });
    let r = c.steady()?;
    let sheet = mean_at(&r.nodes, &r.temperature, "the sheet", |p| {
        (HEIGHTS[1][0]..=HEIGHTS[1][1]).contains(&p.z)
    })?;
    Ok(run_of(
        r.elements,
        &r.nodes,
        vec![1e-3 * r.flows.conditions[0], sheet],
    ))
}
