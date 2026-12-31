// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free voxels that must be alike: mirror images, lines of an extruded
//! section, and copies one after the other. Each gets the mean of its group; the map is its own transpose,
//! so it serves the derivatives too.

use crate::problem::Cell;
use kangal_voxel::Frame;

pub(crate) struct Same {
    /// The groups one after the other, and where each ends.
    members: Vec<u32>,
    ends: Vec<u32>,
}

impl Same {
    fn from_groups(groups: impl Iterator<Item = Vec<u32>>) -> Same {
        let mut own = Same {
            members: Vec::new(),
            ends: Vec::new(),
        };
        for group in groups.filter(|g| g.len() > 1) {
            own.members.extend(group);
            own.ends.push(own.members.len() as u32);
        }
        own
    }

    /// Pairs on both sides of a plane across `axis` at `at`, moved to the
    /// nearest place where voxels meet or a voxel's middle lies. A voxel
    /// whose image is not free stays alone.
    pub fn mirrored(frame: &Frame, cells: &[Cell], axis: usize, at: f64) -> Same {
        let twice = (2.0 * (at - frame.origin[axis]) / frame.cell).round() as i64 - 1;
        let free = |e: &usize| cells[*e] == Cell::Free;
        let pair = |e: usize| {
            let mut other = frame.cube(e);
            let image = twice - other[axis] as i64;
            let image = usize::try_from(image)
                .ok()
                .filter(|i| *i < frame.dims[axis])?;
            other[axis] = image;
            let image = frame.index(other);
            (image > e && free(&image)).then(|| vec![e as u32, image as u32])
        };
        Same::from_groups((0..cells.len()).filter(free).filter_map(pair))
    }

    /// The free voxels of every line along `axis`.
    pub fn extruded(frame: &Frame, cells: &[Cell], axis: usize) -> Same {
        let starts = (0..cells.len()).filter(|e| frame.cube(*e)[axis] == 0);
        let line = |e: usize| {
            let mut at = frame.cube(e);
            (0..frame.dims[axis])
                .map(|n| {
                    at[axis] = n;
                    frame.index(at)
                })
                .filter(|e| cells[*e] == Cell::Free)
                .map(|e| e as u32)
                .collect()
        };
        Same::from_groups(starts.map(line))
    }

    /// The free voxels at the same place in each of `count` copies along
    /// `axis`; the layers of the grid are a whole number for each.
    pub fn repeated(frame: &Frame, cells: &[Cell], axis: usize, count: usize) -> Same {
        // Of the whole grid: a body that runs to a point has no voxel at its end,
        // and its copies would come too close to each other.
        let pitch = (frame.dims[axis] / count).max(1);
        let starts = (0..cells.len()).filter(move |e| frame.cube(*e)[axis] < pitch);
        let line = |e: usize| {
            let mut at = frame.cube(e);
            let from = at[axis];
            (0..count)
                .map(|n| {
                    at[axis] = from + n * pitch;
                    frame.index(at)
                })
                .filter(|e| cells[*e] == Cell::Free)
                .map(|e| e as u32)
                .collect()
        };
        Same::from_groups(starts.map(line))
    }

    /// Gives every member the mean of its group.
    pub fn level(&self, x: &mut [f32]) {
        let mut from = 0;
        for &end in &self.ends {
            let group = &self.members[from..end as usize];
            let sum: f64 = group.iter().map(|e| f64::from(x[*e as usize])).sum();
            let mean = (sum / group.len() as f64) as f32;
            for e in group {
                x[*e as usize] = mean;
            }
            from = end as usize;
        }
    }
}
