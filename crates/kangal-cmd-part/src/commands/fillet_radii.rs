// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillet Radii (docs/design/small-detail.md, "Radii"): the fillets of the
//! part coloured by radius while the window is open, with a count for each
//! radius. A click on a row selects its fillets. The part is not changed.

use crate::build::Shape;
use crate::command::{
    number_text, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Request, SelItem,
    FIELD_DECIMALS,
};
use crate::doc::Reference;
use crate::i18n::{tr, Lang};
use crate::naming::{FaceName, SubName};
use kangal_kernel::detail::{by_radius, fillets, Fillet};
use std::sync::Arc;

const LIST: &str = "f_fr_list";
const COUNT: &str = "f_fr_count";

/// One colour for a row, far from those beside it; after the last they start
/// again, and the radius written at the face tells the rows apart.
const COLOURS: [[u8; 3]; 8] = [
    [40, 90, 220],
    [240, 140, 20],
    [40, 170, 60],
    [220, 50, 40],
    [140, 70, 200],
    [20, 170, 190],
    [230, 80, 160],
    [140, 120, 30],
];

/// Fillets of one radius.
struct Row {
    radius: String,
    count: usize,
    faces: Vec<FaceName>,
}

/// The Fillet Radii window.
#[derive(Default)]
pub struct FilletRadiiCommand {
    rows: Vec<Row>,
    chosen: Option<usize>,
    overlay: Overlay,
}

/// `3`, or `3 - 8` for a changing radius.
fn radius_text(f: &Fillet) -> String {
    let mm = |v: f64| number_text(v, FIELD_DECIMALS);
    match f.is_constant() {
        true => mm(f.least),
        false => format!("{} - {}", mm(f.least), mm(f.most)),
    }
}

impl FilletRadiiCommand {
    pub fn new(cx: &Cx) -> Self {
        let shapes = &cx.build.shapes;
        // All bodies are listed together: each fillet with the shape it is of.
        let (mut all, mut of) = (Vec::new(), Vec::new());
        for shape in shapes {
            let own = fillets(&shape.solid);
            of.extend(own.iter().map(|_| shape));
            all.extend(own);
        }
        let mut out = FilletRadiiCommand::default();
        let mut shaded = Vec::new();
        for (k, row) in by_radius(&all).iter().enumerate() {
            let radius = radius_text(&all[row[0]]);
            let mut faces = Vec::new();
            for &i in row {
                let (shape, own): (&Shape, _) = (of[i], &all[i].faces);
                faces.extend(own.iter().map(|f| shape.faces[*f]));
                let of_it = shape.mesh.tris.iter().filter(|t| {
                    let f = t.face as usize;
                    own.binary_search(&f).is_ok()
                });
                let from = shaded.len();
                shaded.extend(of_it.map(|t| (t.p, [COLOURS[k % COLOURS.len()]; 3])));
                // The radius stands at the first fillet of its row.
                if let (true, Some((p, _))) = (i == row[0], shaded.get(from)) {
                    let at = (p[0] + p[1] + p[2]) / 3.0;
                    out.overlay.labels.push((at, format!("R {radius}")));
                }
            }
            out.rows.push(Row {
                radius,
                count: row.len(),
                faces,
            });
        }
        out.overlay.shaded = Arc::new(shaded);
        out
    }

    /// Selects the fillets of the chosen row.
    fn show(&self, cx: &mut Cx) {
        let faces = self.chosen.map_or(&[][..], |r| &self.rows[r].faces);
        let item = |f: &FaceName| {
            let face = Reference::Sub(SubName::Face(*f));
            crate::transformation::item_of(&face)
        };
        cx.selection = faces.iter().filter_map(item).collect::<Vec<SelItem>>();
    }
}

impl Command for FilletRadiiCommand {
    fn id(&self) -> &'static str {
        "fillet_radii"
    }

    fn prompt(&self) -> &'static str {
        match self.rows.is_empty() {
            true => "prompt_fillet_radii_none",
            false => "prompt_fillet_radii",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let count = self.rows.iter().map(|r| r.count).sum();
        vec![
            Field {
                key: LIST,
                value: FieldValue::List {
                    rows: self.rows.len(),
                    selected: self.chosen,
                },
            },
            Field {
                key: COUNT,
                value: FieldValue::Count(count),
            },
        ]
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != LIST {
            return Vec::new();
        }
        let cells = |r: &Row| ListRow::plain(format!("{}\t{}", r.radius, r.count));
        self.rows.iter().map(cells).collect()
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        if key != LIST {
            return Vec::new();
        }
        ["fr_col_radius", "fr_col_count"]
            .map(|k| tr(lang, k).to_string())
            .to_vec()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key != LIST {
            return;
        }
        // A second click takes the choice back.
        self.chosen = row.filter(|r| *r < self.rows.len() && self.chosen != Some(*r));
        self.show(cx);
    }

    fn overlay(&self) -> Overlay {
        self.overlay.clone()
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
