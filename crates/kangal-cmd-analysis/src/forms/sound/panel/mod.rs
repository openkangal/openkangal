// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sound Through a Panel study (docs/design/sound.md, "Through a panel"): the
//! formulas of `kangal_sound::panel` in bands. The part itself does not count.

mod window;

pub(in crate::forms) use window::WINDOW;

use super::{asked, medium};
use crate::analysis::{FormCell, FormValues, Settings, Study, Values, Weight, SOUND_THROUGH};
use crate::analysis_fields::Fields;
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use kangal_analysis::sound::sound_error;
use kangal_analysis::Watch;
use kangal_sound::levels::{thirds, Band};
use kangal_sound::panel::{against_each_other, loss, rated, two_pass, Comes, Panel};
use kangal_sound::{Medium, SoundError};

struct ThroughEngine;

/// The bands that are shown, and the first one of the rated index, Hz.
const SHOWN: [f64; 2] = [50.0, 10_000.0];
const RATED_FROM: f64 = 100.0;
/// Frequencies in a band whose energies are averaged.
const IN_BAND: usize = 9;
/// kg/m³ in t/mm³.
const DENSE: f64 = 1e-12;
/// Up to this angle from the normal sound comes in a real room.
const MOST: f64 = 78.0;

/// What is asked about.
struct Wall {
    first: Panel,
    second: Option<(Panel, f64)>,
    comes: Comes,
    medium: Medium,
}

impl Wall {
    fn of(s: &Settings) -> Wall {
        let stiff = !s.is_on("limp");
        let plate = |thickness: &str, density: &str| {
            let (young, loss) = match stiff {
                true => (s.get("young"), s.get("loss")),
                false => (0.0, 0.0),
            };
            let density = DENSE * s.get(density);
            Panel::plate(s.get(thickness), density, young, s.get("poisson"), loss)
        };
        let second = s.is_on("double");
        let second = second.then(|| (plate("second_thickness", "second_density"), s.get("gap")));
        Wall {
            first: plate("thickness", "panel_density"),
            comes: match s.chosen("comes") {
                _ if second.is_some() => Comes::Under(0.0),
                "square" => Comes::Under(0.0),
                "slanted" => Comes::Under(s.get("angle")),
                "most_sides" => Comes::FromAll(MOST.to_radians()),
                _ => Comes::FromAll(std::f64::consts::FRAC_PI_2),
            },
            second,
            medium: medium(s),
        }
    }

    /// The part of the energy that gets through.
    fn passes(&self, frequency: f64) -> Result<f64, SoundError> {
        match &self.second {
            Some((second, gap)) => two_pass([&self.first, second], *gap, &self.medium, frequency),
            None => self.first.passes(&self.medium, frequency, self.comes),
        }
    }

    /// What a band as a whole loses, dB.
    fn in_band(&self, b: &Band) -> Result<f64, SoundError> {
        let step = (b.high / b.low).powf(1.0 / IN_BAND as f64);
        let at = |i: usize| self.passes(b.low * step.powf(i as f64 + 0.5));
        let sum: f64 = (0..IN_BAND).map(at).sum::<Result<f64, _>>()?;
        Ok(loss(sum / IN_BAND as f64))
    }
}

fn values(s: &Settings) -> Result<FormValues, SoundError> {
    let wall = Wall::of(s);
    let bands = thirds(SHOWN[0], SHOWN[1]);
    let losses: Vec<f64> = (bands.iter())
        .map(|b| wall.in_band(b))
        .collect::<Result<_, _>>()?;
    let mut out = FormValues::of(&SOUND_THROUGH);
    let first = bands.iter().position(|b| b.middle > 0.95 * RATED_FROM);
    let own = first.and_then(|n| losses.get(n..n + 16));
    if let Some(own) = own.and_then(|own| <&[f64; 16]>::try_from(own).ok()) {
        out = out.number("rated", rated(own));
    }
    let all = bands.iter().zip(&losses);
    let row = |(b, l): (&Band, &f64)| vec![FormCell::from(b.middle), FormCell::from(*l)];
    let line = all.clone().map(|(b, l)| [b.middle, *l]).collect();
    out = out
        .table("bands", all.map(row).collect())
        .chart("bands", vec![("sound kept back".to_owned(), line)]);
    let critical = wall.first.critical(&wall.medium);
    let text = match &wall.second {
        Some((second, gap)) => {
            let rings = against_each_other([&wall.first, second], *gap, &wall.medium);
            out = out.number("rings", rings);
            format!(
                "For sound that meets both panels squarely. At {rings:.0} Hz they swing against \
                 each other on what is between them and keep next to nothing back; well above, \
                 they keep back more than one panel of the same mass. Frames that join them, and \
                 sound that comes slanted, make it less."
            )
        }
        None => "For an endless flat panel: a real one, held at its rims, differs at its first \
                 few resonances, and gaps beside it let more through than the panel."
            .to_owned(),
    };
    if let Some(at) = critical {
        out = out.number("critical", at);
        if wall.second.is_none() && !matches!(wall.comes, Comes::Under(a) if a == 0.0) {
            let text = format!(
                "From {at:.0} Hz on waves in the panel run along with the sound in the medium: \
                 there it lets much more through, held back only by its loss."
            );
            out = out.say(Weight::Note, text);
        }
    }
    Ok(out.say(Weight::Note, text))
}

impl OnBodies for ThroughEngine {
    fn stages(&self, _study: &Study) -> usize {
        1
    }

    fn compute(&self, job: &Job, _bodies: &[BodyOf], _watch: &mut Watch) -> Outcome {
        let s = asked(job.study, &SOUND_THROUGH)?;
        Ok(Computed {
            values: Values::Form(values(&s).map_err(sound_error)?),
            fields: Fields::default(),
            elements: 0,
            meshes: Vec::new(),
            parts: Parts::default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn a_steel_sheet_and_two_of_them() {
        let usual = Filled::usual(&SOUND_THROUGH);
        let one = values(&usual.settings).unwrap();
        assert!(one.fits(&SOUND_THROUGH), "{one:?}");
        // 12 kHz for a millimetre of steel in air.
        let critical = one.numbers["critical"][0];
        assert!((critical - 11_977.0).abs() < 10.0, "{critical}");
        assert!(!one.numbers.contains_key("rings"));
        let at_500 = |v: &FormValues| {
            let own = &v.charts["bands"][0].1;
            own.iter().find(|p| (p[0] - 501.187).abs() < 0.1).unwrap()[1]
        };
        // 24.37 dB at 500 Hz by its mass alone.
        let kept = at_500(&one);
        assert!((kept - 24.4).abs() < 0.3, "{kept}");
        let two = values(&usual.with("double", 1.0).unwrap().settings).unwrap();
        assert!(two.fits(&SOUND_THROUGH), "{two:?}");
        assert!((two.numbers["rings"][0] - 95.67).abs() < 0.1);
        assert!(at_500(&two) > 60.0);
        // Limp panels have no critical frequency.
        let limp = values(&usual.with("limp", 1.0).unwrap().settings).unwrap();
        assert!(!limp.numbers.contains_key("critical"));
    }
}
