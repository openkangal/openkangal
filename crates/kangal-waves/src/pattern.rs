// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which entries a matrix of elements has.

use kangal_linsolve::Csr;

/// The rows and columns of a matrix of `count` unknowns whose elements have
/// the unknowns `of(element)`. All values are 0.
pub(crate) fn pattern(count: usize, elements: usize, of: impl Fn(usize) -> Vec<u32>) -> Csr {
    // The elements of each unknown.
    let mut start = vec![0usize; count + 1];
    for e in 0..elements {
        of(e).iter().for_each(|i| start[*i as usize + 1] += 1);
    }
    for i in 0..count {
        start[i + 1] += start[i];
    }
    let mut fill = start.clone();
    let mut own = vec![0u32; start[count]];
    for e in 0..elements {
        for i in of(e) {
            own[fill[i as usize]] = e as u32;
            fill[i as usize] += 1;
        }
    }
    let mut out = Csr {
        nrows: count,
        ncols: count,
        indptr: Vec::with_capacity(count + 1),
        indices: Vec::new(),
        vals: Vec::new(),
    };
    out.indptr.push(0);
    let mut seen = vec![u32::MAX; count];
    let mut row: Vec<u32> = Vec::new();
    for i in 0..count {
        row.clear();
        for e in &own[start[i]..start[i + 1]] {
            for j in of(*e as usize) {
                if seen[j as usize] != i as u32 {
                    seen[j as usize] = i as u32;
                    row.push(j);
                }
            }
        }
        row.sort_unstable();
        out.indices.extend(&row);
        out.indptr.push(out.indices.len());
    }
    out.vals = vec![0.0; out.indices.len()];
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknowns_that_share_an_element_meet() {
        let elements = [vec![2, 0], vec![1, 2], vec![3]];
        let p = pattern(4, 3, |e| elements[e].clone());
        assert_eq!(p.indptr, [0, 2, 4, 7, 8]);
        assert_eq!(p.indices, [0, 2, 1, 2, 0, 1, 2, 3]);
        assert_eq!(p.position(2, 1), Some(5));
        assert_eq!(p.position(0, 1), None);
    }
}
