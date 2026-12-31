// SPDX-License-Identifier: AGPL-3.0-or-later
//! The OpenKangal icon set, drawn in code.
//!
//! Icons are original artwork described as vector strokes in a unit square
//! (x right, y down), so they scale to any size, follow the theme colours and
//! need no image files or image decoding dependency. They follow the meaning of
//! the commands, never another program's artwork.
//!
//! Each core module's icons live in a file of their own here (`icons/<module>.rs`,
//! named like `kangal_commands::modules`); [`BUILTIN`] lists them, and the set is built
//! once, the first time an icon is drawn (docs/design/registry.md). The core knows
//! no icons, so MCP and headless use stay free of egui.

use eframe::egui::{vec2, Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use glam::DVec3;
use kangal_core::registry::icon::{Ink, Stroke as IconStroke};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_8};
use std::sync::OnceLock;

mod analysis;
mod analysis_joining;
mod analysis_standing;
mod artisan;
mod artisan_blocks;
mod assembly;
mod bar_frame;
mod bladed_wheel;
mod composites;
mod curve_laws;
mod cutting;
mod data;
mod design_graph;
mod drafting;
mod drafting_editing;
mod drafting_parts;
mod drafting_sheets;
mod drafting_shop;
mod drafting_views;
mod freeform;
mod from_mesh;
mod general;
mod generative_shape_design;
mod generative_texture;
mod gsd_shape_ops;
mod gsd_surfaces;
mod gsd_wire_ops;
mod import;
mod inspect;
mod kinematics;
mod knowledge;
mod lens;
mod macros;
mod manufacturing;
mod materials;
mod part_bodies;
mod part_design;
mod part_pattern;
mod part_transform;
mod reference;
mod selection;
mod shaping;
mod sheet_metal;
mod sketch_3d;
mod sketch_analysis;
mod sketch_constraints;
mod sketch_create;
mod sketch_modify;
mod sketch_palette;
mod standard_part;
mod study_fatigue;
mod study_flow;
mod study_heat;
mod study_impact;
mod study_map;
mod study_nonlinear;
mod study_response;
mod study_rotor;
mod table_curves;
mod tree_ops;
mod update;
mod workplaces;

/// Colour used for the part of an icon that shows what the command acts on.
const ACCENT: Color32 = Color32::from_rgb(90, 170, 255);
/// The same on a light ground, dark enough for words too.
const ACCENT_ON_LIGHT: Color32 = Color32::from_rgb(0, 98, 200);

/// The accent colour of the dark or the light theme.
pub fn accent(dark_mode: bool) -> Color32 {
    match dark_mode {
        true => ACCENT,
        false => ACCENT_ON_LIGHT,
    }
}

const DANGER: Color32 = Color32::from_rgb(235, 90, 80);

/// Draws one icon with the pen (strokes in the unit square).
pub type Draw = fn(&Pen);

/// What an icon is made of.
#[derive(Clone, Copy)]
enum Art {
    Code(Draw),
    /// Strokes a core module registered beside its command.
    Data(&'static [IconStroke]),
}

impl Art {
    fn draw(self, pen: &Pen) {
        match self {
            Art::Code(draw) => draw(pen),
            Art::Data(strokes) => strokes.iter().for_each(|s| pen.stroke_of(s)),
        }
    }
}

/// What icon modules register into.
#[derive(Default)]
pub struct IconRegistrar {
    module: &'static str,
    icons: Vec<(&'static str, Art)>,
    problems: Vec<String>,
}

impl IconRegistrar {
    /// The icon of command `id`.
    pub fn icon(&mut self, id: &'static str, draw: Draw) {
        self.command_icon(id, Art::Code(draw));
    }

    fn command_icon(&mut self, id: &'static str, art: Art) {
        if self.icons.iter().any(|i| i.0 == id) {
            self.problems.push(format!(
                "the icon of {id} is registered twice ({})",
                self.module
            ));
            return;
        }
        if kangal_core::workbench::command_info(id).is_none() {
            self.problems
                .push(format!("the icon {id} ({}) names no command", self.module));
        }
        self.icons.push((id, art));
    }

