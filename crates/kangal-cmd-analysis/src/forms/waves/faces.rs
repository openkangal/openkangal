// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wave Wall and Wave Material: what the settings make of faces and of
//! bodies.

use super::{GIGA, PER_METRE};
use crate::analysis::Settings;
use kangal_analysis::waves::{
    water, Coat, Conducts, Medium, Metal, Roughness, Sheet, Spread, WallKind,
};
use kangal_analysis::AnalysisError;

/// H in a mH, and F in a pF.
const MILLI: f64 = 1e-3;
const PICO: f64 = 1e-12;
/// Hz: the laws hold up to here.
const WATER_TO: f64 = 1e11;
const BOARD_TO: f64 = 5e11;

fn refuse<T>(why: String) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(why))
}

fn there(v: f64, by: f64) -> Option<f64> {
    (v > 0.0).then_some(v * by)
}

/// What the faces do, and for parts of a circuit how long their way is.
pub(super) fn wall(s: &Settings) -> Result<(WallKind, Option<f64>), AnalysisError> {
    let conducts = |resistivity: &str, permeability: &str| Conducts {
        resistivity: PER_METRE * s.get(resistivity),
        permeability: s.get(permeability),
    };
    let kind = match s.chosen("kind") {
        "along" => WallKind::Mirror,
        "open" => WallKind::Absorbing,
        "metal" => WallKind::Metal(Metal::Lossy {
            of: conducts("resistivity", "permeability"),
            roughness: match s.chosen("rough") {
                "height" => Roughness::Height(s.get("height")),
                "balls" => Roughness::Balls {
                    radius: s.get("ball"),
                    share: s.get("balls"),
                },
                _ => Roughness::Times(s.get("roughness")),
            },
            coat: there(s.get("coat"), 1.0).map(|thickness| Coat {
                of: conducts("coat_resistivity", "coat_permeability"),
                thickness,
            }),
        }),
        "sheet" => WallKind::Sheet(Sheet::Resisting(s.get("square"))),
        "foil" => WallKind::Sheet(Sheet::Foil {
            metal: conducts("resistivity", "permeability"),
            thickness: s.get("thickness"),
        }),
        "parts" => {
            let resistance = there(s.get("part_resistance"), 1.0);
            let inductance = there(s.get("part_inductance"), MILLI);
            let capacitance = there(s.get("part_capacitance"), PICO);
            if [resistance, inductance, capacitance] == [None; 3] {
                return refuse(
                    "a Wave Wall that is a part of a circuit needs a resistance, an inductance or \
                     a capacitance"
                        .into(),
                );
            }
            let parts = Sheet::Parts {
                resistance,
                inductance,
                capacitance,
                in_a_row: s.chosen("joined") == "row",
                length: 1.0,
            };
            return Ok((WallKind::Sheet(parts), Some(s.get("length"))));
        }
        _ => WallKind::Metal(Metal::Perfect),
    };
    Ok((kind, None))
}

