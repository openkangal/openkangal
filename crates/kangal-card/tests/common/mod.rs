// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts for the tests: thin, of two materials, nearly incompressible.
#![allow(dead_code)]

use kangal_card::levels::{Cycle, Levels};
use kangal_fe::*;
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;
use kangal_linsolve::place::{Aim, Backend, Declined, Kind, Near, Prepared, System};

/// A bar or plate `size`, held at one end and pulled and bent at the other.
pub fn bar(size: [f64; 3], cells: [usize; 3], nu: f64) -> (Mesh, Problem) {
    let along = |k: usize| linspace(0.0, size[k], cells[k]);
    let mesh = box_tet4(&along(0), &along(1), &along(2)).to_tet10();
    let mut p = Problem::new(Material { e: 200_000.0, nu });
    p.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    p.traction_on_faces(&mesh, [0.3, 0.1, 1.0], |f| {
        f.iter().all(|q| (q[0] - size[0]).abs() < 1e-9)
    });
    (mesh, p)
}

pub fn iterate() -> SolveOptions<'static> {
    SolveOptions {
        direct_corner_nodes: 0,
        ..SolveOptions::default()
    }
}

/// The largest difference relative to the largest value.
pub fn difference(a: &[f64], b: &[f64]) -> f64 {
    let size = b.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
    let off = a.iter().zip(b).map(|(a, b)| (a - b).abs());
    off.fold(0.0, f64::max) / size
}

/// The arithmetic of a card on the processor.
pub struct Imitated;

struct Run(Levels);

impl Backend for Imitated {
    fn prepare(
        &self,
        system: &System,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Box<dyn Prepared>, Declined> {
        let start = std::time::Instant::now();
        let levels = Levels::of(system, stopped)?;
        println!("prepared in {:.2} s", start.elapsed().as_secs_f64());
        for l in &levels.steps {
            println!(
                "  {} rows of {}, {:.1} blocks a row, reach {:.2}",
                l.matrix.rows,
                l.matrix.high,
                l.matrix.index.len() as f64 / l.matrix.rows as f64,
                l.reach
            );
        }
        println!("  last {}, {} MB", levels.last_size, levels.bytes() >> 20);
        Ok(Box::new(Run(levels)))
    }
    fn pays(&self, _: Kind, _: usize) -> bool {
        true
    }
}

impl Prepared for Run {
    fn near(
        &self,
        r: &[f64],
        z: &mut [f64],
        Aim { part, enough }: Aim,
        _: &dyn Fn() -> bool,
    ) -> Result<Near, Declined> {
        let size = r.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
        let r = self.0.right(r, size);
        let mut out = vec![0.0; r.len()];
        Cycle(&self.0).apply(&r, &mut out);
        let energy: f32 = r.iter().zip(&out).map(|(r, z)| r * z).sum();
        let energy = self.0.energy(energy.into(), size);
        if energy <= enough {
            return Ok(Near { energy, rounds: 0 });
        }
        let (energy, rounds) = Cycle(&self.0).solve(&r, &mut out, part as f32, 1000);
        println!(
            "  part {part:.1e}: energy {:.2e}, {rounds} rounds",
            self.0.energy(energy, size)
        );
        self.0
            .solution(&out, size, z)
            .then_some(())
            .ok_or(Declined::Slow)?;
        Ok(Near {
            energy: self.0.energy(energy, size),
            rounds,
        })
    }
    fn name(&self) -> &str {
        "imitated"
    }
}
