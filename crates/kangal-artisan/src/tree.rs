// SPDX-License-Identifier: AGPL-3.0-or-later
//! Data trees: a map from paths (`{0;1}`) to lists of values
//! (artisan-core.md §3).
//!
//! Branches are kept in path order (a path compares index by index, a
//! shorter path before its extensions), so walking a tree is the same in
//! every run.

use crate::hash::Fnv;
use crate::value::Value;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// The address of a branch: `{0;1}` is `[0, 1]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Path(pub Vec<u32>);

impl Path {
    pub fn new(indices: &[u32]) -> Path {
        Path(indices.to_vec())
    }

    /// The path with `i` added at the end.
    pub fn with(&self, i: u32) -> Path {
        let mut p = self.0.clone();
        p.push(i);
        Path(p)
    }

    /// Reads `{0;1}` (spaces allowed; the braces may be left out).
    pub fn parse(text: &str) -> Option<Path> {
        let t = text.trim();
        let t = t
            .strip_prefix('{')
            .and_then(|t| t.strip_suffix('}'))
            .unwrap_or(t);
        if t.trim().is_empty() {
            return None;
        }
        t.split(';')
            .map(|s| s.trim().parse::<u32>().ok())
            .collect::<Option<Vec<u32>>>()
            .map(Path)
    }
}

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parts: Vec<String> = self.0.iter().map(u32::to_string).collect();
        write!(f, "{{{}}}", parts.join(";"))
    }
}

/// Branches of values by path.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree {
    branches: BTreeMap<Path, Vec<Value>>,
}

impl Tree {
    pub fn new() -> Tree {
        Tree::default()
    }

    /// One value at `{0}`.
    pub fn item(v: Value) -> Tree {
        Tree::list(vec![v])
    }

    /// One list at `{0}`.
    pub fn list(values: Vec<Value>) -> Tree {
        let mut t = Tree::new();
        t.branches.insert(Path::new(&[0]), values);
        t
    }

    pub fn is_empty(&self) -> bool {
        self.branches.is_empty()
    }

    /// How many branches.
    pub fn branch_count(&self) -> usize {
        self.branches.len()
    }

    /// How many values in all branches.
    pub fn item_count(&self) -> usize {
        self.branches.values().map(Vec::len).sum()
    }

    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.branches.keys()
    }

    pub fn branches(&self) -> impl Iterator<Item = (&Path, &Vec<Value>)> {
        self.branches.iter()
    }

    pub fn branch(&self, p: &Path) -> Option<&Vec<Value>> {
        self.branches.get(p)
    }

    /// The `k`-th branch in path order.
    pub fn nth(&self, k: usize) -> Option<(&Path, &Vec<Value>)> {
        self.branches.iter().nth(k)
    }

    /// Adds `values` at the end of the branch at `p` (made when absent).
    pub fn append(&mut self, p: Path, values: impl IntoIterator<Item = Value>) {
        self.branches.entry(p).or_default().extend(values);
    }

    /// Makes the branch at `p` exist, empty if new.
    pub fn touch(&mut self, p: Path) {
        self.branches.entry(p).or_default();
    }

    /// Every value, in path order.
    pub fn values(&self) -> impl Iterator<Item = &Value> {
        self.branches.values().flatten()
    }

    /// Every value of `other` added to this tree, branch by branch.
    pub fn merge(&mut self, other: &Tree) {
        for (p, v) in &other.branches {
            self.append(p.clone(), v.iter().cloned());
        }
    }

    /// Each value in a branch of its own: the value at index `i` of `{p}`
    /// goes to `{p;i}`. An empty branch stays, as `{p}`.
    pub fn graft(&self) -> Tree {
        let mut t = Tree::new();
        for (p, values) in &self.branches {
            if values.is_empty() {
                t.touch(p.clone());
            }
            for (i, v) in values.iter().enumerate() {
                t.append(p.with(i as u32), [v.clone()]);
            }
        }
        t
    }

    /// Every value in one branch `{0}`, in path order. An empty tree stays
    /// empty.
    pub fn flatten(&self) -> Tree {
        if self.is_empty() {
            return Tree::new();
        }
        Tree::list(self.values().cloned().collect())
    }

    /// Takes off the leading indices that every path shares, as long as
    /// each path keeps at least one index: `{0;0;1}` and `{0;0;2}` become
    /// `{1}` and `{2}`, and a single branch `{0;3}` becomes `{3}`.
    pub fn simplify(&self) -> Tree {
        let paths: Vec<&Path> = self.branches.keys().collect();
        let Some(first) = paths.first() else {
            return Tree::new();
        };
        let shortest = paths.iter().map(|p| p.0.len()).min().unwrap_or(0);
        let mut shared = 0;
        while shared + 1 < shortest && paths.iter().all(|p| p.0[shared] == first.0[shared]) {
            shared += 1;
        }
        let mut t = Tree::new();
        for (p, v) in &self.branches {
            t.append(Path(p.0[shared..].to_vec()), v.iter().cloned());
        }
        t
    }

    /// Each branch's values in the other order.
    pub fn reverse(&self) -> Tree {
        let mut t = self.clone();
        for v in t.branches.values_mut() {
            v.reverse();
        }
        t
    }

    /// Feeds the tree, bit for bit, into a cache key.
    pub fn hash(&self, h: &mut Fnv) {
        h.u64(self.branches.len() as u64);
        for (p, values) in &self.branches {
            h.u64(p.0.len() as u64);
            for i in &p.0 {
                h.u64(u64::from(*i));
            }
            h.u64(values.len() as u64);
            for v in values {
                v.hash(h);
            }
        }
    }
}

