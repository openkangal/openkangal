// SPDX-License-Identifier: AGPL-3.0-or-later
//! Circuit Board study: the layers, the parts and the air of a study as `kangal-boards`
//! takes them, and the temperatures as tables and a picture.

use super::body::{all_of, doubts, place, refused, why, BoardBody};
use super::life::Lived;
use super::limits;
use super::picture::{at_corners, Drawn, On, Picture};
use super::pulsed;
use super::solder;
use crate::analysis::{
    FormCell, FormValues, Settings, Values, Weight, BOARD, BOARD_COPPER, BOARD_PART, BOARD_VIAS,
    FILM,
};
use crate::analysis_fields::{Fields, Step};
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use crate::material::Material;
use kangal_analysis::flow::WallMap;
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_boards::{
    cool, Air, Board, Cooled, Copper, CopperArea, Grid, Layer, Part, Sheet, Side, Surroundings,
    Top, Vias,
};
use std::sync::Arc;

pub(super) struct CoolingEngine;

/// W/(mm·K) in a W/(m·K), and W/(mm²·K) in a W/(m²·K).
const PER_MM: f64 = 1e-3;
const PER_MM2: f64 = 1e-6;
/// W/(mm²·K) in the mW/(mm²·K) of a flow.
const OF_FLOW: f64 = 1e-3;
/// Below this margin, K, a part is close to its limit: a rule of ours.
const CLOSE: f64 = 10.0;
/// More of the heat than this gone astray is told.
const BALANCED: f64 = 0.01;

fn layers(s: &Settings) -> Vec<Layer> {
    let count = s.count("layers");
    let inner = match s.chosen("inner_are") {
        "tracks" => Copper::Tracks,
        _ => Copper::Plane,
    };
    let of = |n: usize| {
        let is_outer = n == 0 || n + 1 == count;
        Layer {
            thickness: s.get("foil"),
            share: s.get(if is_outer { "outer" } else { "inner" }),
            copper: if is_outer { Copper::Tracks } else { inner },
        }
    };
    (0..count).map(of).collect()
}

fn side(s: &Settings) -> Side {
    match s.chosen("side") {
        "bottom" => Side::Bottom,
        _ => Side::Top,
    }
}

fn part(name: &str, s: &Settings, wall: f64) -> Result<Part, AnalysisError> {
    let filler = s.get("filler");
    Ok(Part {
        name: name.to_owned(),
        place: place(s),
        side: side(s),
        power: pulsed::mean_power(name, s)?,
        to_board: s.get("to_board"),
        to_case: s.get("to_case"),
        top: match s.chosen("cooling") {
            "sink" => Top::Sink {
                filler,
                sink: s.get("sink"),
            },
            "wall" => Top::Wall { filler, at: wall },
            _ => Top::Air,
        },
    })
}

fn vias(s: &Settings) -> Vias {
    Vias {
        place: place(s),
        count: s.count("count"),
        diameter: s.get("drill"),
        plating: s.get("plating"),
        filling: PER_MM * s.get("filling"),
    }
}

/// An area of copper; without a size it is the whole layer.
fn copper(
    name: &str,
    s: &Settings,
    count: usize,
    whole: &BoardBody,
) -> Result<CopperArea, AnalysisError> {
    let layer = s.count("layer");
    if layer > count {
        return Err(why(format!(
            "{name} is on layer {layer}, but the board has {count}"
        )));
    }
    let mut own = place(s);
    if own.size.contains(&0.0) {
        let [low, high] = whole.outline.bounds();
        own.middle = [0, 1].map(|k| 0.5 * (low[k] + high[k]));
        // Whichever way it is turned.
        own.size = [2.0 * (high[0] - low[0]).hypot(high[1] - low[1]); 2];
    }
    Ok(CopperArea {
        place: own,
        layer: layer - 1,
        share: s.get("share"),
    })
}

