// SPDX-License-Identifier: AGPL-3.0-or-later
//! Antenna (Part Design, docs/design/waves.md, "Ready antennas"): first sizes
//! of a dipole, a patch, a horn, a row of rods or a small loop from the
//! frequency. OK draws it as bodies of their own with their materials.

use super::stages::body_for;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::doc::{
    Extrusion, FeatureId, FeatureKind, MultiSection, MultiSections, Reference, SectionCoupling,
};
use crate::i18n::Lang;
use crate::material::{self, Target};
use crate::reference::{FramePart, FrameRef, PlaneDef};
use crate::sketch::{Sketch, SketchEntity, Support};
use crate::units::{NumberFormat, Quantity};
use glam::DVec3;
use kangal_kernel::geom::{Mesh, Plane, Tri};
use kangal_kernel::prism::prism;
use kangal_kernel::profile::{find_loops, regions};
use kangal_kernel::tess::preview_mesh;
use kangal_waves::first::{Drawn, First, Kind, Lies, Piece, Role, RowLength};
use kangal_waves::LIGHT;

const KIND: &str = "f_al_kind";
const FREQUENCY: &str = "f_al_frequency";
const BOARD: &str = "f_al_board";
const PERMITTIVITY: &str = "f_al_permittivity";
const THICK: &str = "f_al_thick";
const RESISTANCE: &str = "f_al_resistance";
const GAIN: &str = "f_al_gain";
const GUIDE_WIDE: &str = "f_al_guide_wide";
const GUIDE_HIGH: &str = "f_al_guide_high";
const LENGTH: &str = "f_al_length";
const AROUND: &str = "f_al_around";
const TABLE: &str = "f_al_table";
const NOTE: &str = "f_al_note";

const KINDS: &[&str] = &["al_dipole", "al_patch", "al_horn", "al_row", "al_loop"];
const PATCH: usize = 1;
const HORN: usize = 2;
const ROW: usize = 3;
const LOOP: usize = 4;
const BOARDS: &[&str] = &["al_fr4", "al_ptfe", "al_other_board"];
/// The materials of the first boards; the last has none.
const OF_BOARD: [&str; 2] = ["FR-4 laminate", "PTFE"];
const LENGTHS: &[&str] = &["al_row_three", "al_row_five", "al_row_six", "al_row_twelve"];
const OF_LENGTH: [RowLength; 4] = [
    RowLength::Three,
    RowLength::Five,
    RowLength::Six,
    RowLength::Twelve,
];
const COPPER: &str = "Copper Cu-ETP";
const AIR: &str = "Air";
const GIGA: f64 = 1e9;
/// A usual guide, in waves: only one kind of wave goes through it.
const USUAL_GUIDE: [f64; 2] = [0.76, 0.34];

/// The Antenna dialog.
pub struct AntennaLayoutCommand {
    kind: usize,
    /// GHz.
    frequency: f64,
    board: usize,
    /// Of another board.
    permittivity: f64,
    thick: f64,
    resistance: f64,
    /// dBi.
    gain: f64,
    /// 0: found.
    guide: [f64; 2],
    length: usize,
    around: f64,
    format: NumberFormat,
    first: Option<First>,
    shown: Option<Mesh>,
}

impl Default for AntennaLayoutCommand {
    fn default() -> Self {
        AntennaLayoutCommand {
            kind: 0,
            frequency: 2.4,
            board: 0,
            permittivity: 3.0,
            thick: 1.6,
            resistance: 50.0,
            gain: 15.0,
            guide: [0.0; 2],
            length: 0,
            around: 0.1,
            format: NumberFormat::default(),
            first: None,
            shown: None,
        }
    }
}

/// Of a material at room temperature.
fn permittivity_of(name: &str) -> Option<f64> {
    let data = kangal_matdata::builtin::find(name)?;
    data.permittivity_at(kangal_matdata::ROOM_TEMPERATURE).ok()
}

fn entity(p: &Piece) -> SketchEntity {
    match *p {
        Piece::Line([a, b]) => SketchEntity::Line {
            a: a.into(),
            b: b.into(),
        },
        Piece::Arc { centre, ends } => SketchEntity::Arc {
            center: centre.into(),
            start: ends[0].into(),
            end: ends[1].into(),
        },
    }
}

fn entities(d: &Drawn) -> Vec<SketchEntity> {
    d.loops.iter().flatten().map(entity).collect()
}

