// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sizes, tolerances and datums of a part as AP242 has them, bound to its
//! faces (docs/design/part-notes.md, "In a STEP file").

use super::brep::Made;
use super::text::{real, refs, string, Writer};
use std::collections::HashMap;

/// A face: the body among those of the product, and its face.
pub type FaceOf = (usize, usize);

/// A note a file can hold.
#[derive(Clone, Debug, PartialEq)]
pub struct StepNote {
    pub faces: Vec<FaceOf>,
    pub says: Says,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Says {
    /// The diameter of the faces.
    Diameter {
        value: f64,
        off: Off,
    },
    /// The distance from the faces to `to`.
    Distance {
        to: Vec<FaceOf>,
        value: f64,
        off: Off,
    },
    Datum {
        letter: String,
    },
    Tolerance {
        /// The name of the characteristic as the notes have it (`Position`).
        characteristic: String,
        value: f64,
        /// The zone is a cylinder.
        round: bool,
        /// `M` or `L`.
        modifier: Option<char>,
        /// In order: the letters of each datum and its modifier.
        datums: Vec<(Vec<String>, Option<char>)>,
    },
}

/// How far a size may be off.
#[derive(Clone, Debug, PartialEq)]
pub enum Off {
    Unsaid,
    /// Offsets from the nominal value, mm; the lower one first.
    Limits(f64, f64),
    /// A class of ISO 286: its letters, whether it is a hole's, its grade.
    Class(String, bool, String),
}

/// The entity of a characteristic, and whether it always has datums.
fn entity(characteristic: &str) -> Option<(&'static str, bool)> {
    Some(match characteristic {
        "Straightness" => ("STRAIGHTNESS_TOLERANCE", false),
        "Flatness" => ("FLATNESS_TOLERANCE", false),
        "Roundness" => ("ROUNDNESS_TOLERANCE", false),
        "Cylindricity" => ("CYLINDRICITY_TOLERANCE", false),
        "LineProfile" => ("LINE_PROFILE_TOLERANCE", false),
        "SurfaceProfile" => ("SURFACE_PROFILE_TOLERANCE", false),
        "Position" => ("POSITION_TOLERANCE", false),
        "Parallelism" => ("PARALLELISM_TOLERANCE", true),
        "Perpendicularity" => ("PERPENDICULARITY_TOLERANCE", true),
        "Angularity" => ("ANGULARITY_TOLERANCE", true),
        "Concentricity" => ("CONCENTRICITY_TOLERANCE", true),
        "Symmetry" => ("SYMMETRY_TOLERANCE", true),
        "CircularRunout" => ("CIRCULAR_RUNOUT_TOLERANCE", true),
        "TotalRunout" => ("TOTAL_RUNOUT_TOLERANCE", true),
        _ => return None,
    })
}

fn requirement(modifier: char) -> &'static str {
    match modifier {
        'L' => ".LEAST_MATERIAL_REQUIREMENT.",
        _ => ".MAXIMUM_MATERIAL_REQUIREMENT.",
    }
}

/// The ids the notes of one product hang on.
pub(super) struct Host<'a> {
    pub pds: u64,
    /// The representation that holds the solids.
    pub shape: u64,
    pub context: u64,
    pub mm: u64,
    /// The bodies written, `None` for one left out.
    pub bodies: &'a [Option<Made>],
}

struct Notes<'a> {
    w: &'a mut Writer,
    host: Host<'a>,
    /// One aspect for each group of faces, whatever refers to it.
    aspects: HashMap<Vec<u64>, u64>,
    datums: HashMap<String, u64>,
    /// `A|B|C` used by several frames is one system.
    systems: HashMap<String, u64>,
}

/// Writes `notes`. One whose faces are not in the file, or whose datum no
/// note gives, is left out.
pub(super) fn write(w: &mut Writer, notes: &[StepNote], host: Host) {
    let mut all = Notes {
        w,
        host,
        aspects: HashMap::new(),
        datums: HashMap::new(),
        systems: HashMap::new(),
    };
    // Datums first: their faces are datum features, and frames name them.
    let datum = |n: &&StepNote| matches!(n.says, Says::Datum { .. });
    for note in notes.iter().filter(datum) {
        all.note(note);
    }
    for note in notes.iter().filter(|n| !datum(n)) {
        all.note(note);
    }
}