/// The board as the study describes it. `through`: of its material, W/(mm·K).
fn board(
    job: &Job,
    s: &Settings,
    body: &BoardBody,
    grid: Grid,
    through: f64,
) -> Result<Board, AnalysisError> {
    let laminate = [PER_MM * s.get("along"), through];
    let count = s.count("layers");
    let area = |(name, s): (&str, Settings)| copper(name, &s, count, body);
    Ok(Board {
        grid,
        sheet: Sheet::even(layers(s), body.thickness, laminate).map_err(refused)?,
        copper: all_of(job, &BOARD_COPPER)
            .map(area)
            .collect::<Result<_, _>>()?,
        vias: all_of(job, &BOARD_VIAS).map(|(_, s)| vias(&s)).collect(),
        parts: all_of(job, &BOARD_PART)
            .map(|(name, own)| part(name, &own, s.get("wall")))
            .collect::<Result<_, _>>()?,
    })
}

/// The air by the settings, or by the flow that goes into the study.
fn surroundings(
    job: &Job,
    s: &Settings,
    body: &BoardBody,
    grid: &Grid,
) -> Result<Surroundings, AnalysisError> {
    let [wide, high] = body.size();
    let air = match by_flow(job, body, grid)? {
        Some(air) => air,
        None => match s.chosen("air") {
            "level" => Air::Level {
                size: body.outline.area() / (2.0 * (wide + high)),
            },
            "blown" => Air::Blown {
                speed: s.get("speed"),
                length: wide,
            },
            "film" => Air::Film(PER_MM2 * s.get("film")),
            _ => Air::Upright { height: high },
        },
    };
    Ok(Surroundings {
        air,
        around: s.get("around"),
        emissivity: s.get("emissivity"),
    })
}

fn by_flow(job: &Job, body: &BoardBody, grid: &Grid) -> Result<Option<Air>, AnalysisError> {
    let Some(fed) = job.fed.iter().find(|f| f.input.what == FILM) else {
        return Ok(None);
    };
    let walls = fed.fields.steps.last().and_then(|s| s.walls.as_deref());
    let walls = walls
        .ok_or_else(|| why("the flow study has kept nothing of its walls: compute it again"))?;
    let map = WallMap::new(walls);
    let heights = [body.top, body.top - body.thickness];
    let on = |side: usize| -> Result<Vec<[f64; 2]>, AnalysisError> {
        let one = |n: usize| {
            let place = grid.middle(grid.cell(n));
            if !grid.inside[n] {
                return Ok([0.0, 1.0]);
            }
            let face = body.face_at(side, place).unwrap_or_default();
            let p = body.axes.point(place, heights[side]).to_array();
            let found = map.at(body.number as u32, face as u32, p);
            let found = found.filter(|w| w.film >= 0.0 && w.around > 0.0);
            let film = found.map(|w| [OF_FLOW * w.film, w.around]);
            film.ok_or_else(|| {
                why(
                    "the flow study has no heat exchange on both sides of the board: it must be \
                     a body in its stream, and the flow must be computed with heat",
                )
            })
        };
        (0..grid.inside.len()).map(one).collect()
    };
    Ok(Some(Air::ByPlace {
        top: on(0)?,
        bottom: on(1)?,
    }))
}

/// The conductivity of `m` through a board, W/(mm·K).
fn through(m: &Material, kelvin: f64) -> Result<f64, AnalysisError> {
    let all = m.full_data().conductivity_at(kelvin);
    let all = all.map_err(|e| why(format!("the material of the board: {e}")))?;
    // Held in mW.
    Ok(PER_MM * all.into_iter().fold(f64::INFINITY, f64::min))
}

fn text(s: &str) -> FormCell {
    s.to_owned().into()
}

/// The part with the smallest margin, and that margin, K.
fn closest(parts: &[(Settings, &str)], found: &Cooled) -> Option<(usize, f64)> {
    let margin =
        |(i, (s, _)): (usize, &(Settings, &str))| (i, s.get("hottest") - found.parts[i].junction);
    let all = parts.iter().enumerate().map(margin);
    all.min_by(|a, b| a.1.total_cmp(&b.1))
}

