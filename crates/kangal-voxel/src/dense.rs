// SPDX-License-Identifier: AGPL-3.0-or-later
//! A value for every cube.

use crate::threads;
use crate::{Frame, FrameError};
use glam::DVec3;

/// A value for every cube of a grid, x first, then y, then z.
#[derive(Clone, Debug, PartialEq)]
pub struct Dense<T> {
    frame: Frame,
    values: Vec<T>,
}

impl<T: Copy + Send + Sync> Dense<T> {
    /// The same value everywhere.
    pub fn filled(frame: Frame, value: T) -> Result<Dense<T>, FrameError> {
        frame.check_dense()?;
        Ok(Dense {
            frame,
            values: vec![value; frame.len()],
        })
    }

    /// `values`, one for each cube.
    ///
    /// # Panics
    /// When there are not as many values as cubes.
    pub fn new(frame: Frame, values: Vec<T>) -> Dense<T> {
        assert_eq!(values.len(), frame.len(), "a value for every cube");
        Dense { frame, values }
    }

    /// `f` of the middle of every cube.
    pub fn of(frame: Frame, f: impl Fn(DVec3) -> T + Sync) -> Result<Dense<T>, FrameError> {
        frame.check_dense()?;
        let [nx, ny, nz] = frame.dims;
        let layers = threads::map(nz, |k| {
            let mut layer = Vec::with_capacity(nx * ny);
            for j in 0..ny {
                layer.extend((0..nx).map(|i| f(frame.centre([i, j, k]))));
            }
            layer
        });
        Ok(Dense {
            frame,
            values: layers.concat(),
        })
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    pub fn values(&self) -> &[T] {
        &self.values
    }

    pub fn values_mut(&mut self) -> &mut [T] {
        &mut self.values
    }

    pub fn into_values(self) -> Vec<T> {
        self.values
    }

    pub fn get(&self, at: [usize; 3]) -> T {
        self.values[self.frame.index(at)]
    }

    pub fn set(&mut self, at: [usize; 3], value: T) {
        let i = self.frame.index(at);
        self.values[i] = value;
    }

    /// The values through `f`.
    pub fn map<U: Copy + Send + Sync>(&self, f: impl Fn(T) -> U) -> Dense<U> {
        Dense {
            frame: self.frame,
            values: self.values.iter().map(|&v| f(v)).collect(),
        }
    }
}
