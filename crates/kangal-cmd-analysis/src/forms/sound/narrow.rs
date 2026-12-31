// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the air rubs: what the settings of narrow passages, wool and sheets
//! with holes say (docs/design/sound.md, "Narrow passages").

use super::ZERO;
use crate::analysis::{FormValues, Settings, Weight};
use kangal_analysis::AnalysisError;
use kangal_sound::filling::{Filling, Inside, Perforated, Wool};
use kangal_sound::gas::{Gas, Section};
use kangal_sound::Wall;

/// mm in m.
const METRE: f64 = 1e-3;

pub(super) const TEXT: &[(&str, &str, &str)] = &[
    ("f_ana_sound_filled", "The space is", ""),
    ("ana_sound_free", "open: the air swings freely", ""),
    ("ana_sound_tubes", "narrow round tubes everywhere", ""),
    ("ana_sound_slits", "narrow slits everywhere", ""),
    ("ana_sound_wool", "filled with wool or open foam", ""),
    ("f_ana_sound_bore", "Diameter of a tube", ""),
    ("f_ana_sound_slit", "Width of a slit", ""),
    ("f_ana_wool_open", "Part of it that is air", ""),
    (
        "f_ana_wool_winding",
        "Winding of the ways through it (1: straight)",
        "",
    ),
    (
        "f_ana_wool_rubbing",
        "Length that counts for the rubbing",
        "",
    ),
    (
        "f_ana_wool_warming",
        "Length that counts for the warmth",
        "",
    ),
    (
        "ana_room_by_sheet",
        "a sheet with small holes, air and a hard wall",
        "",
    ),
    ("ana_room_by_wool", "wool or open foam by five numbers", ""),
    ("f_ana_room_hole", "Diameter of a hole", ""),
    ("f_ana_room_sheet", "Thickness of the sheet", ""),
    ("f_ana_room_open_part", "Part of the sheet that is open", ""),
    ("f_ana_room_behind", "Air behind the sheet", ""),
    (
        "f_ana_room_rims",
        "Rubbing at the rims (1: rounded, 4: sharp)",
        "",
    ),
];

/// The air of a study; what else a space may hold has no such laws here.
pub(super) fn gas(s: &Settings) -> Result<Gas, AnalysisError> {
    if s.chosen("medium") != "air" {
        let why = "how the medium rubs in small holes and in wool is known for air only: let the \
                   sound run through air, or give the wall by its impedance";
        return Err(AnalysisError::Condition(why.into()));
    }
    Ok(Gas::air(
        s.get("air_temperature") - ZERO,
        1e6 * s.get("air_pressure"),
    ))
}

fn wool(s: &Settings) -> Inside {
    Inside::Wool(Wool {
        resistivity: s.get("wool_resistivity"),
        open: s.get("wool_open"),
        winding: s.get("wool_winding"),
        rubbing: METRE * s.get("wool_rubbing"),
        warming: METRE * s.get("wool_warming"),
    })
}

/// What fills the whole space of a Room Sound study.
pub(super) fn filling(s: &Settings) -> Result<Option<Filling>, AnalysisError> {
    if s.chosen("medium") != "air" {
        return Ok(None);
    }
    let inside = match s.chosen("filled") {
        "tubes" => Inside::Passage(Section::Round {
            radius: 0.5 * METRE * s.get("bore"),
        }),
        "slits" => Inside::Passage(Section::Slit {
            width: METRE * s.get("slit"),
        }),
        "wool" => wool(s),
        _ => return Ok(None),
    };
    let gas = gas(s)?;
    Ok(Some(Filling { gas, inside }))
}

/// A Sound Absorber with the settings `s` in the air of a study.
pub(super) fn sheet(s: &Settings, gas: Gas) -> Wall {
    Wall::Perforated(Perforated {
        gas,
        hole: METRE * s.get("hole"),
        sheet: METRE * s.get("sheet"),
        open: s.get("open"),
        depth: METRE * s.get("behind"),
        ends: s.get("rims"),
    })
}

pub(super) fn wool_on_wall(s: &Settings, gas: Gas) -> Wall {
    Wall::Wool {
        filling: Filling {
            gas,
            inside: wool(s),
        },
        depth: METRE * s.get("thickness"),
    }
}

/// Says how the sound runs in `filling`, from `low` to `high`, Hz.
pub(super) fn say(out: FormValues, filling: &Filling, [low, high]: [f64; 2]) -> FormValues {
    let of = |f: f64| {
        let (speed, loss) = filling.runs(f);
        format!("{speed:.0} m/s and {loss:.3} dB lost in a metre at {f:.0} Hz")
    };
    let text = format!(
        "The air rubs everywhere in the space: the sound runs with {}, {}.",
        of(low),
        of(high)
    );
    let mut out = out.say(Weight::Note, text);
    let half = match filling.inside {
        Inside::Passage(Section::Round { radius }) => radius,
        Inside::Passage(Section::Slit { width }) => 0.5 * width,
        Inside::Wool(_) => return out,
    };
    // Wider than ten layers the walls hardly count.
    if half > 10.0 * filling.gas.layer(low) {
        let text = "The passages are so wide that their walls hardly count: the study could be \
                    left without them.";
        out = out.say(Weight::Note, text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, ROOM_ABSORBER, ROOM_SOUND};

    #[test]
    fn settings_become_passages_wool_and_sheets() {
        let usual = Filled::usual(&ROOM_SOUND);
        assert_eq!(filling(&usual.settings).unwrap(), None);
        let of = |n: f64| usual.with("filled", n).unwrap().settings;
        let tubes = filling(&of(1.0)).unwrap().unwrap();
        assert_eq!(
            tubes.inside,
            Inside::Passage(Section::Round { radius: 0.5e-3 })
        );
        let (speed, _) = tubes.runs(1000.0);
        assert!((speed - 311.5).abs() < 1.0, "{speed}");
        let Some(Inside::Wool(own)) = filling(&of(3.0)).unwrap().map(|f| f.inside) else {
            panic!("no wool")
        };
        assert!((own.rubbing - 1e-4).abs() < 1e-18);
        let water = usual.with("medium", 1.0).unwrap().settings;
        assert_eq!(filling(&water).unwrap(), None);
        assert!(gas(&water).is_err());
        let wall = Settings::usual(ROOM_ABSORBER.settings);
        let Wall::Perforated(p) = sheet(&wall, tubes.gas) else {
            panic!("no sheet")
        };
        assert!((p.depth - 0.05).abs() < 1e-15 && (p.open - 0.01).abs() < 1e-15);
    }
}
