// SPDX-License-Identifier: AGPL-3.0-or-later
//! One skin from its first layer to the part on the bench
//! (docs/design/additive.md): built, in the oven when it is asked for, cut off
//! its plate.

use super::asked::{Asked, Heated, Shrinks};
use crate::engines::heat_material::{along, heat_material};
use crate::forms::creep_life::laws::Laws;
use crate::material::Material;
use glam::DVec3;
use kangal_additive::heat::{heat, Heater, Heating, Warmth};
use kangal_additive::{
    build_by, Built, ByTracks, Grid, Oven, Plan, PrintError, Released, Stays, Warming,
};
use kangal_analysis::fatigue::creep::CreepLaws;
use kangal_analysis::heat::HeatMaterial;
use kangal_analysis::AnalysisError;
use kangal_kernel::geom::Tri;
use kangal_matdata::Material as Data;
use std::cell::RefCell;

/// mW/(mm·K) in W/(mm·K), and mJ in J.
const MILLI: f64 = 1e-3;

/// The strength of a material over the temperature.
type Strength<'a> = Box<dyn Fn(f64) -> f64 + 'a>;

pub(super) fn failed(body: &str, e: PrintError) -> AnalysisError {
    match e {
        PrintError::Stopped => AnalysisError::Stopped,
        other => AnalysisError::Condition(format!("{body}: {other}")),
    }
}

/// A body as it goes through the printer.
pub(super) struct Process<'a> {
    asked: &'a Asked,
    name: &'a str,
    data: Data,
    pub(super) material: kangal_additive::Material,
    /// The skins of its drawn supports.
    props: Vec<Tri>,
    /// The triangles that stay on the plate.
    kept: &'a [[DVec3; 3]],
    /// What it does with heat; `None`: it does not say, or no one asked.
    heat: Option<HeatMaterial>,
    /// How it creeps in the oven, and what is to be said of that.
    creep: Option<CreepLaws>,
    pub(super) notes: Vec<String>,
}

/// A skin that was built, and cut off again.
pub(super) struct Printed {
    pub(super) grid: Grid,
    pub(super) built: Built,
    /// On its plate, after the oven.
    pub(super) eased: Option<Built>,
    /// Cut off, before it went into the oven.
    pub(super) cut: Option<Released>,
    /// At the end.
    pub(super) free: Released,
    /// The heat that went into its stresses.
    warm: Option<Warmth>,
}

impl<'a> Process<'a> {
    pub(super) fn new(
        asked: &'a Asked,
        (name, m): (&'a str, &Material),
        props: Vec<Tri>,
        kept: &'a [[DVec3; 3]],
    ) -> Result<Process<'a>, AnalysisError> {
        let wrong = |why: String| AnalysisError::Condition(format!("{name}: {why}"));
        let data = m.full_data();
        let own = heat_material(m, true).ok().filter(|h| h.capacity.is_some());
        let heat = own.filter(|_| asked.warm.is_some());
        if asked.heat_pulls && heat.is_none() {
            return Err(wrong(
                "its material has no thermal conductivity or heat capacity, so the heat of the \
                 build cannot go into its stresses"
                    .into(),
            ));
        }
        let mut notes = Vec::new();
        let mut creep = None;
        if let Some(oven) = &asked.oven {
            let warmest = |a: f64, p: &[f64; 2]| a.max(p[1]);
            let coldest = |a: f64, p: &[f64; 2]| a.min(p[1]);
            let range = [
                oven.course.iter().fold(f64::INFINITY, coldest),
                oven.course.iter().fold(0.0, warmest),
            ];
            let own = Laws::of(&data, range);
            if own.laws.is_none() {
                let why = own.notes.join("; ");
                return Err(wrong(format!(
                    "what the oven takes from its stresses needs the creep rate of its material: \
                     {why}"
                )));
            }
            (creep, notes) = (own.laws, own.notes);
        }
        Ok(Process {
            asked,
            name,
            data,
            material: kangal_additive::Material {
                young: m.young_modulus,
                poisson: m.poisson_ratio,
                yields: (asked.yields && m.yield_strength > 0.0).then_some(m.yield_strength),
            },
            props,
            kept,
            heat,
            creep,
            notes,
        })
    }

