// SPDX-License-Identifier: AGPL-3.0-or-later
//! Import of foreign files (docs/design/import.md): meshes and points, STEP
//! B-rep solids and assemblies, and IGES solids.
//!
//! - **STL** ([`stl`]): ASCII or binary triangles, welded into a mesh. The
//!   file carries no unit; the import dialog asks for one (mm by default).
//!   The result is a [`MeshBody`] feature `Mesh.n` in a geometrical set:
//!   shown, picked as a whole, measured when closed, part of a clash and of
//!   an export, but never modelled on (an imported STL is a cloud or
//!   mesh, not a solid).
//! - **PLY, OBJ, lists of points** ([`points`]): meshes the same way; points
//!   without triangles are made into a mesh (`mesh_tools::cloud`).
//! - **STEP** ([`step`]): our own ISO 10303-21 reader. The analytic B-rep
//!   entities the kernel can hold (planes, cylinders, cones, spheres, tori;
//!   lines, circles, ellipses) become a [`DatumSolid`] feature `Solid.n`: a
//!   dead solid, not parametric, that later features model on (an
//!   imported datum solid). An assembly becomes a product with part
//!   documents. Anything else is refused by name and count.
//! - **IGES** ([`iges`]): our own IGES 5.3 reader. Manifold solid B-rep
//!   objects and trimmed surfaces sewn into closed shells become dead
//!   solids the same way, one per solid; sheets, wires and entities the
//!   kernel has no form for are named in a notice.
//!
//! - **Path files** ([`beads`]): the beads a printer lays along its path, as a
//!   mesh with the volume that came out (docs/design/bead-paths.md).
//! - **IDF** ([`idf`]): a circuit board with its parts as plates and blocks,
//!   from the Intermediate Data Format 3.0 (docs/design/boards.md).
//!
//! Everything here is pure: bytes in, data out. The front end reads the
//! file (`FileRequest::Import`, File > Open) and the workspace makes the
//! documents and features (workspace_import.rs).

pub mod beads;
pub mod bounds;
pub mod drawn;
pub mod idf;
pub mod iges;
pub mod legacy;
pub mod mesh;
mod obj;
mod ply;
pub mod points;
pub mod step;
pub mod stl;
pub mod taken;

pub use mesh::MeshBody;
pub use taken::Taking;

use serde::{Deserialize, Serialize};

/// Why a file could not be imported: an i18n key and what it is about
/// (an entity and its count, a line number), shown as the notice's detail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportError {
    pub key: &'static str,
    pub detail: String,
}

impl ImportError {
    pub fn new(key: &'static str, detail: String) -> Self {
        ImportError { key, detail }
    }
}

/// The kinds of foreign file the import reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    /// Triangles or points ([`points::MESHES`]).
    Mesh,
    Step,
    Iges,
    Idf,
    /// Where the nozzle of a printer goes.
    Path,
}

/// The extensions File > Open and File > Import offer besides the
/// documents.
pub const EXTENSIONS: &[&str] = &[
    "stl", "ply", "obj", "xyz", "asc", "pts", "stp", "step", "igs", "iges", "emn", "idf", "gcode",
    "gco",
];

impl FileKind {
    /// The kind a file name says (by its extension, any case).
    pub fn of_name(name: &str) -> Option<FileKind> {
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        match ext.as_str() {
            "stp" | "step" | "p21" => Some(FileKind::Step),
            "igs" | "iges" => Some(FileKind::Iges),
            "emn" | "idf" => Some(FileKind::Idf),
            "gcode" | "gco" => Some(FileKind::Path),
            e if points::MESHES.contains(&e) => Some(FileKind::Mesh),
            _ => None,
        }
    }
}

/// Is `name` a file of another program (and not an OpenKangal document)? Also
/// one that is not read here: [`refusal`] says then where it goes.
pub fn is_foreign(name: &str) -> bool {
    FileKind::of_name(name).is_some() || refusal(name) != "err_import_kind"
}

/// Why the file `name`, of no [`FileKind`], does not open as a part: an i18n
/// key about the file, which says what to do with one of that kind.
pub fn refusal(name: &str) -> &'static str {
    let ending = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    match ending.as_deref() {
        Some("dxf") => "err_import_dxf",
        Some("svg") => "err_import_svg",
        Some("dwg") => "err_import_dwg",
        Some("3mf" | "glb" | "gltf" | "amf" | "off") => "err_import_mesh_kind",
        Some("sat" | "sab" | "x_t" | "x_b" | "xmt_txt" | "jt" | "3dm") => "err_import_solid_kind",
        _ => "err_import_kind",
    }
}