    /// A tree-only icon: the `tree_icon` of a feature kind its core module
    /// registers (`registry::FeatureHooks`) that is no command's id.
    pub fn tree_icon(&mut self, id: &'static str, draw: Draw) {
        if self.icons.iter().any(|i| i.0 == id) {
            self.problems.push(format!(
                "the icon of {id} is registered twice ({})",
                self.module
            ));
            return;
        }
        if !is_tree_icon(id) {
            self.problems.push(format!(
                "the tree icon {id} ({}) is no feature kind's tree icon",
                self.module
            ));
        }
        self.icons.push((id, Art::Code(draw)));
    }
}

/// A Start menu row or a workbench (the Sketcher, shown on the switcher
/// while a sketch is open, has no row): it may have a workbench icon.
fn is_workbench_icon(name: &str) -> bool {
    kangal_core::start_rows::start_entry(name).is_some()
        || kangal_core::workbench::workbenches()
            .iter()
            .any(|w| w.name == name)
}

impl IconRegistrar {
    /// The icon of a Start menu row (`kangal_core::workbench::START_MENU`),
    /// keyed by the row's name: the workbench switcher and the Start menu
    /// draw it.
    pub fn workbench_icon(&mut self, name: &'static str, draw: Draw) {
        if self.icons.iter().any(|i| i.0 == name) {
            self.problems.push(format!(
                "the icon of {name} is registered twice ({})",
                self.module
            ));
            return;
        }
        if !is_workbench_icon(name) {
            self.problems.push(format!(
                "the workbench icon {name} ({}) names no Start menu row or workbench",
                self.module
            ));
        }
        self.icons.push((name, Art::Code(draw)));
    }
}

/// Whether `id` is the tree icon some feature kind registers.
fn is_tree_icon(id: &str) -> bool {
    kangal_core::registry::registry()
        .features()
        .iter()
        .any(|h| h.tree_icon == id)
}

/// A unit of icons, named like the core module whose commands it draws.
#[derive(Clone, Copy)]
pub struct IconModule {
    pub name: &'static str,
    pub register: fn(&mut IconRegistrar),
}

/// The built-in icon modules.
pub const BUILTIN: &[IconModule] = &[
    IconModule {
        name: "macros",
        register: macros::register,
    },
    IconModule {
        name: "general",
        register: general::register,
    },
    IconModule {
        name: "cutting",
        register: cutting::register,
    },
    IconModule {
        name: "artisan",
        register: artisan::register,
    },
    IconModule {
        name: "design_graph",
        register: design_graph::register,
    },
    IconModule {
        name: "sheet_metal",
        register: sheet_metal::register,
    },
    IconModule {
        name: "freeform",
        register: freeform::register,
    },
    IconModule {
        name: "generative_texture",
        register: generative_texture::register,
    },
    IconModule {
        name: "from_mesh",
        register: from_mesh::register,
    },
    IconModule {
        name: "assembly",
        register: assembly::register,
    },
    IconModule {
        name: "drafting",
        register: drafting::register,
    },
    IconModule {
        name: "analysis",
        register: analysis::register,
    },
    IconModule {
        name: "part_design",
        register: part_design::register,
    },
    IconModule {
        name: "sketch_create",
        register: sketch_create::register,
    },
    IconModule {
        name: "sketch_modify",
        register: sketch_modify::register,
    },
    IconModule {
        name: "sketch_constraints",
        register: sketch_constraints::register,
    },
    IconModule {
        name: "sketch_palette",
        register: sketch_palette::register,
    },
    IconModule {
        name: "inspect",
        register: inspect::register,
    },
    IconModule {
        name: "manufacturing",
        register: manufacturing::register,
    },
    IconModule {
        name: "materials",
        register: materials::register,
    },
    IconModule {
        name: "import",
        register: import::register,
    },
    IconModule {
        name: "sketch_analysis",
        register: sketch_analysis::register,
    },
    IconModule {
        name: "part_transform",
        register: part_transform::register,
    },
    IconModule {
        name: "composites",
        register: composites::register,
    },
    IconModule {
        name: "workplaces",
        register: workplaces::register,
    },
    IconModule {
        name: "bladed_wheel",
        register: bladed_wheel::register,
    },
    IconModule {
        name: "lens",
        register: lens::register,
    },
    IconModule {
        name: "bar_frame",
        register: bar_frame::register,
    },
    IconModule {
        name: "standard_part",
        register: standard_part::register,
    },
    IconModule {
        name: "part_bodies",
        register: part_bodies::register,
    },
    IconModule {
        name: "part_pattern",
        register: part_pattern::register,
    },
    IconModule {
        name: "update",
        register: update::register,
    },
    IconModule {
        name: "tree_ops",
        register: tree_ops::register,
    },
    IconModule {
        name: "reference",
        register: reference::register,
    },
    IconModule {
        name: "sketch_3d",
        register: sketch_3d::register,
    },
    IconModule {
        name: "knowledge",
        register: knowledge::register,
    },
    IconModule {
        name: "generative_shape_design",
        register: generative_shape_design::register,
    },
    IconModule {
        name: "gsd_surfaces",
        register: gsd_surfaces::register,
    },
    IconModule {
        name: "table_curves",
        register: table_curves::register,
    },
    IconModule {
        name: "gsd_shape_ops",
        register: gsd_shape_ops::register,
    },
    IconModule {
        name: "gsd_wire_ops",
        register: gsd_wire_ops::register,
    },
    IconModule {
        name: "curve_laws",
        register: curve_laws::register,
    },
    IconModule {
        name: "selection",
        register: selection::register,
    },
    IconModule {
        name: "shaping",
        register: shaping::register,
    },
    IconModule {
        name: "kinematics",
        register: kinematics::register,
    },
    IconModule {
        name: "data",
        register: data::register,
    },
];

/// Every registered icon, built once.
pub struct IconSet {
    #[cfg_attr(not(test), allow(dead_code))]
    ids: Vec<&'static str>,
    draw: HashMap<&'static str, Art>,
    problems: Vec<String>,
}

impl IconSet {
    pub fn build(modules: &[IconModule]) -> IconSet {
        let mut r = IconRegistrar::default();
        for m in modules {
            r.module = m.name;
            (m.register)(&mut r);
        }
        r.module = "strokes";
        for (id, strokes) in kangal_core::registry::registry().icons() {
            if !strokes.iter().all(IconStroke::fits) {
                r.problems
                    .push(format!("the icon of {id} leaves its square"));
            }
            r.command_icon(id, Art::Data(strokes));
        }
        let draw: HashMap<&'static str, Art> = r.icons.iter().copied().collect();
        let mut problems = r.problems;
        // Every command a toolbar shows as a button needs an icon (a command
        // without one falls back to a text button, which the bars do not fit).
        let wbs = kangal_core::workbench::workbenches();
        for tb in kangal_core::workbench::common_toolbars()
            .iter()
            .copied()
            .chain(wbs.iter().flat_map(|w| w.groups()))
        {
            for id in tb.commands {
                if !draw.contains_key(id) {
                    problems.push(format!("toolbar {} needs an icon for {id}", tb.name));
                }
            }
        }
        // Every row of the Start menu and the switcher has an icon.
        for entry in kangal_core::start_rows::start_entries() {
            if !draw.contains_key(entry.name) {
                problems.push(format!("the Start menu row {} needs an icon", entry.name));
            }
        }
        IconSet {
            ids: r.icons.iter().map(|i| i.0).collect(),
            draw,
            problems,
        }
    }