impl fmt::Display for Tree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (p, values) in &self.branches {
            let items: Vec<String> = values.iter().map(Value::to_string).collect();
            writeln!(f, "{p} [{}]", items.join(", "))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(v: f64) -> Value {
        Value::Number(v)
    }

    fn tree(branches: &[(&[u32], &[f64])]) -> Tree {
        let mut t = Tree::new();
        for (p, v) in branches {
            t.append(Path::new(p), v.iter().map(|x| n(*x)));
        }
        t
    }

    #[test]
    fn paths_read_write_and_sort_by_index() {
        let p = Path::parse("{0; 12;3}").unwrap();
        assert_eq!(p, Path::new(&[0, 12, 3]));
        assert_eq!(p.to_string(), "{0;12;3}");
        assert_eq!(Path::parse("2;1"), Some(Path::new(&[2, 1])));
        assert_eq!(Path::parse("{}"), None);
        assert_eq!(Path::parse("{a}"), None);
        let mut v = [
            Path::new(&[1]),
            Path::new(&[0, 2]),
            Path::new(&[0]),
            Path::new(&[0, 10]),
        ];
        v.sort();
        assert_eq!(
            v.iter().map(Path::to_string).collect::<Vec<_>>(),
            ["{0}", "{0;2}", "{0;10}", "{1}"]
        );
    }

    #[test]
    fn graft_flatten_simplify_reverse() {
        let t = tree(&[(&[0], &[1.0, 2.0]), (&[1], &[3.0])]);
        assert_eq!(
            t.graft(),
            tree(&[(&[0, 0], &[1.0]), (&[0, 1], &[2.0]), (&[1, 0], &[3.0])])
        );
        assert_eq!(t.graft().flatten(), tree(&[(&[0], &[1.0, 2.0, 3.0])]));
        assert_eq!(t.reverse(), tree(&[(&[0], &[2.0, 1.0]), (&[1], &[3.0])]));
        let deep = tree(&[(&[0, 0, 1], &[1.0]), (&[0, 0, 2], &[2.0])]);
        assert_eq!(deep.simplify(), tree(&[(&[1], &[1.0]), (&[2], &[2.0])]));
        assert_eq!(
            tree(&[(&[0, 3], &[1.0])]).simplify(),
            tree(&[(&[3], &[1.0])])
        );
        // Nothing shared: as it is.
        assert_eq!(t.simplify(), t);
        assert!(Tree::new().flatten().is_empty());
    }
}
