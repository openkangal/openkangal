// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nodes that rebuild trees (docs/design/artisan-core.md §17): merging,
//! swapping rows and columns, trimming and rewriting paths, and copying
//! the branches of another tree.

use super::{def, item, list, opt, tree};
use crate::node::{Call, Group};
use crate::path_rule::Rule;
use crate::registry::Registry;
use crate::tree::{Path, Tree};
use crate::value::{Value, ValueType as T};

/// The names of the streams a merge takes.
const STREAMS: [&str; 6] = ["a", "b", "c", "d", "e", "f"];

fn merge(c: &mut Call) -> Result<(), String> {
    let mut out = Tree::new();
    for i in 0..STREAMS.len() {
        out.merge(&c.tree(i));
    }
    c.set_tree(0, out);
    Ok(())
}

fn entwine(c: &mut Call) -> Result<(), String> {
    let mut out = Tree::new();
    let filled = (0..STREAMS.len())
        .rev()
        .find(|i| !c.tree(*i).is_empty())
        .map_or(0, |i| i + 1);
    for i in 0..filled {
        let head = Path::new(&[i as u32]);
        let t = c.tree(i);
        if c.option_bool("flatten") {
            out.touch(head.clone());
            out.append(head, t.values().cloned());
            continue;
        }
        for (p, values) in t.branches() {
            let path = p.0.iter().fold(head.clone(), |at, k| at.with(*k));
            out.append(path, values.iter().cloned());
        }
    }
    c.set_tree(0, out);
    Ok(())
}

fn flip(c: &mut Call) -> Result<(), String> {
    let t = c.tree(0);
    let mut out = Tree::new();
    let uneven = {
        let mut lengths = t.branches().map(|(_, b)| b.len());
        let first = lengths.next();
        lengths.any(|n| Some(n) != first)
    };
    for (_, values) in t.branches() {
        for (k, v) in values.iter().enumerate() {
            out.append(Path::new(&[k as u32]), [v.clone()]);
        }
    }
    if uneven {
        c.warn("the branches have different lengths: the new ones have gaps closed up");
    }
    c.set_tree(0, out);
    Ok(())
}

fn trim(c: &mut Call) -> Result<(), String> {
    let t = c.tree(0);
    let depth = c.int(1)?.max(0) as usize;
    let mut out = Tree::new();
    for (p, values) in t.branches() {
        let keep = p.0.len().saturating_sub(depth).max(1).min(p.0.len());
        out.append(Path::new(&p.0[..keep]), values.iter().cloned());
    }
    c.set_tree(0, out);
    Ok(())
}

fn prune(c: &mut Call) -> Result<(), String> {
    let t = c.tree(0);
    let least = c.int(1)?.max(0) as usize;
    let mut out = Tree::new();
    for (p, values) in t.branches().filter(|(_, v)| v.len() >= least) {
        out.append(p.clone(), values.iter().cloned());
    }
    c.set_tree(0, out);
    Ok(())
}

fn unflatten(c: &mut Call) -> Result<(), String> {
    let t = c.tree(0);
    let guide = c.tree(1);
    let mut values = t.values().cloned();
    let mut out = Tree::new();
    for (p, b) in guide.branches() {
        out.touch(p.clone());
        out.append(p.clone(), values.by_ref().take(b.len()).collect::<Vec<_>>());
    }
    let (have, want) = (t.item_count(), guide.item_count());
    if have != want {
        c.warn(format!("{have} items for the {want} places of the guide"));
    }
    c.set_tree(0, out);
    Ok(())
}

fn statistics(c: &mut Call) -> Result<(), String> {
    let t = c.tree(0);
    let paths = t.paths().map(|p| Value::Text(p.to_string())).collect();
    let lengths = t.branches().map(|(_, b)| Value::Integer(b.len() as i64));
    let lengths = lengths.collect();
    c.set_tree(0, Tree::list(paths));
    c.set_tree(1, Tree::list(lengths));
    c.set_tree(2, Tree::item(Value::Integer(t.branch_count() as i64)));
    Ok(())
}

fn map_paths(c: &mut Call) -> Result<(), String> {
    let rule = Rule::parse(&c.option_text("from"), &c.option_text("to"))?;
    let (out, missed) = rule.apply(&c.tree(0))?;
    if missed > 0 {
        c.warn(format!(
            "Items left out: {missed}. Their path does not have the form of the rule"
        ));
    }
    c.set_tree(0, out);
    Ok(())
}

