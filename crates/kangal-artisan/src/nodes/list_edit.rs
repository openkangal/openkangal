// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nodes that cut, join and rearrange lists (docs/design/artisan-core.md
//! §17): parts of a list, chunks, inserted, replaced and repeated items,
//! interleaved lists.

use super::{def, item, list, opt};
use crate::node::{Call, Group};
use crate::registry::Registry;
use crate::tree::{Path, Tree};
use crate::value::{Value, ValueType as T};

/// The most items one of these nodes makes in a run.
const MAX_ITEMS: usize = 1_000_000;

fn within_limit(n: usize) -> Result<usize, String> {
    if n > MAX_ITEMS {
        return Err(format!("{n} items are above the limit of {MAX_ITEMS}"));
    }
    Ok(n)
}

fn integers(c: &Call, port: usize) -> Result<Vec<i64>, String> {
    let read = |v: &Value| match crate::value::convert(v, T::Integer)? {
        Value::Integer(i) => Ok(i),
        _ => unreachable!("converted to an integer"),
    };
    c.list(port).iter().map(read).collect()
}

/// `index` in a list of `len`: from the end when negative, None outside.
fn place(index: i64, len: usize) -> Option<usize> {
    let len = len as i64;
    let i = if index < 0 { index + len } else { index };
    (0..len).contains(&i).then_some(i as usize)
}

fn sub_list(c: &mut Call) -> Result<(), String> {
    let l = c.list(0);
    let first = c.int(1)?.max(0) as usize;
    let count = c.int(2)?;
    let rest = l.into_iter().skip(first);
    let out = match usize::try_from(count) {
        Ok(n) => rest.take(n).collect(),
        // Below zero: to the end.
        Err(_) => rest.collect(),
    };
    c.set_list(0, out);
    Ok(())
}

fn split(c: &mut Call) -> Result<(), String> {
    let mut l = c.list(0);
    let at = c.int(1)?;
    let at = if at < 0 { at + l.len() as i64 } else { at };
    let tail = l.split_off(at.clamp(0, l.len() as i64) as usize);
    c.set_list(0, l);
    c.set_list(1, tail);
    Ok(())
}

fn partition(c: &mut Call) -> Result<(), String> {
    let l = c.list(0);
    let sizes = integers(c, 1)?;
    if sizes.is_empty() || sizes.iter().any(|s| *s < 1) {
        return Err("a chunk holds one item or more".into());
    }
    let mut out = Tree::new();
    let mut rest = l.into_iter().peekable();
    let mut k = 0usize;
    while rest.peek().is_some() {
        let size = sizes[k % sizes.len()] as usize;
        let chunk: Vec<Value> = rest.by_ref().take(size).collect();
        out.append(Path::new(&[k as u32]), chunk);
        k += 1;
    }
    c.set_tree(0, out);
    Ok(())
}

fn insert(c: &mut Call) -> Result<(), String> {
    let mut l = c.list(0);
    let items = c.list(1);
    let at = c.int(2)?;
    let at = if at < 0 { at + l.len() as i64 + 1 } else { at };
    let at = at.clamp(0, l.len() as i64) as usize;
    l.splice(at..at, items);
    c.set_list(0, l);
    Ok(())
}

fn replace(c: &mut Call) -> Result<(), String> {
    let mut l = c.list(0);
    let items = c.list(1);
    let at = integers(c, 2)?;
    if items.is_empty() {
        return Err("there is nothing to put in".into());
    }
    let len = l.len();
    for (k, i) in at.iter().enumerate() {
        match place(*i, len) {
            Some(p) => l[p] = items[k % items.len()].clone(),
            None => c.warn(format!("index {i} is outside the list of {len}")),
        }
    }
    c.set_list(0, l);
    Ok(())
}

fn cull_index(c: &mut Call) -> Result<(), String> {
    let l = c.list(0);
    let len = l.len();
    let mut gone = vec![false; len];
    for i in integers(c, 1)? {
        match place(i, len) {
            Some(p) => gone[p] = true,
            None => c.warn(format!("index {i} is outside the list of {len}")),
        }
    }
    let kept = l.into_iter().zip(gone).filter(|(_, g)| !g).map(|(v, _)| v);
    let kept = kept.collect();
    c.set_list(0, kept);
    Ok(())
}

fn cull_nth(c: &mut Call) -> Result<(), String> {
    let l = c.list(0);
    let n = c.int(1)?;
    if n < 2 {
        return Err(format!(
            "every {n}. item cannot be taken out: use 2 or more"
        ));
    }
    let n = n as usize;
    let (mut kept, mut taken) = (Vec::new(), Vec::new());
    for (i, v) in l.into_iter().enumerate() {
        if (i + 1) % n == 0 {
            taken.push(v);
        } else {
            kept.push(v);
        }
    }
    c.set_list(0, kept);
    c.set_list(1, taken);
    Ok(())
}

