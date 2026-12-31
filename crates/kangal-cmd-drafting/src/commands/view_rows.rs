// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows that say what a view shows (docs/design/
//! product-drawing-options.md): hidden lines first, and under More axes,
//! centre marks, threads, tangent edges, label and alignment, with a
//! section's hatching, depth and the parts it leaves whole. The view
//! commands and View Properties show the same rows.

use super::dim_rows::{choice, flag};
use super::view_part_rows::PartRows;
use crate::command::{more_heading, Cx, Field, FieldValue, ListRow};
use crate::drawing::{View, ViewKind};
use crate::drawing_view_look::{HatchLook, TangentEdges, ViewDress, ViewLook};

/// The list of the parts a section can leave whole.
const UNCUT: &str = "f_drw_uncut";

/// What a view shows, as its dialog holds it.
#[derive(Clone, Debug, Default)]
pub(super) struct ViewRows {
    pub dress: ViewDress,
    section: bool,
    /// A view cut open (`drawing_shape::Opening`): it has hatching too.
    opened: bool,
    /// The parts of the product shown, by part number.
    parts: Vec<String>,
    /// How the product stands in it.
    of_parts: PartRows,
}

fn length(key: &'static str, v: f64) -> Field {
    Field {
        key,
        value: FieldValue::Length(v),
    }
}

impl ViewRows {
    /// What the next view made by command `id` starts with: what the options
    /// say, then the last one's dress, but its depth and whole parts, which are of one section.
    pub fn remembered(cx: &Cx, id: &'static str, section: bool) -> ViewRows {
        let last = cx.memory.drafting.views.get(id).cloned();
        let dress = last.unwrap_or_else(|| {
            let mut dress = crate::settings::view_dress(&cx.options);
            // The rule of drawing: a rib cut along is not hatched.
            dress.look.ribs_whole = section;
            dress
        });
        ViewRows {
            dress,
            section,
            of_parts: PartRows {
                picture: id == "drw_isometric_view",
                plain: !section,
                ..PartRows::default()
            },
            ..ViewRows::default()
        }
    }

    pub fn remember(&self, cx: &mut Cx, id: &'static str) {
        let mut dress = self.dress.clone();
        dress.look = ViewLook {
            depth: None,
            uncut: Vec::new(),
            unfolded: false,
            scene: None,
            second: None,
            parts: Vec::new(),
            edges: Vec::new(),
            corner: None,
            ..dress.look
        };
        cx.memory.drafting.views.insert(id, dress);
    }

    pub fn of(cx: &Cx, v: &View) -> ViewRows {
        let dress = ViewDress::of(v);
        let mut out = ViewRows {
            section: matches!(v.kind, ViewKind::Section { .. }),
            opened: !v.shape.openings.is_empty(),
            dress,
            parts: Vec::new(),
            of_parts: PartRows {
                picture: matches!(v.kind, ViewKind::Isometric { .. }),
                plain: !matches!(v.kind, ViewKind::Section { .. }) && v.shape.openings.is_empty(),
                ..PartRows::default()
            },
        };
        out.show_parts(cx, v.source.as_deref());
        out
    }

    /// Lists the parts of document `source`.
    pub fn show_parts(&mut self, cx: &Cx, source: Option<&str>) {
        self.parts = source
            .and_then(|s| cx.drawing.get(s))
            .map(|r| r.bom.iter().map(|b| b.part_number.clone()).collect())
            .unwrap_or_default();
        self.of_parts.show(cx, source, &self.dress.look);
        // One the product no longer holds can still be taken off.
        for n in &self.dress.look.uncut {
            if !self.parts.contains(n) {
                self.parts.push(n.clone());
            }
        }
    }

    /// Does the view use one of the rows under More?
    pub fn refined(&self) -> bool {
        let d = &self.dress;
        let plain = ViewLook {
            ribs_whole: self.section && d.look.ribs_whole,
            ..ViewLook::default()
        };
        d.axes || d.center_marks || d.threads || d.look != plain
    }