fn values(b: &Board, parts: &[(Settings, &str)], found: &Cooled) -> FormValues {
    let row = |((s, name), h): (&(Settings, &str), &kangal_boards::PartHeat)| {
        vec![
            text(name),
            s.get("power").into(),
            h.junction.into(),
            s.get("hottest").into(),
            (s.get("hottest") - h.junction).into(),
            h.case.into(),
            h.board.into(),
            h.into_board.into(),
        ]
    };
    let mut rows: Vec<Vec<FormCell>> = parts.iter().zip(&found.parts).map(row).collect();
    // The one that is in danger first.
    let margin = |r: &Vec<FormCell>| match r[4] {
        FormCell::Number(v) => v,
        FormCell::Text(_) => f64::INFINITY,
    };
    rows.sort_by(|a, b| margin(a).total_cmp(&margin(b)));
    let warmest = b.grid.cells().flat_map(|n| [found.top[n], found.bottom[n]]);
    let power: f64 = b.parts.iter().map(|p| p.power).sum();
    let tops: f64 = found.parts.iter().map(|p| p.through_top).sum();
    let ways = [
        ("Top of the board", found.from_board[0]),
        ("Bottom of the board", found.from_board[1]),
        ("Tops of the parts", tops),
    ];
    let mut out = FormValues::of(&BOARD)
        .number("board", warmest.fold(0.0, kangal_field::larger))
        .number("power", power)
        .table("parts", rows)
        .table(
            "ways",
            ways.iter()
                .map(|(n, w)| vec![text(n), (*w).into()])
                .collect(),
        );
    let junctions = found.parts.iter().map(|p| p.junction);
    out = out.number("hottest", junctions.fold(0.0, kangal_field::larger));
    if let Some((i, margin)) = closest(parts, found) {
        let name = parts[i].1;
        out = out.number("margin", margin);
        out = if margin < 0.0 {
            let by = -margin;
            let text = format!("{name} gets {by:.0} K warmer than it may.");
            out.say(Weight::Critical, text)
        } else if margin < CLOSE {
            let text = format!(
                "{name} stays only {margin:.0} K below its limit: less than what the two \
                 resistances of a part and the films are known to."
            );
            out.say(Weight::Warning, text)
        } else {
            let text = format!("All parts stay below their limits, {name} by {margin:.0} K.");
            out.say_good("the power of the parts", power, text)
        };
    }
    if found.balance.abs() > BALANCED {
        let text = format!(
            "{:.1} % of the heat is not accounted for: do not trust the numbers.",
            100.0 * found.balance.abs()
        );
        out = out.say(Weight::Warning, text);
    }
    out
}