impl Notes<'_> {
    fn faces(&self, of: &[FaceOf]) -> Option<Vec<u64>> {
        let one = |&(body, face): &FaceOf| {
            let made = self.host.bodies.get(body)?.as_ref()?;
            made.faces.get(face).copied().filter(|&id| id != 0)
        };
        let mut ids: Vec<u64> = of.iter().map(one).collect::<Option<_>>()?;
        ids.sort_unstable();
        ids.dedup();
        (!ids.is_empty()).then_some(ids)
    }

    /// The aspect of the part that `of` is.
    fn aspect(&mut self, of: &[FaceOf], entity: &str) -> Option<u64> {
        let faces = self.faces(of)?;
        if let Some(&there) = self.aspects.get(&faces) {
            return Some(there);
        }
        let (pds, shape) = (self.host.pds, self.host.shape);
        let id = self.w.add(format!("{entity}('','',#{pds},.T.)"));
        let number = self.aspects.len() + 1;
        self.w.add(format!("ID_ATTRIBUTE('F{number}',#{id})"));
        self.w.add(match faces.as_slice() {
            [one] => format!("GEOMETRIC_ITEM_SPECIFIC_USAGE('','',#{id},#{shape},#{one})"),
            many => format!(
                "ITEM_IDENTIFIED_REPRESENTATION_USAGE('','',#{id},#{shape},\
                 SET_REPRESENTATION_ITEM({}))",
                refs(many)
            ),
        });
        self.aspects.insert(faces, id);
        Some(id)
    }

    fn length(&mut self, value: f64) -> u64 {
        let mm = self.host.mm;
        self.w.add(format!(
            "LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE({}),#{mm})",
            real(value)
        ))
    }

    fn note(&mut self, note: &StepNote) -> Option<()> {
        match &note.says {
            Says::Datum { letter } => {
                if self.datums.contains_key(letter) {
                    return None;
                }
                let feature = self.aspect(&note.faces, "DATUM_FEATURE")?;
                let pds = self.host.pds;
                let text = format!("DATUM('','',#{pds},.F.,{})", string(letter));
                let datum = self.w.add(text);
                self.w.add(format!(
                    "SHAPE_ASPECT_RELATIONSHIP('','',#{feature},#{datum})"
                ));
                self.datums.insert(letter.clone(), datum);
            }
            Says::Diameter { value, off } => {
                let of = self.aspect(&note.faces, "SHAPE_ASPECT")?;
                let size = self.w.add(format!("DIMENSIONAL_SIZE(#{of},'diameter')"));
                self.size(size, *value, off);
            }
            Says::Distance { to, value, off } => {
                self.faces(to)?;
                let from = self.aspect(&note.faces, "SHAPE_ASPECT")?;
                let to = self.aspect(to, "SHAPE_ASPECT")?;
                let size = self.w.add(format!(
                    "DIMENSIONAL_LOCATION('linear distance','',#{from},#{to})"
                ));
                self.size(size, *value, off);
            }
            Says::Tolerance {
                characteristic,
                value,
                round,
                modifier,
                datums,
            } => {
                let (entity, always) = entity(characteristic)?;
                if always && datums.is_empty() {
                    return None;
                }
                let system = match datums.is_empty() {
                    true => None,
                    false => Some(self.system(datums)?),
                };
                let of = self.aspect(&note.faces, "SHAPE_ASPECT")?;
                let size = self.length(*value);
                let base = format!("'','',#{size},#{of}");
                let text =
                    match (system, modifier) {
                        (None, None) => format!("{entity}({base})"),
                        (Some(system), None) if always => format!("{entity}({base},(#{system}))"),
                        _ => {
                            let mut parts = vec![
                                format!("GEOMETRIC_TOLERANCE({base})"),
                                format!("{entity}()"),
                            ];
                            parts.extend(system.map(|s| {
                                format!("GEOMETRIC_TOLERANCE_WITH_DATUM_REFERENCE((#{s}))")
                            }));
                            parts.extend(modifier.map(|m| {
                                format!("GEOMETRIC_TOLERANCE_WITH_MODIFIERS(({}))", requirement(m))
                            }));
                            // The parts of a complex entity go by their names.
                            parts.sort_by(|a, b| name(a).cmp(name(b)));
                            format!("({})", parts.concat())
                        }
                    };
                let tolerance = self.w.add(text);
                if *round {
                    let pds = self.host.pds;
                    let form = self
                        .w
                        .add("TOLERANCE_ZONE_FORM('within a cylinder')".into());
                    self.w.add(format!(
                        "TOLERANCE_ZONE('','',#{pds},.F.,(#{tolerance}),#{form})"
                    ));
                }
            }
        }
        Some(())
    }

    /// The value of the size `dimension` and what it may be off.
    fn size(&mut self, dimension: u64, value: f64, off: &Off) {
        let (mm, context) = (self.host.mm, self.host.context);
        let item = self.w.add(format!(
            "(LENGTH_MEASURE_WITH_UNIT()MEASURE_REPRESENTATION_ITEM()\
             MEASURE_WITH_UNIT(LENGTH_MEASURE({}),#{mm})REPRESENTATION_ITEM('nominal value'))",
            real(value)
        ));
        let rep = self.w.add(format!(
            "SHAPE_DIMENSION_REPRESENTATION('',(#{item}),#{context})"
        ));
        self.w.add(format!(
            "DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(#{dimension},#{rep})"
        ));
        let range = match off {
            Off::Unsaid => return,
            Off::Limits(lower, upper) => {
                let (lower, upper) = (self.length(*lower), self.length(*upper));
                format!("TOLERANCE_VALUE(#{lower},#{upper})")
            }
            Off::Class(letters, hole, grade) => {
                let zone = if *hole { "hole" } else { "shaft" };
                format!(
                    "LIMITS_AND_FITS({},'{zone}',{},'')",
                    string(letters),
                    string(grade)
                )
            }
        };
        let range = self.w.add(range);
        self.w
            .add(format!("PLUS_MINUS_TOLERANCE(#{range},#{dimension})"));
    }

    /// The datums of a frame in their order; `None` when no note gives one.
    fn system(&mut self, datums: &[(Vec<String>, Option<char>)]) -> Option<u64> {
        let key = format!("{datums:?}");
        if let Some(&there) = self.systems.get(&key) {
            return Some(there);
        }
        let known = |letter: &String| self.datums.get(letter).copied();
        let ids: Option<Vec<Vec<u64>>> = (datums.iter())
            .map(|(letters, _)| letters.iter().map(known).collect())
            .collect();
        let pds = self.host.pds;
        let mut places = Vec::new();
        for (datum, (_, modifier)) in ids?.iter().zip(datums) {
            let modifiers = match modifier {
                Some(m) => format!("({})", requirement(*m)),
                None => "$".to_owned(),
            };
            let base = match datum.as_slice() {
                [] => return None,
                [one] => format!("#{one}"),
                many => {
                    let element = |d: &u64| {
                        self.w
                            .add(format!("DATUM_REFERENCE_ELEMENT('','',#{pds},.F.,#{d},$)"))
                    };
                    let elements: Vec<u64> = many.iter().map(element).collect();
                    format!("COMMON_DATUM_LIST({})", refs(&elements))
                }
            };
            places.push(self.w.add(format!(
                "DATUM_REFERENCE_COMPARTMENT('','',#{pds},.F.,{base},{modifiers})"
            )));
        }
        let id = self
            .w
            .add(format!("DATUM_SYSTEM('','',#{pds},.F.,{})", refs(&places)));
        self.systems.insert(key, id);
        Some(id)
    }
}

/// The name of a part of a complex entity.
fn name(part: &str) -> &str {
    part.split('(').next().unwrap_or(part)
}
