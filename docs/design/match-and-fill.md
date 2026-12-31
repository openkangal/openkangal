# Matching and filling of the best skins

What Match Surface, Blend, Fill, Rebuild and Control Points do beyond a plain
joint: all sides solved at once, any edge or face as a target, both surfaces
half the way, a blend with the rate of the bend, a fill of least bend, rows put
into an edited net.

## 1. All sides in one system

`kangal-geom/src/bspline/match_sides.rs`. The unknown is the change of the
control points. Every place a side has to meet gives linear wishes: its place,
`S_u = a Tn + b T_v` for the tangent plane,
`S_uu = a² Tnn + 2ab Tn_v + b² T_vv + e Tn + f T_v` for the bend. `a`, `b`, `e`
and `f` change the parameters and not the joint, so they are taken from the
surface as it is; at a corner of two matched sides from the other side's curve,
with slopes that make both sides ask for the same twist as nearly as can be.
Among all changes that fulfil the wishes the one with the least second
differences is taken.

- Wishes that cannot be had together are met as nearly as can be, places first,
  the others with less weight near the corner. What is left is read off the
  finished surface and told with its side and place; it is no failure.
- Where something is left the net is made finer, up to twice. A target of the
  surface's own kind is met exactly: its knots are put in.
- Depth: only so many rows from a side move, the last ones little. Tension
  scales `a` (and `e`, `f` by its square).
- Up to the bend. The rate of the bend stays with the match of one side
  (`match_surface.rs`), and so does every definition that asks for nothing new:
  files keep their shapes.

## 2. What a side can meet

`kangal-geom/src/bspline/rims.rs`. A side of a surface or a stretch of it
(`BoundaryRim`); a curve anywhere on a face (`FaceRim`): the way across it in the
tangent plane and the bend along that way from the second derivatives of the
face. A face that is picked itself is met where the side falls on it by the
shortest way.

Half the way (`half_way`): at every place the middle of both, the mean normal
and the mean bend across; then each surface is matched to that by itself. Which
one is named first makes no difference.

## 3. The used part of a trimmed face

`kangal-kernel/src/used_part.rs`. The outline is cut at its four sharpest corners,
the four stretches are blended in the parameters (a Boolean sum) and the face is
fitted over the map. A map that folds is refused: such an outline has not four
sides. Match Surface does it by itself for a trimmed face and says how near it
came; Rebuild on wish.

## 4. The blend

`kangal-kernel/src/gsd_ops/blend_form.rs`. A cross curve that leaves its support
with `P' = v D`, `P'' = v² k N + g D`, `P''' = v³ (k' N − k² D) + 3 v g k N` has the
bend `k` and the rate `k'` of the support for every `v` and `g`. `v` is the tension,
`g` the bulge (0 as before). With the rate the curves have degree 7. `k'` is read
from the section of the support over three places.

An end that goes on along the border of its support turns `D` by the angle of
that border; the turn dies out over 0.3 of the side. More than 70 degrees is
refused.

## 5. The fill of least bend

`kangal-kernel/src/gsd_surface/{plate,fill_energy}.rs`. A height over the plane of
the boundary, on one B-spline sheet over a square a little larger. Least is the
integral of the squared second derivatives, with curvature continuity that of
the third ones (it follows a ball closer), taken inside the boundary; outside it
counts 1e-7 of that, only to have one answer. Places, slopes and bends along the
boundary are wishes; a free side has none. The spans are doubled until the
boundary is met within 0.0002 mm. The sheet is cut out along the boundary, so
any number of sides, free sides and openings are the same thing.

A height is no good on steep supports: more than 60 degrees over the plane is
refused, and the usual fill does those.

## 6. Rows put into an edited net

`kangal-model/src/freeform_stages.rs`. The edits so far are kept with the counts of
the net they were made on and with what made the next net: a raise of the degree
and new knots, both exact. New edits go onto the finer net. When the element's
own net changes, nothing is guessed: the feature is stale, as before.

## 7. Left out

- The rate of the bend at more than one side at once, or half the way.
- A fill of least bend over a steep rim.
- Corners of an outline picked by hand; an outline whose map folds is not
  smoothed out.
- Edits on earlier nets are no parameters.
