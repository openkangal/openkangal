# SPDX-License-Identifier: AGPL-3.0-or-later
"""Keeps the guide (docs/guide) true to the program.

    python tools/guide.py                  write the command tables of the chapters,
                                           docs/guide/skill and docs/llms.txt
    python tools/guide.py --check          fail when a table is out of date or a
                                           command stands in no chapter
    python tools/guide.py --from EXE       write the tables with the commands an
                                           openkangal-mcp knows, before TOOLS.md has them
    python tools/guide.py --try EXE [n]    run the recipes of docs/guide/agents.md
                                           (all, or number n) with an openkangal-mcp

The names and texts come from docs/TOOLS.md, which the tool library generates:
after a change of commands write that file first, then the tables. Which
chapter a command belongs to is said by its aim (crates/kangal-mcp/src/map/aims.json, see
tools/aims.py). A recipe is a fenced block `jsonl` whose lines are a tool and its arguments.
"""
import collections
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile

import aims

ROOT = pathlib.Path(__file__).resolve().parent.parent
GUIDE = ROOT / "docs" / "guide"
START, END = "<!-- commands: start (tools/guide.py) -->", "<!-- commands: end -->"


def commands():
    """Every command of TOOLS.md in its order: (section, id, name, summary)."""
    rows, section, head = [], "", None
    for line in (ROOT / "docs" / "TOOLS.md").read_text(encoding="utf-8").splitlines():
        found = re.fullmatch(r"### (.+) \(`(\w+)`\)", line)
        if line.startswith("## "):
            section = line[3:].strip()
        elif found:
            head = found
        elif head and line.strip():
            rows.append((section, head[2], head[1], line.strip()))
            head = None
    return rows


class Program:
    """An openkangal-mcp that is asked over its pipe, in a folder of its own."""

    def __init__(self, exe, folder):
        env = dict(os.environ, OPENKANGAL_RECOVERY_DIR=str(pathlib.Path(folder) / "recovery"))
        self.process = subprocess.Popen([exe, "--answer-limit", "0"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=subprocess.DEVNULL, cwd=folder, env=env)
        self.number = 0
        self.ask("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                "clientInfo": {"name": "guide", "version": "1"}})

    def ask(self, method, params):
        self.number += 1
        request = {"jsonrpc": "2.0", "id": self.number, "method": method, "params": params}
        self.process.stdin.write(json.dumps(request).encode() + b"\n")
        self.process.stdin.flush()
        return json.loads(self.process.stdout.readline())["result"]

    def call(self, tool, arguments):
        return self.ask("tools/call", {"name": tool, "arguments": arguments})

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.process.kill()
        self.process.wait()


def commands_of(exe):
    """The rows of TOOLS.md and, beside those of their ribbon group, the commands
    the program has more."""
    rows = commands()
    sections = {row[1]: row[0] for row in rows}
    with tempfile.TemporaryDirectory() as folder, Program(exe, folder) as program:
        known = json.loads(program.call("list_commands", {"full": True})["content"][0]["text"])["commands"]
        groups = {}
        for c in known:
            if c["id"] in sections and c.get("ribbon_group"):
                groups.setdefault((c.get("workbench"), c["ribbon_group"]), sections[c["id"]])
        for c in known:
            if c["id"] not in sections:
                text = json.loads(program.call("get_tool_help", {"command": c["id"]})["content"][0]["text"])
                section = groups.get((c.get("workbench"), c.get("ribbon_group")), "More commands")
                rows.append((section, c["id"], c["name"], text["summary"]))
    return rows


def chapter_of(section, command):
    aim = aims.aim_of(section, command)
    return aim and aim["chapter"]


def anchor(name, command):
    """The anchor GitHub gives the heading of the command in TOOLS.md."""
    text = f"{name} ({command})".lower()
    return re.sub(r"[^\w\- ]", "", text).replace(" ", "-")


def first_sentence(text):
    """The summary up to its first full stop, fit for a table cell."""
    end = re.search(r"\.(?= [A-Z])", text)
    return (text[: end.end()] if end else text).replace("|", "\\|")


def table(rows):
    groups = collections.OrderedDict()
    for section, command, name, summary in rows:
        groups.setdefault(section, []).append((command, name, summary))
    out = [START]
    for section, items in groups.items():
        out += ["", f"**{section}**"] if len(groups) > 1 else []
        out += ["", "| Command | What it does |", "|---|---|"]
        out += [
            f"| [{name.rstrip('.')}](../TOOLS.md#{anchor(name, command)}) `{command}` | {first_sentence(text)} |"
            for command, name, text in items
        ]
    return "\n".join(out + ["", END])


def tables(rows, check):
    faults, chapters = [], collections.defaultdict(list)
    for row in rows:
        chapter = chapter_of(row[0], row[1])
        if chapter is None:
            faults.append(f"command '{row[1]}' ({row[0]}) has no aim, or two: see aims.json")
        chapters[chapter].append(row)
    for chapter in aims.chapters():
        path = GUIDE / f"{chapter}.md"
        text = path.read_text(encoding="utf-8") if path.is_file() else ""
        if text.count(START) != 1 or text.count(END) != 1:
            faults.append(f"{path.relative_to(ROOT)}: no place for the command table")
            continue
        before, rest = text.split(START)
        new = before + table(chapters[chapter]) + rest.split(END)[1]
        if new != text and check:
            faults.append(f"{path.relative_to(ROOT)}: the table is out of date, run tools/guide.py")
        elif new != text:
            path.write_text(new, encoding="utf-8", newline="\n")
    return faults


def recipes():
    text = (GUIDE / "agents.md").read_text(encoding="utf-8")
    for part in re.split(r"^### ", text, flags=re.M)[1:]:
        blocks = re.findall(r"^```jsonl\n(.*?)^```", part, flags=re.M | re.S)
        if blocks:
            yield part.splitlines()[0], "".join(blocks).splitlines()


def run_recipe(exe, title, lines, folder):
    """Runs the calls of one recipe; the first one refused is the fault."""
    with Program(exe, folder) as program:
        for line in lines:
            tool, _, given = line.partition(" ")
            answer = program.call(tool, json.loads(given or "{}"))
            if answer.get("isError") and "refused on purpose" not in title:
                return f"{title}: {line}: {answer['content'][0].get('text', '')[:400]}"
    return None


def main(args):
    if args[:1] == ["--try"]:
        exe, only = str(pathlib.Path(args[1]).resolve()), args[2:3]
        faults = []
        with tempfile.TemporaryDirectory() as folder:
            for title, lines in recipes():
                if only and not title.startswith(f"{only[0]}."):
                    continue
                fault = run_recipe(exe, title, lines, folder)
                print("refused" if fault else "ok     ", title, flush=True)
                faults += [fault] if fault else []
    else:
        rows = commands_of(str(pathlib.Path(args[1]).resolve())) if args[:1] == ["--from"] else commands()
        check = "--check" in args
        faults = tables(rows, check) + aims.write(rows, check)
    for fault in faults:
        print(f"guide: {fault}", file=sys.stderr)
    return 1 if faults else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
