// SPDX-License-Identifier: AGPL-3.0-or-later
//! Light Guide study: a round fibre, a stack of layers, or a rod whose index
//! falls from its axis outwards.

use super::super::given::{condition, refused};
use super::{asked, films, named, numbers, PERCENT};
use crate::analysis::{FormCell, FormValues, Line, Settings, Weight, LIGHT_GUIDE};
use crate::engines::{Job, Outcome};
use kangal_analysis::AnalysisError;
use kangal_optics::layers::fibre::Fibre;
use kangal_optics::layers::guide::{crossing, guided};
use kangal_optics::layers::rod::{Rod, Through};
use kangal_optics::layers::Swing;

/// Wavelengths of the diagram, and how far they go to each side.
const COLOURS: usize = 21;
const ASIDE: f64 = 0.4;
/// Waves with a line of their own there.
const LINES: usize = 8;
/// Points of the way of a ray.
const POINTS: usize = 300;
/// A step of the index above this is not weak.
const WEAK: f64 = 0.02;

pub(super) fn compute(job: &Job) -> Outcome {
    let s = asked(job, &LIGHT_GUIDE)?;
    let out = match s.chosen("guide") {
        "layers" => of_layers(job, &s)?,
        "rod" => of_rod(&s)?,
        _ => of_fibre(&s)?,
    };
    numbers(out)
}

/// The index each wave feels over the wavelengths about `main`; `of` gives
/// the waves by name.
fn over_colours(main: f64, of: impl Fn(f64) -> Vec<(String, f64)>) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for i in 0..COLOURS {
        let part = 2.0 * i as f64 / (COLOURS - 1) as f64 - 1.0;
        let nm = main * (1.0 + ASIDE * part);
        for (name, index) in of(nm) {
            let few = out.len() < LINES;
            match out.iter_mut().find(|l| l.0 == name) {
                Some(line) => line.1.push([nm, index]),
                None if few => out.push((name, vec![[nm, index]])),
                None => {}
            }
        }
    }
    out
}

fn of_fibre(s: &Settings) -> Result<FormValues, AnalysisError> {
    let nm = s.get("main");
    let fibre = Fibre {
        core: s.get("core"),
        cladding: s.get("cladding"),
        radius: s.get("radius"),
    };
    let exact = fibre.exact(nm).map_err(refused)?;
    let weak = fibre.weak(nm).map_err(refused)?;
    let is_weak = fibre.core - fibre.cladding <= WEAK;
    let of = |w: &kangal_optics::layers::fibre::Wave| -> Vec<FormCell> {
        vec![FormCell::Text(w.name()), w.index.into(), w.u.into()]
    };
    let mut rows: Vec<Vec<FormCell>> = exact.iter().map(of).collect();
    if is_weak {
        rows.extend(weak.iter().map(of));
    }
    let mut out = FormValues::of(&LIGHT_GUIDE)
        .number("waves", exact.len() as f64)
        .number("v", fibre.v(nm))
        .number("alone", fibre.alone_above())
        .table("waves", rows);
    if let Some(first) = exact.first() {
        out = out.number("index", first.index);
    }
    if !weak.is_empty() {
        let first = fibre.first(nm).map_err(refused)?;
        out = out
            .number("in_core", PERCENT * first.in_core)
            .number("width", first.width);
        let beam = s.get("beam");
        if beam > 0.0 {
            out = out.number("takes_beam", PERCENT * first.takes_beam(beam));
        }
        if s.get("other_radius") > 0.0 {
            let other = Fibre {
                core: s.get("other_core"),
                cladding: s.get("other_cladding"),
                radius: s.get("other_radius"),
            };
            let other = other.first(nm).map_err(refused)?;
            out = out.number("takes_other", PERCENT * first.takes(&other));
        }
    }
    out = match exact.len() {
        0 => out.say(
            Weight::Warning,
            "The core is so thin for this wavelength that its wave is not found: the light runs in the cladding.",
        ),
        1 => out.say(Weight::Good, "The fibre carries one wave alone."),
        n => out.say(
            Weight::Note,
            format!("The fibre carries {n} waves; each HE and EH one stands for two that are turned against one another."),
        ),
    };
    if is_weak {
        out = out.say(
            Weight::Note,
            "TE, TM, HE and EH waves are exact; an LP wave stands for two or four of them that are nearly alike.",
        );
    } else {
        out = out.say(
            Weight::Warning,
            "The step of the index is above 0.02: light in the core, width and what is taken in come from the rule for weak steps and are rough.",
        );
    }
    let felt = over_colours(nm, |nm| {
        let all = fibre.weak(nm).unwrap_or_default();
        all.iter().map(|w| (w.name(), w.index)).collect()
    });
    Ok(out.chart("felt", felt))
}