fn repeat(c: &mut Call) -> Result<(), String> {
    let l = c.list(0);
    let n = within_limit(c.int(1)?.max(0) as usize)?;
    let out = l.iter().cycle().take(n).cloned().collect();
    c.set_list(0, out);
    Ok(())
}

fn duplicate(c: &mut Call) -> Result<(), String> {
    let l = c.list(0);
    let n = c.int(1)?.max(0) as usize;
    within_limit(n.saturating_mul(l.len()))?;
    let out = if c.option_bool("in_order") {
        l.iter().cycle().take(n * l.len()).cloned().collect()
    } else {
        l.iter()
            .flat_map(|v| std::iter::repeat_n(v, n))
            .cloned()
            .collect()
    };
    c.set_list(0, out);
    Ok(())
}

fn weave(c: &mut Call) -> Result<(), String> {
    let pattern = integers(c, 0)?;
    let mut streams: Vec<_> = (1..=4).map(|i| c.list(i).into_iter()).collect();
    if pattern.is_empty() || pattern.iter().any(|i| !(0..4).contains(i)) {
        return Err("the pattern names the lists 0 to 3".into());
    }
    let mut out = Vec::new();
    // Round the pattern until a whole round gives nothing; an empty list
    // is passed over.
    loop {
        let before = out.len();
        out.extend(pattern.iter().filter_map(|i| streams[*i as usize].next()));
        if out.len() == before {
            break;
        }
    }
    c.set_list(0, out);
    Ok(())
}

pub(super) fn register(r: &mut Registry) {
    let g = Group::Lists;
    let any = |name| list(name, T::Any, "The list.");
    let whole = |name, v, summary| item(name, T::Integer, summary).default(Value::Integer(v));
    let out = |summary| vec![list("list", T::Any, summary)];
    let mut add = |id, title, summary, inputs, outputs, run| {
        r.add(def(id, title, g, summary, inputs, outputs, run));
    };
    add(
        "list.sub@1",
        "Sub list",
        "Gives a run of items of a list.",
        vec![
            any("list"),
            whole("first", 0, "The index of the first item."),
            whole("count", -1, "How many items; below zero: to the end."),
        ],
        out("The items."),
        sub_list,
    );
    add(
        "list.split@1",
        "Split list",
        "Cuts a list in two at an index.",
        vec![
            any("list"),
            whole(
                "index",
                1,
                "The first item of the second part; below zero from the end.",
            ),
        ],
        vec![
            list("a", T::Any, "The items before the index."),
            list("b", T::Any, "The items from the index on."),
        ],
        split,
    );
    add(
        "list.partition@1",
        "Partition list",
        "Cuts a list into chunks, each a branch of its own.",
        vec![
            any("list"),
            list(
                "sizes",
                T::Integer,
                "How many items a chunk holds; several sizes take turns.",
            )
            .default(Value::Integer(2)),
        ],
        vec![crate::nodes::tree(
            "chunks",
            T::Any,
            "The chunks, one branch each.",
        )],
        partition,
    );
    add(
        "list.insert@1",
        "Insert items",
        "Puts items into a list before an index.",
        vec![
            any("list"),
            list("items", T::Any, "What is put in."),
            whole(
                "index",
                0,
                "Where; below zero from the end, -1 after the last item.",
            ),
        ],
        out("The longer list."),
        insert,
    );
    add(
        "list.replace@1",
        "Replace items",
        "Puts other items at some indices of a list.",
        vec![
            any("list"),
            list("items", T::Any, "The new items, taking turns."),
            list(
                "indices",
                T::Integer,
                "The places; below zero from the end.",
            ),
        ],
        out("The changed list."),
        replace,
    );
    add(
        "list.cull_index@1",
        "Remove by index",
        "Takes the items at some indices out of a list.",
        vec![
            any("list"),
            list(
                "indices",
                T::Integer,
                "The places; below zero from the end.",
            ),
        ],
        out("The items left."),
        cull_index,
    );
    add(
        "list.cull_nth@1",
        "Remove every n-th",
        "Takes every n-th item out of a list.",
        vec![
            any("list"),
            whole("n", 2, "2: every second item, and so on."),
        ],
        vec![
            list("list", T::Any, "The items left."),
            list("removed", T::Any, "The items taken out."),
        ],
        cull_nth,
    );
    add(
        "list.repeat@1",
        "Repeat list",
        "Repeats a list until it has a length.",
        vec![any("list"), whole("length", 10, "How many items to give.")],
        out("The repeated list."),
        repeat,
    );
    add(
        "list.weave@1",
        "Weave lists",
        "Takes items from several lists in turns, as a pattern of list numbers says.",
        vec![
            list(
                "pattern",
                T::Integer,
                "The lists in the order they give an item: 0, 1 for one from each.",
            )
            .default(Value::Integer(0)),
            list("list0", T::Any, "List 0.").optional(),
            list("list1", T::Any, "List 1.").optional(),
            list("list2", T::Any, "List 2.").optional(),
            list("list3", T::Any, "List 3.").optional(),
        ],
        out("The woven list; a list that has run out is passed over."),
        weave,
    );
    let mut d = def(
        "list.duplicate@1",
        "Duplicate items",
        g,
        "Gives every item of a list several times.",
        vec![any("list"), whole("times", 2, "How often.")],
        out("The longer list."),
        duplicate,
    );
    d.options = vec![opt(
        "in_order",
        Value::Bool(false),
        "Repeat the whole list instead of each item in place.",
    )];
    r.add(d);
}

