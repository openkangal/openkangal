// SPDX-License-Identifier: AGPL-3.0-or-later
//! The named choices some options hold: backgrounds, the origin's look, the
//! detail of the log; and colours as text.

/// The colours behind the model in the 3D view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Background {
    /// The dark blue-grey gradient.
    #[default]
    Gradient,
    /// A light grey-blue gradient: the view colours switch to their light
    /// variants.
    Light,
    /// One colour of the user's (`Options::background_color`); the view
    /// colours follow its lightness.
    Single,
    /// From one colour of the user's at the top (`BACKGROUND_TOP`) to
    /// another at the bottom (`Options::background_color`).
    Two,
}

/// The colour of a Single background until the user picks one: the plain dark
/// grey of the "Plain dark" choice.
pub const DEFAULT_SINGLE_BACKGROUND: [u8; 3] = [20, 22, 28];

impl Background {
    pub const ALL: [Background; 4] = [
        Background::Gradient,
        Background::Light,
        Background::Single,
        Background::Two,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Background::Gradient => "gradient",
            Background::Light => "light",
            Background::Single => "single",
            Background::Two => "two",
        }
    }

    pub(super) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.name() == name)
    }

    /// Has it colours of the user's?
    pub fn is_own(self) -> bool {
        matches!(self, Background::Single | Background::Two)
    }

    /// The colours at the top and the bottom of the view, as RGB; `own` are
    /// those of the user, top and bottom (the bottom one is that of a Single
    /// background).
    pub fn colors(self, own: [[u8; 3]; 2]) -> ([u8; 3], [u8; 3]) {
        match self {
            Background::Gradient => ([44, 52, 78], [14, 16, 24]),
            Background::Light => ([236, 240, 247], [184, 194, 212]),
            Background::Single => (own[1], own[1]),
            Background::Two => (own[0], own[1]),
        }
    }

    /// Whether the view is light enough that lines and text must be dark
    /// to be read on it (the light variants of the view colours).
    pub fn is_light(self, own: [[u8; 3]; 2]) -> bool {
        let (top, bottom) = self.colors(own);
        let luma = |c: [u8; 3]| {
            0.2126 * f64::from(c[0]) + 0.7152 * f64::from(c[1]) + 0.0722 * f64::from(c[2])
        };
        (luma(top) + luma(bottom)) / 2.0 > 140.0
    }
}

/// `#RRGGBB` of a colour.
pub fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// A colour from `#RRGGBB` (or `RRGGBB`, any case).
pub fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let t = text.trim().trim_start_matches('#');
    if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&t[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// How much the program writes to its log (Tools > Options > Files > Log
/// detail; docs/design/diagnostics.md). `OPENKANGAL_LOG` in the environment
/// wins over it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LogLevel {
    /// Warnings and errors: failed features, slow steps.
    #[default]
    Warn,
    /// Also how long updates and file opens took.
    Info,
    /// Also the kernel's refusals and undecided cases, every update.
    Debug,
}

impl LogLevel {
    pub const ALL: [LogLevel; 3] = [LogLevel::Warn, LogLevel::Info, LogLevel::Debug];

    pub fn name(self) -> &'static str {
        match self {
            LogLevel::Warn => "warn",
            LogLevel::Info => "info",
            LogLevel::Debug => "debug",
        }
    }

    pub(super) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.name() == name)
    }

    /// The level of the `log` facade.
    pub fn filter(self) -> log::LevelFilter {
        match self {
            LogLevel::Warn => log::LevelFilter::Warn,
            LogLevel::Info => log::LevelFilter::Info,
            LogLevel::Debug => log::LevelFilter::Debug,
        }
    }
}

/// How the origin of the part is drawn in the 3D view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OriginDisplay {
    /// An axis system (three arrows) with a small corner patch for each
    /// reference plane.
    #[default]
    Axis,
    /// The three reference planes as squares.
    Planes,
    /// The arrows and the squares.
    Both,
}

impl OriginDisplay {
    pub const ALL: [OriginDisplay; 3] = [
        OriginDisplay::Axis,
        OriginDisplay::Planes,
        OriginDisplay::Both,
    ];

    pub fn name(self) -> &'static str {
        match self {
            OriginDisplay::Axis => "axis",
            OriginDisplay::Planes => "planes",
            OriginDisplay::Both => "both",
        }
    }

    pub(super) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|o| o.name() == name)
    }

    /// Whether the arrows of the axis system are drawn.
    pub fn has_axes(self) -> bool {
        self != OriginDisplay::Planes
    }

    /// Whether the planes are drawn as full squares (else as corner patches).
    pub fn has_squares(self) -> bool {
        self != OriginDisplay::Axis
    }
}

/// The colours at the top and the bottom of the view while the no-show space
/// is shown (Swap Visible Space): a muted dark green, whatever the
/// background option is, so that the user sees where they are.
pub const SWAPPED_SPACE_COLORS: ([u8; 3], [u8; 3]) = ([30, 62, 44], [16, 36, 25]);
