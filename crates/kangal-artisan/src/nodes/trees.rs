// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tree nodes: they take the whole tree and run once.

use super::{def, item, list, tree};
use crate::node::{Call, Group};
use crate::registry::Registry;
use crate::tree::{Path, Tree};
use crate::value::{Value, ValueType as T};

/// How many branch outputs Explode tree has.
pub const EXPLODE_OUTPUTS: usize = 4;

fn explode(c: &mut Call) -> Result<(), String> {
    let t = c.tree(0);
    if t.branch_count() > EXPLODE_OUTPUTS {
        c.warn(format!(
            "the tree has {} branches; only the first {EXPLODE_OUTPUTS} are given",
            t.branch_count()
        ));
    }
    let lists: Vec<Vec<Value>> = t
        .branches()
        .take(EXPLODE_OUTPUTS)
        .map(|(_, v)| v.clone())
        .collect();
    for (o, v) in lists.into_iter().enumerate() {
        c.set_tree(o, Tree::list(v));
    }
    Ok(())
}

fn branch(c: &mut Call) -> Result<(), String> {
    let t = c.tree(0);
    let text = c.text(1)?;
    let Some(p) = Path::parse(&text) else {
        return Err(format!("'{text}' is not a path such as {{0;1}}"));
    };
    match t.branch(&p) {
        Some(v) => c.set_tree(0, Tree::list(v.clone())),
        None => c.warn(format!("the tree has no branch {p}")),
    }
    Ok(())
}

pub(super) fn register(r: &mut Registry) {
    let g = Group::Trees;
    let the_tree = || tree("tree", T::Any, "The tree.");
    let ops: [(&str, &str, &str, crate::node::RunFn); 3] = [
        (
            "tree.graft@1",
            "Graft tree",
            "Puts each item in a branch of its own: item i of {p} goes to {p;i}.",
            |c| {
                let t = c.tree(0).graft();
                c.set_tree(0, t);
                Ok(())
            },
        ),
        (
            "tree.flatten@1",
            "Flatten tree",
            "Puts every item in one branch {0}, in path order.",
            |c| {
                let t = c.tree(0).flatten();
                c.set_tree(0, t);
                Ok(())
            },
        ),
        (
            "tree.simplify@1",
            "Simplify tree",
            "Takes off the leading path indices that every branch shares.",
            |c| {
                let t = c.tree(0).simplify();
                c.set_tree(0, t);
                Ok(())
            },
        ),
    ];
    for (id, title, summary, run) in ops {
        r.add(def(
            id,
            title,
            g,
            summary,
            vec![the_tree()],
            vec![tree("tree", T::Any, "The new tree.")],
            run,
        ));
    }
    r.add(def(
        "tree.explode@1",
        "Explode tree",
        g,
        "Gives the first four branches of a tree, each on an output of its own.",
        vec![the_tree()],
        ["b0", "b1", "b2", "b3"]
            .into_iter()
            .map(|n| list(n, T::Any, "A branch, in path order."))
            .collect(),
        explode,
    ));
    r.add(def(
        "tree.branch@1",
        "Tree branch",
        g,
        "Gives the branch of a tree at a path such as {0;1}.",
        vec![
            the_tree(),
            item("path", T::Text, "The path.").default(Value::Text("{0}".into())),
        ],
        vec![list("branch", T::Any, "The branch's items.")],
        branch,
    ));
    r.add(def(
        VIEWER,
        "Value viewer",
        Group::Output,
        "Shows the data on a wire, branch by branch: numbers, points, text and a summary of each curve, surface or body. It passes the data on unchanged.",
        vec![tree("data", T::Any, "The data to show.")],
        vec![tree("data", T::Any, "The same data.")],
        |c| {
            let t = c.tree(0);
            c.set_tree(0, t);
            Ok(())
        },
    ));
}

/// The value viewer: the canvas lists its data inside the node.
pub const VIEWER: &str = "view.values@1";

#[cfg(test)]
mod tests {
    use crate::node::Output;
    use crate::nodes::testing::*;
    use crate::tree::{Path, Tree};
    use crate::value::Value;
    use crate::Input;

    fn t() -> Tree {
        let mut t = Tree::new();
        t.append(Path::new(&[0]), [Value::Number(1.0), Value::Number(2.0)]);
        t.append(Path::new(&[1]), [Value::Number(3.0)]);
        t
    }

    fn tree_out(o: &Output) -> Tree {
        match o {
            Output::Tree(t) => t.clone(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn tree_nodes() {
        let g = run("tree.graft@1", vec![Input::Tree(t())]);
        assert_eq!(tree_out(&g.outputs[0]), t().graft());
        let f = run("tree.flatten@1", vec![Input::Tree(t())]);
        assert_eq!(tree_out(&f.outputs[0]).item_count(), 3);
        let s = run("tree.simplify@1", vec![Input::Tree(t().graft())]);
        assert_eq!(tree_out(&s.outputs[0]), t().graft());
        let e = run("tree.explode@1", vec![Input::Tree(t())]);
        assert_eq!(
            tree_out(&e.outputs[1]),
            Tree::list(vec![Value::Number(3.0)])
        );
        assert!(matches!(e.outputs[2], Output::None));
        let b = run(
            "tree.branch@1",
            vec![Input::Tree(t()), Input::Item(Value::Text("{1}".into()))],
        );
        assert_eq!(
            tree_out(&b.outputs[0]),
            Tree::list(vec![Value::Number(3.0)])
        );
        let none = run(
            "tree.branch@1",
            vec![Input::Tree(t()), Input::Item(Value::Text("{7}".into()))],
        );
        assert!(none.none(0) && !none.warnings.is_empty());
        // The viewer passes its tree on as it is.
        let v = run(super::VIEWER, vec![Input::Tree(t())]);
        assert_eq!(tree_out(&v.outputs[0]), t());
        assert!(run_with(
            "tree.branch@1",
            vec![Input::Tree(t()), Input::Item(Value::Text("x".into()))],
            &[]
        )
        .is_err());
    }
}
