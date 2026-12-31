// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the 3D view looks and behaves, as the user wants it
//! (docs/design/view-display.md). These are preferences and session state:
//! nothing here changes a part, and nothing is written into one. The
//! defaults are the picture and the behaviour without any setting.

mod fineness;
mod options;
mod rows;
mod style;

pub use fineness::{drawn, drawn_shape, worth_a_look, Drawn, Fineness};
pub use kangal_model::view_settings::{
    cut_face, outline, CameraState, Cut, Keep, Section, MAX_CUTS,
};
pub use options::settings;
use rows::HIDDEN_TONE;
pub use rows::{dialog_page, row, Kind, Row, Value, When, ROWS};
pub use style::{Faces, RenderStyle};

use serde::{Deserialize, Serialize};

/// The lights of the shading.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lights {
    /// Even light from everywhere: only the colours tell faces apart.
    None,
    /// One lamp that goes with the viewer.
    #[default]
    One,
    /// A second, weaker lamp from the other side.
    Two,
    /// The lamp, and light from above that stays with the part (its +Z).
    Sky,
}

/// Where the bars of light stand whose reflections are the stripes of Zebra.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StripeLamps {
    /// They go with the viewer: the stripes run over the model as it turns.
    #[default]
    Viewer,
    /// They stand in space around the model, and the viewer walks about in
    /// it. Seen from the front they are where the others are.
    Space,
}

/// How finely curved faces and edges are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accuracy {
    /// The mesh the part was updated with (Fast).
    Standard,
    /// No further from the exact shape than can be seen, as the view is
    /// zoomed now.
    #[default]
    Automatic,
    /// The same with half of that distance, and with a quarter: for a
    /// large screen looked at closely, or a picture to be enlarged.
    Fine,
    Finest,
    /// So many facets around a full circle, whatever its size.
    BySize,
    /// Nowhere further from the exact shape than a length.
    Fixed,
}

/// What is left out while the view moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Moving {
    #[default]
    Everything,
    /// No edges, points and isoparametric curves while faces are drawn.
    FacesOnly,
    /// No bodies that are seen smaller than two pixels.
    NoSmall,
}

/// How many views of the model the window shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    #[default]
    One,
    /// Two, side by side.
    TwoColumns,
    /// Two, one above the other.
    TwoRows,
    Four,
}

impl Layout {
    /// How many views there are.
    pub fn count(self) -> usize {
        match self {
            Layout::One => 1,
            Layout::TwoColumns | Layout::TwoRows => 2,
            Layout::Four => 4,
        }
    }

    /// The place of view `i` as fractions of the area: left, top, right,
    /// bottom.
    pub fn place(self, i: usize) -> [f32; 4] {
        match (self, i) {
            (Layout::TwoColumns, 0) => [0.0, 0.0, 0.5, 1.0],
            (Layout::TwoColumns, _) => [0.5, 0.0, 1.0, 1.0],
            (Layout::TwoRows, 0) => [0.0, 0.0, 1.0, 0.5],
            (Layout::TwoRows, _) => [0.0, 0.5, 1.0, 1.0],
            (Layout::Four, 0) => [0.0, 0.0, 0.5, 0.5],
            (Layout::Four, 1) => [0.5, 0.0, 1.0, 0.5],
            (Layout::Four, 2) => [0.0, 0.5, 0.5, 1.0],
            (Layout::Four, _) => [0.5, 0.5, 1.0, 1.0],
            (Layout::One, _) => [0.0, 0.0, 1.0, 1.0],
        }
    }
}

/// Every setting of the view. They are kept in the options
/// (view_settings/options.rs), and the state of the session is not.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewSettings {
    /// What View > Custom Style draws.
    pub custom: RenderStyle,

    /// The angle a perspective view takes in from top to bottom of a view
    /// 900 points high, degrees.
    pub view_angle: f64,
    /// The camera glides to a new view; off, it is there at once.
    pub animate: bool,
    /// How far Turn Left and the like turn, degrees.
    pub turn_step: f64,

    /// The colour of what is selected.
    pub selected: [u8; 3],
    /// The colour of what the cursor is on.
    pub preselected: [u8; 3],
    /// The colour of edges behind faces; `None`: a faint tone of theirs.
    pub hidden: Option<[u8; 3]>,
    /// Width of the edges, points.
    pub edge_width: u8,
    /// Size of the vertices where the style draws them, points.
    pub point_size: u8,
    /// The steps between a line and the background are smoothed.
    pub smooth_lines: bool,

    pub lights: Lights,
    /// Where the lamp stands: to the right of the viewer (negative: left)
    /// and above, degrees.
    pub light_side: f64,
    pub light_height: f64,
    /// How bright the lamp is and how bright what it does not reach,
    /// percent.
    pub light_strength: u8,
    pub ambient: u8,
    /// How much the faces shine, percent.
    pub shine: u8,
    /// Things further away fade into the background.
    pub depth: bool,
    /// How much the furthest fade, percent.
    pub depth_strength: u8,
    /// A grid on the ground, under the model.
    pub ground: bool,

    /// How much of the stripes of Zebra is dark, percent.
    pub stripe_dark: u8,
    pub stripe_lamps: StripeLamps,

    pub accuracy: Accuracy,
    /// `Accuracy::BySize`: facets around a full circle.
    pub facets: u32,
    /// `Accuracy::Fixed`: the largest distance from the exact shape, mm.
    pub sag: f64,
    pub moving: Moving,
    /// How long a frame takes, written in the corner of the view.
    pub frame_time: bool,

    /// How much larger the magnifier shows what is about the cursor.
    pub magnifier_zoom: f64,

    /// The cut that is drawn, and whether it is on. Session state.
    pub section: Section,
    pub magnifier: bool,
    pub layout: Layout,
    /// Only the view fills the screen.
    pub full_screen: bool,
}

