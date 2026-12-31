// SPDX-License-Identifier: AGPL-3.0-or-later
//! The path file of a printer that lays beads (docs/design/bead-paths.md):
//! where its nozzle goes, what it pushes out, how long it takes, and the beads
//! as a mesh in mm.

mod arcs;
mod read;
mod skin;

use super::mesh::MeshData;
use super::ImportError;
use glam::DVec3;

/// The thread when the file does not say how thick it is, mm.
const THREAD: f64 = 1.75;

/// A straight bit of a bead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bead {
    /// The path of the nozzle: the top of the bead.
    pub ends: [DVec3; 2],
    /// mm³
    pub volume: f64,
    /// Over what lies below; `None`: it could not be told.
    pub height: Option<f64>,
}

impl Bead {
    /// How thick it is across, mm².
    pub fn section(&self) -> f64 {
        self.volume / self.ends[0].distance(self.ends[1])
    }

    /// Its width as a rectangle with two half circles, and its height, mm.
    /// One that is higher than wide is round: it hangs in the air.
    pub fn size(&self) -> [f64; 2] {
        let section = self.section();
        let round = (4.0 * section / std::f64::consts::PI).sqrt();
        let Some(h) = self.height else {
            return [round; 2];
        };
        let width = section / h + h * (1.0 - std::f64::consts::FRAC_PI_4);
        match width >= h {
            true => [width, h],
            false => [round; 2],
        }
    }
}

/// What a path file says.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub beads: Vec<Bead>,
    /// The commands that laid them: an arc is one.
    pub laid: usize,
    /// Seconds, as if the nozzle were at full speed at once.
    pub time: f64,
    /// The thread, mm, and whether the file says so.
    pub thread: f64,
    pub is_told: bool,
    /// Commands that could change what comes out and are not followed, and how
    /// often each stands there.
    pub unknown: Vec<(String, usize)>,
    /// Absolute and relative lengths of the thread are mixed in a way machines
    /// read differently.
    pub is_doubtful: bool,
}

impl Path {
    pub fn read(text: &str) -> Path {
        read::read(text)
    }

    /// mm³
    pub fn volume(&self) -> f64 {
        self.beads.iter().map(|b| b.volume).sum()
    }

    /// Smallest and largest width of its beads, mm.
    pub fn widths(&self) -> [f64; 2] {
        let all = self.beads.iter().map(|b| b.size()[0]);
        all.fold([f64::INFINITY, 0.0], |[lo, hi], w| [lo.min(w), hi.max(w)])
    }

    /// The same in words, for the notice.
    pub fn said(&self) -> String {
        let [lo, hi] = self.widths();
        let time = match self.time < 120.0 {
            true => format!("{:.0} s", self.time),
            false => format!("{:.0} min", self.time / 60.0),
        };
        let mut out = format!(
            "{} moves lay {:.1} mm\u{b3} in {time}, in beads {lo:.2} to {hi:.2} mm wide. The time \
             leaves speeding up and slowing down out",
            self.laid,
            self.volume(),
        );
        if !self.is_told {
            out += &format!(
                ". The file does not say how thick the thread is: {} mm was taken",
                self.thread
            );
        }
        let air = self.beads.iter().filter(|b| b.height.is_none()).count();
        if air > 0 {
            out += &format!(". {air} pieces have nothing told below them and are drawn round");
        }
        if self.is_doubtful {
            out += ". G90 or G91 stands after M82 or M83, which some machines take for the \
                    thread too, as was done here, and others not";
        }
        if !self.unknown.is_empty() {
            let all = self.unknown.iter().take(8);
            let all: Vec<String> = all.map(|(c, n)| format!("{c} ({n} times)")).collect();
            out += &format!(". Not followed: {}", all.join(", "));
        }
        out
    }
}

/// The beads of a path file as a mesh, and what is to be said of them.
pub fn read(bytes: &[u8]) -> Result<(MeshData, String), ImportError> {
    let path = Path::read(&super::legacy::text(bytes));
    if path.beads.is_empty() {
        return Err(ImportError::new("err_path_no_beads", String::new()));
    }
    let said = path.said();
    match skin::mesh(&path.beads) {
        Some(mesh) => Ok((mesh, said)),
        None => Err(ImportError::new("err_path_many", said)),
    }
}

#[cfg(test)]
mod tests;
