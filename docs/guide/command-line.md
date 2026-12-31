# Compute a file from a command line

`openkangal-run` opens an analysis, computes it and prints the values. It needs no window, so a script, a spreadsheet macro or
a scheduled task can start it.

```
openkangal-run bracket.kanalysis
```

It computes only what is not up to date. Your files stay as they are unless you add `--save`.

## Change an input

Give a parameter of the part or product another value:

```
openkangal-run bracket.kanalysis --set "Wall=2.5" --set "Bore=0.5in" --table values.csv
```

A number without a unit is in mm or degrees. Use the names from the parameter table of the part. If several documents have the
same name, write the document first: `--set "Bracket/Wall=2.5"`.

## Options

| Option | What it does |
|---|---|
| `--study NAME` | Computes only this study and those it needs. Repeat it for several |
| `--set NAME=VALUE` | Changes an input. Repeat it for several |
| `--table FILE` | Writes the values as a CSV table |
| `--report FILE` | Writes the report as an HTML page |
| `--save` | Saves the analysis with its results, and the parts you changed |
| `--json` | Prints the answer as JSON, with every digit |
| `--at-once N` | How many studies are computed at the same time; 2 if you leave it out |
| `--threads N`, `--memory GB` | What all of them may use together |
| `--quiet` | Prints nothing on the way |

## Run a packed model

A file ending in `.fmu` holds a model another program gave out by the open exchange standard, version 2.0 or 3.0. First look at it:

```
openkangal-run ball.fmu
```

This prints who made it, its variables and the hash of the file. Nothing of it runs yet, so the program ends with code 1. A packed model is
foreign code: once it runs it may do everything you may, such as read and delete your files. If you trust whoever made it, allow this
very file by its hash:

```
openkangal-run ball.fmu --allow 3f6c... --until 3 --step 0.01 --set "e=0.8" --table ball.csv
```

`--set` takes numbers in the units of the model. Leave out `--until` and `--step` to use the model's own. It runs in a process of its own; if
it crashes, or does not answer for a minute, only that process ends.

## Did it work?

The program ends with a code your script can read:

| Code | Meaning |
|---|---|
| 0 | Everything was computed |
| 1 | A packed model was only looked at or failed, or a study failed or still needs something. The answer says which one and why; the others are there |
| 2 | The options are wrong |
| 3 | The file could not be opened, or an input could not be changed |
| 4 | A file could not be written |

## Example: try three wall thicknesses

```
for wall in 2 3 4; do
  openkangal-run bracket.kanalysis --quiet --set "Wall=$wall" --table "wall-$wall.csv" || echo "$wall mm did not work"
done
```

To let the program look for the best value itself, use **Parameter Study** or a [design graph](design-graph.md).