impl OnBodies for CoolingEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let own = job.study.kind.form().filter(|f| f.of.id == BOARD.id);
        let own = own.ok_or(AnalysisError::BadInput("the settings of the board"))?;
        let s = own.settings;
        if !(watch.stage)(Stage::Mesh) {
            return Err(AnalysisError::Stopped);
        }
        let body = BoardBody::of(job, bodies)?;
        let grid = body.grid(job, bodies)?;
        let material = bodies[body.number].material.as_deref();
        let material = material.ok_or(AnalysisError::BadInput("the material"))?;
        let through = through(material, job.kelvin())?;
        let board = board(job, &s, &body, grid, through)?;
        let air = surroundings(job, &s, &body, &board.grid)?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let parts: Vec<(Settings, &str)> = all_of(job, &BOARD_PART)
            .map(|(name, s)| (s, name))
            .collect();
        let run = pulsed::found(&board, &air, &parts, material, job.kelvin(), &watch.stopped)?;
        let found = match &run {
            Some(run) => run.hottest.clone(),
            None => cool(&board, &air, &watch.stopped).map_err(refused)?,
        };
        let mut values = values(&board, &parts, &found);
        if let Some(run) = &run {
            values = pulsed::told(values, &parts, run);
        }
        for doubt in doubts(job, &board.grid) {
            values = values.say(Weight::Warning, doubt);
        }
        if s.is_on("life") {
            let expands = material.thermal_expansion;
            if s.chosen("cycle") == "events" {
                solder::needs_expansion(expands)?;
            } else {
                values = solder::judged(values, &s, &parts, &found, expands)?;
            }
            let lived = Lived {
                job,
                s: &s,
                parts: &parts,
                found: &found,
                grid: &board.grid,
                thickness: body.thickness,
                expands,
            };
            values = lived.told(values)?;
        }
        values = limits::told(values, &s, &parts, &found);
        let drawn: Vec<Drawn> = (parts.iter())
            .map(|(s, _)| Drawn {
                place: place(s),
                side: s.count("side"),
                height: s.get("height"),
            })
            .collect();
        let picture = Picture::of(&body, &board.grid, &drawn);
        let sides = [&found.top, &found.bottom].map(|t| at_corners(&board.grid, t));
        let warm = |on: &On| match *on {
            On::Board(side, corner) => sides[side][corner],
            On::Part(p) => found.parts[p].case,
        };
        let step = Step {
            temperature: picture.on.iter().map(warm).collect(),
            ..Step::default()
        };
        Ok(Computed {
            values: Values::Form(values),
            elements: board.grid.cells().count() * (2 * board.sheet.layers.len()).saturating_sub(1),
            meshes: Vec::new(),
            parts: Parts {
                bodies: picture.solved(bodies[body.number].id),
                ..Parts::default()
            },
            fields: Fields {
                skin: Arc::new(picture.skin),
                steps: vec![step],
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn settings_reach_the_engine_in_its_units() {
        let usual = Filled::usual(&BOARD);
        let l = layers(&usual.settings);
        assert_eq!(l.len(), 4);
        assert_eq!((l[0].copper, l[1].copper), (Copper::Tracks, Copper::Plane));
        assert_eq!((l[3].share, l[2].share), (0.3, 0.9));
        let one = usual.with("layers", 1.0).unwrap();
        assert_eq!(layers(&one.settings).len(), 1);

        let sink = Filled::usual(&BOARD_PART).with("cooling", 1.0).unwrap();
        let sink = sink.with("side", 1.0).unwrap();
        let p = part("U1", &sink.settings, 300.0).unwrap();
        assert_eq!(p.side, Side::Bottom);
        assert_eq!(
            p.top,
            Top::Sink {
                filler: 1.0,
                sink: 10.0
            }
        );
        let v = vias(
            &Filled::usual(&BOARD_VIAS)
                .with("filling", 400.0)
                .unwrap()
                .settings,
        );
        assert!((v.filling - 0.4).abs() < 1e-12 && v.count == 25);
    }

    #[test]
    fn the_part_in_danger_stands_first_and_is_named() {
        let s = Filled::usual(&BOARD_PART).settings;
        let parts = [(s, "U1"), (s, "U2")];
        let b = Board {
            grid: Grid::over(&kangal_boards::Outline::rectangle(40.0, 40.0), 4).unwrap(),
            sheet: Sheet::even(layers(&Filled::usual(&BOARD).settings), 1.6, [8e-4, 3e-4]).unwrap(),
            copper: Vec::new(),
            vias: Vec::new(),
            parts: parts.map(|(s, n)| part(n, &s, 300.0).unwrap()).to_vec(),
        };
        let heat = |junction| kangal_boards::PartHeat {
            junction,
            ..Default::default()
        };
        let found = Cooled {
            top: vec![320.0; 16],
            bottom: vec![310.0; 16],
            parts: vec![heat(350.0), heat(410.0)],
            ..Cooled::default()
        };
        let v = values(&b, &parts, &found);
        assert!(v.fits(&BOARD));
        assert_eq!(v.tables["parts"][0][0], text("U2"));
        assert_eq!(v.said[0].weight, Weight::Critical);
        assert!(v.said[0].text.starts_with("U2"));
        assert_eq!(v.numbers["board"], [320.0]);
    }
}
