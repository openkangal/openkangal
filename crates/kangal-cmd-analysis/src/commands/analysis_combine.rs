// SPDX-License-Identifier: AGPL-3.0-or-later
//! Load Combination study (docs/design/analysis-options.md, "Cases"): the solutions
//! of cases on the current mesh, each so many times, added up. A row for
//! each case that can go in, and the factor of the chosen row; 0 leaves the
//! case out. Worst Case (docs/design/worst-case.md) is set up the same way; there
//! every case is taken unless it is left out.

use super::analysis_cases::text_row;
use super::analysis_setup::{write, NO_ANALYSIS};
use crate::analysis::{Analysis, Filled, Input, ItemId, Study, StudyKind, SOLUTION, WORST};
use crate::analysis_state::current_mesh;
use crate::command::{number_text, Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::Lang;

const NAME: &str = "f_ana_case_name";
const PARTS: &str = "f_ana_parts";
const FACTOR: &str = "f_ana_factor";

pub struct CombinedCase {
    kind: StudyKind,
    editing: Option<ItemId>,
    name: String,
    /// The cases that can go in, with their names and factors.
    parts: Vec<(ItemId, String, f64)>,
    row: usize,
    mesh: ItemId,
}

/// Can `from` go into a case of `kind` on `mesh`? One that takes in study
/// `own` itself cannot.
fn can_go_in(
    a: &Analysis,
    kind: StudyKind,
    from: &Study,
    mesh: ItemId,
    own: Option<ItemId>,
) -> bool {
    let circle = own.is_some_and(|own| a.depends(from, own));
    let feeds = kind.about().feeds.iter();
    let mut whole = feeds.filter(|f| f.what == SOLUTION);
    whole.any(|f| f.fits(from, mesh)) && !circle
}

impl Default for CombinedCase {
    fn default() -> CombinedCase {
        CombinedCase::of(StudyKind::Combined)
    }
}

impl CombinedCase {
    fn of(kind: StudyKind) -> CombinedCase {
        CombinedCase {
            kind,
            editing: None,
            name: String::new(),
            parts: Vec::new(),
            row: 0,
            mesh: ItemId::default(),
        }
    }

    pub(crate) fn worst() -> CombinedCase {
        CombinedCase::of(StudyKind::Form(Filled::usual(&WORST)))
    }

    fn is_mine(&self, s: &Study) -> bool {
        s.kind.about().command == self.kind.about().command
    }

    fn inputs(&self) -> Vec<Input> {
        let used = self.parts.iter().filter(|p| p.2 != 0.0);
        used.map(|(from, _, factor)| Input {
            factor: *factor,
            ..Input::new(*from, SOLUTION)
        })
        .collect()
    }
}

impl Command for CombinedCase {
    fn id(&self) -> &'static str {
        self.kind.about().command
    }

    fn prompt(&self) -> &'static str {
        self.kind.about().prompt
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let edited = cx.analysis.edit.take();
        let taken = cx.analysis.take.take().map(|t| t.0);
        let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        let edited = edited
            .and_then(|id| a.study(id))
            .filter(|s| self.is_mine(s));
        self.editing = edited.map(|s| s.id);
        // The mesh whose cases are listed.
        let like = edited.or_else(|| a.study(taken?));
        self.mesh = like.map_or(current_mesh(a, &cx.analysis).id, |s| s.mesh);
        self.name = match edited {
            Some(s) => s.name.clone(),
            None => a.next_name(self.kind.base()),
        };
        let factor = |s: &Study| match edited {
            Some(e) => (e.inputs.iter().find(|i| i.from == s.id)).map_or(0.0, |i| i.factor),
            None if taken == Some(s.id) || self.kind != StudyKind::Combined => 1.0,
            // Which cases are added up is for the user to say.
            None => 0.0,
        };
        let parts = a.studies.iter();
        self.parts = parts
            .filter(|s| can_go_in(a, self.kind, s, self.mesh, self.editing))
            .map(|s| (s.id, s.name.clone(), factor(s)))
            .collect();
        if self.parts.is_empty() {
            return Err("err_ana_nothing_to_combine");
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let factor = self.parts.get(self.row).map_or(0.0, |p| p.2);
        vec![
            Field {
                key: NAME,
                value: FieldValue::Edit,
            },
            Field {
                key: PARTS,
                value: FieldValue::List {
                    rows: self.parts.len(),
                    selected: Some(self.row),
                },
            },
            Field {
                key: FACTOR,
                value: FieldValue::Number(factor),
            },
        ]
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        let text = |p: &(ItemId, String, f64)| format!("{} \u{d7} {}", number_text(p.2, 4), p.1);
        self.parts.iter().map(|p| text_row(text(p))).collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if let (PARTS, Some(row)) = (key, row.filter(|r| *r < self.parts.len())) {
            self.row = row;
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (FACTOR, FieldValue::Number(v)) = (key, value) {
            if let Some(p) = self.parts.get_mut(self.row).filter(|_| v.is_finite()) {
                p.2 = v;
            }
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            NAME => self.name.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == NAME {
            self.name = super::analysis_studies::free_name(cx, text, self.editing)?;
        }
        Ok(())
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(match self.inputs().is_empty() {
            true => Err("err_ana_no_parts"),
            false => Ok(()),
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.ok_ready().unwrap_or(Ok(()))?;
        let mut next = cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone();
        let id = match self.editing {
            Some(id) => id,
            None => next.add_study(self.kind, self.mesh, None),
        };
        if let Some(study) = next.study_mut(id) {
            study.name.clone_from(&self.name);
            study.inputs = self.inputs();
        }
        write(cx, next);
        cx.analysis.current = Some(id);
        Ok(Flow::Finish)
    }
}