impl Default for ViewSettings {
    fn default() -> Self {
        ViewSettings {
            custom: RenderStyle::CUSTOM,
            view_angle: Self::VIEW_ANGLE,
            animate: true,
            turn_step: 15.0,
            selected: [255, 140, 0],
            preselected: [120, 230, 255],
            hidden: None,
            edge_width: 1,
            point_size: 6,
            smooth_lines: true,
            lights: Lights::One,
            light_side: 24.0,
            light_height: 30.0,
            light_strength: 65,
            ambient: 35,
            shine: 0,
            depth: false,
            depth_strength: 60,
            ground: false,
            stripe_dark: 50,
            stripe_lamps: StripeLamps::Viewer,
            accuracy: Accuracy::Automatic,
            facets: 128,
            sag: 0.05,
            moving: Moving::Everything,
            frame_time: false,
            magnifier_zoom: 4.0,
            section: Section::default(),
            magnifier: false,
            layout: Layout::One,
            full_screen: false,
        }
    }
}

impl ViewSettings {
    /// The view angle that gives the eye distance of the view without
    /// settings (1400 points from a view 900 points high), degrees.
    pub const VIEW_ANGLE: f64 = 35.0;

    /// The steps of Smoothness that are commands (the bar of the view, the
    /// menu); the exact numbers are on the page Display Accuracy.
    const SMOOTHNESS: [(&'static str, Accuracy); 4] = [
        ("view_smooth_fast", Accuracy::Standard),
        ("view_smooth_automatic", Accuracy::Automatic),
        ("view_smooth_fine", Accuracy::Fine),
        ("view_smooth_finest", Accuracy::Finest),
    ];

    /// The toggle commands and the values they turn over.
    fn toggle(&mut self, id: &str) -> Option<&mut bool> {
        Some(match id {
            "view_depth_effect" => &mut self.depth,
            "view_ground" => &mut self.ground,
            "view_frame_time" => &mut self.frame_time,
            "view_magnifier" => &mut self.magnifier,
            "view_full_screen" => &mut self.full_screen,
            "view_section_on" => &mut self.section.on,
            _ => return None,
        })
    }

    const LAYOUTS: [(&'static str, Layout); 4] = [
        ("view_layout_one", Layout::One),
        ("view_layout_columns", Layout::TwoColumns),
        ("view_layout_rows", Layout::TwoRows),
        ("view_layout_four", Layout::Four),
    ];

    /// Is the display command `id` on? `None` if it is not one of these.
    pub fn checked(&self, id: &str) -> Option<bool> {
        Some(match id {
            "view_depth_effect" => self.depth,
            "view_ground" => self.ground,
            "view_frame_time" => self.frame_time,
            "view_magnifier" => self.magnifier,
            "view_full_screen" => self.full_screen,
            "view_section_on" => self.section.on,
            _ => {
                if let Some((_, a)) = Self::SMOOTHNESS.iter().find(|(key, _)| *key == id) {
                    return Some(*a == self.accuracy);
                }
                let (_, layout) = Self::LAYOUTS.iter().find(|(key, _)| *key == id)?;
                *layout == self.layout
            }
        })
    }

    /// Carries out the display command `id`; false if it is not one.
    pub fn apply(&mut self, id: &str) -> bool {
        if let Some(on) = self.toggle(id) {
            *on = !*on;
            return true;
        }
        if let Some((_, a)) = Self::SMOOTHNESS.iter().find(|(key, _)| *key == id) {
            self.accuracy = *a;
            return true;
        }
        match Self::LAYOUTS.iter().find(|(key, _)| *key == id) {
            Some((_, layout)) => self.layout = *layout,
            None => return false,
        }
        true
    }

    /// The direction from the part to the lamp, in the view (x right, y
    /// up, z towards the viewer).
    pub fn light(&self) -> glam::DVec3 {
        let start = Self::default();
        if self.light_side == start.light_side && self.light_height == start.light_height {
            // The angles are this direction rounded; the picture without
            // settings keeps the direction itself.
            return glam::DVec3::new(0.35, 0.5, 0.8).normalize();
        }
        let (side, up) = (self.light_side.to_radians(), self.light_height.to_radians());
        glam::DVec3::new(side.sin() * up.cos(), up.sin(), side.cos() * up.cos())
    }

    /// The settings that are stored: without the state of the session.
    pub fn stored(&self) -> Self {
        ViewSettings {
            section: Section::default(),
            magnifier: false,
            layout: Layout::One,
            full_screen: false,
            ..self.clone()
        }
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
