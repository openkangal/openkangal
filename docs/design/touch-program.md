# Touch program

A short program with which a milling machine finds a hole, an edge or an outer corner with a
switching ball in its spindle. `make_touch_program` (`touch_program.rs`), the words in
`kangal-paths/src/touch.rs`. It needs nothing of the part: the person types where the thing is
in the program that comes after.

## One kind of control

Each control has other words for this. These are for one that reads RS274 as the open
interpreter does (NISTIR 6556): `G38.2` goes until the ball switches and stops with an error
when it does not, the place of the touch is in `#5061` and `#5062`, sums stand in square
brackets. `G10 L20` is a later word of the same family: the place where the ball stands gets
the numbers told. With it nothing has to be known of units and offsets of the control. The
file, the window and the help say for which control it is.

## A touch

Quickly until it switches, back, slowly again over twice that way; only the slow one counts.
Then back by the same way, so that every move after it begins in the free. The
second wall of a hole is looked for over twice the way told, for the ball comes from the first.

## What comes out

With the ball `d` across:

```
hole    x = (x1 + x2) / 2 on any chord along X; there y = (y1 + y2) / 2
        diameter = y1 - y2 + d, for the second pair goes through the middle
edge    e = x1 + d/2 when the ball goes forth, x1 - d/2 when it goes back
corner  an edge along X and one along Y, each touched `inside` from the corner
```

These are exact for a round hole and for edges along X and Y. A part that lies turned is not
noticed; a hole that is not round gives the middle of its two widths.

The tests run the written words on a small control of their own, with a ball in a hole of 40
and round a block.

## What is not built

- The height (Z): it hangs on how the control keeps the length of the ball and the tools.
- How far a part lies turned; pins and blocks from outside; more than four places of a circle.
- The place of a hole taken from the part; the way of the ball checked against it.
- Words for other controls.
