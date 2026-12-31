// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plate of a printer as 3MF (docs/design/additive.md, "The plate"):
//! every part is one object, however often it stands there, and each copy an
//! item of the build with its place. What only helps printing (supports, a
//! brim, a raft) is an object of the kind `support` and goes with its part as
//! a component.

use super::tree::numbers;
use super::{escape, kind_object, package, Bases, Body};
use glam::{DMat3, DVec3};
use std::fmt::Write;

/// A part as it stands on the plate.
#[derive(Clone, Debug)]
pub struct PlatePart {
    pub name: String,
    pub part: Body,
    /// Supports, brim, raft.
    pub helps: Vec<Body>,
}

/// A copy of a part: its number, how it is turned round the way up, radians,
/// and where it is moved to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlateItem {
    pub part: usize,
    pub turn: f64,
    pub at: DVec3,
}

/// The base materials come first.
const BASES: usize = 1;

/// A turn round z whose quarter turns are exact.
pub fn turn(angle: f64) -> DMat3 {
    let exact = |v: f64| match (v - v.round()).abs() < 1e-12 {
        true => v.round(),
        false => v,
    };
    let (sin, cos) = (exact(angle.sin()), exact(angle.cos()));
    DMat3::from_cols(
        DVec3::new(cos, sin, 0.0),
        DVec3::new(-sin, cos, 0.0),
        DVec3::Z,
    )
}

/// The model part. Parts no item names are not written.
pub(super) fn model_xml(parts: &[PlatePart], items: &[PlateItem]) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <model unit=\"millimeter\" xml:lang=\"en-US\" \
         xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n<resources>\n",
    );
    let used = |k: usize| items.iter().any(|i| i.part == k);
    let mut bases = Bases::default();
    let of: Vec<Option<usize>> = (parts.iter().enumerate())
        .map(|(k, p)| used(k).then(|| bases.of(&p.part)).flatten())
        .collect();
    bases.write(&mut xml, BASES);
    let mut next = BASES;
    let mut id = || {
        next += 1;
        next
    };
    let mut objects = vec![0; parts.len()];
    for (k, p) in parts.iter().enumerate().filter(|(k, _)| used(*k)) {
        let look = of[k].map_or_else(String::new, |b| format!(" pid=\"{BASES}\" pindex=\"{b}\""));
        let own = id();
        kind_object(&mut xml, own, &p.part, "model", &look);
        objects[k] = own;
        if p.helps.is_empty() {
            continue;
        }
        let mut all = vec![own];
        for help in &p.helps {
            let one = id();
            kind_object(&mut xml, one, help, "support", "");
            all.push(one);
        }
        let whole = id();
        let _ = writeln!(
            xml,
            "<object id=\"{whole}\" type=\"model\" name=\"{}\"><components>",
            escape(&p.name)
        );
        for one in all {
            let _ = writeln!(xml, "<component objectid=\"{one}\"/>");
        }
        xml.push_str("</components></object>\n");
        objects[k] = whole;
    }
    xml.push_str("</resources>\n<build>\n");
    for i in items {
        let place = numbers(turn(i.turn), i.at);
        let object = objects[i.part];
        let _ = writeln!(xml, "<item objectid=\"{object}\" transform=\"{place}\"/>");
    }
    xml.push_str("</build>\n</model>\n");
    xml
}

/// The file of a plate.
pub fn encode_plate(parts: &[PlatePart], items: &[PlateItem]) -> Vec<u8> {
    package(&model_xml(parts, items))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::geom::{Mesh, Tri};
    use std::f64::consts::FRAC_PI_2;

    fn pyramid(name: &str) -> Body {
        let p = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z];
        let tri = |a: usize, b: usize, c: usize| Tri {
            p: [p[a], p[b], p[c]],
            normal: DVec3::ZERO,
            face: 0,
        };
        Body {
            name: name.into(),
            mesh: Mesh {
                tris: vec![tri(0, 2, 1), tri(0, 1, 3), tri(0, 3, 2), tri(1, 2, 3)],
                ..Mesh::default()
            },
            beams: None,
            appearance: None,
        }
    }

    #[test]
    fn copies_share_an_object_and_supports_go_with_their_part() {
        let part = |name: &str, helps: Vec<Body>| PlatePart {
            name: name.into(),
            part: pyramid(name),
            helps,
        };
        let parts = [
            part("Arm", vec![pyramid("Supports")]),
            part("Not there", Vec::new()),
            part("Cap", Vec::new()),
        ];
        let item = |part, turn, x| PlateItem {
            part,
            turn,
            at: DVec3::new(x, 5.0, 0.0),
        };
        let items = [
            item(0, 0.0, 5.0),
            item(0, FRAC_PI_2, 40.0),
            item(2, 0.0, 80.0),
        ];
        let xml = model_xml(&parts, &items);
        assert_eq!(xml.matches("<object ").count(), 4);
        assert_eq!(xml.matches("type=\"support\"").count(), 1);
        assert_eq!(xml.matches("<component ").count(), 2);
        assert_eq!(xml.matches("<item ").count(), 3);
        assert!(!xml.contains("Not there"));
        // The rows of the turn transposed: x goes to y.
        assert!(
            xml.contains("objectid=\"4\" transform=\"0 1 0 -1 0 0 0 0 1 40 5 0\""),
            "{xml}"
        );
    }
}
