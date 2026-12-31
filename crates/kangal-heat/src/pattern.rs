// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the numbers of small dense matrices go in the large sparse one.
//! Every element, face, pair of faces and rod is a cluster of freedoms that
//! are all coupled. Design: `docs/design/heat.md`.

/// Groups of freedoms, numbered in the order they were added.
#[derive(Default)]
pub(crate) struct Clusters {
    freedoms: Vec<u32>,
    /// Where the freedoms of each start, and the end.
    starts: Vec<usize>,
    /// The places of the entries of each, row by row, once the pattern is
    /// known.
    slots: Vec<u32>,
    slot_starts: Vec<usize>,
}

impl Clusters {
    pub fn add(&mut self, freedoms: impl IntoIterator<Item = u32>) -> usize {
        if self.starts.is_empty() {
            self.starts.push(0);
        }
        self.freedoms.extend(freedoms);
        self.starts.push(self.freedoms.len());
        self.starts.len() - 2
    }

    pub fn len(&self) -> usize {
        self.starts.len().saturating_sub(1)
    }

    pub fn of(&self, cluster: usize) -> &[u32] {
        &self.freedoms[self.starts[cluster]..self.starts[cluster + 1]]
    }

    /// Adds a dense matrix, row by row, to the values of the pattern.
    pub fn put(&self, cluster: usize, local: &[f64], values: &mut [f64]) {
        let slots = &self.slots[self.slot_starts[cluster]..self.slot_starts[cluster + 1]];
        for (s, v) in slots.iter().zip(local) {
            values[*s as usize] += v;
        }
    }
}

/// The rows of a sparse matrix without its values.
pub(crate) struct Pattern {
    pub starts: Vec<usize>,
    pub columns: Vec<u32>,
    /// The place of each entry of the main diagonal.
    pub diagonal: Vec<u32>,
}

impl Pattern {
    /// The entries of all `clusters` and the diagonal, and tells the
    /// clusters their places.
    pub fn of(size: usize, clusters: &mut Clusters) -> Pattern {
        // The clusters of each freedom.
        let mut first = vec![0usize; size + 1];
        for &f in &clusters.freedoms {
            first[f as usize + 1] += 1;
        }
        for i in 0..size {
            first[i + 1] += first[i];
        }
        let mut fill = first.clone();
        let mut member = vec![0u32; clusters.freedoms.len()];
        for c in 0..clusters.len() {
            for &f in clusters.of(c) {
                member[fill[f as usize]] = c as u32;
                fill[f as usize] += 1;
            }
        }
        let mut starts = Vec::with_capacity(size + 1);
        starts.push(0);
        let mut columns = Vec::new();
        let mut diagonal = Vec::with_capacity(size);
        let mut row = Vec::new();
        for i in 0..size {
            row.clear();
            row.push(i as u32);
            for &c in &member[first[i]..first[i + 1]] {
                row.extend_from_slice(clusters.of(c as usize));
            }
            row.sort_unstable();
            row.dedup();
            let own = row.partition_point(|c| (*c as usize) < i);
            diagonal.push((columns.len() + own) as u32);
            columns.extend_from_slice(&row);
            starts.push(columns.len());
        }
        let mut out = Pattern {
            starts,
            columns,
            diagonal,
        };
        out.number(clusters);
        out
    }

    fn number(&mut self, clusters: &mut Clusters) {
        let mut slots = Vec::new();
        let mut slot_starts = vec![0];
        for c in 0..clusters.len() {
            for &r in clusters.of(c) {
                let start = self.starts[r as usize];
                let row = &self.columns[start..self.starts[r as usize + 1]];
                for col in clusters.of(c) {
                    let k = row.partition_point(|x| x < col);
                    slots.push((start + k) as u32);
                }
            }
            slot_starts.push(slots.len());
        }
        clusters.slots = slots;
        clusters.slot_starts = slot_starts;
    }

    pub fn size(&self) -> usize {
        self.diagonal.len()
    }

    /// `out = A x`, and the sum of all `|a x|`: the size of the numbers
    /// that cancel in it.
    pub fn times(&self, values: &[f64], x: &[f64], out: &mut [f64]) -> f64 {
        let mut size = 0.0;
        for (i, out) in out.iter_mut().enumerate() {
            let row = self.starts[i]..self.starts[i + 1];
            let mut sum = 0.0;
            for (c, v) in self.columns[row.clone()].iter().zip(&values[row]) {
                let part = v * x[*c as usize];
                sum += part;
                size += part.abs();
            }
            *out = sum;
        }
        size
    }
}
