# Wrap and develop

Kernel: `crates/kangal-kernel/src/develop/`; feature: `kangal-model/src/develop.rs`;
dialog: `kangal-cmd-surface/src/commands/gsd_surface/develop.rs`.

A label drawn flat goes round a bottle, a cam groove round a drum; the outline of
a cut-out in a tube is wanted flat, to be cut from sheet. On a surface that bends
in one direction only, nothing stretches: lengths, angles and areas stay.

## Interface

```rust
Rolled::new(surface, point, direction) -> Result<Rolled, DevelopError>
wrap(pieces, plane, &rolled)    -> Result<Vec<Piece>, DevelopError>
develop(pieces, &rolled, plane) -> Result<Vec<Piece>, DevelopError>
```

`Rolled` is the surface laid against a flat sheet: the sheet's origin at `point`,
its `x` along `direction`, its normal along the surface's. `wrap` takes curves of
a plane onto the surface, `develop` curves of the surface into the plane; they
undo each other. The pieces come back in their order, so a closed outline stays
closed.

| Surface | Flat picture |
|---|---|
| Plane | itself |
| Cylinder | `(r u, v)` |
| Cone | the fan round its tip: angle `u sin a`, distance from the tip |
| Extruded profile | `(length along the profile, v)` |
| Free-form or swept, bent one way | by its rulings, see below |
| Free-form, flat | the coordinates in its plane |

Angles are counted on along a curve and from piece to piece, so an outline may
go round more than once and cross the seam. Lines along the rulings and rows of
a cylinder or cone come back as lines and circles, the rest as splines within a
tenth of the linear tolerance, fitted between the places where the profile or the
curve has a knot (`gsd_ops::fit_between`).

## Free-form and swept surfaces (`develop/ruled.rs`)

A surface that bends one way only is made of straight lines, its rulings.

1. **Does it?** The product `K` of the principal curvatures is read on a grid
   laid out by the pieces of the surface. A disc of radius `r` would change its
   rim by the share `K r²/6`; with half the smaller width for `r` that may be a
   ten-thousandth at the most, else the surface is refused with that share.
2. **Rulings.** From a well bent place inside, steps square to the ruling lead to
   the next one, each time from the middle of the ruling within the surface, so
   that all of it is reached, corners too. A place without bend has no ruling of
   its own: where an S turns over it is filled in from both sides; a flat stretch
   longer than 3 % of the size is refused (`FlatPart`).
3. **The picture.** One smooth curve across all rulings is laid flat. Its steps
   along and across the ruling and the turn of the ruling, all measured in the
   surface, are added up; a place lies on its ruling as far from the curve as on
   the surface. A surface closed in a parameter is gone round once, and a turn is
   a movement of the flat picture; the curve is read on for six rulings past
   either end of the turn, so that it goes round without a kink. The curve runs
   square to the rulings (`develop/crossing.rs`). On the tangents of a helix that
   would lead into the helix, where the surface ends: when its steps shrink below
   a quarter of those between the middles of the rulings, it crosses them all at
   one slant instead, from the middle of the first to that of the last.
4. **Held against the surface.** Every place of the grid must lie on its ruling
   within `1e-5` of the size, and short ways must be as long flat as on the
   surface, to a ten-thousandth. Else more rulings are followed (128 to 1024 over
   the size), and at last it is refused (`Unread`, or `Stretches` with the share).

A surface that bends both ways, but too little for the first question, has no rulings to follow
either. Along straight lines its lengths would change at the rim by `K r²/2`: when that is more than
a ten-thousandth this share is told.

The curves come out on the surface itself; the flat side is as exact as the
picture. They cannot leave the surface: it ends where its parameters end. A
surface that meets itself without being closed in a parameter has a seam no curve
crosses.

## Refused, by name

- surfaces that bend in two directions (`NotDevelopable`, `Stretches` with how
  much), and those with a flat part beside a bent one (`FlatPart`);
- a point off the surface or on a cone's tip, a direction square to the surface;
- a curve off its plane or surface by more than the tolerance, with the distance;
- a curve past the end of an open profile, or through the tip of a cone.

## The command

Develop, with two types: Wrap onto the surface, Unroll into a plane. Curve and
Surface are needed, the rest finds itself:

| Box | Empty, wrapping | Empty, unrolling |
|---|---|---|
| Plane | the plane of the sketch, else the one the curve lies in | the tangent plane at the point |
| Point | the place nearest to the plane's origin | where the curve starts |
| Direction | the plane's first axis | the same with a plane, else across the rulings |

An origin on the axis of a tube is as near to it all round; then the place the
plane's normal points at is taken. An axis square to the surface says nothing of
the turn, so across the rulings is taken for it. Mirrored turns the first axis
round. The curve is laid on the whole surface and may leave the face; a split of
the face by the result makes the label or the groove's floor.
