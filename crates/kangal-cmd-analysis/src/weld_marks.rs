// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a weld would run, while it is being made: its lines or spots for
//! the view, and how long it is, or why there is none
//! (docs/design/analysis-bodies.md, "Welds and connectors in the window").

use crate::analysis::{Analysis, Side, Support, WeldForm};
use crate::analysis_bodies::face_of_source;
use crate::analysis_source::Source;
use crate::analysis_state::edge_of;
use crate::build::Shape;
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};
use crate::welds::lines::{welds, Line, SideOf};
use glam::DVec3;
use kangal_analysis::structure::WeldShape;

#[derive(Clone, Debug, Default)]
pub(crate) struct WeldMarks {
    pub lines: Vec<[DVec3; 2]>,
    /// How many lines, and how long they are together, mm.
    pub seams: (usize, f64),
    pub spots: usize,
    /// Why there is none, in words; empty: there is one, or a side is
    /// missing.
    pub why: String,
}

/// The faces of `side` with their solid; `None`: there is none, or they are
/// on several.
fn side_of<'a>(a: &Analysis, source: &'a Source, side: &Side) -> Option<(&'a Shape, Vec<usize>)> {
    let faces = a.faces_of_side(side);
    let on: Vec<_> = (faces.iter())
        .map(|s| face_of_source(source, s))
        .collect::<Option<_>>()?;
    let solid = on.first()?.0;
    let one = on.iter().all(|f| f.0.feature == solid.feature);
    one.then(|| (solid, on.iter().map(|f| f.1).collect()))
}

/// A weld of `form` between `sides`, along `line` when it is given.
pub(crate) fn weld_marks(
    a: &Analysis,
    source: &Source,
    form: WeldForm,
    sides: &[Side; 2],
    line: &[Support],
) -> WeldMarks {
    let mut out = WeldMarks::default();
    let both = side_of(a, source, &sides[0]).zip(side_of(a, source, &sides[1]));
    let Some((first, second)) = both else {
        return out;
    };
    let given = line.iter().filter_map(|s| {
        let on = [first.0, second.0];
        (0..2).find_map(|side| Some((side, edge_of(on[side], s)?)))
    });
    let given: Vec<(usize, usize)> = given.collect();
    let sides = [first, second].map(|(shape, faces)| SideOf {
        solid: &shape.solid,
        mesh: &shape.mesh,
        faces,
    });
    match welds(form, &sides, &given) {
        Ok(lines) => lines.iter().for_each(|l| out.add(l)),
        Err(why) => out.why = why.to_owned(),
    }
    out
}

impl WeldMarks {
    pub fn is_empty(&self) -> bool {
        self.why.is_empty() && self.lines.is_empty()
    }

    /// How much there is of it, or why there is none.
    pub fn said(&self, lang: Lang, format: &NumberFormat) -> String {
        match () {
            _ if !self.why.is_empty() => self.why.clone(),
            _ if self.spots > 0 => {
                tr(lang, "ana_weld_spots_found").replace("{}", &self.spots.to_string())
            }
            _ => tr(lang, "ana_weld_runs")
                .replacen("{}", &self.seams.0.to_string(), 1)
                .replacen("{}", &format.result(Quantity::Length, self.seams.1), 1),
        }
    }

    fn add(&mut self, line: &Line) {
        match &line.shape {
            WeldShape::Fillet { path, .. } | WeldShape::Butt { path, .. } => {
                self.seams.0 += 1;
                for w in path.windows(2) {
                    self.lines.push([w[0], w[1]]);
                    self.seams.1 += w[0].distance(w[1]);
                }
            }
            WeldShape::Spots { places, diameter } => {
                self.spots += places.len();
                let arms = [DVec3::X, DVec3::Y, DVec3::Z].map(|d| 0.5 * diameter * d);
                let cross = |p: &DVec3| arms.map(|arm| [*p - arm, *p + arm]);
                self.lines.extend(places.iter().flat_map(cross));
            }
        }
    }
}
