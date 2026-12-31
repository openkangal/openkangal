# Find Sizes

Tools > Find Sizes searches up to four sizes of a part within limits: for the
least mass or the least surface, or for a wished volume. It is for questions
the part answers alone. Where a stress or a temperature decides, Parameter
Study and the design graph are the place.

Code: `crates/kangal-cmd-general/src/commands/knowledge/sizes/`: the dialog
(`mod.rs`), the search (`seeking.rs`), the designs (`trying.rs`).

## A design

Every design is made on a copy of the part in a session of its own, so
sketches are solved and features updated exactly as if the sizes had been
typed. The open part changes only when the found sizes are used: one undo step.

A design is refused when a value is not allowed, a feature cannot be made, or
a check of the part does not hold. The checks are thus the limits a user can
write in words of the part (`Wall > 2 mm`); no second place for them exists.

## The search

- Downhill without slopes, `kangal_calibrate::search::lowest` (Nelder and Mead,
  Computer Journal 7, 1965), again and again from the best place, the first
  steps a fifth as long after each round that found nothing better. It ends
  when they are shorter than the step the sizes are found to.
- A place outside the limits is drawn back to them, so that a size can end
  exactly at its limit, which is where the least mass of most parts lies.
- With several sizes, eight places for each of them are tried round the best
  one after every round, always others (after Audet and Dennis, SIAM J. Optim.
  17, 2006). Without this the search folds up at a check, which says only yes
  or no.
- Sizes are rounded to 0.001 mm or degree. Places that fall together are one
  design and made once.
- At most 600 designs; the dialog says when they were used up.

## A wished volume

The last size of the list is solved for the volume in every design (chord,
then between two designs that bracket it), to a ten millionth; the others are
searched. A price on missing the volume would leave it off by a little.

At a wished volume the mass of one material is the same whatever the sizes
are. The dialog then says that all designs are alike.

## Checked by hand

- Closed can, V = pi r² h, A = 2 pi r (r + h): dA/dr = 0 gives h = 2 r, as high
  as it is wide; 1 litre: 108.385 mm.
- a b >= 400 with the least a + b: both 20.

## Not there

- Counts and choices; more than four sizes.
- A volume at least, or at most, a value: today a check can say it only
  through a parameter with a formula.
- The volume inside a hollow body.
- Several starts. The search finds the nearest valley from the part as it is.
