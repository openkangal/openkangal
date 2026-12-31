// SPDX-License-Identifier: AGPL-3.0-or-later
//! Symmetry of components (`asm_symmetry`, docs/design/assembly.md,
//! "Symmetry"): a plane, the components, and what their images are made of.
//! The workspace makes them (workspace_asm_mirror.rs).

use super::asm_pick::{choose, slot, Chosen};
use super::asm_tools::top_component;
use super::kept_rows;
use crate::asm_constraint::Element;
use crate::asm_mirror::{across, Image, MirrorRequest, NAME_ENDING};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, SelFilter, SelItem,
};
use crate::product::{component_of, view_id, ComponentId};
use glam::DVec3;
use kangal_kernel::geom::Plane;
use kangal_kernel::transform::Transform;

/// The rows kept from one run to the next.
const KEPT: &[&str] = &["f_asm_sym_image", FOLLOW];
const FOLLOW: &str = "f_asm_sym_follow";
const NAMES: &str = "f_asm_sym_names";

pub struct Symmetry {
    plane: Option<Chosen>,
    components: Vec<ComponentId>,
    image: Image,
    /// The images follow their originals.
    follow: bool,
    /// What the new parts are called (`asm_mirror::mirrored_name`).
    names: String,
    /// Picks go into the list of components, not into the plane's box.
    listing: bool,
    /// The edges of the images, in the view.
    images: Vec<[DVec3; 2]>,
    changed: bool,
    refused: Option<&'static str>,
}

impl Default for Symmetry {
    fn default() -> Self {
        Symmetry {
            plane: None,
            components: Vec::new(),
            image: Image::default(),
            follow: true,
            names: format!("<name>{NAME_ENDING}"),
            listing: false,
            images: Vec::new(),
            changed: false,
            refused: None,
        }
    }
}

impl Symmetry {
    pub fn new() -> Self {
        Self::default()
    }

    fn mirror_plane(&self) -> Option<Plane> {
        match self.plane.as_ref()?.element? {
            Element::Plane { origin, normal } => Some(across(origin, normal)),
            _ => None,
        }
    }

    /// Takes `item` for the plane where that is asked for and it is one,
    /// else for a component.
    fn take(&mut self, cx: &Cx, item: &SelItem) -> Result<(), &'static str> {
        if !self.listing {
            if let Some((plane, _)) = choose(cx, item).ok().filter(|(c, _)| c.is_plane()) {
                self.plane = Some(plane);
                self.listing = true;
                self.changed = true;
                return Ok(());
            }
        }
        let c = top_component(cx, item).ok_or("err_asm_outside_active")?;
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        if !p.component(c).is_some_and(|k| k.document().is_some()) {
            return Err("err_asm_sym_part");
        }
        match self.components.iter().position(|k| *k == c) {
            Some(i) => {
                self.components.remove(i);
            }
            None => self.components.push(c),
        }
        self.changed = true;
        Ok(())
    }
}

impl Command for Symmetry {
    fn id(&self) -> &'static str {
        "asm_symmetry"
    }

    fn prompt(&self) -> &'static str {
        if self.listing {
            "prompt_asm_sym_components"
        } else {
            "prompt_asm_sym_plane"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(if self.listing {
                SelFilter::Component
            } else {
                SelFilter::AsmElement
            }),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        let parts = self.components.iter();
        let parts = parts.map(|&c| SelItem::Feature(view_id(c, 0)));
        self.plane
            .iter()
            .map(|p| p.item.clone())
            .chain(parts)
            .collect()
    }

    fn reads_selection(&self) -> bool {
        true
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        kept_rows::recall(cx, self, KEPT);
        // Components selected before are the ones to mirror; a face, the
        // plane.
        for item in cx.selection.clone() {
            self.listing = matches!(item, SelItem::Feature(_));
            let _ = self.take(cx, &item);
        }
        self.listing = self.plane.is_some();
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        self.images.clear();
        let Some(plane) = self.mirror_plane() else {
            return;
        };
        let mirror = Transform::mirror(&plane);
        let p = cx.doc.product();
        for shape in &cx.build.shapes {
            let top =
                p.and_then(|p| p.child_in(cx.constraints.active, component_of(shape.feature)));
            if top.is_some_and(|c| self.components.contains(&c)) {
                let edges = shape.mesh.edges.iter();
                self.images
                    .extend(edges.map(|e| e.map(|q| mirror.point(q))));
            }
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        vec![
            row("f_asm_sym_plane", slot(self.plane.as_ref(), !self.listing)),
            row(
                "f_asm_sym_components",
                FieldValue::List {
                    rows: self.components.len(),
                    selected: None,
                },
            ),
            row(
                "f_asm_sym_image",
                FieldValue::Choice {
                    options: Image::KEYS,
                    selected: self.image.index(),
                },
            ),
            row(FOLLOW, FieldValue::Bool(self.follow)),
            row(NAMES, FieldValue::Edit),
        ]
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != "f_asm_sym_components" {
            return Vec::new();
        }
        let row = |&c: &ComponentId| ListRow {
            key: "asm_ft_member",
            items: vec![Pick::Feature(view_id(c, 0))],
            text: None,
        };
        self.components.iter().map(row).collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        // A row clicked leaves the list, as a second pick of it does.
        if let ("f_asm_sym_components", Some(i)) = (key, row) {
            if i < self.components.len() {
                self.components.remove(i);
                self.changed = true;
            }
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_asm_sym_plane", FieldValue::Slot { filled, active }) => {
                self.listing = !active;
                if filled.is_none() {
                    self.plane = None;
                    self.changed = true;
                }
            }
            ("f_asm_sym_image", FieldValue::Choice { selected, .. }) => {
                self.image = Image::from_index(selected);
            }
            (FOLLOW, FieldValue::Bool(on)) => self.follow = on,
            _ => {}
        }
    }

    fn field_enabled(&self, key: &str) -> bool {
        key != NAMES || matches!(self.image, Image::AsFits | Image::NewPart)
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            NAMES => self.names.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == NAMES {
            self.names = text.trim().to_owned();
        }
        Ok(())
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.take(cx, item).err();
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn overlay(&self) -> Overlay {
        Overlay {
            curves: self.images.clone(),
            ..Overlay::default()
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let plane = self.mirror_plane().ok_or("err_asm_sym_pick")?;
        if self.components.is_empty() {
            return Err("err_asm_sym_pick");
        }
        kept_rows::remember(cx, self, KEPT);
        cx.constraints.mirror = Some(MirrorRequest {
            components: self.components.clone(),
            plane,
            on: self.plane.as_ref().map(|c| c.reference.clone()),
            image: self.image,
            follow: self.follow,
            names: self.names.clone(),
        });
        Ok(Flow::Finish)
    }
}