    /// What the checks found: duplicates, icons of unknown commands,
    /// toolbar commands without an icon.
    pub fn problems(&self) -> &[String] {
        &self.problems
    }
}

/// Checks the icon set at start-up: a debug build stops with the list of
/// problems (as the core's registry does); a release build draws what it has.
pub fn check() {
    let problems = icons().problems();
    if cfg!(debug_assertions) && !problems.is_empty() {
        panic!("the icon set has problems:\n  {}", problems.join("\n  "));
    }
}

static ICONS: OnceLock<IconSet> = OnceLock::new();

/// The icon set of the built-in modules. (Icon modules of plugins will be added
/// here the way `kangal_core::registry::install` adds core modules.)
pub fn icons() -> &'static IconSet {
    ICONS.get_or_init(|| IconSet::build(BUILTIN))
}

/// Commands that have an icon, in registration order.
#[cfg(test)]
pub fn ids() -> &'static [&'static str] {
    &icons().ids
}

pub fn has(id: &str) -> bool {
    icons().draw.contains_key(id)
}

/// Draws strokes in the unit square of an icon's rect.
pub struct Pen<'a> {
    painter: &'a Painter,
    rect: Rect,
    fg: Color32,
    accent: Color32,
    width: f32,
    /// How much is left of a colour: 1 where the command is available.
    fade: f32,
}