fn plane(lies: Lies) -> Plane {
    match lies {
        Lies::Upright => Plane::ZX,
        Lies::Flat => Plane::XY,
    }
}

/// The corners of a rectangle about the axis Z, anticlockwise from above.
fn corners([x, y]: [f64; 2]) -> [[f64; 2]; 4] {
    let (x, y) = (0.5 * x, 0.5 * y);
    [[-x, -y], [x, -y], [x, y], [-x, y]]
}

fn rectangle(sides: [f64; 2]) -> Vec<SketchEntity> {
    let all = corners(sides);
    let next = all.iter().cycle().skip(1);
    let line = |(a, b): (&[f64; 2], &[f64; 2])| SketchEntity::Line {
        a: (*a).into(),
        b: (*b).into(),
    };
    all.iter().zip(next).map(line).collect()
}

/// What is inside of a horn: its guide below, its opening above.
fn horn_mesh(opening: [f64; 2], depth: f64, guide: [f64; 2], below: f64) -> Mesh {
    let rings = [(-below, guide), (0.0, guide), (depth, opening)]
        .map(|(z, sides)| corners(sides).map(|[x, y]| DVec3::new(x, y, z)));
    let mut out = Mesh::default();
    let mut add = |p: [DVec3; 3]| {
        let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        out.tris.push(Tri { p, normal, face: 0 });
    };
    for w in rings.windows(2) {
        for i in 0..4 {
            let j = (i + 1) % 4;
            add([w[0][i], w[0][j], w[1][j]]);
            add([w[0][i], w[1][j], w[1][i]]);
        }
    }
    let ([a, b, c, d], [e, f, g, h]) = (rings[0], rings[2]);
    for p in [[a, c, b], [a, d, c], [e, f, g], [e, g, h]] {
        add(p);
    }
    for r in rings {
        for i in 0..4 {
            out.edges.push([r[i], r[(i + 1) % 4]]);
            out.edge_of.push(0);
        }
    }
    out
}

fn shown(first: &First) -> Mesh {
    if let First::Horn {
        opening,
        depth,
        guide,
        wave,
    } = *first
    {
        return horn_mesh(opening, depth, guide, 0.5 * wave);
    }
    let mut out = Mesh::default();
    for d in first.drawn() {
        let all = regions(&find_loops(&entities(&d), 1e-6));
        let half = 0.5 * d.thick;
        out.join(preview_mesh(&prism(&plane(d.lies), &all, -half, half).0));
    }
    out
}

fn base(cx: &Cx, wanted: Plane) -> Option<FeatureId> {
    let mut all = cx.doc.state.features.iter();
    let found = all.find(|f| matches!(&f.kind, FeatureKind::Plane(p) if *p == wanted));
    found.map(|f| f.id)
}

fn sketched(
    cx: &mut Cx,
    body: FeatureId,
    plane: FeatureId,
    all: impl IntoIterator<Item = SketchEntity>,
) -> FeatureId {
    let mut sketch = Sketch::new(Support::Plane(plane));
    for e in all {
        sketch.add(e);
    }
    let sketch = (cx.doc).add_to(Some(body), "Sketch", FeatureKind::Sketch(sketch));
    if let Some(f) = cx.doc.feature_mut(sketch) {
        f.hidden = true;
    }
    sketch
}

/// The inside of a horn as one body of air: its sides are the metal.
fn draw_horn(
    cx: &mut Cx,
    opening: [f64; 2],
    depth: f64,
    guide: [f64; 2],
    below: f64,
) -> Option<FeatureId> {
    let flat = base(cx, Plane::XY)?;
    let above = PlaneDef::Offset {
        plane: Reference::Frame(FrameRef::origin(FramePart::Xy)),
        offset: depth,
        reversed: false,
    };
    let above = cx.doc.add("Plane", FeatureKind::RefPlane(above));
    if let Some(f) = cx.doc.feature_mut(above) {
        f.hidden = true;
    }
    let body = body_for(&mut cx.doc, "Inside of the Horn");
    let lower = sketched(cx, body, flat, rectangle(guide));
    let upper = sketched(cx, body, above, rectangle(opening));
    let mut pad = Extrusion::new(lower, below);
    pad.reversed = true;
    (cx.doc).add_to(Some(body), "Pad", FeatureKind::Pad(pad));
    let mut flare = MultiSections::new();
    // Corner to corner: by the ratio of their lengths the corners of a flat
    // guide would run into the sides of a squarer opening, and the walls bend.
    flare.coupling = SectionCoupling::Vertices;
    flare.sections = [lower, upper]
        .map(|s| MultiSection::new(Reference::Plane(s)))
        .into();
    let last = (cx.doc).add_to(
        Some(body),
        "Multi-sections Solid",
        FeatureKind::MultiSections(flare),
    );
    let air = material::builtin(AIR);
    cx.doc.state.materials.set(Target::Body(body), air);
    Some(last)
}