/// `bytes` of the file `name` with those of the file that belongs to it, when
/// `read` finds one: a circuit board has its parts in a second file.
pub fn with_companion(
    name: &str,
    mut bytes: Vec<u8>,
    read: impl FnOnce(&str) -> Option<Vec<u8>>,
) -> Vec<u8> {
    if let Some(more) = idf::library_beside(name).and_then(|n| read(&n)) {
        bytes.push(b'\n');
        bytes.extend(more);
    }
    bytes
}

/// The solids of a B-rep file (STEP or IGES) or of a circuit board as a model of parts, and
/// a notice of what the import leaves out (solids that do not hold together,
/// IGES sheets and wires), had to heal or took otherwise than it stands in
/// the file; `how` is what the user asks of the surfaces. `tell` hears how far
/// a STEP file is read. `None` for a mesh.
pub fn read_brep(
    kind: FileKind,
    bytes: &[u8],
    name: &str,
    how: Taking,
    tell: step::Tell,
) -> Option<Result<(step::Model, Option<ImportError>), ImportError>> {
    match kind {
        FileKind::Mesh | FileKind::Path => None,
        FileKind::Step => Some(step::read_telling(bytes, name, how, tell).map(|m| {
            let note = m.remark();
            (m, note)
        })),
        FileKind::Iges => Some(iges::read_as(bytes, name, how).and_then(|m| {
            let note = m.remark();
            Ok((m.into_parts()?, note))
        })),
        FileKind::Idf => {
            let text = legacy::text(bytes);
            Some(idf::read(&text).and_then(|files| idf::model(&files, &stem(name))))
        }
    }
}

/// The stem of a file name: `bracket` of `C:\parts\bracket.stp`.
pub fn stem(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = base.rsplit_once('.').map_or(base, |(s, _)| s);
    if stem.is_empty() {
        "Imported".to_owned()
    } else {
        stem.to_owned()
    }
}

/// The length unit an STL file is read in (the format has none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LengthUnit {
    #[default]
    Mm,
    Cm,
    M,
    Inch,
}

impl LengthUnit {
    pub const ALL: [LengthUnit; 4] = [
        LengthUnit::Mm,
        LengthUnit::M,
        LengthUnit::Inch,
        LengthUnit::Cm,
    ];

    /// Millimetres in one unit.
    pub fn mm(self) -> f64 {
        match self {
            LengthUnit::Mm => 1.0,
            LengthUnit::Cm => 10.0,
            LengthUnit::M => 1000.0,
            LengthUnit::Inch => 25.4,
        }
    }

    /// The i18n key of its name in the dialog.
    pub fn key(self) -> &'static str {
        match self {
            LengthUnit::Mm => "unit_mm",
            LengthUnit::Cm => "unit_cm",
            LengthUnit::M => "unit_m",
            LengthUnit::Inch => "unit_inch",
        }
    }

    /// The name agents and the format use.
    pub fn id(self) -> &'static str {
        match self {
            LengthUnit::Mm => "mm",
            LengthUnit::Cm => "cm",
            LengthUnit::M => "m",
            LengthUnit::Inch => "inch",
        }
    }

    pub fn from_id(id: &str) -> Option<LengthUnit> {
        LengthUnit::ALL.into_iter().find(|u| u.id() == id)
    }
}

/// The unit keys in the dialog's order (`LengthUnit::ALL`).
pub const UNIT_KEYS: [&str; 4] = ["unit_mm", "unit_m", "unit_inch", "unit_cm"];

#[cfg(test)]
mod random_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_kinds_and_stems_come_from_the_name() {
        assert_eq!(FileKind::of_name("a/B.STEP"), Some(FileKind::Step));
        assert_eq!(FileKind::of_name("x.stp"), Some(FileKind::Step));
        assert_eq!(FileKind::of_name("x.Stl"), Some(FileKind::Mesh));
        assert_eq!(FileKind::of_name("x.PLY"), Some(FileKind::Mesh));
        assert!(points::MESHES.iter().all(|e| EXTENSIONS.contains(e)));
        assert_eq!(FileKind::of_name("x.IGS"), Some(FileKind::Iges));
        assert_eq!(FileKind::of_name("x.iges"), Some(FileKind::Iges));
        assert_eq!(FileKind::of_name("x.EMN"), Some(FileKind::Idf));
        assert_eq!(FileKind::of_name("x.gcode"), Some(FileKind::Path));
        assert_eq!(FileKind::of_name("x.kpart"), None);
        assert_eq!(stem("C:\\parts\\bracket.stp"), "bracket");
        assert_eq!(stem("/tmp/pin.stl"), "pin");
        assert_eq!(UNIT_KEYS, LengthUnit::ALL.map(LengthUnit::key));
    }
}
