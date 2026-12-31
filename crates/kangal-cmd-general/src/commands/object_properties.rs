// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edit > Properties: the Properties window of the selection
//! (docs/design/graphic-properties.md). It names a body, feature or sketch
//! and gives colour and opacity to bodies, features and faces and line
//! properties to sketches. The dialog edits a draft of the document's
//! graphics table; the view draws the draft while the dialog is open
//! (`Command::graphics_preview`); OK and Apply write it as one undo step,
//! Cancel drops it.

use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::Document;
use crate::graphics::{FaceLook, Graphics, GraphicsTable, LineType, LineWidth, DEFAULT_FILL};
use crate::properties_target::{kind_of, target_of, targets, Kind, Target};

pub const WIDTHS: &[&str] = &["gp_default", "gp_thin", "gp_medium", "gp_thick", "gp_mixed"];
pub const TYPES: &[&str] = &[
    "gp_default",
    "gp_solid",
    "gp_dashed",
    "gp_dotted",
    "gp_mixed",
];

pub struct ObjectProperties {
    targets: Vec<Target>,
    kind: Kind,
    /// The graphics table with the dialog's changes.
    draft: GraphicsTable,
    /// The table as the dialog found it, faces under the names of now.
    found: GraphicsTable,
    /// The name typed (single feature, body or sketch), applied with the rest.
    rename: Option<String>,
    /// The remark typed, applied with the rest, and the one it had.
    remark: Option<String>,
    had_remark: String,
    /// Display names of the targets, for the target row.
    label: String,
    /// The colours the targets inherit, read at the start (the first target).
    inherited_fill: Option<[u8; 3]>,
    /// What the look was taken from, and whether the next click gives it.
    from: Option<Pick>,
    taking: bool,
    /// Why the last click gave none.
    refusal: Option<&'static str>,
}

/// Is a thing of this kind drawn filled? The others are drawn as lines, or
/// not at all.
fn is_filled(kind: Kind) -> bool {
    matches!(kind, Kind::Body | Kind::Feature | Kind::Face)
}

impl ObjectProperties {
    pub fn new() -> Self {
        ObjectProperties {
            targets: Vec::new(),
            kind: Kind::Feature,
            draft: GraphicsTable::default(),
            found: GraphicsTable::default(),
            rename: None,
            remark: None,
            had_remark: String::new(),
            label: String::new(),
            inherited_fill: None,
            from: None,
            taking: false,
            refusal: None,
        }
    }

    /// How `t` is drawn, with `own` in the place of what it has.
    fn look(&self, doc: &Document, t: Target, own: Graphics) -> FaceLook {
        let mut table = self.draft.clone();
        match t {
            Target::Feature(id) => {
                table.set(id, own);
                table.look_over(own, doc.body_of(id).unwrap_or(id), id)
            }
            Target::Face(face) => {
                let body = doc.body_of(face.feature).unwrap_or(face.feature);
                table.look_over(own, body, face.feature)
            }
        }
    }

    /// Gives every target the look of `source`: a filled thing colour and
    /// transparency, lines their colour, thickness and type, a point its
    /// colour. False when they have nothing in common.
    fn take_look(&mut self, cx: &Cx, source: Target) -> bool {
        let kind = kind_of(cx, source);
        let lines = |k: Kind| matches!(k, Kind::Sketch | Kind::Point);
        if is_filled(kind) && is_filled(self.kind) {
            let from = self.look(&cx.doc, source, self.own(source));
            for t in self.targets.clone() {
                let own = self.own(t);
                let bare = Graphics {
                    fill: None,
                    opacity: None,
                    ..own
                };
                let inherited = self.look(&cx.doc, t, bare);
                self.store(t, GraphicsTable::filled_like(own, inherited, from));
            }
        } else if lines(kind) && lines(self.kind) {
            let from = self.own(source);
            let both_lines = kind == Kind::Sketch && self.kind == Kind::Sketch;
            self.edit(|g| {
                g.line_color = from.line_color;
                if both_lines {
                    g.line_width = from.line_width;
                    g.line_type = from.line_type;
                }
            });
        } else {
            return false;
        }
        true
    }

    fn own(&self, t: Target) -> Graphics {
        match t {
            Target::Feature(id) => self.draft.of(id),
            Target::Face(f) => self.draft.of_face(&f),
        }
    }

    fn store(&mut self, t: Target, g: Graphics) {
        match t {
            Target::Feature(id) => self.draft.set(id, g),
            Target::Face(f) => self.draft.set_face(f, g),
        }
    }

    /// Changes one value of every target.
    fn edit(&mut self, change: impl Fn(&mut Graphics)) {
        for t in self.targets.clone() {
            let mut g = self.own(t);
            change(&mut g);
            self.store(t, g);
        }
    }