fn draw(cx: &mut Cx, first: &First, board: Option<&str>) -> Option<FeatureId> {
    if let First::Horn {
        opening,
        depth,
        guide,
        wave,
    } = *first
    {
        return draw_horn(cx, opening, depth, guide, 0.5 * wave);
    }
    let drawn = first.drawn();
    let on_board = drawn.iter().any(|d| d.role == Role::Board);
    let planes: Option<Vec<FeatureId>> = drawn.iter().map(|d| base(cx, plane(d.lies))).collect();
    let mut last = None;
    for (d, plane) in drawn.iter().zip(planes?) {
        let (name, made_of) = match d.role {
            Role::Metal if on_board => ("Patch", Some(COPPER)),
            Role::Metal => ("Metal", Some(COPPER)),
            Role::Ground => ("Ground", Some(COPPER)),
            Role::Board => ("Board", board),
            Role::Gap if on_board => ("Feed", board),
            Role::Gap => ("Feed", Some(AIR)),
        };
        let body = body_for(&mut cx.doc, name);
        let sketch = sketched(cx, body, plane, entities(d));
        let mut pad = Extrusion::new(sketch, 0.5 * d.thick);
        pad.mirrored = true;
        last = Some((cx.doc).add_to(Some(body), "Pad", FeatureKind::Pad(pad)));
        if let Some(name) = made_of {
            let own = material::builtin(name);
            cx.doc.state.materials.set(Target::Body(body), own);
        }
    }
    last
}