    /// Its yield strength over the temperature, never more than when cold.
    fn strength(&self) -> Option<Strength<'_>> {
        let cold = self.material.yields?;
        self.data.yield_strength_at(self.asked.room).ok()?;
        Some(Box::new(move |t| {
            let own = self.data.yield_strength_at(t);
            own.map_or(cold, |v| v.min(cold))
        }))
    }

    /// With the values of the heat of the build.
    fn heating<T>(&self, then: impl FnOnce(&Heating) -> T) -> Option<T> {
        let (own, w) = (self.heat.as_ref()?, self.asked.warm.as_ref()?);
        let capacity = own.capacity.as_ref()?;
        Some(then(&Heating {
            conducts: &|t| MILLI * along(own, t),
            holds: &|t| MILLI * capacity.at(t),
            power: w.power,
            plate: w.plate,
            room: self.asked.room,
            film: w.film,
            shines: w.shines,
        }))
    }

    /// The temperatures of the build, when they are asked for and known.
    pub(super) fn warmth(
        &self,
        printed: &mut Printed,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Option<Warmth>, AnalysisError> {
        if let Some(known) = printed.warm.take() {
            return Ok(Some(known));
        }
        let own = self.heating(|h| heat(&printed.grid, &self.asked.pace, h, stopped));
        own.transpose().map_err(|e| failed(self.name, e))
    }

    /// Builds the skin `tris` in cubes of `cell` and cuts it off. `keep`: the
    /// states to keep. `on`: how much of it is done.
    pub(super) fn print(
        &self,
        (tris, cell): (&[Tri], f64),
        keep: impl FnOnce(&Grid) -> Vec<usize>,
        on: &mut dyn FnMut(f64),
        stopped: &dyn Fn() -> bool,
    ) -> Result<Printed, AnalysisError> {
        let why = |e: PrintError| failed(self.name, e);
        let asked = self.asked;
        let mut grid = Grid::with_supports(tris, &self.props, asked.up, cell).map_err(why)?;
        if let Some([angle, share]) = asked.supports {
            grid.hold_up(angle, share as f32);
        }
        let keep = keep(&grid);
        let (built, warm) = self.build(&grid, keep, on, stopped)?;
        let stays = match grid.nodes_on(self.kept) {
            none if none.is_empty() => Stays::Nothing,
            nodes => Stays::At(nodes),
        };
        let before = asked.oven.as_ref().filter(|o| o.on_plate);
        let after = asked.oven.as_ref().filter(|o| !o.on_plate);
        let eased = before.map(|o| self.with_oven(o, |oven| built.in_oven(&grid, oven, stopped)));
        let eased = eased.transpose().map_err(why)?;
        let from = eased.as_ref().unwrap_or(&built);
        let cut = from.release_by(&grid, &stays, &asked.cut, stopped);
        let cut = cut.map_err(why)?;
        let hot = after
            .map(|o| self.with_oven(o, |oven| cut.in_oven(&grid, from, &stays, oven, stopped)));
        let (cut, free) = match hot.transpose().map_err(why)? {
            Some(free) => (Some(cut), free),
            None => (None, cut),
        };
        Ok(Printed {
            grid,
            built,
            eased,
            cut,
            free,
            warm,
        })
    }

    fn with_oven<T>(&self, o: &Heated, then: impl FnOnce(&Oven) -> T) -> T {
        let strength = self.strength();
        let laws = self.creep.as_ref();
        then(&Oven {
            course: o.course.clone(),
            creeps: &|strain, stress, kelvin, hours| {
                laws.map_or(strain, |l| l.after(strain, stress, kelvin, hours))
            },
            strength: strength.as_deref(),
        })
    }

    fn build(
        &self,
        grid: &Grid,
        keep: Vec<usize>,
        on: &mut dyn FnMut(f64),
        stopped: &dyn Fn() -> bool,
    ) -> Result<(Built, Option<Warmth>), AnalysisError> {
        let (asked, room, cell) = (self.asked, self.asked.room, grid.frame.cell);
        // A temperature the material says nothing of, in words.
        let unknown: RefCell<Option<String>> = RefCell::new(None);
        let grown = |t: f64, free: f64| {
            self.data.thermal_strain_at(t, free).unwrap_or_else(|e| {
                *unknown.borrow_mut() = Some(e.to_string());
                [f64::NAN; 3]
            })
        };
        // What layer `k` of cubes does when it is laid at `at`.
        let of_layer = |k: usize, at: f64| match asked.shrinks {
            // Up it only gets lower, which the next layer fills again.
            Shrinks::Typed([x, y]) => [-x, -y, 0.0, 0.0, 0.0, 0.0],
            Shrinks::Tracks(t) => t.of_cubes(k, cell),
            Shrinks::Cooling(firm) => {
                // What it is longer by when it gets firm.
                let [x, y, _] = grown(firm, at.min(firm));
                [-x, -y, 0.0, 0.0, 0.0, 0.0]
            }
        };
        let plan = Plan {
            material: self.material,
            strain: [0.0; 3],
            keep,
        };
        let layers = grid.layers() as f64;
        let mut told = |k: usize| on(k as f64 / layers);
        let evenly = |t: f64| grown(t, room).iter().sum::<f64>() / 3.0;
        let strength = self.strength();
        let mut hot = |h: &Heating| -> Result<(Built, Option<Warmth>), PrintError> {
            let heater = Heater::new(grid, &asked.pace, h)?;
            let both = grid.part.iter().zip(&grid.support);
            let share = both.map(|(p, s)| (p + s).min(1.0)).collect();
            let mut how = Warming::new(
                heater,
                (share, grid.layer()),
                &of_layer,
                &evenly,
                strength.as_deref(),
                room,
            );
            let built = build_by(grid, &plan, &mut how, &mut told, stopped)?;
            Ok((built, Some(how.done())))
        };
        let warm = match asked.heat_pulls {
            true => self.heating(&mut hot),
            false => None,
        };
        let made = warm.unwrap_or_else(|| {
            let mut how = ByTracks {
                of_layer: |k| of_layer(k, room),
                cubes: grid.layer(),
            };
            build_by(grid, &plan, &mut how, &mut told, stopped).map(|b| (b, None))
        });
        made.map_err(|e| match unknown.take() {
            Some(why) => AnalysisError::Condition(format!("{}: {why}", self.name)),
            None => failed(self.name, e),
        })
    }
}