    /// The common own value of the targets: `None` when they differ.
    fn common<T: PartialEq>(&self, get: impl Fn(&Graphics) -> Option<T>) -> Option<Option<T>> {
        let mut it = self.targets.iter().map(|t| get(&self.own(*t)));
        let first = it.next()?;
        it.all(|v| v == first).then_some(first)
    }

    /// The colour shown in the R, G, B rows of `own`: the value itself, or
    /// what the first target inherits.
    fn shown(&self, own: Option<[u8; 3]>, inherited: Option<[u8; 3]>) -> [u8; 3] {
        own.or(inherited).unwrap_or(DEFAULT_FILL)
    }

    /// A colour row (the colour picker): the common own colour, the inherited
    /// one while none is set, mixed when the targets differ.
    fn colour_row(
        &self,
        rows: &mut Vec<Field>,
        key: &'static str,
        value: Option<Option<[u8; 3]>>,
        inherited: Option<[u8; 3]>,
    ) {
        rows.push(Field {
            key,
            value: FieldValue::Colour {
                rgb: self.shown(value.flatten(), inherited),
                default: value == Some(None),
                mixed: value.is_none(),
                can_default: true,
            },
        });
    }

    /// Writes the draft and the new name as one undo step; nothing changed,
    /// nothing written.
    fn commit(&mut self, cx: &mut Cx) {
        let name = match (&self.rename, self.targets.as_slice()) {
            (Some(name), [Target::Feature(id)]) => {
                let current = cx.doc.feature(*id).map(|f| f.name.as_str());
                (current != Some(name.as_str())).then(|| (*id, name.clone()))
            }
            _ => None,
        };
        let graphics = self.draft != self.found;
        let remark = self.remark.take().filter(|r| *r != self.had_remark);
        if !graphics && name.is_none() && remark.is_none() {
            return;
        }
        cx.doc.checkpoint();
        if let (Some(text), [Target::Feature(id)]) = (remark, self.targets.as_slice()) {
            cx.doc.state.set_remark(*id, &text);
            self.had_remark = text;
        }
        if graphics {
            cx.doc.state.graphics = self.draft.clone();
            self.found = self.draft.clone();
        }
        if let Some((id, name)) = name {
            if let Some(f) = cx.doc.feature_mut(id) {
                f.name = name;
            }
        }
    }
}

impl Default for ObjectProperties {
    fn default() -> Self {
        Self::new()
    }
}

fn head(key: &'static str) -> Field {
    Field {
        key,
        value: FieldValue::Heading,
    }
}

