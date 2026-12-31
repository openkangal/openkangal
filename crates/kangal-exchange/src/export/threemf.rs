// SPDX-License-Identifier: AGPL-3.0-or-later
//! 3MF (3D Manufacturing Format): a ZIP package with the content types, the
//! root relationship and one model part. Unit millimetre; one `object` per
//! body with welded vertices; every object is in the build.
//!
//! A beam lattice body is written with the 3MF Beam Lattice extension
//! (version 1.2 of the public specification, namespace prefix `b`, a
//! required extension of the model): its skin's vertices and triangles,
//! then the lattice's vertices after them, and a `b:beamlattice` whose
//! beams index those vertices with a radius at each end. Ends where a beam
//! was clipped to the body are `butt`, nodes are `sphere` (the default
//! cap). With no skin the mesh has no `triangles` element: the object is
//! the beams alone.
//!
//! Colours and materials (`Body::appearance`) are core base materials: one
//! `basematerials` group before the objects, a `base` for each distinct
//! name and colour (the material's name, else the body's), and each object
//! that has one points to its base with `pid` / `pindex`.

use super::zip::write_stored;
use super::{clean, weld, Beams, Body};
use kangal_implicit::lattice::Cap;
use std::fmt::Write;

const CONTENT_TYPES: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">",
    "<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>",
    "<Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/>",
    "</Types>"
);

const ROOT_RELS: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    "<Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" ",
    "Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/>",
    "</Relationships>"
);

/// Text for an XML attribute, or for HTML.
#[doc(hidden)]
pub fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// The namespace of the Beam Lattice extension.
pub const BEAM_NS: &str = "http://schemas.microsoft.com/3dmanufacturing/beamlattice/2017/02";
/// The namespace of the Beam Lattice extension's balls (version 1.2).
pub const BALLS_NS: &str = "http://schemas.microsoft.com/3dmanufacturing/beamlattice/balls/2020/07";

mod plate;
mod tree;

pub use plate::{encode_plate, turn, PlateItem, PlatePart};
pub(in crate::export) use tree::encode_model;

/// The base materials of a file: each name and colour once.
#[derive(Default)]
struct Bases(Vec<(String, [u8; 3])>);

impl Bases {
    /// The place of the base of `body`; `None`: it has no colour.
    fn of(&mut self, body: &Body) -> Option<usize> {
        let a = body.appearance.as_ref()?;
        let colour = a.colour?;
        let name = a.material.clone().unwrap_or_else(|| body.name.clone());
        let key = (name, colour);
        Some(match self.0.iter().position(|b| *b == key) {
            Some(k) => k,
            None => {
                self.0.push(key);
                self.0.len() - 1
            }
        })
    }

    /// The group as resource `id`; nothing without a base.
    fn write(&self, xml: &mut String, id: usize) {
        if self.0.is_empty() {
            return;
        }
        let _ = writeln!(xml, "<basematerials id=\"{id}\">");
        for (name, c) in &self.0 {
            let _ = writeln!(
                xml,
                "<base name=\"{}\" displaycolor=\"#{:02X}{:02X}{:02X}\"/>",
                escape(name),
                c[0],
                c[1],
                c[2]
            );
        }
        xml.push_str("</basematerials>\n");
    }
}

/// An object of the triangles of `body`; `more`: further attributes.
fn mesh_object(xml: &mut String, id: usize, body: &Body, more: &str) {
    kind_object(xml, id, body, "model", more);
}

/// The same of the kind `kind`, when it encloses a volume.
fn kind_object(xml: &mut String, id: usize, body: &Body, kind: &str, more: &str) {
    let welded = weld(&body.mesh);
    // The standard has a kind of its own for what encloses no volume.
    let kind = if welded.is_closed() { kind } else { "surface" };
    let _ = writeln!(
        xml,
        "<object id=\"{id}\" type=\"{kind}\" name=\"{}\"{more}><mesh><vertices>",
        escape(&body.name)
    );
    for v in &welded.vertices {
        let _ = writeln!(
            xml,
            "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>",
            clean(v.x),
            clean(v.y),
            clean(v.z)
        );
    }
    xml.push_str("</vertices><triangles>\n");
    for t in &welded.triangles {
        let _ = writeln!(
            xml,
            "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
            t[0], t[1], t[2]
        );
    }
    xml.push_str("</triangles></mesh></object>\n");
}