    pub fn fields(&self, out: &mut Vec<Field>) {
        let (d, l) = (&self.dress, &self.dress.look);
        out.push(flag("f_drw_hidden_lines", d.hidden_lines));
        if self.section {
            out.push(flag("f_drw_cut_only", l.cut_only));
        }
        out.extend([
            more_heading(),
            flag("f_drw_axes", d.axes),
            flag("f_drw_center_marks", d.center_marks),
            flag("f_drw_threads", d.threads),
            choice(
                "f_drw_tangent",
                TangentEdges::KEYS,
                TangentEdges::ALL
                    .iter()
                    .position(|t| *t == l.tangent)
                    .unwrap_or(0),
            ),
            flag("f_drw_no_label", l.no_label),
            flag("f_drw_free", l.free),
        ]);
        if !l.unfolded {
            self.of_parts.fields(l, out);
        }
        // Whatever is cut has hatching.
        let hatched = self.section || self.opened;
        if !hatched && l.corner.is_none() {
            return;
        }
        if self.section {
            out.push(length("f_drw_depth", l.depth.unwrap_or(0.0)));
        }
        out.extend([
            Field {
                key: "f_drw_hatch_angle",
                value: FieldValue::Angle(l.hatch.angle.to_radians()),
            },
            length("f_drw_hatch_spacing", l.hatch.spacing),
            flag("f_drw_hatch_parts", l.hatch.per_part),
            flag("f_drw_hatch_black", l.hatch.thin_black),
        ]);
        if hatched {
            out.push(flag("f_drw_ribs_whole", l.ribs_whole));
        }
        if !self.parts.is_empty() {
            out.push(Field {
                key: UNCUT,
                value: FieldValue::List {
                    rows: self.parts.len(),
                    selected: None,
                },
            });
        }
    }

    pub fn set_field(&mut self, key: &str, value: FieldValue) {
        let d = &mut self.dress;
        if self.of_parts.set(&mut d.look, key, &value) {
            return;
        }
        match (key, value) {
            ("f_drw_hidden_lines", FieldValue::Bool(b)) => d.hidden_lines = b,
            ("f_drw_axes", FieldValue::Bool(b)) => d.axes = b,
            ("f_drw_center_marks", FieldValue::Bool(b)) => d.center_marks = b,
            ("f_drw_threads", FieldValue::Bool(b)) => d.threads = b,
            ("f_drw_tangent", FieldValue::Choice { selected, .. }) => {
                d.look.tangent = TangentEdges::ALL[selected.min(2)]
            }
            ("f_drw_no_label", FieldValue::Bool(b)) => d.look.no_label = b,
            ("f_drw_free", FieldValue::Bool(b)) => d.look.free = b,
            ("f_drw_cut_only", FieldValue::Bool(b)) => d.look.cut_only = b,
            ("f_drw_depth", FieldValue::Length(v)) => d.look.depth = Some(v).filter(|v| *v > 0.0),
            ("f_drw_hatch_angle", FieldValue::Angle(a)) => {
                // A whole number of degrees stays one.
                d.look.hatch.angle = (a.to_degrees() * 1e6).round() / 1e6
            }
            ("f_drw_hatch_spacing", FieldValue::Length(v)) => {
                d.look.hatch.spacing = if v > 0.0 {
                    v
                } else {
                    HatchLook::default().spacing
                }
            }
            ("f_drw_hatch_parts", FieldValue::Bool(b)) => d.look.hatch.per_part = b,
            ("f_drw_hatch_black", FieldValue::Bool(b)) => d.look.hatch.thin_black = b,
            ("f_drw_ribs_whole", FieldValue::Bool(b)) => d.look.ribs_whole = b,
            (UNCUT, FieldValue::List { selected, .. }) => self.select_row(UNCUT, selected),
            _ => {}
        }
    }

    pub fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != UNCUT {
            return self.of_parts.rows(&self.dress.look, key);
        }
        self.parts
            .iter()
            .map(|n| {
                let whole = self.dress.look.uncut.contains(n);
                ListRow {
                    key: UNCUT,
                    items: Vec::new(),
                    text: Some(format!("{n}: {}", if whole { "whole" } else { "cut" })),
                }
            })
            .collect()
    }

    /// A click on a part: cut or left whole in turn.
    pub fn select_row(&mut self, key: &str, row: Option<usize>) {
        if self.of_parts.select(&mut self.dress.look, key, row) || key != UNCUT {
            return;
        }
        let Some(n) = row.and_then(|i| self.parts.get(i)) else {
            return;
        };
        let uncut = &mut self.dress.look.uncut;
        match uncut.iter().position(|u| u == n) {
            Some(i) => {
                uncut.remove(i);
            }
            None => uncut.push(n.clone()),
        }
    }
}