fn choice(key: &'static str, options: &'static [&'static str], selected: usize) -> Field {
    Field {
        key,
        value: FieldValue::Choice { options, selected },
    }
}

impl Command for ObjectProperties {
    fn id(&self) -> &'static str {
        "object_properties"
    }

    fn prompt(&self) -> &'static str {
        if self.taking {
            "prompt_properties_look"
        } else {
            "prompt_object_properties"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: self.taking.then_some(SelFilter::Selectable),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.targets = targets(cx)?;
        self.kind = kind_of(cx, self.targets[0]);
        let shapes = cx.build.shapes.iter().map(|s| s.named());
        self.draft = cx.doc.state.graphics.renewed(shapes);
        self.found = self.draft.clone();
        let name_of = |t: &Target| {
            match t {
                Target::Feature(id) => cx.doc.feature(*id).map(|f| f.name.clone()),
                Target::Face(f) => Some(format!(
                    "{} / {:?}",
                    cx.doc.feature(f.feature).map_or("?", |x| x.name.as_str()),
                    f.role
                )),
            }
            .unwrap_or_default()
        };
        self.label = match self.targets.as_slice() {
            [one] => name_of(one),
            many => many.iter().map(name_of).collect::<Vec<_>>().join(", "),
        };
        if let [Target::Feature(id)] = self.targets.as_slice() {
            let own = cx.doc.state.remark(*id);
            self.had_remark = own.unwrap_or_default().to_owned();
        }
        // What the first target inherits when it sets nothing itself.
        self.inherited_fill = match self.targets[0] {
            Target::Face(face) => {
                let body = cx.doc.body_of(face.feature).unwrap_or(face.feature);
                let none = Graphics::default();
                self.draft.look_over(none, body, face.feature).color
            }
            Target::Feature(id) => {
                let body = cx.doc.body_of(id);
                let mut inherit = self.draft.clone();
                inherit.set(id, Graphics::default());
                body.and_then(|b| inherit.of(b).fill)
            }
        };
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![head("p_head_feature")];
        rows.push(Field {
            key: "p_target",
            value: FieldValue::Text,
        });
        if self.kind != Kind::Face && self.targets.len() == 1 {
            rows.push(Field {
                key: "p_name",
                value: FieldValue::Edit,
            });
            rows.push(Field {
                key: "p_remark",
                value: FieldValue::Edit,
            });
        }
        if self.kind != Kind::Set {
            rows.push(head("p_head_graphic"));
            rows.push(Field {
                key: "p_look_from",
                value: FieldValue::Slot {
                    filled: self.from,
                    active: self.taking,
                },
            });
        }
        if self.kind == Kind::Set {
            // A set has no look of its own: its members keep theirs.
        } else if self.kind == Kind::Point {
            let colour = self.common(|g| g.line_color);
            self.colour_row(&mut rows, "p_line_color", colour, None);
        } else if self.kind == Kind::Sketch {
            let colour = self.common(|g| g.line_color);
            self.colour_row(&mut rows, "p_line_color", colour, None);
            let width = match self.common(|g| g.line_width) {
                None => 4,
                Some(None) => 0,
                Some(Some(w)) => 1 + LineWidth::ALL.iter().position(|x| *x == w).unwrap_or(1),
            };
            rows.push(choice("p_line_width", WIDTHS, width));
            let line_type = match self.common(|g| g.line_type) {
                None => 4,
                Some(None) => 0,
                Some(Some(t)) => 1 + LineType::ALL.iter().position(|x| *x == t).unwrap_or(0),
            };
            rows.push(choice("p_line_type", TYPES, line_type));
        } else {
            let fill = self.common(|g| g.fill);
            self.colour_row(&mut rows, "p_fill", fill, self.inherited_fill);
            let opacity = self.common(|g| g.opacity);
            rows.push(Field {
                key: "p_transparency",
                value: FieldValue::Integer {
                    value: 100 - i64::from(opacity.flatten().unwrap_or(100)),
                    min: 0,
                    max: 100,
                },
            });
            rows.push(Field {
                key: "p_transparency_default",
                value: FieldValue::Button {
                    enabled: opacity != Some(None),
                },
            });
        }
        rows.push(Field {
            key: "p_apply",
            value: FieldValue::Button { enabled: true },
        });
        rows
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        // A colour from the picker, or back to the inherited one.
        let colour = |rgb: [u8; 3], default: bool| (!default).then_some(rgb);
        match (key, value) {
            ("p_look_from", FieldValue::Slot { filled, active }) => {
                self.taking = active;
                if filled.is_none() {
                    self.from = None;
                }
            }
            ("p_fill", FieldValue::Colour { rgb, default, .. }) => {
                self.edit(|g| g.fill = colour(rgb, default));
            }
            ("p_line_color", FieldValue::Colour { rgb, default, .. }) => {
                self.edit(|g| g.line_color = colour(rgb, default));
            }
            ("p_transparency", FieldValue::Integer { value, .. }) => {
                let opacity = 100 - value.clamp(0, 100) as u8;
                self.edit(|g| g.opacity = Some(opacity));
            }
            ("p_line_width", FieldValue::Choice { selected, .. }) => match selected {
                0 => self.edit(|g| g.line_width = None),
                s @ 1..=3 => self.edit(|g| g.line_width = Some(LineWidth::ALL[s - 1])),
                _ => {}
            },
            ("p_line_type", FieldValue::Choice { selected, .. }) => match selected {
                0 => self.edit(|g| g.line_type = None),
                s @ 1..=3 => self.edit(|g| g.line_type = Some(LineType::ALL[s - 1])),
                _ => {}
            },
            _ => {}
        }
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "p_remark" && self.targets.len() == 1 {
            self.remark = Some(text.trim().to_owned());
            return Ok(());
        }
        if key != "p_name" {
            return Err("err_properties_row");
        }
        let name = text.trim();
        if name.is_empty() {
            return Err("err_name_empty");
        }
        let own = match self.targets.as_slice() {
            [Target::Feature(id)] => *id,
            _ => return Err("err_properties_row"),
        };
        if cx
            .doc
            .state
            .features
            .iter()
            .any(|f| f.name == name && f.id != own)
        {
            return Err("err_name_duplicate");
        }
        self.rename = Some(name.to_owned());
        Ok(())
    }

    /// The thing the look is taken from. One click: the next is taken only
    /// when the box is pressed again.
    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let given = target_of(cx, item).filter(|t| self.take_look(cx, *t));
        if given.is_some() {
            self.from = crate::measure::pick_of(cx, item);
            self.taking = false;
        } else {
            self.refusal = Some("err_properties_look");
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refusal.take()
    }

    fn multiline(&self, key: &str) -> bool {
        key == "p_remark"
    }

    fn paints_selection(&self) -> bool {
        false
    }

    fn graphics_preview(&self) -> Option<&GraphicsTable> {
        Some(&self.draft)
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            "p_target" => self.label.clone(),
            "p_remark" => self
                .remark
                .clone()
                .unwrap_or_else(|| self.had_remark.clone()),
            "p_name" => self.rename.clone().unwrap_or_else(|| self.label.clone()),
            _ => String::new(),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "p_transparency_default" => self.edit(|g| g.opacity = None),
            "p_apply" => self.commit(cx),
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.commit(cx);
        Ok(Flow::Finish)
    }
}