type Pt = (f32, f32);

impl Pen<'_> {
    /// A colour as drawn: faded when the command is not available.
    fn dim(&self, c: Color32) -> Color32 {
        if self.fade < 1.0 {
            c.gamma_multiply(self.fade)
        } else {
            c
        }
    }

    fn at(&self, (x, y): Pt) -> Pos2 {
        self.rect.min + vec2(x * self.rect.width(), y * self.rect.height())
    }

    fn stroke_of(&self, s: &IconStroke) {
        let of = |ink: Ink| match ink {
            Ink::Plain => self.fg,
            Ink::Accent => self.accent,
        };
        match *s {
            IconStroke::Line(ink, points) => self.line(points, of(ink)),
            IconStroke::Closed(ink, points) => self.closed(points, of(ink)),
            IconStroke::Circle(ink, at, r) => self.circle(at, r, of(ink)),
            IconStroke::Dot(ink, at, r) => self.dot(at, r, of(ink)),
            IconStroke::Arrow(ink, from, to) => self.arrow(from, to, of(ink)),
        }
    }

    fn stroke(&self, color: Color32) -> Stroke {
        Stroke::new(self.width, color)
    }

    fn line(&self, pts: &[Pt], color: Color32) {
        let pts = pts.iter().map(|&p| self.at(p)).collect();
        self.painter.add(Shape::line(pts, self.stroke(color)));
    }

    fn closed(&self, pts: &[Pt], color: Color32) {
        let pts = pts.iter().map(|&p| self.at(p)).collect();
        self.painter
            .add(Shape::closed_line(pts, self.stroke(color)));
    }

    fn fill(&self, pts: &[Pt], color: Color32) {
        let pts = pts.iter().map(|&p| self.at(p)).collect();
        self.painter
            .add(Shape::convex_polygon(pts, color, Stroke::NONE));
    }

    fn dashed(&self, pts: &[Pt], color: Color32) {
        let mut pts: Vec<Pos2> = pts.iter().map(|&p| self.at(p)).collect();
        pts.push(pts[0]);
        let unit = self.rect.width() * 0.08;
        self.painter.extend(Shape::dashed_line(
            &pts,
            Stroke::new(self.width * 0.8, color),
            unit,
            unit * 0.8,
        ));
    }

    fn circle(&self, c: Pt, r: f32, color: Color32) {
        self.painter
            .circle_stroke(self.at(c), r * self.rect.width(), self.stroke(color));
    }

    fn dot(&self, c: Pt, r: f32, color: Color32) {
        self.painter
            .circle_filled(self.at(c), r * self.rect.width(), color);
    }

    /// Arrow head at `tip` pointing along `dir` (screen direction).
    fn head(&self, tip: Pt, dir: Vec2, color: Color32) {
        let tip = self.at(tip);
        let back = -dir.normalized() * self.rect.width() * 0.17;
        for angle in [0.5f32, -0.5] {
            let (s, c) = angle.sin_cos();
            let wing = vec2(back.x * c - back.y * s, back.x * s + back.y * c);
            self.painter
                .line_segment([tip, tip + wing], self.stroke(color));
        }
    }

    /// The point at angle `a` (radians, counter-clockwise as seen, y up) on
    /// the circle around `c`.
    fn polar(c: Pt, r: f32, a: f32) -> Pt {
        (c.0 + r * a.cos(), c.1 - r * a.sin())
    }

    /// A circular arc around `c` from angle `a0` to `a1` (counter-clockwise
    /// as seen when `a1 > a0`).
    fn arc(&self, c: Pt, r: f32, a0: f32, a1: f32, color: Color32) {
        let n = 24;
        let pts: Vec<Pt> = (0..=n)
            .map(|k| Self::polar(c, r, a0 + (a1 - a0) * k as f32 / n as f32))
            .collect();
        self.line(&pts, color);
    }

    fn arrow(&self, from: Pt, to: Pt, color: Color32) {
        self.line(&[from, to], color);
        self.head(to, vec2(to.0 - from.0, to.1 - from.1), color);
    }

    /// Arc around `c` from angle `a0` to `a1` (degrees, counter-clockwise on
    /// screen), with an arrow head at the `a1` end.
    fn arc_arrow(&self, c: Pt, r: f32, a0: f32, a1: f32, color: Color32) {
        let point = |a: f32| {
            let a = a.to_radians();
            (c.0 + r * a.cos(), c.1 - r * a.sin())
        };
        let pts: Vec<Pt> = (0..=24)
            .map(|k| point(a0 + (a1 - a0) * k as f32 / 24.0))
            .collect();
        self.line(&pts, color);
        let a = a1.to_radians();
        let sign = (a1 - a0).signum();
        self.head(point(a1), vec2(-a.sin(), -a.cos()) * sign, color);
    }
}

