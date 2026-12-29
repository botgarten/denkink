#!/usr/bin/env python3
"""Writes the notices of everything that is in one of the apps: licenses.py PACKAGE TARGET [--rtf] [--also FOLDER...]

Each license asks for its text to come along. The same text is there once, with all that it is for. --also: the licenses
in this folder as well, for what does not come from cargo. Stops if there is something whose license it does not find.
"""

import collections
import json
import pathlib
import re
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
ABOUT = """Denkink
Copyright (C) 2026 deemkeen (botgarten)

Denkink is free software under the GNU Affero General Public License, version 3. You may use it, change it and pass it on
under that license, whose text is below. It comes without any warranty. Its source is at
https://github.com/botgarten/denkink

The name and the logo are not part of that.

It is made with the work of many others. What they ask to be passed on follows."""
FILES = re.compile(r"(?i)^(un)?(licen[cs]e|copying|copyright|notice)")
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom
the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE,
ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""
BSD = """Redistribution and use in source and binary forms, with or without modification, are permitted provided that the
following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following
disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following
disclaimer in the documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING,
BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT
SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR
TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
POSSIBILITY OF SUCH DAMAGE."""


def packages(root, target):
    """All that gets into the app. What only runs while it is built does not."""
    asked = ["cargo", "metadata", "--offline", "--format-version", "1", "--filter-platform", target]
    meta = json.loads(subprocess.run(asked, cwd=HERE, check=True, capture_output=True).stdout)
    known = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    first = next(i for i, p in known.items() if p["name"] == root and p["source"] is None)
    seen, todo = {first}, [first]
    while todo:
        for d in nodes[todo.pop()]["deps"]:
            builds = any("proc-macro" in t["kind"] for t in known[d["pkg"]]["targets"])
            if d["pkg"] not in seen and not builds and any(k["kind"] is None for k in d["dep_kinds"]):
                seen.add(d["pkg"])
                todo.append(d["pkg"])
    return [known[i] for i in seen]


def texts(p):
    """The licenses that come with a package. Of several to choose from, one is enough: MIT if it is there."""
    here = pathlib.Path(p["manifest_path"]).parent
    # Rune is one large project with one license, and fonts that have their own.
    top = next((d for d in here.parents if (d / ".cargo-ok").exists()), None)
    found = sorted(f for f in here.iterdir() if f.is_file() and FILES.match(f.name))
    if p["name"] == "rune-text-fonts":
        found += sorted((here / "assets").glob("*LICENSE*"))
    if p["name"] == "openh264-sys2":
        # What it is made of is by others.
        found += sorted((here / "upstream").glob("LICENSE*"))
    if top and top != here:
        found += sorted(f for f in top.iterdir() if f.is_file() and FILES.match(f.name))
    spelled = p["license"] or ""
    if " AND " not in spelled and len(found) > 1 and re.search(r"OR|/", spelled):
        notices = [f for f in found if re.match(r"(?i)notice|copyright", f.name)]
        mit = [f for f in found if "mit" in f.name.lower()]
        found = (mit or [f for f in found if f not in notices])[:1] + notices
    if found:
        return [f.read_text(errors="replace") for f in found]
    # Its authors have left the text out of the package, but say that this is it.
    who = ", ".join(re.sub(r"\s*<.*?>", "", a) for a in p["authors"]) or f"The authors of {p['name']}"
    if "MIT" in spelled:
        return [f"MIT License\n\nCopyright (c) {who}\n\n{MIT}"]
    if spelled == "BSD-2-Clause":
        return [f"BSD 2-Clause License\n\nCopyright (c) {who}\n\n{BSD}"]
    sys.exit(f"no license found for {p['name']} {p['version']} ({spelled})")


def main():
    args = sys.argv[1:]
    also = args[args.index("--also") + 1 :] if "--also" in args else []
    root, target = args[:2]
    groups = collections.OrderedDict()

    def add(name, text):
        text = text.replace("\r\n", "\n").replace("\f", "\n").strip("\n")
        same = re.sub(r"\W+", " ", text).strip().lower()
        groups.setdefault(same, (text, []))[1].append(name)

    for p in sorted(packages(root, target), key=lambda p: (p["name"], p["version"])):
        # Those of our own are under the license at the top.
        if p["license"] == "AGPL-3.0-only":
            continue
        for t in texts(p):
            add(f"{p['name']} {p['version']}", t)
    for folder in map(pathlib.Path, also):
        name = (folder / "NAME").read_text().strip() if (folder / "NAME").exists() else "Kotlin"
        for f in sorted(f for f in folder.iterdir() if f.is_file() and FILES.match(f.name)):
            add(name, f.read_text(errors="replace"))
    line = "\n\n" + "-" * 60 + "\n\n"
    parts = [ABOUT]
    for text, names in sorted(groups.values(), key=lambda g: (-len(g[1]), g[1][0])):
        parts.append(", ".join(dict.fromkeys(names)) + "\n\n" + text)
    parts.append("Denkink\n\n" + (HERE.parent / "LICENSE").read_text().strip("\n"))
    out = line.join(parts) + "\n"
    if "--rtf" in args:
        # Below the name in the window about the app.
        def coded(s):
            s = s.replace("\\", "\\\\").replace("{", "\\{").replace("}", "\\}")
            units = lambda c: memoryview(c.encode("utf-16-le")).cast("H")
            return "".join(c if ord(c) < 128 else "".join(f"\\u{u - 65536 if u > 32767 else u}?" for u in units(c)) for c in s)

        body = coded(out.split("\n", 1)[1].strip("\n")).replace("\n", "\\\n")
        out = (
            "{\\rtf1\\ansi{\\fonttbl{\\f0\\fswiss Helvetica;}}{\\colortbl;\\red38\\green118\\blue255;}\n"
            "\\qc\\f0\\fs24 Th{\\b\\cf1 ink} in {\\b\\cf1 ink}. Without edges.\\\n\\\n\\ql\\fs18 " + body + "}\n"
        )
    sys.stdout.write(out)


main()
