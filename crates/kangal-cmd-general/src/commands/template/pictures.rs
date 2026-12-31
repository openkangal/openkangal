// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pictures of the shelf, drawn from the example each template is kept
//! with: none lies in a file, so none is ever out of date.

use crate::build::build;
use crate::command::Picture;
use crate::platform::now_ms;
use crate::template::TemplateSource;
use kangal_cmd_base::commands::standard_chooser::picture;
use kangal_kernel::geom::Mesh;
use std::sync::Arc;

/// Milliseconds one opening of the window may spend on them; the others stay
/// empty until it is opened again.
const PATIENCE: f64 = 400.0;

pub(super) fn of<'a>(sources: impl Iterator<Item = &'a TemplateSource>) -> Vec<Arc<Picture>> {
    let start = now_ms().unwrap_or(0.0);
    let one = |source: &TemplateSource| {
        let key = format!("template {}", source.head().mark);
        if let Some(known) = picture::made(&key) {
            return known;
        }
        if now_ms().unwrap_or(0.0) - start > PATIENCE {
            return Arc::default();
        }
        picture::keep(&key, picture::shaded(&mesh_of(source)))
    };
    sources.map(one).collect()
}

/// The template with what it stands on, as triangles.
fn mesh_of(source: &TemplateSource) -> Mesh {
    let document = source.document.template_document(&source.template);
    let made = build(&document);
    let mut all = Mesh::default();
    let mut solids = Vec::new();
    for shape in &made.shapes {
        let first = all.edge_of.iter().max().map_or(0, |e| e + 1);
        let mut one = made.preview_of(shape, &mut solids);
        one.edge_of.iter_mut().for_each(|e| *e += first);
        all.join(one);
    }
    all
}
