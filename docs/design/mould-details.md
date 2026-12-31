# Details of a mould: water, pins, runners

What a mould needs besides its cavity and core: ways for the cooling water, pins that push the
part off, and runners that fill several cavities alike. Two commands: **Mould Holes** changes the
part, **Mould Numbers** only computes.

## Mould Holes

One feature, `MouldHoles` (`crates/kangal-model/src/mould_holes/`), of three kinds.

| Kind | Made from | Does |
|---|---|---|
| `Water` | sketches, lines, edges, all straight | takes a round hole along each line out of the body |
| `Pins` | points, sketches of points, a direction | takes a hole through the whole body at each point |
| `PinBodies` | another Mould Holes of kind `Pins` | adds the pins; a new one begins a body of its own |

- **Where a drill comes from.** The end chosen is carried on along the line to the last crossing
  with the skin of the body, and past it. An end that meets another line runs on by a quarter of
  the diameter: a flat end exactly on the axis of the other hole would only touch its wall.
- **Walls.** The least distance of the middle line from the exact faces, less the radius
  (`room.rs`). A distance changes no faster than the way along the line, so stretches that cannot
  hold a smaller one are thrown away and the others halved, to 0.001 mm. Faces the hole goes
  through are left out. Walls of holes (faces made by Hole or Mould Holes) count against the least
  wall between holes, all other faces against the least wall to the part; beside pins the first
  counts for all. Line to line: the nearest places of two segments (`kangal_mould::tool::between`).
- **Too thin is a warning**, never an error: `warn_mh_close` names the holes and the faces, the
  window marks the places. A hole that goes through the part's skin more often than in and out is
  told as `warn_mh_breaks`. A line that ends inside a hollow cannot be told from one that ends
  outside: then nothing is said.
- **Circuits.** Lines that come nearer than 0.01 mm meet. The groups are counted, and the meetings
  beyond those that hold a group together: ways round, where water takes the short one.
- **Heads of the pins.** A pin is the round rod cut by the body *as it was before the holes*, so its
  head is a piece of the face it pushes, whatever that face is. Behind the body follow the length
  that stands out and the foot. A head that leans needs a flat side on the foot against turning:
  `warn_mh_turns` until it has one. The flat side stands across the way the face falls.
- **Presets**, ours and not confirmed by a shop: diameter 8, wall 1.5 D to the part, D/2 between
  holes. They follow the diameter until one of them is typed.

## Mould Numbers

`crates/kangal-mould/src/tool/`; lengths in mm, stress in MPa, heat in W/mm2.

**A row of cooling holes**, diameter D, pitch w, middle z below a flat wall that takes up q evenly,
conductivity k:

    wall - wall of hole = 2 q z/k - q w/(2 pi k) ln( (2 pi D/w) sinh(2 pi z/w) ) - q pi D^2/(8 k w)
    hottest - coldest   = q w/(pi k) ln coth(pi z/w) + q pi D^2/(2 k w sinh(2 pi z/w))
    wall of hole - water = q w/(pi D h)

Line sources and their images; the last terms make the wall of the hole one temperature. Held
against a field computed by differences: within 0.8 % for z >= 1.5 D and w >= 3 D. Outside of that
it refuses. It knows no corners: at an inner corner of a core heat comes from two sides.

**A thin sleeve on its core**, wall s, radius r, length L, shrinkage e, draft g, friction m:

    p = E e s/r      divided by 1 - nu when it is held along the core too
    F = p 2 pi r L (m cos g - sin g)           below 0: it falls off by itself

Under n pins F/(n A); a pin may carry a third of pi^2 E I/l^2. Walls up to r/5. Shrinkage,
stiffness and friction at the moment the mould opens are typed: no usual values are proposed,
because none could be confirmed.

**Branches of a runner**, melt with stress = K rate^n in round pipes:

    dp = 2 K L/R ( (3 n + 1)/n Q/(pi R^3) )^n

The last branch is chosen; the pressure is added up along the main back to each branch, and the
radius that takes this pressure follows. Cooling in the runner is not in it: a filling study
checks the result.

## Known answers

- D 10, w 30, z 20, q 0.05, k 0.035: 26.388 K and 0.6407 K; z 15: 19.257 and 1.8275; D 8, w 40,
  z 16: 26.246 and 3.5387.
- Two holes of 10 crossing 18 apart leave 8; a pin of 6 beside a hole of 10, axes 12 apart, 4.
- E 1500, e 0.006, s 2, r 20, L 40, m 0.3: 0.9 MPa, 1357.168 N, with 1 degree of draft 1278.008 N,
  free from 16.699 degrees. Four pins of 5: 16.272 MPa. A pin of 5 x 200 bends aside at 1589.7 N.
- Main R 4, branches 20 long every 50, 5000 mm3/s each, the last R 2: n = 1, K = 0.0002: R 1.8167
  and 1.9287; n = 0.35, K = 0.01: 1.3120 and 1.5884.

## Not in it

- The best places of pins and cooling: no known answer to hold a proposal against.
- Channels along the form, thin plates and tubes in blind holes, plugs and threads for couplings
  (Hole and Thread/Tap make them), grooves for seals.
- Electrodes and inserts with play, plates and sets of bought parts, slides and lifters.
