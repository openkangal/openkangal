// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fluid beside a part: how it is compressed and how it flows. Design:
//! `docs/design/sound.md`, "Together with what it holds".

use super::Filling;
use crate::room::hold;
use crate::SoundError;
use kangal_linsolve::{Analysis, Cholesky, Csr, SolveError};

pub(super) struct Fluid {
    /// The products of the shape functions over `rho c²`, and those on a
    /// surface that sloshes over `rho g`. Held nodes have a one.
    pub compression: Csr,
    compress: Cholesky,
    /// Of the products of the gradients over the density.
    flow: Cholesky,
    /// Nodes where the pressure is zero.
    open: Vec<bool>,
    /// One node of each closed space, held for `flow`.
    pinned: Vec<usize>,
    /// For each closed space an even pressure in it.
    pub closed: Vec<Vec<f64>>,
}

impl Fluid {
    pub fn of(filling: &Filling, stopped: &dyn Fn() -> bool) -> Result<Fluid, SoundError> {
        let space = filling.space;
        let medium = &space.medium;
        let size = space.mesh.nodes.len();
        let mut open = vec![false; size];
        for n in filling.open {
            let node = open.get_mut(*n as usize);
            *node.ok_or_else(|| SoundError::BadReference(format!("node {n}")))? = true;
        }
        let part = space.parts();
        let count = part.iter().max().map_or(0, |m| m + 1);
        let mut is_closed = vec![true; count];
        for (p, open) in part.iter().zip(&open) {
            is_closed[*p] &= !open;
        }
        let closed: Vec<usize> = (0..count).filter(|k| is_closed[*k]).collect();
        let first = |k: &usize| part.iter().position(|p| p == k);
        let pinned: Vec<usize> = closed.iter().filter_map(first).collect();

        let mut compression = space.mass.clone();
        let by = 1.0 / (medium.density * medium.speed * medium.speed);
        compression.vals.iter_mut().for_each(|v| *v *= by);
        if let Some((faces, gravity)) = filling.surface {
            if !(gravity > 0.0 && gravity.is_finite()) {
                return Err(SoundError::BadValue("the acceleration of gravity".into()));
            }
            let by = 1.0 / (medium.density * gravity);
            let skin = space.skin(faces);
            let both = compression.vals.iter_mut().zip(&skin.vals);
            both.for_each(|(v, s)| *v += by * s);
        }
        hold(&mut compression, &open, 1.0);
        let mut flow = space.stiffness.clone();
        flow.vals.iter_mut().for_each(|v| *v /= medium.density);
        let mut held = open.clone();
        pinned.iter().for_each(|n| held[*n] = true);
        hold(&mut flow, &held, 1.0);

        let analysis = Analysis::of(&compression)?;
        let even = |k: &usize| part.iter().map(|p| f64::from(u8::from(p == k))).collect();
        Ok(Fluid {
            compress: analysis.factor(&compression, stopped)?,
            flow: analysis.factor(&flow, stopped)?,
            compression,
            open,
            pinned,
            closed: closed.iter().map(even).collect(),
        })
    }

    pub fn size(&self) -> usize {
        self.open.len()
    }

    pub fn compress(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        let held = |b: &Vec<f64>| self.zero_at_open(b.clone());
        let b: Vec<_> = b.iter().map(held).collect();
        self.compress.solve_all(&b)
    }

    /// The pressure that sets this flow going.
    pub fn flow(&self, b: Vec<f64>) -> Vec<f64> {
        let mut b = self.zero_at_open(b);
        self.pinned.iter().for_each(|n| b[*n] = 0.0);
        self.flow.solve(&b).expect("the size of the matrix")
    }

    fn zero_at_open(&self, mut b: Vec<f64>) -> Vec<f64> {
        for (b, open) in b.iter_mut().zip(&self.open) {
            if *open {
                *b = 0.0;
            }
        }
        b
    }
}
