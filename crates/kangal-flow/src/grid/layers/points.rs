// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points of which those nearer to each other than rounding are one.

use glam::DVec3;
use std::collections::HashMap;

pub(super) struct Points {
    pub at: Vec<DVec3>,
    near: f64,
    seen: HashMap<[i64; 3], Vec<u32>>,
}

impl Points {
    pub fn new(near: f64) -> Points {
        Points {
            at: Vec::new(),
            near,
            seen: HashMap::new(),
        }
    }

    fn key(&self, p: DVec3) -> [i64; 3] {
        (p / (4.0 * self.near)).floor().as_i64vec3().to_array()
    }

    pub fn find(&self, p: DVec3) -> Option<u32> {
        // A point beside the border of its box may have its twin beyond.
        (0..8).find_map(|k| {
            let way = DVec3::new((k & 1) as f64, (k >> 1 & 1) as f64, (k >> 2) as f64);
            let there = self
                .seen
                .get(&self.key(p + (way * 2.0 - 1.0) * self.near))?;
            (there.iter().copied()).find(|i| self.at[*i as usize].distance(p) <= self.near)
        })
    }

    pub fn add(&mut self, p: DVec3) -> u32 {
        if let Some(i) = self.find(p) {
            return i;
        }
        let i = self.at.len() as u32;
        self.at.push(p);
        self.seen.entry(self.key(p)).or_default().push(i);
        i
    }
}
