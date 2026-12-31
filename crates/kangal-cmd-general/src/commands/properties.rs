// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > Properties: what the document is. The file, the format and
//! the program that wrote it, the permanent document id, the times, counts of
//! the model and the standard properties (docs/format/kpart.md). The Part
//! Number, Description, Nomenclature, Revision and the custom properties
//! are editable: OK writes them as one undo step (docs/design/
//! materials.md, "Properties"); the Part Number only unless another
//! document of a product this one belongs to holds it (docs/design/
//! part-number.md). The material is shown; its button opens Apply Material.

use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::doc::{FeatureKind, FORMAT_VERSION};
use crate::format::FORMAT_NAME;
use crate::identity::Properties;
use std::collections::BTreeMap;

/// The rows typed into, beside the part number.
const EDITS: [&str; 3] = [
    "f_prop_description",
    "f_prop_nomenclature",
    "f_prop_revision",
];

pub struct PropertiesCommand {
    texts: Vec<(&'static str, String)>,
    counts: Vec<(&'static str, usize)>,
    /// The part number as typed, and as it was.
    part_number: String,
    was: String,
    /// Description, nomenclature, revision as typed (`EDITS`).
    edits: [String; 3],
    /// The custom properties as edited, the row chosen, and the key and
    /// value being typed.
    custom: BTreeMap<String, String>,
    chosen: Option<usize>,
    key: String,
    value: String,
    /// A part (not a product or a drawing): it has a material.
    part: bool,
    /// A product: it has a Definition and a Source, as typed and chosen.
    product: bool,
    definition: String,
    source: usize,
}

impl PropertiesCommand {
    pub fn new() -> Self {
        PropertiesCommand {
            texts: Vec::new(),
            counts: Vec::new(),
            part_number: String::new(),
            was: String::new(),
            edits: Default::default(),
            custom: BTreeMap::new(),
            chosen: None,
            key: String::new(),
            value: String::new(),
            part: false,
            product: false,
            definition: String::new(),
            source: 0,
        }
    }

    /// The standard properties as the dialog has them now (the part
    /// number is checked apart).
    fn edited(&self, props: &Properties) -> Properties {
        let text = |t: &str| Some(t.trim().to_owned()).filter(|t| !t.is_empty());
        // A product keeps Definition and Source in the product document.
        let (definition, source) = if self.product {
            (props.definition.clone(), props.source)
        } else {
            (
                text(&self.definition),
                crate::product::SourceKind::ALL
                    .get(self.source)
                    .copied()
                    .unwrap_or_default(),
            )
        };
        Properties {
            definition,
            source,
            description: text(&self.edits[0]),
            nomenclature: text(&self.edits[1]),
            revision: text(&self.edits[2]),
            custom: self.custom.clone(),
            ..props.clone()
        }
    }

    /// Writes what was changed, as one undo step; refuses a part number
    /// that is empty or taken.
    fn commit(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        // Looking is allowed in a read-only document, changing is not.
        if let Some(why) = cx.read_only {
            return Err(why);
        }
        let pn = self.part_number.trim();
        let pn_changed = pn != self.was;
        if pn_changed {
            if pn.is_empty() {
                return Err("err_part_number_empty");
            }
            let me = crate::part_number::Owner::Document(cx.doc.meta.id.clone());
            if crate::part_number::taken(&cx.constraints.part_numbers, &me, pn) {
                return Err("err_part_number_taken");
            }
        }
        let mut props = self.edited(&cx.doc.state.properties);
        if pn_changed {
            props.part_number = Some(pn.to_owned());
        }
        let definition = Some(self.definition.trim().to_owned()).filter(|t| !t.is_empty());
        let source = crate::product::SourceKind::ALL
            .get(self.source)
            .copied()
            .unwrap_or_default();
        let product_changed = self.product
            && cx
                .doc
                .product()
                .is_some_and(|p| p.definition != definition || p.source != source);
        if props != cx.doc.state.properties || product_changed {
            cx.doc.checkpoint();
            cx.doc.state.properties = props;
            if let Some(p) = cx.doc.product_mut().filter(|_| self.product) {
                p.definition = definition;
                p.source = source;
            }
        }
        self.was = pn.to_owned();
        Ok(())
    }
}

/// What is not known is shown as a dash, in every language.
fn shown(text: Option<&str>) -> String {
    text.filter(|t| !t.is_empty()).unwrap_or("-").to_owned()
}

impl Command for PropertiesCommand {
    fn id(&self) -> &'static str {
        "properties"
    }

    fn prompt(&self) -> &'static str {
        "prompt_properties"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let doc = &cx.doc;
        let (meta, props) = (&doc.meta, &doc.state.properties);
        let written_by =
            meta.written_by
                .as_ref()
                .map(|w| match crate::version::parse(&w.version) {
                    // Our own releases read as people know them.
                    Some(_) if w.application == crate::identity::APPLICATION => {
                        crate::version::display_name_of(&w.version)
                    }
                    _ => format!("{} {}", w.application, w.version),
                });
        let count =
            |f: fn(&FeatureKind) -> bool| doc.state.features.iter().filter(|x| f(&x.kind)).count();
        self.texts = vec![
            ("f_prop_file", shown(cx.file_name.as_deref())),
            ("f_prop_name", shown(Some(&doc.state.name))),
            (
                "f_prop_format",
                format!("{FORMAT_NAME}, version {FORMAT_VERSION}"),
            ),
            ("f_prop_written_by", shown(written_by.as_deref())),
            ("f_prop_id", shown(Some(&meta.id))),
            ("f_prop_created", shown(meta.created.as_deref())),
            ("f_prop_modified", shown(meta.modified.as_deref())),
            ("f_prop_part_number", shown(props.part_number.as_deref())),
            ("f_prop_material", shown(props.material.as_deref())),
        ];
        let text = |t: &Option<String>| t.clone().unwrap_or_default();
        self.edits = [
            text(&props.description),
            text(&props.nomenclature),
            text(&props.revision),
        ];
        self.custom = props.custom.clone();
        self.part = doc.is_part();
        self.product = doc.is_product();
        if let Some(p) = doc.product() {
            self.definition = p.definition.clone().unwrap_or_default();
            self.source = p.source.index();
        } else {
            self.definition = props.definition.clone().unwrap_or_default();
            self.source = props.source.index();
        }
        self.was = crate::part_number::of(doc).to_owned();
        self.part_number = self.was.clone();
        self.counts = vec![
            ("f_prop_features", count(FeatureKind::is_solid_feature)),
            (
                "f_prop_sketches",
                count(|k| matches!(k, FeatureKind::Sketch(_))),
            ),
            (
                "f_prop_solids",
                cx.build
                    .shapes
                    .iter()
                    .filter(|sh| sh.solid.kind() == Some(kangal_kernel::brep::BodyKind::Solid))
                    .count(),
            ),
        ];
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let edit = |key| Field {
            key,
            value: FieldValue::Edit,
        };
        let mut out: Vec<Field> = Vec::new();
        for (key, _) in &self.texts {
            match *key {
                "f_prop_part_number" => {
                    out.push(edit(key));
                    out.extend(EDITS.map(edit));
                    out.push(edit("f_prop_definition"));
                    out.push(Field {
                        key: "f_prop_source",
                        value: FieldValue::Choice {
                            options: crate::product::SourceKind::KEYS,
                            selected: self.source,
                        },
                    });
                }
                "f_prop_material" => {
                    out.push(Field {
                        key,
                        value: FieldValue::Text,
                    });
                    // Not for a product or a drawing, which have no material
                    // of their own.
                    out.push(Field {
                        key: "f_prop_apply_material",
                        value: FieldValue::Button { enabled: self.part },
                    });
                }
                _ => out.push(Field {
                    key,
                    value: FieldValue::Text,
                }),
            }
        }
        // The custom properties: the list, the key and value of the row
        // being edited, and Set / Remove.
        out.push(Field {
            key: "f_prop_custom",
            value: FieldValue::List {
                rows: self.custom.len(),
                selected: self.chosen,
            },
        });
        out.push(edit("f_prop_custom_key"));
        out.push(edit("f_prop_custom_value"));
        out.push(Field {
            key: "f_prop_custom_set",
            value: FieldValue::Button {
                enabled: !self.key.trim().is_empty(),
            },
        });
        out.push(Field {
            key: "f_prop_custom_remove",
            value: FieldValue::Button {
                enabled: self.custom.contains_key(self.key.trim()),
            },
        });
        // The counts go between the identity and the standard properties.
        let at = out.iter().position(|f| f.key == "f_prop_part_number");
        let counts = self.counts.iter().map(|(key, n)| Field {
            key,
            value: FieldValue::Count(*n),
        });
        match at {
            Some(i) => {
                out.splice(i..i, counts);
            }
            None => out.extend(counts),
        }
        out
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            "f_prop_part_number" => return self.part_number.clone(),
            "f_prop_definition" => return self.definition.clone(),
            "f_prop_custom_key" => return self.key.clone(),
            "f_prop_custom_value" => return self.value.clone(),
            _ => {}
        }
        if let Some(i) = EDITS.iter().position(|k| *k == key) {
            return self.edits[i].clone();
        }
        self.texts
            .iter()
            .find(|(k, _)| *k == key)
            .map_or_else(String::new, |(_, v)| v.clone())
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            "f_prop_part_number" => self.part_number = text.to_owned(),
            "f_prop_definition" => self.definition = text.to_owned(),
            "f_prop_custom_key" => self.key = text.to_owned(),
            "f_prop_custom_value" => self.value = text.to_owned(),
            _ => {
                if let Some(i) = EDITS.iter().position(|k| *k == key) {
                    self.edits[i] = text.to_owned();
                }
            }
        }
        Ok(())
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != "f_prop_custom" {
            return Vec::new();
        }
        self.custom
            .iter()
            .map(|(k, v)| ListRow {
                key: "",
                items: Vec::new(),
                text: Some(format!("{k} = {v}")),
            })
            .collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key != "f_prop_custom" {
            return;
        }
        self.chosen = row.filter(|&i| i < self.custom.len());
        if let Some((k, v)) = self.chosen.and_then(|i| self.custom.iter().nth(i)) {
            self.key = k.clone();
            self.value = v.clone();
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "f_prop_custom_set" => {
                let k = self.key.trim();
                if k.is_empty() {
                    return Err("err_prop_custom_key_empty");
                }
                self.custom
                    .insert(k.to_owned(), self.value.trim().to_owned());
                self.chosen = self.custom.keys().position(|x| x == k);
            }
            "f_prop_custom_remove" => {
                self.custom.remove(self.key.trim());
                self.chosen = None;
                self.key.clear();
                self.value.clear();
            }
            // Writes what was typed, then Apply Material takes over (on the
            // part: an empty target box).
            "f_prop_apply_material" => {
                self.commit(cx)?;
                cx.follow_up = Some("apply_material");
                return Ok(Flow::Finish);
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_prop_source", FieldValue::Choice { selected, .. }) = (key, value) {
            self.source = selected.min(crate::product::SourceKind::ALL.len() - 1);
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.commit(cx)?;
        Ok(Flow::Finish)
    }
}
