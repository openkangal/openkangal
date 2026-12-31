// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketch Analysis (INSPECT): lists the profiles of the sketch being edited and
//! what keeps them from being usable, shows a chosen entry in the view and
//! repairs it. The checks are `sketch_analysis::analyse`; this is only the
//! dialog around them.
use super::{loose_ends, sketch_repair};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem, ViewRequest,
};
use crate::constrain;
use crate::doc::FeatureId;
use crate::sketch::{ElementId, Ref, Sketch};
use crate::sketch_analysis::{self, analyse_in, Analysis, Problem};
use glam::DVec2;

/// The row the user chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chosen {
    Profile(usize),
    Problem(usize),
}

#[derive(Default)]
pub struct SketchAnalysis {
    /// Started outside the Sketcher: it opens the sketch to analyse.
    outside: bool,
    sketch: Option<FeatureId>,
    analysis: Analysis,
    chosen: Option<Chosen>,
}

fn items(ids: &[ElementId]) -> Vec<Pick> {
    ids.iter().map(|id| Pick::Sketch(Ref::curve(*id))).collect()
}

impl SketchAnalysis {
    /// The tool of the part workbenches: on the selected sketch, or the one
    /// picked next, which it opens.
    pub fn of_part() -> Self {
        SketchAnalysis {
            outside: true,
            ..Default::default()
        }
    }

    fn open(&mut self, cx: &mut Cx, id: FeatureId) -> Result<(), &'static str> {
        self.analysis = analyse_in(&cx.doc, id).ok_or("err_no_sketch")?;
        cx.enter_sketch(id);
        if cx.active_sketch != Some(id) {
            return Err("err_no_sketch");
        }
        self.sketch = Some(id);
        Ok(())
    }

    fn problem(&self) -> Option<&Problem> {
        match self.chosen? {
            Chosen::Problem(i) => self.analysis.problems.get(i),
            Chosen::Profile(_) => None,
        }
    }

    /// Selects the elements (and points) of the chosen row, which the view
    /// highlights, and asks the view to show them.
    #[allow(clippy::type_complexity)]
    fn show(&mut self, cx: &mut Cx, chosen: Option<Chosen>) {
        self.chosen = chosen;
        cx.selection.clear();
        let (Some(chosen), Some(id)) = (chosen, self.sketch) else {
            return;
        };
        let Some(sketch) = cx.doc.sketch(id) else {
            return;
        };
        let (elements, points, at): (Vec<ElementId>, Vec<(Option<Ref>, DVec2)>, Vec<DVec2>) =
            match chosen {
                Chosen::Profile(i) => match self.analysis.profiles.get(i) {
                    Some(p) => (
                        p.elements.clone(),
                        p.open_ends.iter().map(|e| (Some(e.0), e.1)).collect(),
                        Vec::new(),
                    ),
                    None => return,
                },
                Chosen::Problem(i) => match self.analysis.problems.get(i) {
                    Some(p) => (p.elements.clone(), p.points.clone(), vec![p.at]),
                    None => return,
                },
            };
        let (min, max) = sketch_analysis::bounds(
            sketch,
            &elements,
            &points.iter().map(|p| p.1).chain(at).collect::<Vec<DVec2>>(),
        );
        for e in &elements {
            cx.selection.push(SelItem::Element { sketch: id, id: *e });
        }
        for r in points.iter().filter_map(|p| p.0) {
            cx.selection.push(SelItem::Point { sketch: id, at: r });
        }
        cx.request_view(ViewRequest::ReframeSketch { min, max });
    }

    /// The next (or previous) problem after the chosen one, cycling.
    fn step(&mut self, cx: &mut Cx, forward: bool) {
        let n = self.analysis.problems.len();
        if n == 0 {
            return;
        }
        let at = match self.chosen {
            Some(Chosen::Problem(i)) if forward => (i + 1) % n,
            Some(Chosen::Problem(i)) => (i + n - 1) % n,
            _ if forward => 0,
            _ => n - 1,
        };
        self.show(cx, Some(Chosen::Problem(at)));
    }

    /// Runs `repair` on the sketch as one undo step.
    fn repaired(&mut self, cx: &mut Cx, repair: impl FnOnce(&mut Sketch)) {
        let Some(id) = self.sketch else { return };
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(id) {
            repair(s);
        }
        // The old row is gone or changed; the list is recomputed in `sync`.
        self.chosen = None;
        cx.selection.clear();
    }
}

