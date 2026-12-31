# SPDX-License-Identifier: AGPL-3.0-or-later
"""The map of abilities for `tools/guide.py`: which aim, and so which chapter, a
command belongs to, and the pages for assistants that read files: docs/guide/skill
and docs/llms.txt. The aims stand in crates/kangal-mcp/src/map/aims.json, which the
program reads too; `map/mod.rs` has the same rule of what fits best.
"""
import json
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parent.parent
GUIDE = ROOT / "docs" / "guide"
SKILL = GUIDE / "skill"
SOURCE = "https://github.com/openkangal/openkangal/blob/main/docs"
WRITTEN = "<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->"
AIMS = json.loads((ROOT / "crates/kangal-mcp/src/map/aims.json").read_text(encoding="utf-8"))["aims"]


def fit(pattern, command, section):
    """How well a pattern fits: an id before a beginning, a long one before a
    short one, and both before a group of the ribbon."""
    if pattern.startswith("group:"):
        return (1, len(pattern) - 6) if section.startswith(pattern[6:]) else None
    if pattern.endswith("*"):
        return (2, len(pattern) - 1) if command.startswith(pattern[:-1]) else None
    return (3, 0) if pattern == command else None


def aim_of(section, command):
    """The aim whose best pattern fits best; None when none or two do."""
    found = [(max(fits), a["key"]) for a in AIMS
             if (fits := [f for p in a["commands"] if (f := fit(p, command, section))])]
    best = [key for how, key in found if how == max(found)[0]]
    return next(a for a in AIMS if a["key"] == best[0]) if len(best) == 1 else None


def chapters():
    return list(dict.fromkeys(a["chapter"] for a in AIMS))


def slug(title):
    return "-".join(w.lower() for w in re.split(r"[\W_]+", title) if w)


def recipes():
    """Title and text of the recipes of agents.md by their key."""
    text = (GUIDE / "agents.md").read_text(encoding="utf-8")
    out = {}
    for part in re.split(r"^### ", text, flags=re.M)[1:]:
        head, body = re.split(r"^## ", part, flags=re.M)[0].split("\n", 1)
        if "```jsonl" in body:
            title = re.sub(r"^\d+\. ", "", head).strip()
            out[slug(title)] = (title, body.strip())
    return out


def page(aim, rows, cooked, faults):
    """The page of one aim: how to begin, its commands, limits and recipes."""
    out = [WRITTEN, "", f"# {aim['title']}", "", aim["line"][0].upper() + aim["line"][1:] + ".", "",
           f"**Begin.** {aim['begin']}"]
    if aim["sets"]:
        out += ["", f"**Tools.** `tool_sets {{\"on\": \"{','.join(aim['sets'])}\"}}` lists those that are not in the first set."]
    out += ["", "**Limits.**", ""] + [f"- {limit}" for limit in aim["limits"]]
    out += ["", "## Commands", "",
            "Each runs with `run_command`; `abilities {\"at\": command}` tells the keys of its dialog."]
    sections = {}
    for section, command, _, summary in rows:
        sections.setdefault(section, []).append((command, summary))
    for section, items in sections.items():
        out += ["", f"**{section}**", ""]
        out += [f"- `{command}`: {re.split(r'[.](?= [A-Z]|$)', summary)[0]}" for command, summary in items]
    for key in aim["recipes"]:
        if key not in cooked:
            faults.append(f"aims.json: {aim['key']} names the recipe '{key}', which agents.md has not")
            continue
        title, body = cooked[key]
        out += ["", f"## Recipe: {title}", "", body.replace("](", "](../")]
    names = {a["key"]: a["title"] for a in AIMS}
    faults += [f"aims.json: {aim['key']} names the aim '{n}', which is none" for n in aim["next"] if n not in names]
    after = ", ".join(f"[{names[n]}]({n}.md)" for n in aim["next"] if n in names)
    out += ["", "## Then", "", f"{after}. More: [the chapter of the guide](../{aim['chapter']}.md).", ""]
    return "\n".join(out)


