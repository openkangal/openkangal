// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which bearing takes which result, when results that go to one restraint or
//! load each are led into a study (docs/design/design-loop.md, "Results that
//! travel").

use crate::analysis::{Feed, Input, ItemId, Study, COURSE};

/// A place that takes a result, and the study it takes it from in the
/// analysis; none: its values are its own.
type Place = (ItemId, Option<ItemId>);

/// For each result led in, copies of the studies `led`, the places it goes to
/// (its number in `led`, the place). One goes where its study goes already.
/// The others go to the places left, in their order; the only one left goes to
/// all of them. A place that gets none stays as it is.
fn spread(places: &[Place], led: &[ItemId]) -> Result<Vec<(usize, ItemId)>, String> {
    let mut out = Vec::new();
    let mut left = Vec::new();
    for (id, from) in places {
        match led.iter().position(|l| Some(*l) == *from) {
            Some(own) => out.push((own, *id)),
            None => left.push(*id),
        }
    }
    let homeless = (0..led.len()).filter(|i| out.iter().all(|(own, _)| own != i));
    let homeless: Vec<usize> = homeless.collect();
    if homeless.len() > left.len() {
        return Err(format!(
            "{} results are led in for {} bearings or loads that take one",
            led.len(),
            places.len()
        ));
    }
    match homeless.as_slice() {
        [only] => out.extend(left.into_iter().map(|id| (*only, id))),
        several => out.extend(several.iter().copied().zip(left)),
    }
    Ok(out)
}

/// The loads and tables of `out` that follow a course of a study in `led`
/// follow that of its copy. Which line goes where the study says itself.
fn follow(
    out: &mut Study,
    led: &[(ItemId, ItemId)],
    now: impl Fn(Input, ItemId) -> Input,
) -> Result<(), String> {
    for (of, copy) in led {
        let mut met = false;
        let own = out.inputs.iter_mut();
        for i in own.filter(|i| i.course.is_some() && i.from == *of) {
            *i = now(i.clone(), *copy);
            met = true;
        }
        if !met {
            return Err(format!(
                "{}: choose in the dialogs of its loads what each of them follows",
                out.name
            ));
        }
    }
    Ok(())
}

/// Lets the bearings or loads of `out` that take `feed` have the results `led`,
/// each its own ([`spread`]): the study of the analysis and the copy of it that
/// was computed. `now` makes an input one from this copy.
pub(super) fn place(
    out: &mut Study,
    feed: &Feed,
    led: &[(ItemId, ItemId)],
    now: impl Fn(Input, ItemId) -> Input,
) -> Result<(), String> {
    if feed.what == COURSE {
        return follow(out, led, now);
    }
    let given = out.inputs.iter().filter(|i| i.what == feed.what);
    let given = given.filter_map(|i| Some((i.to?, Some(i.from))));
    let mut places: Vec<_> = given.collect();
    let open = out.open_takers(feed.what).into_iter();
    places.extend(open.map(|id| (id, None)));
    let of: Vec<ItemId> = led.iter().map(|l| l.0).collect();
    let spread = spread(&places, &of).map_err(|why| format!("{}: {why}", out.name))?;
    for (number, to) in spread {
        let from = led[number].1;
        let own = out.inputs.iter().position(|i| i.to == Some(to));
        let own = own.map(|i| out.inputs.remove(i));
        let own = own.unwrap_or_else(|| Input {
            to: Some(to),
            ..feed.input(from)
        });
        out.inputs.push(now(own, from));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Analysis;

    fn ids<const N: usize>() -> [ItemId; N] {
        let mut a = Analysis::new();
        [(); N].map(|()| a.new_id())
    }

    #[test]
    fn a_result_goes_where_its_study_goes_already() {
        let [front, back, ball, film] = ids();
        let places = [(front, Some(ball)), (back, Some(film))];
        // Whatever the order of the wires.
        assert_eq!(
            spread(&places, &[film, ball]),
            Ok(vec![(1, front), (0, back)])
        );
        // The other one stays with what the analysis gives it.
        let places = [(front, Some(ball)), (back, None)];
        assert_eq!(spread(&places, &[ball]), Ok(vec![(0, front)]));
    }

    #[test]
    fn the_others_go_to_the_places_left() {
        let [front, back, ball, film, third] = ids();
        let free = [(front, None), (back, None)];
        assert_eq!(spread(&free, &[ball]), Ok(vec![(0, front), (0, back)]));
        assert_eq!(
            spread(&free, &[ball, film]),
            Ok(vec![(0, front), (1, back)])
        );
        let why = spread(&free, &[ball, film, third]).unwrap_err();
        assert!(
            why.contains("3 results") && why.contains("2 bearings"),
            "{why}"
        );
        assert!(spread(&[], &[ball]).is_err());
    }
}
