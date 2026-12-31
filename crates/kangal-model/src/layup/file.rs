// SPDX-License-Identifier: AGPL-3.0-or-later
//! A layup as a file of its own (docs/design/composites.md, "A layup as a
//! file"): materials, stacks, directions and plies with their edges as points,
//! for a program that knows nothing of this one, and read back into a layup.

use super::{
    BorderRow, Laid, Layup, NamedStack, PlyMaterial, PlyRow, TableRow, TurnRow, ZeroBy, ZoneRow,
};
use kangal_composite::Stack;
use kangal_layup::area::Area;
use kangal_layup::Rule;
use serde::{Deserialize, Serialize};

/// The first field of the file.
const WHAT: &str = "layup";
const VERSION: u32 = 1;

/// The units of all numbers, told for the reader; no others are read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Units {
    length: String,
    stress: String,
    density: String,
    angle: String,
}

impl Default for Units {
    fn default() -> Self {
        let own = |t: &str| t.to_owned();
        Units {
            length: own("mm"),
            stress: own("MPa"),
            density: own("kg/mm3"),
            angle: own("deg"),
        }
    }
}

/// A closed curve through points, its left inside as seen from the top.
type Ring = Vec<[f64; 3]>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilePly {
    pub name: String,
    /// From 0.
    pub material: usize,
    /// Degrees from the direction of the layup.
    pub angle: f64,
    /// It covers the whole surface.
    #[serde(default)]
    pub whole: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// As it lies now.
    #[serde(default)]
    pub rings: Vec<Ring>,
    /// Straight cuts, degrees.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cut_angles: Vec<f64>,
    /// How far it is cut back from its contour or rule, mm; `rings` are so
    /// already.
    #[serde(default)]
    pub back: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileZone {
    pub name: String,
    pub laminate: String,
    #[serde(default)]
    pub whole: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// A strip between two regions: the share of its width free of ends at both
    /// sides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strip: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayupFile {
    file: String,
    version: u32,
    units: Units,
    pub materials: Vec<PlyMaterial>,
    #[serde(default)]
    pub stacks: Vec<NamedStack>,
    /// What 0 degrees is measured by; the element itself is of the part.
    #[serde(default)]
    pub zero: ZeroBy,
    #[serde(default)]
    pub follow: bool,
    #[serde(default)]
    pub turns: Vec<TurnRow>,
    /// Of the edges of cores, degrees.
    #[serde(default)]
    pub slant: f64,
    /// The first one lies on the surface.
    pub plies: Vec<FilePly>,
    /// When there are any the plies follow from them.
    #[serde(default)]
    pub regions: Vec<FileZone>,
    /// The plies told by the regions they lie in, in place of the laminates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub table: Vec<TableRow>,
    /// Where plies end between two regions in a way of their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub borders: Vec<BorderRow>,
}

/// Why a file is not taken, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileError(pub String);

fn rings(area: &Area) -> Vec<Ring> {
    let ring = |l: &kangal_layup::Loop| l.points().map(|p| p.to_array()).collect();
    area.loops.iter().map(ring).collect()
}

impl LayupFile {
    /// `laid`: the plies as they lie, for their edges.
    pub fn of(def: &Layup, laid: &Laid) -> LayupFile {
        let edges = |n: usize| laid.plies.get(n).map_or_else(Vec::new, |p| rings(&p.area));
        // Plies that follow from zones or a solid go out as they were found.
        let plies = match def.zones.is_empty() && def.out_of.is_none() {
            true => (def.plies.iter().enumerate())
                .map(|(n, p)| FilePly {
                    name: p.name.clone(),
                    material: p.material,
                    angle: p.angle,
                    whole: p.contour.is_none() && p.rule.is_none(),
                    rule: p.rule.clone(),
                    rings: edges(n),
                    cut_angles: p.cut_angles.clone(),
                    back: p.back,
                })
                .collect(),
            false => (laid.plies.iter().zip(&laid.names).enumerate())
                .map(|(n, (p, name))| FilePly {
                    name: name.clone(),
                    material: p.layer.material,
                    angle: p.layer.angle,
                    whole: p.area.is_whole(),
                    rule: None,
                    rings: edges(n),
                    cut_angles: Vec::new(),
                    back: 0.0,
                })
                .collect(),
        };
        let zone = |z: &ZoneRow| FileZone {
            name: z.name.clone(),
            laminate: z.laminate.clone(),
            whole: z.contour.is_none() && z.rule.is_none() && z.cell.is_none(),
            rule: z.rule.clone(),
            strip: z.strip,
        };
        LayupFile {
            file: WHAT.to_owned(),
            version: VERSION,
            units: Units::default(),
            materials: def.materials.clone(),
            stacks: def.stacks.clone(),
            zero: def.zero,
            follow: def.follow,
            turns: def.turns.clone(),
            slant: def.slant,
            plies,
            regions: match def.out_of {
                None => def.zones.iter().map(zone).collect(),
                Some(_) => Vec::new(),
            },
            table: match def.out_of {
                None => def.table.clone(),
                Some(_) => Vec::new(),
            },
            borders: match def.out_of {
                None => def.borders.clone(),
                Some(_) => Vec::new(),
            },
        }
    }

    /// Numbers are written with as many digits as bring them back unchanged.
    pub fn to_text(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_text(text: &str) -> Result<LayupFile, FileError> {
        let fail = |why: String| Err(FileError(why));
        let own: LayupFile = match serde_json::from_str(text) {
            Ok(own) => own,
            Err(e) => return fail(e.to_string()),
        };
        if own.file != WHAT || own.version != VERSION {
            return fail(format!("version {VERSION} of a {WHAT} file is expected"));
        }
        if own.units != Units::default() {
            return fail("only mm, MPa, kg/mm3 and degrees are read".to_owned());
        }
        own.check()?;
        Ok(own)
    }

    fn check(&self) -> Result<(), FileError> {
        if self.materials.is_empty() {
            return Err(FileError("it has no material".to_owned()));
        }
        for m in &self.materials {
            m.check().map_err(|e| FileError(e.to_string()))?;
        }
        let rule = |name: &str, text: &Option<String>| match text.as_deref().map(Rule::read) {
            Some(Err(e)) => Err(FileError(format!("{name}: {e}"))),
            _ => Ok(()),
        };
        for p in &self.plies {
            if p.material >= self.materials.len() {
                let why = format!("{}: material {} is not there", p.name, p.material);
                return Err(FileError(why));
            }
            rule(&p.name, &p.rule)?;
        }
        for z in &self.regions {
            rule(&z.name, &z.rule)?;
            let read = Stack::read_with(&z.laminate, 0, &self.stacks);
            read.map_err(|e| FileError(format!("{}: {e}", z.name)))?;
        }
        for r in &self.table {
            let there = r.zones.iter().all(|z| *z < self.regions.len());
            if r.material >= self.materials.len() || !there {
                let why = format!("{}: its material or a region is not there", r.name);
                return Err(FileError(why));
            }
        }
        Ok(())
    }

    /// Puts it into `def`, which keeps its surface and its direction. A ply or
    /// region within curves keeps those that the row of the same name has in
    /// `def`; the names of those without such a row come back: they cover the
    /// whole surface until curves are picked.
    pub fn into_layup(self, def: &mut Layup) -> Vec<String> {
        let mut open = Vec::new();
        let same_zero = def.zero == self.zero && def.follow == self.follow;
        if !same_zero {
            // What is picked for one kind of direction does not fit another.
            def.direction = None;
        }
        (def.zero, def.follow) = (self.zero, self.follow);
        (def.turns, def.stacks, def.slant) = (self.turns, self.stacks, self.slant);
        def.materials = self.materials;
        (def.table, def.borders) = (self.table, self.borders);
        let mut missing = |name: &str, whole: bool, has: bool| {
            if !whole && !has {
                open.push(name.to_owned());
            }
        };
        if !self.regions.is_empty() {
            let row = |z: FileZone| {
                let old = def.zones.iter().find(|o| o.name == z.name);
                let contour = old.and_then(|o| o.contour.clone());
                let contour = contour.filter(|_| !z.whole && z.rule.is_none());
                // A cell of the net that is there already.
                let cell = old.and_then(|o| o.cell).filter(|_| !z.whole);
                let has = z.rule.is_some() || contour.is_some() || cell.is_some();
                missing(&z.name, z.whole, has);
                ZoneRow {
                    name: z.name,
                    contour,
                    laminate: z.laminate,
                    rule: z.rule,
                    cell,
                    strip: z.strip,
                }
            };
            let zones = self.regions.into_iter().map(row).collect();
            def.zones = zones;
            return open;
        }
        def.zones.clear();
        let row = |p: FilePly| {
            let old = def.plies.iter().find(|o| o.name == p.name);
            let contour = old.and_then(|o| o.contour.clone());
            let contour = contour.filter(|_| !p.whole && p.rule.is_none());
            missing(&p.name, p.whole, p.rule.is_some() || contour.is_some());
            PlyRow {
                name: p.name,
                material: p.material,
                angle: p.angle,
                contour,
                cut: old.and_then(|o| o.cut.clone()),
                cut_angles: p.cut_angles,
                back: p.back,
                rule: p.rule,
            }
        };
        let plies = self.plies.into_iter().map(row).collect();
        def.plies = plies;
        open
    }
}
