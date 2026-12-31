# A way out of a product

- **Code:** `crates/kangal-model/src/taking_apart/way/` (`tree.rs` the gap,
  `motion.rs` a step that is free, `smaller.rs` contact, `openings.rs` places in
  front of openings, `search.rs` the search, `shorter.rs` fewer steps,
  `mod.rs` what is asked and answered),
  `crates/kangal-cmd-assembly/src/commands/way_out.rs` (the parts of a step and
  what is beside them), the button Find a Way Out of Exploded View in Steps.
- **Tests:** `taking_apart/way/tests.rs`, `session_way_out_tests.rs`.

Find the Order ([taking-apart.md](taking-apart.md)) knows straight ways only.
Find a Way Out takes the parts of one step as one stiff body and looks for moves
and turns that bring it clear of the box of all the rest.

## What is kept

A step of an exploded view has a turn if it needs one: axis, a point of it, and
an angle. While the step is `g` done its parts are turned by `g` times the angle
about that axis and then moved by `g` times its way. The point is the middle of
the part where the step begins. The search moves the part by the same rule, so
what is played is what was proved.

## The gap

The triangles of the part and those of the rest are each in a tree of boxes. The
tree of the part is made once; its boxes are turned with it, and boxes further
apart than the nearest triangles so far are passed over.

## A step that is free

In a step with the way w, the turn a and the reach r of the part from its middle no
point of the part goes further than L = |w| + a r. Where the gap is d the step is
free for d / L to both sides. The step is looked at in its middle, then in the
middles of what is left, until nothing is left or the gap is under the least one.
A thin wall is therefore not jumped over, as it could be by looking at some places
only.

## Contact

Parts of a product touch: their gap is 0, and the triangles of a pin and its hole
cross. The part is therefore made smaller by the contact c on all sides, and has to
keep a gap of c / 10. By itself c is 0.1 mm, and at most a fiftieth of the thinnest
side of the part's box. The window says how much was let through. A part deeper than
that in another where the step begins is named, and nothing is searched.

## The search

1. Straight out along the axes of the product, the nearest way first.
2. Openings (below): places deep in the product that the part leaves straight
   from. Each is joined to places near it by a step that is free, by both at once,
   or by the turn first or last.
3. Else places by chance: along something or turned from a place the part already
   gets to; anywhere, mostly turned square to the axes; and between two places that
   are in the way of something, joined in the same way. It ends when the place at the start hangs together with one that leaves
   straight.
4. Of the way found steps are left out and cut short while they stay free.

The numbers of chance are the same in every run. The search ends after 30 s, with
Cancel, or after 640 000 places where there is no clock. "None was found" is no proof
that there is none, and the window says so.

## Openings

By chance a part is hardly ever put right in front of an opening it just passes. So
for each of the 24 turns in which it stands square to the axes, and each of the six
ways, the rest and the part are looked at along the way on a grid of 64 points on
the longer side: how far the rest reaches at a point, and where the part begins. The
largest difference over the points of the part says how far along it has to stand to
have nothing before it. The three deepest places of each view are taken, the middle
of an opening before its edge, moved a little if they are not free, and with places
on the way from there to outside. A bar in a closed box that goes through the
opening only turned is out with two steps this way. An opening askew to the axes is
left to chance.

## Sources

S. M. LaValle, Rapidly-Exploring Random Trees, 1998. J. J. Kuffner, S. M. LaValle,
RRT-Connect, 2000. L. E. Kavraki and others, Probabilistic Roadmaps, 1996. D. Hsu
and others, The Bridge Test for Sampling Narrow Passages, 2003.

## Not built

- The room of a hand or a tool that holds the part.
- Several parts that have to move at different times to let one out.
- A screw that turns out of its thread; a part that bends.
- A way for a part from outside to a place inside is the same way backwards: Put
  Together.