/// The `3D/3dmodel.model` part.
pub(super) fn model_xml(bodies: &[Body]) -> String {
    let beams = bodies.iter().any(|b| b.beams.is_some());
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <model unit=\"millimeter\" xml:lang=\"en-US\" \
         xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"",
    );
    if beams {
        let _ = write!(xml, " xmlns:b=\"{BEAM_NS}\"");
        // Balls (a node blend) are an addition a consumer may skip: the
        // beams alone are the lattice.
        if bodies
            .iter()
            .any(|b| b.beams.as_ref().is_some_and(|x| !x.balls.is_empty()))
        {
            let _ = write!(xml, " xmlns:b2=\"{BALLS_NS}\"");
        }
        xml.push_str(" requiredextensions=\"b\"");
    }
    xml.push_str(">\n<resources>\n");
    // The base materials, before the objects that point to them.
    let group = bodies.len() + 1;
    let mut bases = Bases::default();
    let base_of: Vec<Option<usize>> = bodies.iter().map(|b| bases.of(b)).collect();
    bases.write(&mut xml, group);
    for (i, body) in bodies.iter().enumerate() {
        let material =
            base_of[i].map_or_else(String::new, |k| format!(" pid=\"{group}\" pindex=\"{k}\""));
        if let Some(b) = &body.beams {
            beam_object(&mut xml, i + 1, &body.name, &material, b);
            continue;
        }
        mesh_object(&mut xml, i + 1, body, &material);
    }
    xml.push_str("</resources>\n<build>\n");
    for i in 0..bodies.len() {
        let _ = writeln!(xml, "<item objectid=\"{}\"/>", i + 1);
    }
    xml.push_str("</build>\n</model>\n");
    xml
}

/// An object of beams and its skin.
fn beam_object(xml: &mut String, id: usize, name: &str, material: &str, b: &Beams) {
    let skin = weld(&b.skin);
    let _ = writeln!(
        xml,
        "<object id=\"{id}\" type=\"model\" name=\"{}\"{material}><mesh><vertices>",
        escape(name)
    );
    for v in skin.vertices.iter().chain(&b.lattice.vertices) {
        let _ = writeln!(
            xml,
            "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>",
            clean(v.x),
            clean(v.y),
            clean(v.z)
        );
    }
    xml.push_str("</vertices>\n");
    if !skin.triangles.is_empty() {
        xml.push_str("<triangles>\n");
        for t in &skin.triangles {
            let _ = writeln!(
                xml,
                "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
                t[0], t[1], t[2]
            );
        }
        xml.push_str("</triangles>\n");
    }
    // The default radius: the largest (every beam gives its own); the
    // shortest beam kept is far longer than `minlength`.
    let radius = b
        .lattice
        .beams
        .iter()
        .flat_map(|x| x.r)
        .fold(0.0f64, f64::max);
    let radius = if radius > 0.0 { radius } else { 1.0 };
    let balls = if b.balls.is_empty() {
        String::new()
    } else {
        // Each ball gives its radius; the default is the largest.
        let r = b.balls.iter().map(|x| x.1).fold(0.0f64, f64::max);
        format!(" b2:ballmode=\"mixed\" b2:ballradius=\"{}\"", clean(r))
    };
    let _ = writeln!(
        xml,
        "<b:beamlattice minlength=\"{}\" radius=\"{}\" cap=\"sphere\"{balls}><b:beams>",
        clean(1e-6),
        clean(radius)
    );
    let base = skin.vertices.len() as u32;
    let cap = |c: Cap| match c {
        Cap::Sphere => "sphere",
        Cap::Butt => "butt",
    };
    for beam in &b.lattice.beams {
        let _ = write!(
            xml,
            "<b:beam v1=\"{}\" v2=\"{}\" r1=\"{}\"",
            beam.v[0] + base,
            beam.v[1] + base,
            clean(beam.r[0])
        );
        if beam.r[1] != beam.r[0] {
            let _ = write!(xml, " r2=\"{}\"", clean(beam.r[1]));
        }
        for (k, c) in beam.cap.iter().enumerate() {
            if *c != Cap::Sphere {
                let _ = write!(xml, " cap{}=\"{}\"", k + 1, cap(*c));
            }
        }
        xml.push_str("/>\n");
    }
    xml.push_str("</b:beams>");
    if !b.balls.is_empty() {
        xml.push_str("<b2:balls>");
        for (v, r) in &b.balls {
            let _ = write!(
                xml,
                "<b2:ball vindex=\"{}\" r=\"{}\"/>",
                v + base,
                clean(*r)
            );
        }
        xml.push_str("</b2:balls>");
    }
    xml.push_str("</b:beamlattice></mesh></object>\n");
}

pub(super) fn encode(bodies: &[Body]) -> Vec<u8> {
    package(&model_xml(bodies))
}

/// The file around the `model` part.
fn package(model: &str) -> Vec<u8> {
    write_stored(&[
        ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
        ("_rels/.rels", ROOT_RELS.as_bytes()),
        ("3D/3dmodel.model", model.as_bytes()),
    ])
}