/// `own` as the settings say it is. `highest`: Hz.
pub(super) fn material(
    name: &str,
    s: &Settings,
    own: Medium,
    kelvin: f64,
    highest: f64,
) -> Result<Medium, AnalysisError> {
    let mut out = own;
    let given = |id: &str, to: &mut f64| {
        if s.get(id) > 0.0 {
            *to = s.get(id);
        }
    };
    match s.chosen("law") {
        "water" => {
            let celsius = kelvin - 273.15;
            let Some((steady, law)) = water(celsius) else {
                return refuse(format!(
                    "{name} is water at {celsius:.0} \u{b0}C: its law holds from -4 to 40 \u{b0}C"
                ));
            };
            if highest > WATER_TO {
                return refuse(format!("{name} is water: its law holds up to 100 GHz"));
            }
            (out.permittivity, out.loss_tangent, out.spread) = (steady, 0.0, Some(law));
            return Ok(out);
        }
        "relaxing" => {
            let (steady, end) = (s.get("steady"), s.get("end"));
            if end > steady {
                return refuse(format!(
                    "{name}: its permittivity far above the frequency it turns at cannot be larger \
                     than that of a steady field"
                ));
            }
            out.permittivity = steady;
            out.loss_tangent = 0.0;
            out.spread = Some(Spread::Relaxing {
                end,
                at: GIGA * s.get("turning"),
            });
        }
        law => {
            given("permittivity", &mut out.permittivity);
            given("loss", &mut out.loss_tangent);
            if law == "board" {
                if highest > BOARD_TO {
                    return refuse(format!(
                        "{name}: the law of an even loss is used up to 500 GHz"
                    ));
                }
                if out.loss_tangent <= 0.0 {
                    return refuse(format!(
                        "{name} loses nothing, so its permittivity does not follow the frequency: \
                         type a loss tangent, or take values that stay the same"
                    ));
                }
                out.spread = Some(Spread::Even {
                    at: GIGA * s.get("at"),
                });
            }
        }
    }
    let along = |id: &str| match s.get(id) {
        v if v > 0.0 => v / out.permittivity,
        _ => 1.0,
    };
    out.along = [1.0, along("permittivity_y"), along("permittivity_z")];
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, WAVE_MATERIAL, WAVE_WALL};

    #[test]
    fn a_wall_reaches_the_engine_in_its_units() {
        let usual = Filled::usual(&WAVE_WALL);
        let of = |kind: f64| usual.with("kind", kind).unwrap();
        assert_eq!(
            wall(&usual.settings).unwrap().0,
            WallKind::Metal(Metal::Perfect)
        );
        let copper = wall(&of(1.0).settings).unwrap().0;
        let WallKind::Metal(Metal::Lossy {
            of: metal,
            coat,
            roughness,
        }) = copper
        else {
            panic!("no metal");
        };
        assert!((metal.resistivity - 1.72e-5).abs() < 1e-18 && coat.is_none());
        assert_eq!(roughness, Roughness::Times(1.0));
        let plated = of(1.0).with("coat", 0.005).unwrap().with("rough", 1.0);
        let WallKind::Metal(Metal::Lossy {
            coat, roughness, ..
        }) = wall(&plated.unwrap().settings).unwrap().0
        else {
            panic!("no metal");
        };
        assert_eq!(coat.unwrap().thickness, 0.005);
        assert_eq!(roughness, Roughness::Height(1e-3));
        // 50 ohm beside 2 pF, 3 mm long; without any of them it is nothing.
        let parts = of(6.0).with("part_capacitance", 2.0).unwrap();
        let parts = parts.with("length", 3.0).unwrap();
        let (kind, apart) = wall(&parts.settings).unwrap();
        assert_eq!(apart, Some(3.0));
        let WallKind::Sheet(Sheet::Parts {
            capacitance,
            inductance,
            ..
        }) = kind
        else {
            panic!("no parts");
        };
        assert!((capacitance.unwrap() - 2e-12).abs() < 1e-24 && inductance.is_none());
        let empty = of(6.0).with("part_resistance", 0.0).unwrap();
        assert!(wall(&empty.settings).is_err());
    }

    #[test]
    fn a_material_keeps_what_is_not_said() {
        let own = Medium::insulator(4.3, 0.02);
        let usual = Filled::usual(&WAVE_MATERIAL);
        let of = |s: &Settings, kelvin| material("Board", s, own, kelvin, 1e10);
        assert_eq!(of(&usual.settings, 293.15).unwrap(), own);
        let turned = usual.with("permittivity_z", 8.6).unwrap();
        let found = of(&turned.settings, 293.15).unwrap();
        assert!((found.along[2] - 2.0).abs() < 1e-12 && found.along[1] == 1.0);
        let board = usual.with("law", 1.0).unwrap();
        assert!(of(&board.settings, 293.15).unwrap().spread.is_some());
        let dry = material("Air", &board.settings, Medium::EMPTY, 293.15, 1e10);
        assert!(dry.is_err());
        let water = usual.with("law", 3.0).unwrap();
        let found = of(&water.settings, 298.15).unwrap();
        assert!((found.permittivity - 78.301).abs() < 1e-3);
        assert!(of(&water.settings, 350.0).is_err());
        assert!(material("Sea", &water.settings, own, 298.15, 2e11).is_err());
    }
}