/// Faces of the unit cube, named after the standard view that looks at them.
#[derive(Clone, Copy, PartialEq)]
enum Face {
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
}

impl Face {
    fn corners(self) -> [DVec3; 4] {
        let v = DVec3::new;
        match self {
            Face::Front => [v(1., 0., 0.), v(1., 1., 0.), v(1., 1., 1.), v(1., 0., 1.)],
            Face::Back => [v(0., 0., 0.), v(0., 1., 0.), v(0., 1., 1.), v(0., 0., 1.)],
            Face::Right => [v(0., 1., 0.), v(1., 1., 0.), v(1., 1., 1.), v(0., 1., 1.)],
            Face::Left => [v(0., 0., 0.), v(1., 0., 0.), v(1., 0., 1.), v(0., 0., 1.)],
            Face::Top => [v(0., 0., 1.), v(1., 0., 1.), v(1., 1., 1.), v(0., 1., 1.)],
            Face::Bottom => [v(0., 0., 0.), v(1., 0., 0.), v(1., 1., 0.), v(0., 1., 0.)],
        }
    }

    /// Seen from the isometric view direction (+x, +y, +z)?
    fn visible(self) -> bool {
        matches!(self, Face::Front | Face::Right | Face::Top)
    }
}

/// A vertical dash-dot centre line at `x` from `y0` to `y1`.
fn axis_line(pen: &Pen, x: f32, y0: f32, y1: f32, color: Color32) {
    let at = |t: f32| (x, y0 + (y1 - y0) * t);
    for (a, b) in [(0.0, 0.26), (0.36, 0.64), (0.74, 1.0)] {
        pen.line(&[at(a), at(b)], color);
    }
    for t in [0.31, 0.69] {
        pen.dot(at(t), 0.025, color);
    }
}

/// The point at angle `a` (degrees, counter-clockwise on screen) of the
/// ellipse around `c` with radii `r`.
fn ellipse_point(c: Pt, r: (f32, f32), a: f32) -> Pt {
    let a = a.to_radians();
    (c.0 + r.0 * a.cos(), c.1 - r.1 * a.sin())
}

/// An elliptic arc from angle `a0` to `a1` (degrees).
fn ellipse(pen: &Pen, c: Pt, r: (f32, f32), a0: f32, a1: f32, color: Color32) {
    let pts: Vec<Pt> = (0..=32)
        .map(|k| ellipse_point(c, r, a0 + (a1 - a0) * k as f32 / 32.0))
        .collect();
    pen.line(&pts, color);
}

/// An elliptic arc with an arrow head at its `a1` end.
fn ellipse_arrow(pen: &Pen, c: Pt, r: (f32, f32), a0: f32, a1: f32, color: Color32) {
    ellipse(pen, c, r, a0, a1, color);
    let (end, before) = (
        ellipse_point(c, r, a1),
        ellipse_point(c, r, a1 - (a1 - a0) * 0.05),
    );
    pen.head(end, vec2(end.0 - before.0, end.1 - before.1), color);
}

