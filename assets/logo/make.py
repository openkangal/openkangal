#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Makes the forms of the OpenKangal logo (a dev-only tool).

    python assets/logo/make.py

Needs Python 3 with Pillow. Reads the artwork beside this file
(openkangal-dog.png, source/wordmark*.png) and writes:
  openkangal-lockup.png, openkangal-lockup-dark.png   dog and name
  png/openkangal-icon-<N>.png   N = 16, 32, 48, 64, 128, 256, 512
  openkangal.ico                16..256, PNG-compressed entries
  openkangal.res                Windows resource (icon group)

The icon shows the head alone: the whole dog cannot be made out at 16 px.
"""
import os
import struct

from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
SIZES = [16, 32, 48, 64, 128, 256, 512]
ICO_SIZES = [16, 32, 48, 64, 128, 256]
SS = 4  # supersampling factor
TILE = "#3D73AE"  # the blue of the wordmark, calmer
# Squares of openkangal-dog.png that hold the head: tight for small icons, with
# room around the ears for large ones. Both run into the neck at the lower edge.
HEAD_SMALL = (0, -14, 372, 358)
HEAD_LARGE = (-14, -34, 386, 366)


def art(*name):
    return Image.open(os.path.join(HERE, *name)).convert("RGBA")


def icon(dog, size):
    big = size * SS
    tile = Image.new("RGBA", (big, big), TILE)
    head = dog.crop(HEAD_SMALL if size <= 48 else HEAD_LARGE)
    tile.alpha_composite(head.resize((big, big), Image.LANCZOS))
    mask = Image.new("L", (big, big), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, big - 1, big - 1], radius=big * 0.22, fill=255)
    tile.putalpha(mask)
    return tile.resize((size, size), Image.LANCZOS)


def lockup(dog, word):
    """The dog above the name, as on the original."""
    width = 900
    word = word.resize((width, round(word.height * width / word.width)), Image.LANCZOS)
    height = 620
    dog = dog.resize((round(dog.width * height / dog.height), height), Image.LANCZOS)
    out = Image.new("RGBA", (width, height + 50 + word.height), (0, 0, 0, 0))
    out.alpha_composite(dog, ((width - dog.width) // 2, 0))
    out.alpha_composite(word, (0, height + 50))
    return out


def ico(blobs):
    """An .ico of PNG-compressed entries (Windows Vista and later)."""
    head = struct.pack("<HHH", 0, 1, len(blobs))
    offset = 6 + 16 * len(blobs)
    entries = b""
    for size, data in blobs:
        entries += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    return head + entries + b"".join(data for _, data in blobs)


def pad(b):
    return b + b"\0" * (-len(b) % 4)


def res_entry(kind, name, data):
    """One resource of a Win32 .res file (language neutral)."""
    ids = struct.pack("<HHHH", 0xFFFF, kind, 0xFFFF, name)
    header = ids + struct.pack("<IHHII", 0, 0x1030, 0, 0, 0)
    return struct.pack("<II", len(data), 8 + len(header)) + header + pad(data)


def res(blobs):
    """A .res file: the empty marker entry, the icons, the icon group."""
    out = struct.pack("<II", 0, 32) + struct.pack("<HHHH", 0xFFFF, 0, 0xFFFF, 0)
    out += struct.pack("<IHHII", 0, 0, 0, 0, 0)
    group = struct.pack("<HHH", 0, 1, len(blobs))
    for i, (size, data) in enumerate(blobs, start=1):
        out += res_entry(3, i, data)  # RT_ICON
        group += struct.pack("<BBBBHHIH", size % 256, size % 256, 0, 0, 1, 32, len(data), i)
    return out + res_entry(14, 1, group)  # RT_GROUP_ICON


def main():
    os.makedirs(os.path.join(HERE, "png"), exist_ok=True)
    dog = art("openkangal-dog.png")
    for word, name in (("wordmark.png", "lockup"), ("wordmark-dark.png", "lockup-dark")):
        path = os.path.join(HERE, f"openkangal-{name}.png")
        lockup(dog, art("source", word)).save(path, optimize=True)
    data = {}
    for size in SIZES:
        path = os.path.join(HERE, "png", f"openkangal-icon-{size}.png")
        icon(dog, size).save(path, optimize=True)
        with open(path, "rb") as f:
            data[size] = f.read()
    blobs = [(s, data[s]) for s in ICO_SIZES]
    with open(os.path.join(HERE, "openkangal.ico"), "wb") as f:
        f.write(ico(blobs))
    with open(os.path.join(HERE, "openkangal.res"), "wb") as f:
        f.write(res(blobs))
    print("wrote", len(SIZES), "icons, two lockups, openkangal.ico, openkangal.res")


if __name__ == "__main__":
    main()
