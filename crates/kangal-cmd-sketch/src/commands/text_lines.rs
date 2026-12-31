// SPDX-License-Identifier: AGPL-3.0-or-later
//! Text: a line of text as outlines of sketch elements, to pad, pocket or
//! engrave (docs/design/sketch-text.md). The letters hold together with a
//! construction base line, so they are placed and turned as one.

use crate::acting::is_other_beside_person;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::constrain::on_current_branch;
use crate::geom2;
use crate::linked_files::in_network;
use crate::sketch::{ConstraintKind, ElementRole, Ref, Sketch, SketchEntity};
use crate::text_outline::{line, Outline, OWN_FONT};
use glam::DVec2;

const TEXT: &str = "txt_text";
const HEIGHT: &str = "txt_height";
const SPACING: &str = "txt_spacing";
const AT: &str = "txt_at";
const H: &str = "txt_h";
const V: &str = "txt_v";
const ANGLE: &str = "txt_angle";
const ALIGN: &str = "txt_align";
const ALIGNS: [&str; 3] = ["txt_left", "txt_middle", "txt_right"];
const FONT: &str = "txt_font";
const TOGETHER: &str = "txt_together";
const NOTE: &str = "txt_note";

/// Longer texts make sketches too large to solve while they are drawn.
const MOST_LETTERS: usize = 60;

pub struct TextLines {
    text: String,
    height: f64,
    spacing: f64,
    /// The point of the sketch it stands on.
    anchor: Option<Ref>,
    at: DVec2,
    angle: f64,
    align: usize,
    /// The file of another font than the program's own, and its content.
    path: String,
    font: Option<Vec<u8>>,
    together: bool,
    /// The outlines from the origin along +x, and their width.
    made: Vec<Outline>,
    width: f64,
    refused: Option<&'static str>,
}

impl Default for TextLines {
    fn default() -> Self {
        TextLines {
            text: String::new(),
            height: 10.0,
            spacing: 0.0,
            anchor: None,
            at: DVec2::ZERO,
            angle: 0.0,
            align: 0,
            path: String::new(),
            font: None,
            together: true,
            made: Vec::new(),
            width: 0.0,
            refused: None,
        }
    }
}

impl TextLines {
    fn set(&mut self) {
        let font = self.font.as_deref().unwrap_or(OWN_FONT);
        match line(font, &self.text, self.height, self.spacing) {
            Ok(made) => {
                self.made = made.outlines;
                self.width = made.width;
                self.refused = None;
            }
            Err(e) => {
                self.made.clear();
                self.refused = Some(e);
            }
        }
    }

    /// Where a point of the line stands in the sketch.
    fn placed(&self, p: DVec2) -> DVec2 {
        let back = [0.0, 0.5, 1.0][self.align] * self.width;
        self.at + DVec2::from_angle(self.angle).rotate(p - DVec2::new(back, 0.0))
    }

    fn outlines(&self) -> Vec<Outline> {
        let place = |c: &SketchEntity| geom2::map_curve(c, |p| self.placed(p), false);
        self.made
            .iter()
            .map(|o| o.iter().map(place).collect())
            .collect()
    }

    fn make(&self, s: &mut Sketch, role: ElementRole) {
        let mut set = Vec::new();
        for outline in self.outlines() {
            let ids: Vec<_> = outline
                .into_iter()
                .map(|c| {
                    let id = s.add(c);
                    s.set_role(id, role);
                    id
                })
                .collect();
            if self.together {
                set.extend(ids.iter().map(|id| Ref::curve(*id)));
                continue;
            }
            for (k, id) in ids.iter().enumerate() {
                s.constrain(ConstraintKind::Coincident {
                    a: Ref::end(*id),
                    b: Ref::start(ids[(k + 1) % ids.len()]),
                });
            }
        }
        if !self.together {
            return;
        }
        let base = s.add(SketchEntity::Line {
            a: self.placed(DVec2::ZERO),
            b: self.placed(DVec2::new(self.width, 0.0)),
        });
        s.set_role(base, ElementRole::Construction);
        set.push(Ref::curve(base));
        let kind = on_current_branch(
            s,
            ConstraintKind::FixTogether {
                elements: set,
                values: Vec::new(),
            },
        );
        s.constrain(kind);
        // The text stands on the point picked, and level when it was typed so.
        let mut wishes = Vec::new();
        if let Some(anchor) = self.anchor {
            wishes.push(match self.align {
                0 => ConstraintKind::Coincident {
                    a: Ref::start(base),
                    b: anchor,
                },
                1 => ConstraintKind::Midpoint {
                    point: anchor,
                    line: Ref::curve(base),
                },
                _ => ConstraintKind::Coincident {
                    a: Ref::end(base),
                    b: anchor,
                },
            });
        }
        let line = Ref::curve(base);
        if self.angle.sin().abs() <= 1.0e-12 {
            wishes.push(ConstraintKind::Horizontal { line });
        } else if self.angle.cos().abs() <= 1.0e-12 {
            wishes.push(ConstraintKind::Vertical { line });
        }
        for kind in wishes {
            crate::auto_constraint::add(s, kind);
        }
    }
}