/// A small box in an oblique view: the front square of side `s` with its
/// top left corner at `at`, the depth going up and to the right. Solid
/// (shaded front) or dashed (where a body was before it moved).
fn block(pen: &Pen, at: Pt, s: f32, color: Color32, solid: bool) {
    let (x, y) = at;
    let d = 0.4 * s;
    let front = [(x, y), (x + s, y), (x + s, y + s), (x, y + s)];
    let top = [(x, y), (x + d, y - d), (x + s + d, y - d), (x + s, y)];
    let side = [
        (x + s, y),
        (x + s + d, y - d),
        (x + s + d, y + s - d),
        (x + s, y + s),
    ];
    if solid {
        pen.fill(&front, color.gamma_multiply(0.35));
        for face in [front, top, side] {
            pen.closed(&face, color);
        }
    } else {
        for face in [front, top, side] {
            pen.dashed(&face, color);
        }
    }
}

/// The unit cube as the application's isometric view shows it.
fn iso(p: DVec3) -> Pt {
    let p = p - DVec3::splat(0.5);
    let right = DVec3::new(-1.0, 1.0, 0.0).normalize();
    let up = DVec3::new(-1.0, -1.0, 2.0).normalize();
    (
        0.5 + 0.5 * p.dot(right) as f32,
        0.5 - 0.5 * p.dot(up) as f32,
    )
}

fn cube(pen: &Pen, highlight: Option<Face>) {
    let visible = [Face::Front, Face::Right, Face::Top];
    match highlight {
        Some(face) if face.visible() => {
            pen.fill(&face.corners().map(iso), pen.accent.gamma_multiply(0.8))
        }
        Some(face) => pen.dashed(&face.corners().map(iso), pen.accent),
        None => {
            for (face, shade) in visible.iter().zip([0.18, 0.3, 0.45]) {
                pen.fill(&face.corners().map(iso), pen.fg.gamma_multiply(shade));
            }
        }
    }
    for face in visible {
        pen.closed(&face.corners().map(iso), pen.fg);
    }
}

/// The unit cube in an oblique view (front face square, depth up and to the
/// right), where the hidden corner does not coincide with a visible one.
fn oblique(p: DVec3) -> Pt {
    (
        0.12 + 0.52 * p.x as f32 + 0.3 * p.y as f32,
        0.9 - 0.52 * p.z as f32 - 0.3 * p.y as f32,
    )
}

/// A cube drawn the way a view mode draws solids. Visible faces: front (y = 0),
/// right (x = 1), top (z = 1); the hidden corner is (0, 1, 0).
fn mode_cube(pen: &Pen, faces: bool, edges: bool, hidden: bool) {
    let v = DVec3::new;
    let front = [v(0., 0., 0.), v(1., 0., 0.), v(1., 0., 1.), v(0., 0., 1.)];
    let right = [v(1., 0., 0.), v(1., 1., 0.), v(1., 1., 1.), v(1., 0., 1.)];
    let top = [v(0., 0., 1.), v(1., 0., 1.), v(1., 1., 1.), v(0., 1., 1.)];
    if faces {
        for (face, shade) in [(front, 0.65), (right, 0.45), (top, 0.9)] {
            pen.fill(&face.map(oblique), pen.accent.gamma_multiply(shade));
        }
    }
    let corner = v(0., 1., 0.);
    let hidden_edges = [v(0., 0., 0.), v(1., 1., 0.), v(0., 1., 1.)].map(|end| [corner, end]);
    if hidden && faces {
        let unit = pen.rect.width() * 0.07;
        for edge in hidden_edges {
            pen.painter.extend(Shape::dashed_line(
                &edge.map(|p| pen.at(oblique(p))),
                Stroke::new(pen.width * 0.7, pen.fg.gamma_multiply(0.7)),
                unit,
                unit,
            ));
        }
    } else if hidden {
        for edge in hidden_edges {
            pen.line(&edge.map(oblique), pen.fg);
        }
    }
    if edges {
        for face in [front, right, top] {
            pen.closed(&face.map(oblique), pen.fg);
        }
    }
}

