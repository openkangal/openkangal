// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cell Constants study (docs/design/even-cell.md): a pattern, a honeycomb,
//! the drawn body or pieces laid by chance as a cell that repeats, told as one
//! even material with directions. What it asks for and gives is `kangal_model::analysis::CELL`; it
//! is computed by `kangal_generate::EvenCell` and `kangal_handcalc::Honeycomb`.

mod chance;
pub(super) mod outcome;
mod running;
pub(super) mod warmth;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Settings, Values, CELL};
use crate::analysis_fields::Fields;
use crate::commands::results::Pattern;
use crate::engines::{elastic, BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use crate::implicit::leaf_name;
use glam::DVec3;
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_generate::{size_for, CellError, Directions, EvenCell, FillError, Stuffs};
use kangal_handcalc::Honeycomb;
use kangal_implicit::{BrepDistance, Graph, Tape};
use kangal_mixture::StrewnError;
use kangal_topology::elastic::ElasticError;
use outcome::{Found, OfFoil, Row};
use std::sync::Arc;
use warmth::Both;

struct CellEngine;

/// How often the progress moves.
const STAGES: usize = 20;
/// Shares closer than this are one, percent.
const SAME: f64 = 1e-6;

fn refuse(text: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(text.into())
}

fn why(e: CellError) -> AnalysisError {
    match e {
        CellError::Fill(FillError::Stopped)
        | CellError::Elastic(ElasticError::Stopped)
        | CellError::Strewn(StrewnError::Stopped) => AnalysisError::Stopped,
        other => refuse(other.to_string()),
    }
}

/// The built-in pattern the setting `cell` names; none: another cell.
fn pattern(s: &Settings) -> Option<Pattern> {
    let named = !matches!(s.chosen("cell"), "honeycomb" | "body" | "balls" | "rods");
    // They stand first in the list, in the order of the patterns.
    Pattern::all().nth(s.count("cell")).filter(|_| named)
}

/// The largest wall, or radius of a bar, that is tried.
fn most(p: Pattern) -> f64 {
    match p {
        // A printer's walls have no cell and are not among the patterns of the setting.
        Pattern::Sheet(_) | Pattern::Walls(_) => p.most(),
        // Bars of one radius are built up to a quarter of the cell.
        Pattern::Beams(_) => 0.249,
    }
}

/// What the cell is made of, and how finely it is looked at.
struct Given {
    stuffs: Stuffs,
    voxels: usize,
}

impl Given {
    fn cell(
        &self,
        tape: &Tape,
        corner: DVec3,
        sides: DVec3,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<EvenCell, CellError> {
        EvenCell::mixed(tape, corner, sides, self.voxels, &self.stuffs, stopped)
    }
}

/// The filled shares that are asked for, in percent, from the least to the
/// most; the wanted one is among them.
fn shares(s: &Settings) -> Result<Vec<f64>, AnalysisError> {
    let wanted = s.get("share");
    let mut out = vec![wanted];
    if s.is_on("range") {
        let (least, most, steps) = (s.get("least"), s.get("most"), s.count("steps"));
        if least >= most {
            return Err(refuse(
                "the range of filled shares ends before it begins: type a larger last share",
            ));
        }
        let step = (most - least) / (steps.max(2) - 1) as f64;
        out.extend((0..steps.max(2)).map(|i| least + step * i as f64));
    }
    out.sort_by(f64::total_cmp);
    // The wanted one stays as it was typed.
    out.retain(|v| *v == wanted || (v - wanted).abs() > SAME);
    out.dedup();
    Ok(out)
}

/// The sides of the cell the body repeats in, and where it begins: as large
/// as the body unless they are typed.
fn cell_of(s: &Settings, (lo, hi): (DVec3, DVec3)) -> Result<(DVec3, DVec3), AnalysisError> {
    let own = hi - lo;
    let typed = DVec3::new(s.get("side_x"), s.get("side_y"), s.get("side_z"));
    let side = |typed: f64, own: f64| if typed > 0.0 { typed } else { own };
    let sides = DVec3::new(
        side(typed.x, own.x),
        side(typed.y, own.y),
        side(typed.z, own.z),
    );
    if (0..3).any(|i| sides[i] < own[i] * (1.0 - 1e-9)) {
        return Err(refuse(format!(
            "the body is {:.4} x {:.4} x {:.4} mm and does not fit into a cell of {:.4} x {:.4} x \
             {:.4} mm",
            own.x, own.y, own.z, sides.x, sides.y, sides.z
        )));
    }
    Ok((lo - 0.5 * (sides - own), sides))
}

fn honeycomb(s: &Settings, young: f64, poisson: f64) -> Result<OfFoil, AnalysisError> {
    let own = Honeycomb {
        foil: s.get("foil"),
        cell: s.get("width"),
        doubled: s.is_on("doubled"),
    };
    let core = own.core(young, poisson).ok_or_else(|| {
        refuse(format!(
            "the foil is {:.2} of the side of a cell: the formulas hold for thin walls, up to {}. \
             Draw one cell as a body and choose Body of the part",
            own.slender(),
            kangal_handcalc::THICKEST
        ))
    })?;
    Ok(OfFoil {
        along: Directions {
            young: core.young,
            poisson: core.poisson,
            shear: core.shear,
            coupled: 0.0,
        },
        share: core.share,
        shear_most: core.shear_most,
    })
}

impl OnBodies for CellEngine {
    fn stages(&self, _: &crate::analysis::Study) -> usize {
        STAGES
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let form = job.study.kind.form().filter(|f| f.of.id == CELL.id);
        let s = form.ok_or(AnalysisError::BadInput("the settings of the cell"))?;
        let s = s.settings;
        let [body] = bodies else {
            return Err(refuse(
                "a cell has one body, whose material it is made of: leave the others out",
            ));
        };
        let own = body.material.as_deref();
        let own = own.ok_or_else(|| refuse(format!("{} has no material", body.name)))?;
        let m = elastic(own);
        let both = Both::of(&s, own, (m.young, m.poisson));
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let ask = watch.stopped;
        let stopped = || ask();
        let given = Given {
            stuffs: both.stuffs(),
            voxels: s.count("voxels"),
        };
        let mut found = Found {
            material: own.name.clone(),
            has_directions: !own.full_data().elasticity.is_none_or(|e| e.is_isotropic()),
            both,
            is_pattern: false,
            wanted: 0,
            rows: Vec::new(),
            left_out: Vec::new(),
            foil: None,
            doubt: None,
            waves: None,
        };
        // The cell whose waves are looked at, and mm for a length of 1 of it.
        let mut waving = None;
        if s.chosen("cell") == "honeycomb" {
            found.foil = Some(honeycomb(&s, m.young, m.poisson)?);
        } else if matches!(s.chosen("cell"), "balls" | "rods") {
            let told = |done: f64| {
                job.telling.part(done, STAGES);
            };
            let (cell, doubt) = chance::strewn(&s, &given, &told, &stopped)?;
            found.rows.push(Row { size: None, cell });
            found.doubt = Some(doubt);
        } else if let Some(p) = pattern(&s) {
            found.is_pattern = true;
            let all = shares(&s)?;
            for (n, share) in all.iter().enumerate() {
                job.telling.part(n as f64 / all.len() as f64, STAGES);
                let is_wanted = *share == s.get("share");
                let size = size_for(|v| p.unit(v), 0.01 * share, most(p), &stopped);
                let cell = size.and_then(|size| {
                    let tape = p.unit(size).map_err(CellError::Build)?;
                    let cell = given.cell(&tape, DVec3::splat(-0.5), DVec3::ONE, &stopped)?;
                    if is_wanted {
                        let sides = (DVec3::splat(-0.5), DVec3::ONE);
                        waving = Some((tape, sides, s.get("side")));
                    }
                    Ok(Row {
                        size: Some(size),
                        cell,
                    })
                });
                match cell {
                    Ok(row) => {
                        if is_wanted {
                            found.wanted = found.rows.len();
                        }
                        found.rows.push(row);
                    }
                    // A share of the range that no wall gives is only left out.
                    Err(CellError::Share | CellError::Loose) if !is_wanted => {
                        found.left_out.push(*share);
                    }
                    Err(e) => return Err(why(e)),
                }
            }
        } else {
            let solid = BrepDistance::new(leaf_name(0), &body.solid.solid);
            let solid = solid.map_err(|e| refuse(format!("{}: {e}", body.name)))?;
            // The box of the distance is a little larger than the body: with it
            // every body stood loose in its cell and touched no neighbour.
            let bounds = body.solid.extents();
            let bounds = bounds.ok_or_else(|| refuse(format!("{} has no size", body.name)))?;
            let (corner, sides) = cell_of(&s, bounds)?;
            let mut g = Graph::new();
            let leaf = g.leaf(Arc::new(solid));
            let tape = Tape::new(&g, leaf).map_err(|e| why(CellError::Build(e)))?;
            let cell = given.cell(&tape, corner, sides, &stopped).map_err(why)?;
            found.rows.push(Row { size: None, cell });
            waving = Some((tape, (corner, sides), 1.0));
        }
        if !(watch.stage)(Stage::Stress) {
            return Err(AnalysisError::Stopped);
        }
        if let Some((tape, sides, scale)) = waving.filter(|_| s.is_on("bands")) {
            let told = |done: f64| {
                job.telling.part(done, STAGES);
            };
            let is_pattern = found.is_pattern;
            let cell = running::Cell {
                tape: &tape,
                sides,
                scale,
                is_pattern,
            };
            let own = cell.waves(&found.both, s.count("curves"), &told, &stopped)?;
            found.waves = Some(own);
        }
        Ok(Computed {
            values: Values::Form(found.values()),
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

    fn with(set: &[(&str, f64)]) -> Settings {
        let usual = Filled::usual(&CELL);
        let all = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        all.settings
    }

    #[test]
    fn every_pattern_can_be_built() {
        for n in 0..11 {
            let s = with(&[("cell", f64::from(n))]);
            let p = pattern(&s).unwrap();
            // The names stand in the order of the patterns.
            let kind = match p {
                Pattern::Sheet(t) => format!("{t:?}"),
                Pattern::Beams(l) => format!("{l:?}"),
                Pattern::Walls(w) => format!("{w:?}"),
            };
            let name = s.chosen("cell").replace('_', "");
            assert_eq!(kind.to_lowercase(), name);
            assert!(p.unit(0.1).is_ok() && p.unit(most(p)).is_ok(), "{n}");
        }
        assert!(pattern(&with(&[("cell", 11.0)])).is_none());
        for other in [12.0, 13.0, 14.0] {
            assert!(pattern(&with(&[("cell", other)])).is_none());
        }
    }

    #[test]
    fn the_wanted_share_is_among_the_range_once() {
        let all = shares(&with(&[])).unwrap();
        assert_eq!(all.len(), 4, "10, 20, 30, 40 and 20 again: {all:?}");
        let all = shares(&with(&[("share", 33.0)])).unwrap();
        assert_eq!(all.len(), 5);
        assert!(all.contains(&33.0) && all.is_sorted());
        assert_eq!(shares(&with(&[("range", 0.0)])).unwrap(), [20.0]);
        assert!(shares(&with(&[("least", 50.0)])).is_err());
    }

    #[test]
    fn a_body_lies_in_the_middle_of_a_larger_cell() {
        let bounds = (DVec3::ZERO, DVec3::new(4.0, 4.0, 1.0));
        let (corner, sides) = cell_of(&with(&[("side_z", 2.0)]), bounds).unwrap();
        assert_eq!(sides, DVec3::new(4.0, 4.0, 2.0));
        assert_eq!(corner, DVec3::new(0.0, 0.0, -0.5));
        assert!(cell_of(&with(&[("side_x", 3.0)]), bounds).is_err());
    }
}
