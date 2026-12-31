// SPDX-License-Identifier: AGPL-3.0-or-later
//! Part files of a user or a firm as further rows of the parts library
//! (docs/design/standard-parts.md section 8). There is no index file: the
//! name, the properties and the folder a part lies in are what a search
//! finds, so an ordinary saved part is a row as it is.

use crate::build;
use crate::doc::Document;
use kangal_kernel::geom::Mesh;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, OnceLock};

/// A part file, its solid computed when it is first asked for.
pub struct OwnPart {
    /// The permanent id of the document.
    pub id: String,
    pub name: String,
    pub part_number: String,
    pub description: String,
    pub location: String,
    pub text: String,
    /// Differs when the file differs.
    pub stamp: u64,
    document: Document,
    words: String,
    mesh: OnceLock<Mesh>,
}

impl OwnPart {
    /// The part in the file `text` at `location`; `folder` is the one the
    /// library starts in. `None`: no part document.
    pub fn read(folder: &str, location: &str, text: &str) -> Option<OwnPart> {
        let document = Document::from_json(text).ok()?;
        if document.is_product() {
            return None;
        }
        let of = &document.state.properties;
        let below = location.strip_prefix(folder).unwrap_or(location);
        let mut words = vec![document.state.name.as_str(), below];
        let texts = [
            &of.part_number,
            &of.description,
            &of.nomenclature,
            &of.definition,
            &of.material,
        ];
        words.extend(texts.into_iter().flatten().map(String::as_str));
        words.extend(of.custom.values().map(String::as_str));
        let words = words.join(" ").to_lowercase();
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        Some(OwnPart {
            id: document.meta.id.clone(),
            name: document.state.name.clone(),
            part_number: crate::part_number::of(&document).to_owned(),
            description: of.description.clone().unwrap_or_default(),
            location: location.to_owned(),
            text: text.to_owned(),
            stamp: hasher.finish(),
            document,
            words,
            mesh: OnceLock::new(),
        })
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    /// The solids of the part in triangles; empty if it has none. It keeps
    /// the solids, to be drawn as finely as it is looked at.
    pub fn mesh(&self) -> &Mesh {
        self.mesh.get_or_init(|| {
            // Kept for good, so it is never a computation cut short.
            let _whole = kangal_kernel::interrupt::install(None);
            let mut all = Mesh::default();
            let made = build::build(&self.document);
            let mut solids = Vec::new();
            for shape in &made.shapes {
                let first = all.edge_of.iter().max().map_or(0, |e| e + 1);
                let mut one = made.preview_of(shape, &mut solids);
                one.edge_of.iter_mut().for_each(|e| *e += first);
                all.join(one);
            }
            all
        })
    }

    /// Is every word of `text` found in it? Not when there is none.
    pub fn matches(&self, text: &str) -> bool {
        let text = text.to_lowercase();
        let mut words = text.split([' ', ',', ';']).filter(|w| !w.is_empty());
        let mut any = false;
        words.all(|w| {
            any = true;
            self.words.contains(w)
        }) && any
    }
}

impl PartialEq for OwnPart {
    fn eq(&self, other: &OwnPart) -> bool {
        self.location == other.location && self.stamp == other.stamp
    }
}

impl std::fmt::Debug for OwnPart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "OwnPart({})", self.location)
    }
}

/// The parts read from the folder, in the order of their places. Shared:
/// a copy of the list costs nothing.
pub type OwnParts = Arc<Vec<Arc<OwnPart>>>;

#[cfg(test)]
mod tests {
    use super::*;

    fn text(name: &str) -> String {
        let mut doc = Document::new();
        doc.state.name = name.into();
        doc.state.properties.description = Some("Spacer of brass".into());
        doc.to_json()
    }

    #[test]
    fn a_part_is_found_by_name_property_and_folder() {
        let at = "/lib/spacers/D12.kpart";
        let part = OwnPart::read("/lib", at, &text("D12")).unwrap();
        assert_eq!(
            (part.name.as_str(), part.part_number.as_str()),
            ("D12", "D12")
        );
        for found in ["d12", "BRASS spacer", "spacers d12"] {
            assert!(part.matches(found), "{found}");
        }
        for not in ["", "steel", "d12 steel", "lib/"] {
            assert!(!part.matches(not), "{not}");
        }
        assert!(part.mesh().tris.is_empty());
        assert!(OwnPart::read("/lib", at, "{}").is_none());
    }

    #[test]
    fn a_changed_file_is_another_part() {
        let read = |t: &str| OwnPart::read("/lib", "/lib/a.kpart", t).unwrap();
        let first = text("A");
        assert_eq!(read(&first), read(&first));
        assert_ne!(read(&first), read(&first.replace("brass", "steel")));
    }
}