/// The funnel shared by the selection filter icons, in the lower right corner.
fn funnel(pen: &Pen) {
    pen.closed(
        &[
            (0.56, 0.6),
            (0.96, 0.6),
            (0.81, 0.78),
            (0.81, 0.94),
            (0.71, 0.94),
            (0.71, 0.78),
        ],
        pen.fg,
    );
}

/// Paints the icon of command `id` into `rect`. Returns false if it has none.
pub fn paint(id: &str, painter: &Painter, rect: Rect, fg: Color32, enabled: bool) -> bool {
    let Some(draw) = icons().draw.get(id) else {
        return false;
    };
    let fade = crate::ink::faded(fg);
    let dim = |c: Color32| if enabled { c } else { c.gamma_multiply(fade) };
    let pen = Pen {
        painter,
        rect,
        fg: dim(fg),
        accent: dim(accent(!crate::ink::is_dark(fg))),
        width: (rect.width() / 13.0).max(1.0),
        fade: if enabled { 1.0 } else { fade },
    };
    draw.draw(&pen);
    true
}

/// Square region of `size` centred in `rect`.
pub fn inset(rect: Rect, size: f32) -> Rect {
    Rect::from_center_size(rect.center(), vec2(size, size))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;
    use kangal_core::workbench::{commands, common_toolbars, workbench, WorkbenchId};

    #[test]
    fn every_toolbar_command_has_an_icon() {
        let wbs = [
            workbench(WorkbenchId::PartDesign),
            workbench(WorkbenchId::Sketcher),
            workbench(WorkbenchId::Assembly),
            workbench(WorkbenchId::Analysis),
            workbench(WorkbenchId::DesignGraph),
        ];
        for tb in common_toolbars()
            .iter()
            .copied()
            .chain(wbs.iter().flat_map(|w| w.groups()))
        {
            for id in tb.commands {
                assert!(has(id), "toolbar {} needs an icon for {id}", tb.name);
            }
        }
    }

    /// Without one the button shows the first letters of the name.
    #[test]
    fn every_command_of_the_start_tab_has_an_icon() {
        let start = kangal_core::workbench::no_document();
        assert!(start.commands.contains(&"new_drawing"));
        for id in start.commands {
            assert!(has(id), "the start tab needs an icon for {id}");
        }
    }

    #[test]
    fn every_kind_of_study_has_an_icon() {
        for kind in kangal_core::session::Session::new().study_kinds() {
            assert!(has(kind.icon), "{} needs an icon", kind.icon);
        }
    }

    #[test]
    fn the_icon_modules_register_without_problems() {
        assert!(icons().problems().is_empty(), "{:?}", icons().problems());
        // Each module adds icons, and none of them is lost in the whole set.
        let of_data = kangal_core::registry::registry().icons().len();
        let mut total = of_data;
        for module in BUILTIN {
            let own = IconSet::build(&[*module]).ids.len() - of_data;
            assert!(own > 0, "the icon module {} draws nothing", module.name);
            total += own;
        }
        assert_eq!(ids().len(), total);
        let names: Vec<_> = BUILTIN.iter().map(|m| m.name).collect();
        for name in &names {
            assert!(
                kangal_core::registry::registry().modules().contains(name),
                "the icon module {name} is named like no core module"
            );
        }
    }

    #[test]
    fn every_listed_icon_is_drawn_and_names_a_command() {
        let ctx = eframe::egui::Context::default();
        let painter = Painter::new(ctx, eframe::egui::LayerId::background(), Rect::EVERYTHING);
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(22.0, 22.0));
        for id in ids() {
            assert!(
                commands().iter().any(|c| c.id == *id) || is_tree_icon(id) || is_workbench_icon(id),
                "{id} is neither a command, a tree icon nor a Start menu row or workbench"
            );
            assert!(paint(id, &painter, rect, Color32::WHITE, true), "{id}");
        }
        assert!(!paint(
            "no_such_command",
            &painter,
            rect,
            Color32::WHITE,
            true
        ));
    }
}