START = """---
name: openkangal
description: Design and compute with OpenKangal, a CAD and analysis program, over the Model Context Protocol. Use it to draw parts, sheet metal, surfaces and assemblies, to make drawings, to compute strength, vibration, flow, heat, sound or fields, to find the best size, and to check how something can be made.
---

{written}

# OpenKangal

OpenKangal designs and computes. You drive it over the Model Context Protocol as a person drives the
window: the same commands, dialogs, checks and errors. Units are mm, degrees, N and MPa.

## Connect

See [Start it](../agents.md#start-it) for each system. When the program is not there, say so; do not
make up a result.

## Work

1. Find your aim below and read its page, or ask the program: `abilities {{"aim": "your words"}}`. The map in
   the program is made for the version you talk to, and tells what is possible with the open document.
2. Begin from the recipe of the page when it has one.
3. `run_command` starts a command, clicks fill its selection boxes, `set_field` its values, `ok` ends it. Read each
   reply: `changes`, `why_not`, `failed`, `volumes`.
4. Find faces and edges with `find_subs`. Never guess an index.
5. Look at `render_shaded` after each larger step, and save after each part that works.
6. Hold each result against a second look, and tell the person what you assumed, what failed, and how far it can be
   trusted: [trust a result, report a fault](../trust.md).

Leave to the person: turning on plugins, agreeing to macros that came with a part, releasing versions,
sending reports, discarding unsaved work.

## Aims

| Aim | What can be done |
|---|---|
{rows}

When something does not work: [the table of reasons](../agents.md#when-it-does-not-work).
"""

LLMS = """# OpenKangal

> An open-source CAD and analysis program in Rust, for Windows, macOS and Linux. People use its window; assistants and
> scripts use the same commands over the Model Context Protocol (`openkangal --mcp`, or the window's own port).

An assistant that is connected asks the tool `abilities` for the map of what can be done. The pages below say the same
for one that is not yet.

## For assistants

- [Start page]({source}/guide/skill/SKILL.md): how to work, and every aim
- [Guide for agents]({source}/guide/agents.md): connect, choose faces, files, pictures, recipes that run as written
{aims}

## Guide

{chapters}

## Optional

- [Tool reference]({source}/TOOLS.md): every command with its values and limits
- [Agent interface]({source}/design/mcp.md): protocol, security, limits
"""


def pages(rows, faults):
    """Every file for assistants: path and text."""
    cooked = recipes()
    mine = {a["key"]: [] for a in AIMS}
    for row in rows:
        aim = aim_of(row[0], row[1])
        if aim:
            mine[aim["key"]].append(row)
    out = {SKILL / f"{a['key']}.md": page(a, mine[a["key"]], cooked, faults) for a in AIMS}
    lines = "\n".join(f"| [{a['title']}]({a['key']}.md) | {a['line'][0].upper()}{a['line'][1:]} |" for a in AIMS)
    out[SKILL / "SKILL.md"] = START.format(written=WRITTEN, rows=lines)
    aims = "\n".join(f"- [{a['title']}]({SOURCE}/guide/skill/{a['key']}.md): {a['line']}" for a in AIMS)
    titles = {name: (GUIDE / f"{name}.md").read_text(encoding="utf-8").splitlines()[0].lstrip("# ")
              for name in ["start", *chapters()]}
    chapter = "\n".join(f"- [{title}]({SOURCE}/guide/{name}.md)" for name, title in titles.items())
    out[ROOT / "docs" / "llms.txt"] = LLMS.format(source=SOURCE, aims=aims, chapters=chapter)
    return out


def write(rows, check):
    """Writes the files for assistants, or says which are out of date."""
    faults = []
    texts = pages(rows, faults)
    left = set(SKILL.glob("*.md")) - set(texts)
    faults += [f"{p.relative_to(ROOT).as_posix()}: no aim has this page any more, remove it" for p in sorted(left)]
    for path, text in texts.items():
        old = path.read_text(encoding="utf-8") if path.is_file() else None
        if old != text and check:
            faults.append(f"{path.relative_to(ROOT).as_posix()}: out of date, run tools/guide.py")
        elif old != text:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8", newline="\n")
    return faults