impl AntennaLayoutCommand {
    fn board_material(&self) -> Option<&'static str> {
        OF_BOARD.get(self.board).copied()
    }

    fn wished(&self) -> Kind {
        let wave = LIGHT / (GIGA * self.frequency);
        match self.kind {
            PATCH => Kind::Patch {
                permittivity: (self.board_material())
                    .and_then(permittivity_of)
                    .unwrap_or(self.permittivity),
                height: self.thick,
                resistance: self.resistance,
            },
            HORN => Kind::Horn {
                gain: 10f64.powf(0.1 * self.gain),
                guide: [0, 1].map(|i| match self.guide[i] > 0.0 {
                    true => self.guide[i],
                    false => USUAL_GUIDE[i] * wave,
                }),
            },
            ROW => Kind::Row(OF_LENGTH[self.length]),
            LOOP => Kind::Loop {
                around: self.around,
            },
            _ => Kind::Dipole,
        }
    }

    fn update(&mut self) {
        let first = self.wished().first(GIGA * self.frequency);
        if first != self.first || self.shown.is_none() {
            self.shown = first.as_ref().map(shown);
            self.first = first;
        }
    }

    fn lines(&self, first: &First) -> Vec<String> {
        let mm = |v: f64| self.format.text(Quantity::Length, v);
        let ohm = |v: f64| self.format.text(Quantity::Resistance, v);
        match first {
            First::Dipole { length } => vec![
                format!("Length: {}", mm(*length)),
                format!("Resistance: about {}", ohm(73.0)),
                "Gain: 2.15 dBi".into(),
            ],
            First::Patch {
                width,
                length,
                feed,
                resistance,
                ..
            } => vec![
                format!("Width, along Y: {}", mm(*width)),
                format!("Length, along X: {}", mm(*length)),
                format!("Fed so far from the edge: {}", mm(*feed)),
                format!("Resistance at the edge: about {}", ohm(*resistance)),
            ],
            First::Horn {
                opening,
                depth,
                guide,
                wave,
            } => vec![
                format!("Guide: {} x {}", mm(guide[0]), mm(guide[1])),
                format!("Opening: {} x {}", mm(opening[0]), mm(opening[1])),
                format!("From the guide to the opening: {}", mm(*depth)),
                format!("Wave length in the guide: {}", mm(*wave)),
            ],
            First::Row { rods, thick, gain } => {
                let mut out = vec![
                    format!("Gain: {gain:.1} dBi, towards X"),
                    format!("Rods as thick as {}", mm(*thick)),
                ];
                for (i, [x, length]) in rods.iter().enumerate() {
                    let which = match i {
                        0 => "Behind",
                        1 => "Fed",
                        _ => "Ahead",
                    };
                    out.push(format!("{which}: {} long at {}", mm(*length), mm(*x)));
                }
                out
            }
            First::Loop {
                diameter,
                resistance,
            } => vec![
                format!("Diameter: {}", mm(*diameter)),
                format!("Resistance of what it sends: {}", ohm(*resistance)),
            ],
        }
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

impl Command for AntennaLayoutCommand {
    fn id(&self) -> &'static str {
        "antenna_layout"
    }

    fn prompt(&self) -> &'static str {
        "prompt_antenna_layout"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let number = |key, v| row(key, FieldValue::Number(v));
        let length = |key, v| row(key, FieldValue::Length(v));
        let choice = |key, options, selected| row(key, FieldValue::Choice { options, selected });
        let mut out = vec![
            choice(KIND, KINDS, self.kind),
            number(FREQUENCY, self.frequency),
        ];
        match self.kind {
            PATCH => {
                out.push(choice(BOARD, BOARDS, self.board));
                if self.board_material().is_none() {
                    out.push(number(PERMITTIVITY, self.permittivity));
                }
                out.push(length(THICK, self.thick));
                out.push(number(RESISTANCE, self.resistance));
            }
            HORN => out.extend([
                number(GAIN, self.gain),
                length(GUIDE_WIDE, self.guide[0]),
                length(GUIDE_HIGH, self.guide[1]),
            ]),
            ROW => out.push(choice(LENGTH, LENGTHS, self.length)),
            LOOP => out.push(number(AROUND, self.around)),
            _ => {}
        }
        if let Some(first) = &self.first {
            let rows = self.lines(first).len();
            let selected = None;
            out.push(row(TABLE, FieldValue::List { rows, selected }));
        }
        out.push(row(NOTE, FieldValue::Text));
        out
    }

    fn field_quantity(&self, key: &str) -> Option<Quantity> {
        match key {
            FREQUENCY => Some(Quantity::WaveFrequency),
            RESISTANCE => Some(Quantity::Resistance),
            _ => None,
        }
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        let lines = self.first.as_ref().map(|f| self.lines(f));
        let lines = lines.unwrap_or_default().into_iter();
        lines.map(ListRow::plain).collect()
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        let id = match (key, &self.first) {
            (NOTE, None) => "err_al_none",
            (NOTE, Some(First::Horn { .. })) => "al_note_horn",
            (NOTE, Some(First::Patch { .. })) => "al_note_patch",
            (NOTE, _) => "al_note_wire",
            _ => return String::new(),
        };
        crate::i18n::tr(lang, id).to_owned()
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.format = cx.options.reading_format();
        self.update();
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.first.as_ref().map(|_| ()).ok_or("err_al_none"))
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (KIND, FieldValue::Choice { selected, .. }) => {
                self.kind = selected.min(KINDS.len() - 1);
            }
            (BOARD, FieldValue::Choice { selected, .. }) => {
                self.board = selected.min(BOARDS.len() - 1);
            }
            (LENGTH, FieldValue::Choice { selected, .. }) => {
                self.length = selected.min(LENGTHS.len() - 1);
            }
            (FREQUENCY, FieldValue::Number(v)) => self.frequency = v,
            (PERMITTIVITY, FieldValue::Number(v)) => self.permittivity = v,
            (RESISTANCE, FieldValue::Number(v)) => self.resistance = v,
            (GAIN, FieldValue::Number(v)) => self.gain = v,
            (AROUND, FieldValue::Number(v)) => self.around = v,
            (THICK, FieldValue::Length(v)) => self.thick = v,
            (GUIDE_WIDE, FieldValue::Length(v)) => self.guide[0] = v,
            (GUIDE_HIGH, FieldValue::Length(v)) => self.guide[1] = v,
            _ => {}
        }
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.shown.clone()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update();
        let first = self.first.clone().ok_or("err_al_none")?;
        cx.doc.checkpoint();
        let last = draw(cx, &first, self.board_material()).ok_or("err_al_none")?;
        cx.select_only(last);
        cx.committed = Some(last);
        Ok(Flow::Finish)
    }
}