fn of_layers(job: &Job, s: &Settings) -> Result<FormValues, AnalysisError> {
    let (nm, films) = (s.get("main"), films(job));
    if films.is_empty() {
        return Err(condition(
            "no layers are typed: add a Stack of Layers to the study",
        ));
    }
    let ends = [s.get("above"), s.get("below")];
    let of = |nm: f64| -> Result<Vec<(Swing, Vec<f64>)>, AnalysisError> {
        let one = |w: Swing| guided(&films, ends, nm, w).map(|v| (w, v)).map_err(refused);
        Swing::BOTH.into_iter().map(one).collect()
    };
    let both = of(nm)?;
    let mut rows: Vec<Vec<FormCell>> = Vec::new();
    for (swing, waves) in &both {
        for (i, index) in waves.iter().enumerate() {
            let name = format!("{}, {}", named(*swing), i + 1);
            rows.push(vec![
                FormCell::Text(name),
                (*index).into(),
                FormCell::Text("-".to_owned()),
            ]);
        }
    }
    let count = rows.len();
    let mut out = FormValues::of(&LIGHT_GUIDE)
        .number("waves", count as f64)
        .table("waves", rows);
    let first = both.iter().filter_map(|(_, w)| w.first());
    if let Some(first) = first.copied().max_by(f64::total_cmp) {
        out = out.number("index", first);
    }
    if let Some(far) = crossing(&both[0].1, nm) {
        out = out.number("crossing", far).say(
            Weight::Note,
            "Where two like layers guide side by side, light has gone over from one to the other after the way told; for a single layer the number says how far its first two waves run until they are half a wave apart.",
        );
    }
    if count == 0 {
        out = out.say(
            Weight::Warning,
            "These layers hold no light at this wavelength: none has a larger index than both sides, or they are too thin.",
        );
    }
    if films.iter().any(|f| f.loss > 0.0) {
        out = out.say(
            Weight::Warning,
            "What the layers swallow does not count here.",
        );
    }
    let felt = over_colours(nm, |nm| {
        let all = of(nm).unwrap_or_default();
        let named = |(swing, waves): (Swing, Vec<f64>)| {
            let short = match swing {
                Swing::Across => "s",
                Swing::Within => "p",
            };
            let own = waves.into_iter().enumerate();
            own.map(move |(i, n)| (format!("{short} {}", i + 1), n))
        };
        all.into_iter().flat_map(named).collect()
    });
    Ok(out.chart("felt", felt))
}

/// The distance from the axis over the length, no more points than are seen.
fn way(t: &Through) -> Vec<[f64; 2]> {
    let every = t.points.len().div_ceil(POINTS).max(1);
    let last = t.points.len() - 1;
    let own = t.points.iter().enumerate();
    let own = own.filter(|(i, _)| i % every == 0 || *i == last);
    own.map(|(_, p)| [p.z, p.x]).collect()
}

fn of_rod(s: &Settings) -> Result<FormValues, AnalysisError> {
    let rod = Rod {
        on_axis: s.get("on_axis"),
        falls: s.get("falls"),
        fourth: s.get("fourth"),
        radius: s.get("rod_radius"),
        long: s.get("long"),
    };
    rod.sound().map_err(refused)?;
    let (beside, lean) = (s.get("beside"), s.get("lean"));
    let own = rod
        .follow([beside, 0.0], [lean.sin(), 0.0])
        .map_err(refused)?;
    let mut lines = vec![("the ray asked for".to_owned(), way(&own))];
    for part in [-0.8, -0.4, 0.4, 0.8] {
        let at = part * rod.radius;
        // One that meets the side ends there.
        if let Ok(t) = rod.follow([at, 0.0], [0.0, 0.0]) {
            lines.push((format!("even light at {at:.3} mm"), way(&t)));
        }
    }
    let mut out = FormValues::of(&LIGHT_GUIDE)
        .number("pitch", rod.pitch())
        .number("aperture", rod.aperture())
        .chart("ways", lines);
    out = match rod.focal() {
        Some([focal, behind]) => out.number("focal", focal).number("behind", behind),
        None => out.say(Weight::Note, "Even light leaves the rod even."),
    };
    if own.left {
        let z = own.points.last().map_or(0.0, |p| p.z);
        out = out.say(
            Weight::Critical,
            format!("The ray meets the side of the rod after {z:.3} mm and is lost."),
        );
    } else {
        let x = own.points.last().map_or(f64::NAN, |p| p.x);
        out = out.number("leaves_at", x);
    }
    Ok(out.say(
        Weight::Note,
        "Focal length, focus and the length of a swing hold near the axis; the rays drawn are exact.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn the_usual_fibre_is_that_of_a_long_line() {
        let s = Filled::usual(&LIGHT_GUIDE).with("beam", 4.6).unwrap();
        let v = of_fibre(&s.settings).unwrap();
        assert_eq!(v.numbers["waves"], [1.0]);
        assert!((v.numbers["width"][0] - 9.649_03).abs() < 1e-3);
        assert!(v.numbers["takes_beam"][0] > 98.0);
        assert!(!v.numbers.contains_key("takes_other"));
        // LP01 is there at all wavelengths of the diagram.
        assert_eq!(v.charts["felt"][0].1.len(), COLOURS);
    }

    #[test]
    fn the_usual_rod_bends_light_as_it_should() {
        let s = Filled::usual(&LIGHT_GUIDE).with("guide", 2.0).unwrap();
        let v = of_rod(&s.settings).unwrap();
        assert!((v.numbers["pitch"][0] - 62.831_853).abs() < 1e-5);
        // 1/(1.6·0.1·sin 3).
        let focal = 1.0 / (0.16 * 3f64.sin());
        assert!((v.numbers["focal"][0] / focal - 1.0).abs() < 1e-12);
        // Nearly half a swing: 0.5·cos 3, but for the ray's own angle.
        assert!((v.numbers["leaves_at"][0] - 0.5 * 3f64.cos()).abs() < 1e-3);
        assert_eq!(v.charts["ways"].len(), 5);
    }
}
