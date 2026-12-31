# Small helps in part and view

Things that spare a detour. Each stands where its subject is already, changes
nothing until it is used and is off or out of sight before.

## Points from measures

The point command makes three kinds of points a measure used to show only:
`PointDef::Middle` (the centre of area of a face, or with `whole` the centre of
mass of its body) and `PointDef::Nearest` (the point of one element nearest to
another). They are features at their place in the tree and read the body as it
is there. Two parallel segments give the middle of the stretch they share; two
elements that lie level with each other have no nearest point and are refused,
because the answer would jump. The picked face stands for its body, so the
point follows it by name (`kangal-model/src/reference/measured.rs`).

## Starting values

Options > Part holds what the windows of the pad, pocket, fillet, chamfer,
shell, thickness and draft begin with. They are ordinary rows of the options
([options.md](options.md)): the program's value, over it the administrator's,
who may lock it, over it the user's. A feature already made never changes.

## Remarks

`DocState.remarks`: a text for a feature, typed in its Properties. It is kept
beside the features like the graphic properties, so it is no input of any
result and makes nothing old. The tree marks it with a dot, tells it under the
mouse and finds its words; Copy and Paste take it along.

## Time per feature

`FeatureTimes` lists the times of the last update, the slowest first, with
their share of the whole. A feature whose result was kept shows the time of
its last run (`UpdateCache::remember_times`). The last row is what no feature
stands for; features that ran side by side may take more than the whole, which
the row then says.

## The net

`dependence_net::Net` lays out what reads what: layers by the longest way from
something that reads nothing, helper points where a line passes a layer, the
order in a layer by the mean of the neighbours (eight rounds, the best kept),
places moved to the mean at least one apart. A line another way makes needless
is left out unless asked for. Above 300 features only two steps around the
chosen one are shown.

## Copy a value

A right click on a measured value copies it as it is shown, with every digit
(millimetres and degrees, a point for the decimals), or all values of the
window as rows of name, value and unit (`session/copied_values.rs`).

## Named views that bring back one thing

`NamedView.brings` lets a view bring back only its section, only the camera, or
only the places of the components: cuts kept by their names are named views of
the first kind.

## Looks of an instance

Component State sets a colour and a clearness for one instance in its product
(`Component.color`, `opacity`). The outermost instance with a colour wins over
the part's own; the clearnesses multiply. A named view that keeps the places
keeps these looks as well (`Arrangement.looks`); one kept before there were any
leaves them alone.

## Pictures of any size

`gpu/big_picture.rs` draws the last frame of the view once more into tiles of
at most 2048 pixels, puts them together and stores a PNG of up to 16000 pixels
a side. The tile from `x0` to `x1` of a width `W` is the usual projection times
`W / (x1 - x0)`, shifted by `(1 - (x0 + x1) / W) W / (x1 - x0)`. The target is
clear from the start, so a clear ground needs no second drawing. Lines and
points keep their share of the height. Texts and symbols the program writes
over the view are not part of the frame; a browser cannot wait for the device
and has the picture of the window only.

## Not made

A working axis system for typed coordinates, pictures and patterns laid on
faces, a list window for the boxes of every command, measuring the solid
inside a sketch, the axis of largest inertia as a line, a device with six
motions.
