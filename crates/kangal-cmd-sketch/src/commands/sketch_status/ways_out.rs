// SPDX-License-Identifier: AGPL-3.0-or-later
//! The clashes of the sketch in Sketch Solving Status, with the ways out of
//! each (docs/design/sketch-clashes.md).

use crate::command::{number_text, Cx, Field, FieldValue, ListRow, SelItem};
use crate::commands::surplus;
use crate::constrain::{self, Clash, Member};
use crate::doc::FeatureId;
use crate::params::{fields::dimension_path, ParamRef};
use crate::sketch::{ConstraintId, ConstraintKind, Sketch};
use kangal_solve::Status;

pub(super) const LIST: &str = "f_clash";
const STATE: &str = "f_clash_state";
const FIT: &str = "f_clash_fit";
const READ_ONLY: &str = "f_clash_read_only";
const TAKE_OUT: &str = "f_clash_take_out";
/// The buttons of the ways out.
pub(super) const WAYS: [&str; 3] = [FIT, READ_ONLY, TAKE_OUT];

/// One constraint of a clash, as the list shows it.
struct Row {
    /// The number of its clash, from 1.
    clash: usize,
    name: String,
    angle: bool,
    member: Member,
}

#[derive(Default)]
pub(super) struct WaysOut {
    rows: Vec<Row>,
    chosen: Option<usize>,
    /// The sketch does not solve, and no clash was found.
    unexplained: bool,
}

fn is_angle(kind: &ConstraintKind) -> bool {
    matches!(
        kind,
        ConstraintKind::Angle { .. }
            | ConstraintKind::ArcAngle { .. }
            | ConstraintKind::Pattern { .. }
    )
}

impl WaysOut {
    pub fn of(sketch: &Sketch, status: Status) -> WaysOut {
        if status != Status::Inconsistent {
            return WaysOut::default();
        }
        let clashes: Vec<Clash> = constrain::clashes(sketch);
        let rows: Vec<Row> = clashes
            .iter()
            .enumerate()
            .flat_map(|(k, c)| c.members.iter().map(move |m| (k + 1, *m)))
            .filter_map(|(clash, member)| {
                let c = sketch.constraint(member.id)?;
                Some(Row {
                    clash,
                    name: c.name(),
                    angle: is_angle(&c.kind),
                    member,
                })
            })
            .collect();
        WaysOut {
            unexplained: rows.is_empty(),
            rows,
            chosen: None,
        }
    }

    fn row(&self) -> Option<&Row> {
        self.rows.get(self.chosen?)
    }

    pub fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        if self.unexplained {
            return vec![field(STATE, FieldValue::Info("clash_not_found"))];
        }
        if self.rows.is_empty() {
            return Vec::new();
        }
        let button = |key, enabled| field(key, FieldValue::Button { enabled });
        let sized = self.row().is_some_and(|r| r.member.fits.is_some());
        vec![
            field(
                LIST,
                FieldValue::List {
                    rows: self.rows.len(),
                    selected: self.chosen,
                },
            ),
            button(FIT, sized),
            button(READ_ONLY, sized),
            button(TAKE_OUT, self.chosen.is_some()),
        ]
    }

    pub fn rows(&self) -> Vec<ListRow> {
        let shown = |r: &Row, v: f64| match r.angle {
            true => format!("{}\u{b0}", number_text(v.to_degrees(), 4)),
            false => format!("{} mm", number_text(v, 4)),
        };
        self.rows
            .iter()
            .map(|r| ListRow {
                key: "",
                items: Vec::new(),
                text: Some(match r.member.fits {
                    Some((asked, fits)) => format!(
                        "{}) {}: {} -> {}",
                        r.clash,
                        r.name,
                        shown(r, asked),
                        shown(r, fits)
                    ),
                    None => format!("{}) {}", r.clash, r.name),
                }),
            })
            .collect()
    }

    /// Takes row `row`: its constraint is selected, so the view shows it.
    pub fn choose(&mut self, cx: &mut Cx, sketch: FeatureId, row: Option<usize>) {
        self.chosen = row.filter(|r| *r < self.rows.len());
        cx.selection.clear();
        if let Some(r) = self.row() {
            let id = r.member.id;
            cx.selection.push(SelItem::Constraint { sketch, id });
        }
    }

    /// The way out `key` for the chosen constraint, as one undo step. The
    /// sketch is solved after it: it moves once the last clash is gone.
    pub fn take(&self, cx: &mut Cx, sketch: FeatureId, key: &str) -> Result<(), &'static str> {
        let member = self.row().ok_or("err_clash_choose")?.member;
        let mut changed = cx.doc.sketch(sketch).ok_or("err_no_sketch")?.clone();
        match key {
            FIT => {
                let (_, fits) = member.fits.ok_or("err_clash_choose")?;
                let target = ParamRef::feature(sketch, dimension_path(member.id));
                if cx.doc.formula_of(&target).is_some() {
                    return Err("err_clash_formula");
                }
                set_value(&mut changed, member.id, fits);
            }
            READ_ONLY => surplus::set(&mut changed, member.id, false),
            _ => {
                changed.unconstrain(member.id);
            }
        }
        constrain::solve(&mut changed, &[]);
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(sketch) {
            *s = changed;
        }
        cx.selection.clear();
        Ok(())
    }
}

fn set_value(sketch: &mut Sketch, id: ConstraintId, value: f64) {
    if let Some(c) = sketch.constraints.iter_mut().find(|c| c.id == id) {
        c.kind.set_value(value);
    }
}
