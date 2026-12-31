# SPDX-License-Identifier: AGPL-3.0-or-later
"""A plate with ribs: a small example of a generator for OpenKangal.

One line of JSON comes in, lines of JSON go out (docs/guide/generators.md).
The plate lies on the xy plane; its ribs run along x.
"""

import array
import json
import os
import struct
import sys
import threading


def say(message):
    print(json.dumps(message), flush=True)


def stop_when_told():
    """A second line, or the end of the input, means: stop."""
    sys.stdin.readline()
    os._exit(1)


def ribs_of(v):
    """The ribs as (y from, y to), without those that meet a body to keep free."""
    count, width = int(v["ribs"]), v["width"]
    thick = min(v["thickness"], width / (2 * count + 1))
    out = []
    for i in range(count):
        middle = -width / 2 + (i + 1) * width / (count + 1)
        rib = (middle - thick / 2, middle + thick / 2)
        lo = (-v["length"] / 2, rib[0], v["thickness"])
        hi = (v["length"] / 2, rib[1], v["thickness"] + v["height"])
        if not any(meets(lo, hi, body["box"]) for body in v["free"]):
            out.append(rib)
    return out


def meets(lo, hi, box):
    return all(lo[i] < box[1][i] and hi[i] > box[0][i] for i in range(3))


def steps(v, ribs):
    """Commands: a sketch and a pad for the plate and for each rib."""
    x = v["length"] / 2
    parts = [(-v["width"] / 2, v["width"] / 2, v["thickness"])]
    parts += [(a, b, v["thickness"] + v["height"]) for a, b in ribs]
    text = ""
    for a, b, height in parts:
        text += f"""run("sketch");
click(feature("xy plane"));
run("rectangle");
point({-x}, {a});
point({x}, {b});
run("exit_sketch");
run("pad");
set("f_length", {height});
ok();
"""
    return text


def triangles(v, ribs):
    """A closed mesh: every edge is shared by two triangles."""
    x, half, low = v["length"] / 2, v["width"] / 2, v["thickness"]
    high = low + v["height"]
    ys = sorted({-half, half} | {y for rib in ribs for y in rib})
    quads = []
    for a, b in zip(ys, ys[1:]):
        rib = any(r[0] <= (a + b) / 2 <= r[1] for r in ribs)
        top = high if rib else low
        quads.append([(-x, a, 0), (-x, b, 0), (x, b, 0), (x, a, 0)])
        quads.append([(-x, a, top), (x, a, top), (x, b, top), (-x, b, top)])
        for z0, z1 in [(0, low)] + ([(low, high)] if rib else []):
            quads.append([(x, a, z0), (x, b, z0), (x, b, z1), (x, a, z1)])
            quads.append([(-x, b, z0), (-x, a, z0), (-x, a, z1), (-x, b, z1)])
        if rib:
            quads.append([(-x, a, low), (x, a, low), (x, a, high), (-x, a, high)])
            quads.append([(x, b, low), (-x, b, low), (-x, b, high), (x, b, high)])
    quads.append([(-x, -half, 0), (x, -half, 0), (x, -half, low), (-x, -half, low)])
    quads.append([(x, half, 0), (-x, half, 0), (-x, half, low), (x, half, low)])
    return [t for q in quads for t in ((q[0], q[1], q[2]), (q[0], q[2], q[3]))]


def mesh(v, ribs, path):
    tris = triangles(v, ribs)
    with open(path, "wb") as f:
        f.write(bytes(80) + struct.pack("<I", len(tris)))
        for t in tris:
            f.write(struct.pack("<12fH", 0, 0, 0, *(c for p in t for c in p), 0))


def boxes(v, ribs):
    """Middle and half size of every box."""
    low, high = v["thickness"], v["thickness"] + v["height"]
    x = v["length"] / 2
    out = [((0, 0, low / 2), (x, v["width"] / 2, low / 2))]
    for a, b in ribs:
        out.append(((0, (a + b) / 2, high / 2), (x, (b - a) / 2, high / 2)))
    return out


def distance(p, box):
    q = [abs(p[i] - box[0][i]) - box[1][i] for i in range(3)]
    outside = sum(max(c, 0) ** 2 for c in q) ** 0.5
    return outside + min(max(q), 0)


def voxels(v, ribs, path):
    size = (v["length"], v["width"], v["thickness"] + v["height"])
    cell = max(size) / 60
    origin = [-size[0] / 2 - 3 * cell, -size[1] / 2 - 3 * cell, -3 * cell]
    dims = [int(s / cell) + 8 for s in size]
    all_boxes = boxes(v, ribs)
    values = array.array("f")
    for k in range(dims[2]):
        say({"progress": k / dims[2], "says": "voxels"})
        for j in range(dims[1]):
            for i in range(dims[0]):
                p = [origin[n] + cell * (i, j, k)[n] for n in range(3)]
                values.append(min(distance(p, b) for b in all_boxes))
    if sys.byteorder == "big":
        values.byteswap()
    with open(path, "wb") as f:
        values.tofile(f)
    return {"cell": cell, "origin": origin, "dims": dims}


def expression(v, ribs):
    nodes, last = [], None
    for middle, half in boxes(v, ribs):
        nodes.append({"op": "box@1", "half": half})
        nodes.append({"op": "translate@1", "a": len(nodes) - 1, "by": middle})
        if last is not None:
            nodes.append({"op": "union@1", "a": last, "b": len(nodes) - 1})
        last = len(nodes) - 1
    return {"format": "kangal-implicit", "version": 1, "root": last, "nodes": nodes}


def main():
    message = json.loads(sys.stdin.readline())
    if message["openkangal_generator"] != 1:
        return say({"failed": "this generator speaks version 1 of the interface"})
    threading.Thread(target=stop_when_told, daemon=True).start()
    v, folder = message["values"], message["folder"]
    ribs = ribs_of(v)
    say({"progress": 0.1, "says": f"{len(ribs)} ribs"})
    left_out = int(v["ribs"]) - len(ribs)
    done = {"says": f"{len(ribs)} ribs, {left_out} left out"}
    form, name = v["form"], "Ribbed Plate"
    if form == "steps":
        done["script"] = steps(v, ribs)
    elif form == "mesh":
        mesh(v, ribs, os.path.join(folder, "plate.stl"))
        done["results"] = [{"kind": "mesh", "name": name, "file": "plate.stl"}]
    elif form == "voxels":
        grid = voxels(v, ribs, os.path.join(folder, "plate.f32"))
        done["results"] = [{"kind": "voxels", "name": name, "file": "plate.f32", **grid}]
    else:
        done["results"] = [{"kind": "expression", "name": name, "expression": expression(v, ribs)}]
    say({"done": done})


main()