#[cfg(test)]
mod tests {
    use crate::nodes::testing::*;
    use crate::{Input, Output, Path, Value};

    fn ints(v: &[i64]) -> Input {
        Input::List(v.iter().map(|i| Value::Integer(*i)).collect())
    }

    fn i(v: i64) -> Input {
        Input::Item(Value::Integer(v))
    }

    fn list(r: &Ran, o: usize) -> Vec<i64> {
        let read = |v| match v {
            Value::Integer(i) => i,
            v => panic!("{v:?}"),
        };
        r.list(o).into_iter().map(read).collect()
    }

    #[test]
    fn lists_are_cut_and_joined() {
        let l = || ints(&[0, 1, 2, 3, 4]);
        assert_eq!(list(&run("list.sub@1", vec![l(), i(1), i(2)]), 0), [1, 2]);
        assert_eq!(list(&run("list.sub@1", vec![l(), i(3), i(-1)]), 0), [3, 4]);
        let s = run("list.split@1", vec![l(), i(-2)]);
        assert_eq!((list(&s, 0), list(&s, 1)), (vec![0, 1, 2], vec![3, 4]));
        let p = run("list.partition@1", vec![l(), ints(&[1, 3])]);
        let Output::Tree(t) = &p.outputs[0] else {
            panic!("a tree")
        };
        let sizes: Vec<usize> = t.branches().map(|(_, b)| b.len()).collect();
        assert_eq!(sizes, [1, 3, 1]);
        assert_eq!(t.branch(&Path::new(&[2])), Some(&vec![Value::Integer(4)]));
        let r = run("list.insert@1", vec![l(), ints(&[9]), i(-1)]);
        assert_eq!(list(&r, 0), [0, 1, 2, 3, 4, 9]);
    }

    #[test]
    fn items_are_replaced_removed_and_repeated() {
        let l = || ints(&[0, 1, 2, 3, 4]);
        let r = run(
            "list.replace@1",
            vec![l(), ints(&[8, 9]), ints(&[0, -1, 7])],
        );
        assert_eq!(list(&r, 0), [8, 1, 2, 3, 9]);
        assert_eq!(r.warnings.len(), 1, "index 7 is outside");
        assert_eq!(
            list(&run("list.cull_index@1", vec![l(), ints(&[0, -1])]), 0),
            [1, 2, 3]
        );
        let r = run("list.cull_nth@1", vec![l(), i(2)]);
        assert_eq!((list(&r, 0), list(&r, 1)), (vec![0, 2, 4], vec![1, 3]));
        assert_eq!(
            list(&run("list.repeat@1", vec![ints(&[1, 2]), i(5)]), 0),
            [1, 2, 1, 2, 1]
        );
        assert_eq!(
            list(&run("list.duplicate@1", vec![ints(&[1, 2]), i(2)]), 0),
            [1, 1, 2, 2]
        );
        assert!(run_with("list.repeat@1", vec![l(), i(5_000_000)], &[]).is_err());
    }

    #[test]
    fn lists_are_woven_by_a_pattern() {
        let none = || ints(&[]);
        let r = run(
            "list.weave@1",
            vec![
                ints(&[0, 0, 1]),
                ints(&[1, 2, 3, 4]),
                ints(&[7, 8, 9]),
                none(),
                none(),
            ],
        );
        assert_eq!(list(&r, 0), [1, 2, 7, 3, 4, 8, 9]);
    }
}
