// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands beside the lenses and cuts light off: every body light does
//! not go through, as `kangal_optics::lens::Mounts` (docs/design/optics.md,
//! "Mounts").

use super::found::Found;
use crate::engines::{BodyOf, Job};
use crate::forms::light::given::{media, refused};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_optics::lens::{Beam, Mounts, Walls};
use std::sync::Arc;

impl Found {
    /// Puts all bodies beside the lenses into the system. `plane`: where the
    /// picture is looked at, when that is given; else it is where the light
    /// near the axis comes together.
    pub(super) fn put_mounts(
        &mut self,
        job: &Job,
        bodies: &[BodyOf],
        beam: &Beam,
        nm: f64,
        plane: Option<f64>,
    ) -> Result<(), AnalysisError> {
        let media = media(job, bodies);
        let mut walls = Vec::new();
        for (b, body) in bodies.iter().enumerate() {
            // A glass mirror silvered in front lets nothing through either.
            let entered = self.met.iter().any(|m| m.behind == Some(b));
            let is_met = self.met.iter().any(|m| m.faces.iter().any(|f| f.0 == b));
            if entered || (media[b].is_some() && !is_met) {
                continue;
            }
            let mut crossed = self.crossed.iter().filter(|h| h.face.0 == b).peekable();
            let on_axis = crossed.peek().is_some();
            let before = crossed.any(|h| h.z < self.starts);
            if before && !is_met {
                self.notes.push(format!(
                    "{} stands on the axis before the lens and is not counted",
                    body.name
                ));
                continue;
            }
            // Where the axis goes through a wall behind the lens, the light has
            // ended there: the sensor, the wall the picture falls on.
            let is_open = |face: usize| {
                let own = (b, face);
                let met = self.met.iter().any(|m| m.faces.contains(&own));
                let ends = !is_met && self.crossed.iter().any(|h| h.face == own);
                met || ends
            };
            let own = body.solid.mesh.tris.iter();
            let own = own.filter(|t| !is_open(t.face as usize));
            let triangles: Vec<[DVec3; 3]> = own.map(|t| t.p.map(|p| self.axis.local(p))).collect();
            if !triangles.is_empty() {
                walls.push(Walls {
                    number: b,
                    crossed: on_axis,
                    triangles,
                });
            }
        }
        if walls.is_empty() {
            return Ok(());
        }
        let first = self.system.surfaces[0].place;
        let front = first - beam.distance;
        let back = match plane {
            Some(z) => z,
            None => {
                let colour = self.system.colour(nm).map_err(refused)?;
                let near = self.system.first_order(beam, &colour);
                near.map_err(refused)?.image
            }
        };
        let mounts = Mounts::new(&walls, front, back);
        if mounts.has_walls() {
            self.notes.push(
                "bodies beside the lenses whose bore is not round are met by the triangles they are drawn with".into(),
            );
        }
        self.system.mounts = Arc::new(mounts);
        Ok(())
    }
}