impl Command for TextLines {
    fn id(&self) -> &'static str {
        "sketch_text"
    }

    fn prompt(&self) -> &'static str {
        "prompt_sketch_text"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::SketchGeometry),
            point: true,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut out = vec![
            row(TEXT, FieldValue::Edit),
            row(HEIGHT, FieldValue::Length(self.height)),
            row(
                AT,
                FieldValue::Slot {
                    filled: self.anchor.map(Pick::Sketch),
                    active: true,
                },
            ),
        ];
        if self.anchor.is_none() {
            out.push(row(H, FieldValue::Length(self.at.x)));
            out.push(row(V, FieldValue::Length(self.at.y)));
        }
        out.extend([
            row(ANGLE, FieldValue::Angle(self.angle)),
            row(
                ALIGN,
                FieldValue::Choice {
                    options: &ALIGNS,
                    selected: self.align,
                },
            ),
            row(SPACING, FieldValue::Length(self.spacing)),
            row(FONT, FieldValue::Edit),
            row(TOGETHER, FieldValue::Bool(self.together)),
        ]);
        if let Some(why) = self.refused {
            out.push(row(NOTE, FieldValue::Info(why)));
        }
        out
    }

    fn live_text(&self, key: &str) -> bool {
        key == TEXT
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            TEXT => self.text.clone(),
            FONT => self.path.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            TEXT => {
                if text.chars().count() > MOST_LETTERS {
                    return Err("err_text_long");
                }
                text.clone_into(&mut self.text);
            }
            FONT => {
                let path = text.trim().trim_matches('"');
                self.font = if path.is_empty() {
                    None
                } else {
                    // Only the person sends their name to another computer.
                    if is_other_beside_person() && in_network(path) {
                        return Err("err_text_file");
                    }
                    let bytes = std::fs::read(path).map_err(|_| "err_text_file")?;
                    // Checked before it takes the place of the one in use.
                    line(&bytes, "", self.height, 0.0)?;
                    Some(bytes)
                };
                path.clone_into(&mut self.path);
            }
            _ => return Ok(()),
        }
        self.set();
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (HEIGHT, FieldValue::Length(v)) if v.is_finite() && v > 0.0 => self.height = v,
            (SPACING, FieldValue::Length(v)) if v.is_finite() => self.spacing = v,
            (H, FieldValue::Length(v)) if v.is_finite() => self.at.x = v,
            (V, FieldValue::Length(v)) if v.is_finite() => self.at.y = v,
            (ANGLE, FieldValue::Angle(v)) if v.is_finite() => self.angle = v,
            (ALIGN, FieldValue::Choice { selected, .. }) => {
                self.align = selected.min(ALIGNS.len() - 1);
            }
            (TOGETHER, FieldValue::Bool(on)) => self.together = on,
            (AT, FieldValue::Slot { filled: None, .. }) => self.anchor = None,
            _ => return,
        }
        self.set();
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let sketch = cx.active_sketch.and_then(|s| cx.doc.sketch(s));
        if let (SelItem::Point { at, .. }, Some(s)) = (item, sketch) {
            if let Some(p) = s.point(at) {
                self.anchor = Some(*at);
                self.at = p;
            }
        }
        Flow::Continue
    }

    fn point(&mut self, _cx: &mut Cx, p: DVec2) -> Flow {
        self.anchor = None;
        self.at = p;
        Flow::Continue
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        self.outlines().into_iter().flatten().collect()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some(why) = self.refused {
            return Err(why);
        }
        if self.made.is_empty() {
            return Err("err_text_empty");
        }
        let role = match cx.element_mode {
            ElementRole::Axis => ElementRole::Standard,
            role => role,
        };
        cx.doc.checkpoint();
        if let Some(s) = cx.active_sketch.and_then(|id| cx.doc.sketch_mut(id)) {
            self.make(s, role);
        }
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}
