# Things that float

The Floating study puts the parts of an analysis into still water: how deep and how level they
lie, the arm that turns them back when they heel, what loose liquid takes from it, and how the
hull bends. `crates/kangal-float` has the sums, form `FLOATING` says what is asked, and
`forms/floating` in `kangal-cmd-analysis` makes a craft of the bodies.

## What is a hull

Every body is a part of the hull unless a **Body Aboard** says otherwise:

| It is | It weighs | It keeps water out |
|---|---|---|
| hull (not marked) | by its material | yes, with the hollows it shuts in |
| cargo | by its material | no |
| room of a tank | by its filling | no |
| empty room | nothing | yes |

A hull drawn as a thin open shell drives away only the water of its walls and would sink. The
study then says so and asks for a body that fills it up to the deck, as empty room.

The skins are triangles with 180 chords round a circle. A round hull loses 2 parts in 10 000 of
its volume by that; the density of the water is raised by the same part, so the draught is that
of the exact solid. The hollows of a solid are skins of their own that look inwards
(`Skin::outside` takes them away for the water, their weight stays out).

## At rest

`Skin::below` cuts each triangle at the water. Volume and middle are summed by tetrahedra from a
point in the plane, so the lid adds nothing; the pieces of the waterline give area, middle and
second moments of the cut. The depth for a way up follows from the volume by Newton's rule kept
between two bounds (`Skin::level`).

The craft rests where the middle of weight `G` stands over that of the water `B`. With the
second moments `I` of the cut and the volume `V`

    S = I / V + (B - G).n 1        two by two, along two directions in the water

says how it holds against a lean; its two values are the metacentric heights. A round leans by
`S⁻¹` times how far `G` is off, at most 0.2 rad. Where a value of `S` is below 0 the craft tips:
`Craft::settles` then goes down in the stored energy `(G - B).n`, from a small push, to the
place it comes to rest at. Both are told.

## The arm over the heel

At each heel about the line along the craft the depth, and the trim if it is free, are found
anew; the arm is `(B - G)` along the level direction. The angle at which it is gone and that at
which a place to keep dry goes under are halved to 1e-9 rad. Both sides are computed; when they
are alike one is shown.

The liquid of a tank is cut with the same way up at its own volume, so its middle moves as it
does. For the metacentric height each tank takes `density I / weight` of its surface. How full
it is worst is tried from 2 to 98 %.

## Bending in still water

At 201 cuts across the craft `bending` sums mass and first moment of all that weighs on one side,
less those of the water. A body cut by the water and by the station needs no lids when the
tetrahedra start at a point in both planes. Shear and moment end at 0, which the tests check.

## By formula

`kangal-handcalc/src/waves.rs`, offered beside every study: length and speed of a wave, the
periods of a sea by its height and strongest period, push and moment on a slender pile (drag and
inertia) and on a wide one (on frames of round bars: Sea Waves, [frame-case.md](frame-case.md)), and a heavy line that lies partly on the ground.

## Checked against

`crates/kangal-float/src/tests.rs`: a box of 100 by 20 by 10 m (closed forms, and arms summed
apart from this code), a tank in it, a square log that floats on its edge, a load beside the
middle, a barge loaded on its middle half, lengths of waves, three spectra, a pile, a line.

## Left out

* Waves, wind and drift on something that floats: the motions of large bodies need added water
  and damping by panels, and a trial with a known answer first (a floating half ball).
* A period of roll: without the added water it would mislead.
* Judging by rules for craft: the study gives the numbers they ask for and no approval.
* Bodies that overlap count twice. Water that has come in is not followed.
* A sea over time, and several lines that hold a craft.

## Sources

* J. M. J. Journée, W. W. Massie: Offshore Hydromechanics, TU Delft (floating stability).
* J. R. Morison et al.: The force exerted by surface waves on piles, Petroleum Transactions 189
  (1950) 149. Whole pile and usual numbers after S. A. Kinnas, course notes, University of Texas.
* R. C. MacCamy, R. A. Fuchs: Wave forces on piles, Beach Erosion Board TM 69 (1954).
* K. Hasselmann et al.: Measurements of wind-wave growth (JONSWAP), 1973.