impl Command for SketchAnalysis {
    fn id(&self) -> &'static str {
        if self.outside {
            "analyse_sketch"
        } else {
            "sketch_analysis"
        }
    }

    fn prompt(&self) -> &'static str {
        if self.sketch.is_none() {
            "prompt_analyse_sketch"
        } else {
            "prompt_sketch_analysis"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: self.sketch.is_none().then_some(SelFilter::Sketch),
            dialog: true,
            ..Default::default()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.outside {
            let picked = cx.selection.iter().find_map(|i| match i {
                SelItem::Feature(id) if cx.doc.sketch(*id).is_some() => Some(*id),
                _ => None,
            });
            if let Some(id) = picked {
                self.open(cx, id)?;
            }
            return Ok(Flow::Continue);
        }
        let id = cx.active_sketch.ok_or("err_no_sketch")?;
        self.analysis = analyse_in(&cx.doc, id).ok_or("err_no_sketch")?;
        self.sketch = Some(id);
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let (None, SelItem::Feature(id)) = (self.sketch, item) {
            // One that cannot be opened leaves the box waiting.
            let _ = self.open(cx, *id);
        }
        Flow::Continue
    }

    fn sync(&mut self, cx: &mut Cx) {
        let Some(analysis) = self.sketch.and_then(|id| analyse_in(&cx.doc, id)) else {
            return;
        };
        self.analysis = analysis;
        let valid = match self.chosen {
            Some(Chosen::Profile(i)) => i < self.analysis.profiles.len(),
            Some(Chosen::Problem(i)) => i < self.analysis.problems.len(),
            None => true,
        };
        if !valid {
            self.chosen = None;
        }
    }

    fn fields(&self) -> Vec<Field> {
        if self.sketch.is_none() {
            return vec![Field {
                key: "f_analysed",
                value: FieldValue::Slot {
                    filled: None,
                    active: true,
                },
            }];
        }
        let a = &self.analysis;
        let button = |key, enabled| Field {
            key,
            value: FieldValue::Button { enabled },
        };
        let problem = self.problem();
        let mut out = vec![Field {
            key: "f_result",
            value: FieldValue::Info(if a.profiles.is_empty() && a.problems.is_empty() {
                "analysis_empty"
            } else if a.problems.is_empty() {
                "analysis_clean"
            } else {
                "analysis_problems"
            }),
        }];
        if !a.profiles.is_empty() {
            out.push(Field {
                key: "f_profiles",
                value: FieldValue::List {
                    rows: a.profiles.len(),
                    selected: match self.chosen {
                        Some(Chosen::Profile(i)) => Some(i),
                        _ => None,
                    },
                },
            });
        }
        if !a.problems.is_empty() {
            out.push(Field {
                key: "f_problems",
                value: FieldValue::List {
                    rows: a.problems.len(),
                    selected: match self.chosen {
                        Some(Chosen::Problem(i)) => Some(i),
                        _ => None,
                    },
                },
            });
        }
        let has_targets = problem.is_some_and(|p| !p.targets().is_empty());
        out.push(button("f_to_construction", has_targets));
        out.push(button("f_delete", has_targets));
        out.push(button("f_close", problem.is_some_and(Problem::can_close)));
        out.push(button(
            "f_trim_loose",
            problem.is_some_and(loose_ends::may_trim),
        ));
        out.push(button(
            "f_repair_all",
            sketch_repair::has_obvious(&a.problems),
        ));
        out.push(button("f_show_constraints", true));
        out.push(button("f_prev_problem", !a.problems.is_empty()));
        out.push(button("f_next_problem", !a.problems.is_empty()));
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            "f_profiles" => self
                .analysis
                .profiles
                .iter()
                .map(|p| ListRow {
                    key: match (p.closed, p.depth) {
                        (false, _) => "profile_open",
                        (true, 0) => "profile_closed",
                        (true, _) => "profile_hole",
                    },
                    items: items(&p.elements),
                    text: None,
                })
                .collect(),
            "f_problems" => self
                .analysis
                .problems
                .iter()
                .map(|p| ListRow {
                    key: p.kind.key(),
                    items: items(&p.elements),
                    text: None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        let chosen = row.and_then(|i| match key {
            "f_profiles" if i < self.analysis.profiles.len() => Some(Chosen::Profile(i)),
            "f_problems" if i < self.analysis.problems.len() => Some(Chosen::Problem(i)),
            _ => None,
        });
        self.show(cx, chosen);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "f_next_problem" => self.step(cx, true),
            "f_prev_problem" => self.step(cx, false),
            "f_to_construction" | "f_delete" => {
                let targets = self.problem().map(Problem::targets).unwrap_or_default();
                if targets.is_empty() {
                    return Err("err_no_repair");
                }
                let delete = key == "f_delete";
                self.repaired(cx, |s| {
                    for id in targets {
                        if delete {
                            s.remove(id);
                        } else {
                            s.set_role(id, crate::sketch::ElementRole::Construction);
                        }
                    }
                });
            }
            // The symbols can hide the ends looked for.
            "f_show_constraints" => {
                let shown = cx.grid.show_geometric || cx.grid.show_dimensional;
                cx.grid.show_geometric = !shown;
                cx.grid.show_dimensional = !shown;
            }
            "f_trim_loose" => {
                let fixed = self
                    .sketch
                    .zip(self.problem())
                    .and_then(|(id, p)| loose_ends::trim(cx.doc.sketch(id)?, p))
                    .ok_or("err_no_loose_end")?;
                self.repaired(cx, |s| *s = fixed);
            }
            "f_repair_all" => {
                let fixed = self
                    .sketch
                    .and_then(|id| sketch_repair::repair_all(cx.doc.sketch(id)?))
                    .ok_or("err_no_repair")?;
                self.repaired(cx, |s| *s = fixed);
            }
            "f_close" => {
                let (Some(problem), Some(id)) = (self.problem().cloned(), self.sketch) else {
                    return Err("err_no_repair");
                };
                // Try it on a copy: a gap between ends the constraints hold
                // apart cannot be closed, and nothing should change then.
                let Some(mut trial) = cx.doc.sketch(id).cloned() else {
                    return Err("err_no_sketch");
                };
                if !sketch_analysis::close(&mut trial, &problem) {
                    return Err("err_no_repair");
                }
                if !constrain::solve(&mut trial, &[]).conflicting.is_empty() {
                    return Err("err_cannot_close");
                }
                self.repaired(cx, |s| *s = trial);
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }
}