pub(super) fn register(r: &mut Registry) {
    let g = Group::Trees;
    let the_tree = || tree("tree", T::Any, "The tree.");
    let new_tree = || vec![tree("tree", T::Any, "The new tree.")];
    let streams = || {
        STREAMS
            .iter()
            .map(|n| tree(n, T::Any, "A stream of data.").optional())
            .collect::<Vec<_>>()
    };
    let whole = |name, v, summary| item(name, T::Integer, summary).default(Value::Integer(v));
    r.add(def(
        "tree.merge@1",
        "Merge",
        g,
        "Puts several streams into one: branches with the same path are joined, in the order of the inputs.",
        streams(),
        new_tree(),
        merge,
    ));
    let mut d = def(
        "tree.entwine@1",
        "Entwine",
        g,
        "Puts each stream into branches of its own: the first under {0}, the second under {1}, and so on.",
        streams(),
        new_tree(),
        entwine,
    );
    d.options = vec![opt(
        "flatten",
        Value::Bool(true),
        "Make one branch of each stream; off: keep its branches below its number.",
    )];
    r.add(d);
    r.add(def(
        "tree.flip@1",
        "Swap rows and columns",
        g,
        "Item i of every branch goes into branch {i}: the rows of a table become its columns.",
        vec![the_tree()],
        new_tree(),
        flip,
    ));
    r.add(def(
        "tree.trim@1",
        "Trim tree",
        g,
        "Takes the last indices off every path and joins the branches that then have the same one.",
        vec![the_tree(), whole("depth", 1, "How many indices.")],
        new_tree(),
        trim,
    ));
    r.add(def(
        "tree.prune@1",
        "Prune tree",
        g,
        "Takes out the branches with few items.",
        vec![
            the_tree(),
            whole("least", 1, "The fewest items a branch may have."),
        ],
        new_tree(),
        prune,
    ));
    r.add(def(
        "tree.unflatten@1",
        "Unflatten tree",
        g,
        "Lays the items of a list out in the branches of another tree.",
        vec![
            the_tree(),
            tree("guide", T::Any, "The tree whose branches are copied."),
        ],
        new_tree(),
        unflatten,
    ));
    r.add(def(
        "tree.statistics@1",
        "Tree statistics",
        g,
        "Lists the paths of a tree and how many items each branch has.",
        vec![the_tree()],
        vec![
            list("paths", T::Text, "The paths."),
            list("lengths", T::Integer, "The number of items of each branch."),
            item("count", T::Integer, "The number of branches."),
        ],
        statistics,
    ));
    let mut d = def(
        "tree.map@1",
        "Path mapper",
        g,
        "Moves every item to a path worked out from its old one by a rule: {a;b}(i) to {b;a}(i) swaps two levels.",
        vec![the_tree()],
        new_tree(),
        map_paths,
    );
    d.options = vec![
        opt(
            "from",
            Value::Text("{a}(i)".into()),
            "The form of the old paths: a name for each index in braces, then a name for the item's index in brackets.",
        ),
        opt(
            "to",
            Value::Text("{a}(i)".into()),
            "The new path, and in brackets what the items are ordered by. Each place takes the names, whole numbers and + - * / %.",
        ),
    ];
    r.add(d);
}

#[cfg(test)]
mod tests {
    use crate::nodes::testing::*;
    use crate::{Input, Output, Path, Tree, Value};

    fn tree(branches: &[(&[u32], &[i64])]) -> Tree {
        let mut t = Tree::new();
        for (p, v) in branches {
            t.append(Path::new(p), v.iter().map(|i| Value::Integer(*i)));
        }
        t
    }

    fn given(r: &Ran) -> &Tree {
        match &r.outputs[0] {
            Output::Tree(t) => t,
            o => panic!("{o:?}"),
        }
    }

    fn i(v: i64) -> Input {
        Input::Item(Value::Integer(v))
    }

    #[test]
    fn rows_become_columns_and_back() {
        let t = tree(&[(&[0], &[1, 2, 3]), (&[1], &[4, 5, 6])]);
        let once = run("tree.flip@1", vec![Input::Tree(t.clone())]);
        let want = tree(&[(&[0], &[1, 4]), (&[1], &[2, 5]), (&[2], &[3, 6])]);
        assert_eq!(given(&once), &want);
        let back = run("tree.flip@1", vec![Input::Tree(want)]);
        assert_eq!(given(&back), &t);
    }

    #[test]
    fn streams_are_merged_and_entwined() {
        let none = || Input::Tree(Tree::new());
        let streams = || {
            let a = Input::Tree(tree(&[(&[0], &[1]), (&[1], &[2])]));
            let b = Input::Tree(tree(&[(&[0], &[3])]));
            vec![a, none(), b, none(), none(), none()]
        };
        let r = run("tree.merge@1", streams());
        assert_eq!(given(&r), &tree(&[(&[0], &[1, 3]), (&[1], &[2])]));
        let r = run("tree.entwine@1", streams());
        assert_eq!(
            given(&r),
            &tree(&[(&[0], &[1, 2]), (&[1], &[]), (&[2], &[3])])
        );
        let r = run_with(
            "tree.entwine@1",
            streams(),
            &[("flatten", Value::Bool(false))],
        );
        let want = tree(&[(&[0, 0], &[1]), (&[0, 1], &[2]), (&[2, 0], &[3])]);
        assert_eq!(given(&r.unwrap()), &want);
    }

    #[test]
    fn paths_are_trimmed_pruned_copied_and_mapped() {
        let t = || {
            Input::Tree(tree(&[
                (&[0, 0], &[1, 2]),
                (&[0, 1], &[3]),
                (&[1, 0], &[4]),
            ]))
        };
        let r = run("tree.trim@1", vec![t(), i(1)]);
        assert_eq!(given(&r), &tree(&[(&[0], &[1, 2, 3]), (&[1], &[4])]));
        let r = run("tree.prune@1", vec![t(), i(2)]);
        assert_eq!(given(&r), &tree(&[(&[0, 0], &[1, 2])]));
        let flat = Input::Tree(tree(&[(&[0], &[9, 8, 7, 6])]));
        let r = run("tree.unflatten@1", vec![flat, t()]);
        let want = tree(&[(&[0, 0], &[9, 8]), (&[0, 1], &[7]), (&[1, 0], &[6])]);
        assert_eq!(given(&r), &want);
        let rule = [
            ("from", Value::Text("{a;b}(i)".into())),
            ("to", Value::Text("{b;a}(i)".into())),
        ];
        let r = run_with("tree.map@1", vec![t()], &rule).unwrap();
        let want = tree(&[(&[0, 0], &[1, 2]), (&[0, 1], &[4]), (&[1, 0], &[3])]);
        assert_eq!(given(&r), &want);
    }
}
