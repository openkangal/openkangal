// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pictures of a study in the report: those kept in the tree, or the
//! usual ones when none is, and curves.

use super::{note, Of, Report};
use crate::analysis::{CutAt, Picture, Shown, Shows};
use crate::analysis_snapshot::shot;
use crate::analysis_state::is_picture_lost;
use crate::command::{Chart, Legend};
use crate::picture::{draw, has_values, name_of, title_of, Ground, Scene, Solved};
use crate::units::Quantity as Q;
use kangal_report::{Axis, Block, ColourScale, Level, LineChart, PictureLabel, Quantity};

/// How many mode shapes are pictured when none is kept.
const MODES_SHOWN: usize = 4;

/// `chart` on the page; a gap in a curve parts it in two lines.
pub(super) fn curve(caption: &str, chart: Chart) -> Block {
    // A page refuses a logarithmic axis with a value that is not above zero.
    let above = |at: usize| {
        let all = chart.series.iter().flat_map(|l| &l.points);
        all.map(|p| p[at])
            .filter(|v| v.is_finite())
            .all(|v| v > 0.0)
    };
    let logarithmic = [
        chart.x.logarithmic && above(0),
        chart.y.logarithmic && above(1),
    ];
    let axis = |name: String, log| {
        let axis = Axis::new(name, Quantity::None);
        if log {
            axis.log()
        } else {
            axis
        }
    };
    let (x, y) = (
        axis(chart.x.title, logarithmic[0]),
        axis(chart.y.title, logarithmic[1]),
    );
    let mut out = LineChart::new(caption, x, y);
    for line in chart.series {
        for piece in line.points.split(|p| !p[1].is_finite()) {
            if !piece.is_empty() {
                out = out.series(line.name.clone(), piece.to_vec());
            }
        }
    }
    out.into()
}

fn colour_scale(legend: &Legend, range: [f64; 2]) -> ColourScale {
    ColourScale {
        label: legend.title.clone(),
        quantity: Quantity::None,
        min: range[0],
        max: range[1],
        colours: legend.bands.clone(),
        bands: Some(legend.bands.len()),
        labels: legend.labels.clone(),
    }
}

impl Report<'_> {
    /// The usual pictures of a study in which none is kept.
    fn usual(&self, of: &Of, solved: &Solved) -> Vec<(String, Picture)> {
        let shows = of.study.kind.about().shows;
        let picture = |shown, step| Picture {
            shown,
            step,
            extremes: !shows.swings(),
            outline: shows.swings(),
            amplify: shows.is_true_size().then_some(1.0),
            ..Picture::default()
        };
        let last = solved.fields.steps.len().saturating_sub(1);
        let both = match shows {
            Shows::Stress | Shows::Largest => Some([Shown::VonMises, Shown::Displacement]),
            // Of the state or moment that says most.
            Shows::Yielding(_) => {
                let all = [Shown::VonMises, Shown::PlasticStrain, Shown::Displacement];
                let told = self.values(of).map_or(0, |v| v.telling_step());
                let step = told.min(last);
                let named = |s| (self.t(name_of(s, false)).to_owned(), picture(s, step));
                return all.map(named).to_vec();
            }
            Shows::Flow => Some([Shown::Speed, Shown::FlowPressure]),
            // The first motions, or the step that says most.
            Shows::Form(_) if shows.swings() => None,
            Shows::Form(_) => {
                let told = self.values(of).map_or(0, |v| v.telling_step());
                let step = told.min(last);
                let named = |s: Shown| (self.t(name_of(s, false)).to_owned(), picture(s, step));
                // Not every study of the kind looks for all of them.
                let own = solved.fields.steps.get(step);
                let known = |s: &Shown| own.is_some_and(|step| has_values(step, *s));
                let all = shows.fields().iter().copied();
                return all.filter(known).map(named).collect();
            }
            Shows::Life | Shows::LifeTurning => Some([Shown::FatigueSafety, Shown::Life]),
            // Those of what a kind shows by itself.
            Shows::Heat if last == 0 => Some([Shown::Temperature, Shown::HeatFlux]),
            Shows::Heat | Shows::HeatOfCurrent => {
                let name = self.t(name_of(Shown::Temperature, false)).to_owned();
                return vec![(name, picture(Shown::Temperature, last))];
            }
            Shows::Shapes => None,
        };
        // Of a flow over time its end.
        let step = if shows == Shows::Flow { last } else { 0 };
        if let Some(both) = both {
            return both
                .map(|s| (self.t(name_of(s, false)).to_owned(), picture(s, step)))
                .to_vec();
        }
        let steps = solved.fields.steps.iter().enumerate();
        let mode = |(i, step): (usize, &crate::analysis_fields::Step)| {
            let own = of.study.kind.about().gives.step;
            let (what, quantity) = own.unwrap_or(("ana_mode", Q::Real));
            let at = self.f.result(quantity, step.at);
            let name = format!("{} {}: {at}", self.t(what), i + 1);
            (name, picture(Shown::Displacement, i))
        };
        steps.take(MODES_SHOWN).map(mode).collect()
    }

    pub(super) fn figures(&self, of: &Of) -> Vec<Block> {
        if !self.is_current(of) {
            return Vec::new();
        }
        let Some(solved) = &of.solved else {
            let lost = is_picture_lost(self.a, of.study, self.sources);
            let said = lost.then(|| note(Level::Warning, self.t("ana_note_no_fields")));
            return said.into_iter().collect();
        };
        let kept = of
            .study
            .pictures()
            .map(|(k, p)| (k.name.clone(), p.clone()));
        let mut all: Vec<(String, Picture)> = kept.collect();
        if all.is_empty() {
            all = self.usual(of, solved);
        }
        let mut out = Vec::new();
        for (name, picture) in all {
            let other = picture
                .against
                .and_then(|held| Solved::of(self.a, self.a.study(held.study)?, self.sources));
            // Without the other study it would be another picture.
            let scene = (picture.against.is_none() || other.is_some())
                .then(|| {
                    draw(
                        solved,
                        &picture,
                        other.as_ref(),
                        &self.words(),
                        Ground::Light,
                    )
                })
                .flatten();
            let times = picture.amplify;
            let times = times.unwrap_or_else(|| solved.proposed_scale(picture.step));
            let caption = self.caption(&name, &picture, times);
            let figure = scene.and_then(|s| self.scene_figure(caption, &s, times, picture.cut));
            out.push(figure.unwrap_or_else(|| {
                let text = format!("{name}: {}", self.t("ana_note_no_picture"));
                note(Level::Warning, text)
            }));
        }
        out
    }

    fn caption(&self, name: &str, picture: &Picture, times: f64) -> String {
        let shown = title_of(picture, self.lang);
        let shown = shown.as_str();
        let times = self.f.result_number(Q::Real, times);
        let own = self.with("ana_rep_caption", &[shown, &times]);
        if name == shown {
            own
        } else {
            format!("{name}. {own}")
        }
    }

    pub(super) fn scene_figure(
        &self,
        caption: String,
        scene: &Scene,
        times: f64,
        cut: Option<CutAt>,
    ) -> Option<Block> {
        let shot = shot(scene, times, cut)?;
        let mut out = kangal_report::Picture::new(caption, shot.png);
        let labels = shot.labels.into_iter();
        out.labels = labels.map(|(at, text)| PictureLabel { at, text }).collect();
        let scale = scene.legend.as_ref().filter(|_| scene.is_coloured());
        out.scale = scale.map(|l| colour_scale(l, scene.scale.range));
        Some(out.into())
    }
}
