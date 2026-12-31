# SPDX-License-Identifier: AGPL-3.0-or-later
"""Writes THIRD-PARTY.md: the direct dependencies of the shipped crates with
their licences, read from `cargo metadata` (nothing is typed by hand).

    python tools/third_party.py            write THIRD-PARTY.md
    python tools/third_party.py --check    fail when the file is out of date

Run it from anywhere inside the repository after a dependency changes.
"""
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
# Every workspace crate is shipped except the build tool `xtask`, so a new
# crate is listed without anyone remembering to add it here.
NOT_SHIPPED = {"xtask"}

HEADER = """# Third-party software

OpenKangal is free software under the GNU Affero General Public License,
version 3 or later (see [LICENSE](LICENSE)). It uses the libraries below,
each under its own licence. This list is generated from the dependency
metadata by `tools/third_party.py` (do not edit it by hand); it names the
direct dependencies of the shipped crates. The libraries they use in turn are
listed by `cargo tree`, and `deny.toml` allows only permissive licences.

Fonts: the text of the program and of the PDF drawings is set in Roboto
(Apache License 2.0), bundled with the program.

| Crate | Version | Licence | Used by |
|---|---|---|---|
"""


def metadata():
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return json.loads(out)


def render(meta):
    by_id = {p["id"]: p for p in meta["packages"]}
    members = {i for i in meta["workspace_members"]}
    used = {}
    for pid in members:
        pkg = by_id[pid]
        if pkg["name"] in NOT_SHIPPED:
            continue
        for dep in pkg["dependencies"]:
            if dep["kind"] not in (None, "normal"):
                continue
            # The resolved package of this requirement (by name and version).
            found = [
                p
                for p in meta["packages"]
                if p["name"] == dep["name"] and p["source"] is not None
            ]
            for p in found:
                used.setdefault((p["name"], p["version"]), (p, set()))[1].add(pkg["name"])
    # A requirement matches every locked version of that name; keep only the
    # versions the resolver picked for one of the shipped crates.
    resolved = set()
    for node in meta["resolve"]["nodes"]:
        if node["id"] in members and by_id[node["id"]]["name"] not in NOT_SHIPPED:
            for d in node["deps"]:
                resolved.add(d["pkg"])
    rows = []
    for (name, version), (pkg, who) in sorted(used.items()):
        if pkg["id"] not in resolved:
            continue
        licence = pkg["license"] or "see the crate"
        link = pkg["repository"]
        label = f"[{name}]({link})" if link else name
        rows.append(f"| {label} | {version} | {licence} | {', '.join(sorted(who))} |")
    return HEADER + "\n".join(rows) + "\n"


def main():
    text = render(metadata())
    target = ROOT / "THIRD-PARTY.md"
    if "--check" in sys.argv:
        have = target.read_text(encoding="utf-8").replace("\r\n", "\n") if target.exists() else ""
        if have != text:
            sys.exit("THIRD-PARTY.md is out of date: run python tools/third_party.py")
        return
    target.write_text(text, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
