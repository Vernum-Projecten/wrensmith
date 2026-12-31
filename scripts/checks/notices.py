#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Finds work of others inside the source of the libraries that go into the app.

cargo-about reads the licence of a whole library, and not a notice inside one of its files.

  notices.py               hold the page with the licences to the source of Bevy, GPUI and GPUI Kit
  notices.py --write FILE  write each notice of a holder that the licence of its library does not name
  notices.py --self-test   prove the answers

For Bevy, GPUI and GPUI Kit it finds a licence, an address that code came from, and each project on GitHub,
GitLab or Shadertoy. Each needs an answer in notices.txt. For all libraries it finds a copyright. Work of
others that says none of these stays unseen. It needs Cargo and Python 3.9.
"""

import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
# The systems of the page. about.toml has the same ones.
TARGETS = ("x86_64-pc-windows-msvc", "aarch64-apple-darwin", "x86_64-unknown-linux-gnu")
PROGRAMS = ("wrensmith", "wrensmith_engine")
# The libraries that hold most work of others, with their many small packages.
READ_BY_US = re.compile(r"(bevy|gpui)[ _-]")
OURS = re.compile(r"wrensmith(_|$)")
# An empty or broken answer of Cargo must not pass.
LEAST = 750

LICENCE_FILE = re.compile(r"(licen[sc]e|copying|copyright|notice|authors|unlicense|ftl\.txt)", re.I)
# cargo-about gives these to the page, and no others: the licences of the library itself.
LICENCE_OF_ALL = re.compile(
    r"((un)?licen[sc]e|copying)"
    r"([-_.](mit0?|apache[-_.0-9a-z]*|a2(llvm)?|zlib|bsd(-3-clause)?|0bsd|cc0|boost|gplv2))?(\.(md|txt))?$",
    re.I,
)
# These name people, and nothing gives them to the page.
HOLDERS_FILE = re.compile(r"(copyright|authors)(\.(md|txt))?$", re.I)
NOT_IN_THE_PROGRAM = re.compile(
    r"(^|/)(tests?|benches|fuzz|testdata|\.github)/|^(?!src/)(.*/)?(examples|docs?)/"
    r"|(^|/)(readme|changelog|history|contributing)(\.(md|txt|rst|adoc))?$"
    # These only build a C library.
    r"|\.(m4|sh|py|cmake)$|(^|/)(install-sh|config\.(guess|sub))$",
    re.I,
)
COPYRIGHT = re.compile(
    r"(copyright(text)?:? *(©|\(c\)|\[?[0-9]{4}|by )|© *[0-9]{4}|copyrighttext: *\S|(?<!\w)(?-i:Copyright: *[A-Z]\w+ [A-Z])).*", re.I
)
LICENSED = re.compile(r".*(-licensed|\((mit license|apache-2\.0)\)|licensed under|adapted under|under the following license).*", re.I)
CAME_FROM = re.compile(
    r"(?:adapted|copied|ported|stolen|derived|transcribed|taken|forked|fork|source|based on)\b[^\n]{0,60}?"
    r"(https?://[^\s>)\"]+)",
    re.I,
)
ANNOUNCES = re.compile(r"\b(adapted|copied|ported|derived|taken) from:?\s*$", re.I)
ADDRESS = re.compile(r"https?://[^\s>)\"]+")
PROJECT = re.compile(
    r"\b(github|gitlab|shadertoy)\.com/([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]*[A-Za-z0-9_-])(/(?:issues|pull|discussions)\b)?",
    re.I,
)
# Only the documentation of a library, or an address that nobody has.
NO_SOURCE = re.compile(r"https?://(example\.com|doc\.rust-lang\.org|docs\.rs/(?!.*/src/))")
# What these wrote is the library itself.
OWN = ("bevyengine", "gfx-rs", "rust-lang", "zed-industries", "longbridge")
LINE_COMMENT = re.compile(r"^\s*(//|#(?!\[)|;|--)")
# What a line of a comment begins with.
MARK = re.compile(r"\s*(?:/\*+!?|//[/!]?|\*(?!/)|#+|;+|--)? ?")
# A line of `cargo tree` about a feature.
FEATURE = re.compile(r'(\S+) feature "([^"]+)"')
# The signs around a notice in C, and in the descriptions of Wayland.
AROUND = (("/*", "*/"), ("<copyright>", "</copyright>"))
LONGEST_NOTICE = 200


def fail(why):
    sys.exit(f"notices: {why}")


def cargo(*words, program=("cargo",)):
    done = subprocess.run([*program, *words], cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
    if done.returncode != 0:
        fail(done.stderr.strip())
    return done.stdout


def is_ours(package, crates):
    """Says whether we wrote it. A copy of somebody else's library can have two of these three."""
    place = Path(package["manifest_path"]).resolve().parent.parent
    return not package["source"] and place == crates.resolve() and OURS.match(package["name"])


def libraries(cargo=cargo, least=LEAST, crates=ROOT / "crates"):
    """Returns the folder of each library in the programs, and all their features that are built."""
    words = ["tree", "--locked", "--prefix", "none"]
    for program in PROGRAMS:
        words += ["--package", program]
    for target in TARGETS:
        words += ["--target", target]
    built = set()
    for line in filter(None, cargo(*words, "--edges", "normal").splitlines()):
        name, version = line.split(" ")[:2]
        built.add((name, version.removeprefix("v")))
    lines = cargo(*words, "--edges", "normal,features").splitlines()
    features = {found.groups() for found in map(FEATURE.match, lines) if found}
    folders, known = {}, {}
    for package in json.loads(cargo("metadata", "--locked", "--format-version", "1"))["packages"]:
        if (package["name"], package["version"]) in built and not is_ours(package, crates):
            folder = Path(package["manifest_path"]).parent
            # Cargo takes a copy in the project for one of ours, and cargo-about leaves those out.
            if not package["source"]:
                fail(
                    f"{package['name']} comes from {folder}, and the page can miss its licence then. "
                    "Take it from a registry or from Git"
                )
            if not folder.is_dir():
                fail(f"the source of {package['name']} is not in {folder}")
            folders[f"{package['name']} {package['version']}"] = folder
            known.setdefault(package["name"], set()).update(package["features"])
    if len(folders) < least:
        fail(f"Cargo named only {len(folders)} libraries")
    return folders, features, known


def files(folder, part=""):
    """Reads each text file of a library that can go into the program, with its path inside it."""
    for place, folders, names in os.walk(folder / part):
        folders.sort()
        for name in sorted(names):
            file = Path(place, name)
            path = file.relative_to(folder).as_posix()
            if NOT_IN_THE_PROGRAM.search(path) and not is_licence(path):
                continue
            with file.open("rb") as opened:
                data = opened.read(4096)
                if b"\0" not in data:
                    yield path, (data + opened.read()).decode("utf-8", "replace")


def is_licence(path):
    return LICENCE_FILE.match(path.rpartition("/")[2]) and not path.endswith(".rs")


def holder(line):
    """Returns only the words of a name, to compare it."""
    line = re.sub(r"copyright(text)?|\(c\)|all rights reserved|\bby\b|\bpresent\b|[^a-z ]", " ", line.lower())
    return " ".join(line.split())


def without_marks(line):
    line = line.rstrip()
    if line.endswith("*/"):
        line = line[:-2].rstrip("*").rstrip()
    return line[MARK.match(line).end() :]


def notice_around(lines, at):
    """Returns the whole comment around a line."""
    first = last = at
    if LINE_COMMENT.match(lines[at]):
        while first > 0 and LINE_COMMENT.match(lines[first - 1]):
            first -= 1
        while last + 1 < len(lines) and LINE_COMMENT.match(lines[last + 1]):
            last += 1
    else:
        for opens, closes in AROUND:
            begin = at
            while begin > 0 and at - begin < LONGEST_NOTICE and opens not in lines[begin]:
                begin -= 1
            if opens in lines[begin] and not any(closes in line for line in lines[begin:at]):
                first = begin
                while last + 1 < len(lines) and closes not in lines[last]:
                    last += 1
                break
    last = min(last, first + LONGEST_NOTICE)
    text = "\n".join(without_marks(line) for line in lines[first : max(last, at) + 1])
    text = re.sub(r"</?copyright>|<!\[CDATA\[|\]\]>", "", text)
    return re.sub(r"\n{3,}", "\n\n", text).strip()


def notices(folders):
    """Returns each notice with the libraries that have it."""
    found = {}
    for library, folder in folders.items():
        read = list(files(folder))
        licences = holder(" ".join(text for path, text in read if LICENCE_OF_ALL.match(path)))
        seen = set()
        for path, text in read:
            if LICENCE_OF_ALL.match(path):
                continue
            has_holder = COPYRIGHT.search(text) and holder(text) not in licences
            if HOLDERS_FILE.match(path.rpartition("/")[2]) or (is_licence(path) and has_holder):
                found.setdefault(text.replace("\r", "").strip(), []).append(library)
            if is_licence(path) or not COPYRIGHT.search(text):
                continue
            lines = text.splitlines()
            for at, line in enumerate(lines):
                match = COPYRIGHT.search(line)
                name = holder(match.group()) if match else ""
                # One notice of each holder is enough, and many files repeat it.
                if name and name not in licences and name not in seen:
                    seen.add(name)
                    text = notice_around(lines, at)
                    seen.update(holder(other.group()) for other in COPYRIGHT.finditer(text))
                    found.setdefault(text, []).append(library)
    return found


def named(folder):
    """Returns who the source of a library names."""
    names = set()
    # Some keep their source beside Cargo.toml.
    part = "src" if (folder / "src").is_dir() else ""
    for path, text in files(folder, part):
        if path.endswith("tests.rs") or LICENCE_OF_ALL.match(path):
            continue
        lines = [without_marks(line).strip() for line in text.splitlines()]
        for at, line in enumerate(lines):
            for pattern in (COPYRIGHT, LICENSED):
                if match := pattern.search(line):
                    names.add(match.group().strip())
            addresses = [match.group(1) for match in CAME_FROM.finditer(line)]
            if ANNOUNCES.search(line):
                for next_line in lines[at + 1 :]:
                    if not (match := ADDRESS.match(next_line)):
                        break
                    addresses.append(match.group())
            for match in PROJECT.finditer(line):
                site, owner, project, talk = match.groups()
                if not talk and owner.lower() not in OWN:
                    names.add(f"{site}.com/{owner}/{project}")
            # A project has its line already.
            for address in addresses:
                if not PROJECT.search(address) and not NO_SOURCE.match(address):
                    names.add(f"from {address}")
    return names


def compare(names, answers, page, about, texts, features, known):
    """Returns what is wrong between the source, our answers and the page."""
    wrong, seen = [], set()
    for line in answers.splitlines():
        if not line or line.startswith("#"):
            continue
        name, answer, why = ([*line.rsplit(" | ", 2), "", ""])[:3]
        if name in seen:
            wrong.append(f"This stands twice in the list: {name}")
        seen.add(name)
        if answer == "page":
            if why not in page:
                wrong.append(f'The page does not have "{why}": {name}')
            if why.endswith(".txt") and why not in texts:
                wrong.append(f"There is no site/licences/{why}: {name}")
        elif answer == "about":
            if why not in about:
                wrong.append(f'about.toml does not have "{why}": {name}')
        elif answer == "off":
            library, _, feature = why.partition(" ")
            if feature not in known.get(library, ()):
                wrong.append(f'There is no feature "{feature}" in {library} any more: {name}')
            elif (library, feature) in features:
                wrong.append(f"This feature is built now, so the page needs the notice: {name}")
        elif answer != "link" or not why:
            wrong.append(f"No answer that we know: {line}")
    wrong += [f"notices.txt has no answer: {name}" for name in sorted(names - seen)]
    wrong += [f"This is gone from the source: {name}" for name in sorted(seen - names)]
    return wrong


def check(folders, features, known, answers):
    ours = [folder for library, folder in folders.items() if READ_BY_US.match(library)]
    names = set().union(*map(named, ours))
    wrong = compare(
        names,
        answers,
        (ROOT / "site/licences.hbs").read_text("utf-8"),
        (ROOT / "about.toml").read_text("utf-8"),
        {file.name for file in (ROOT / "site/licences").iterdir()},
        features,
        known,
    )
    if wrong:
        fail("\n".join([*wrong, "Read each new one, and give it an answer."]))
    print(f"notices: all {len(names)} names in {len(ours)} libraries of Bevy, GPUI and GPUI Kit have an answer")


def write(file, folders):
    found = notices(folders)
    if not found:
        fail("not one notice was found")
    parts = [
        "Notices inside the files of the libraries in Wrensmith\n\n"
        "Most name somebody whom the licence of the library itself does not name. The files COPYRIGHT and AUTHORS\n"
        "of a library are here as a whole, also when they name nobody. A program made this list from the source,\n"
        "for Windows, macOS and Linux. Some notices stand in files that your system does not use."
    ]
    for text, holders in sorted(found.items(), key=lambda item: item[1]):
        parts.append(f"{', '.join(holders)}\n\n{text}")
    file.write_text(f"\n\n{'-' * 80}\n\n".join(parts) + "\n", "utf-8")
    print(f"notices: {len(found)} notices from {len(folders)} libraries")


def self_test():
    def expect(what, is_right):
        if not is_right:
            fail(f"self-test: {what}")

    def stops(what, run):
        """Holds that this ends the program with these words."""
        try:
            run()
        except SystemExit as end:
            expect(f"it ended with {end}, and not with {what}", what in str(end))
        else:
            fail(f"self-test: it went on without a word: {what}")

    with tempfile.TemporaryDirectory() as folder:
        folder = Path(folder)
        for path, text in {
            "LICENSE": "Copyright (c) 2019 Ann Maker",
            "LICENSE-THIRD-PARTY": "Copyright 2016 Gus\nThis part.\n",
            "src/history.rs": "// SPDX-FileCopyrightText: Hal\n",
            "src/docs/a.rs": "// © 2020 Ida\n",
            "docs/history.md": "Copyright 2020 Nobody\n",
            "src/a.rs": "// Copyright 2020 Ann Maker\nfn a() {}\n\n// Copyright (c) 2021 Bob\n//\n// Keep this.\nfn b() {}\n",
            "src/d.rs": "const A: B = b; // no Copyright: Option<A>\n/// Copyright: Jo Moss\n",
            "src/b.c": "/* Copyright (C) 1999 Cara\n   Keep this too.\n */\nint a;\n",
            "src/b.xml": "<copyright>\n  Copyright 2018 Dan\n\n  And this.\n</copyright>\n<a/>\n",
            "src/c.wesl": "//! Formulas adapted from:\n//! https://example.org/one\n//! https://example.org/two\n\n"
            "// Source: https://example.com/no\n/// See https://github.com/a/b/blob/main/c.rs.\n"
            "// Source: https://example.org/three\n// https://github.com/a/tracker/issues/3\n"
            "// https://github.com/bevyengine/bevy\n// from Them (MIT-licensed)\n",
            "AUTHORS": "Kim\n",
            "part/COPYRIGHT": "Copyright 2019 Ann Maker\nand others\n",
            "part/copyright.txt": "Under two licences.\n",
            "part/deep/AUTHORS.md": "Lee and Mia\n",
            "part/LICENSE.txt": "Copyright 2017 Eve\nAll of it.\n",
            "tests/a.rs": "// Copyright 2022 Nobody\n",
        }.items():
            (folder / path).parent.mkdir(parents=True, exist_ok=True)
            (folder / path).write_text(text, "utf-8")
        (folder / "src/d.bin").write_bytes(b"\0Copyright 2020 Machine")
        found = notices({"one 1.0": folder, "two 1.0": folder})
        expect(
            f"other notices were found: {found}",
            found
            == {
                "Copyright (c) 2021 Bob\n\nKeep this.": ["one 1.0", "two 1.0"],
                "Copyright (C) 1999 Cara\nKeep this too.": ["one 1.0", "two 1.0"],
                "Kim": ["one 1.0", "two 1.0"],
                "Copyright 2019 Ann Maker\nand others": ["one 1.0", "two 1.0"],
                "Under two licences.": ["one 1.0", "two 1.0"],
                "Lee and Mia": ["one 1.0", "two 1.0"],
                "Copyright 2016 Gus\nThis part.": ["one 1.0", "two 1.0"],
                "SPDX-FileCopyrightText: Hal": ["one 1.0", "two 1.0"],
                "Copyright: Jo Moss": ["one 1.0", "two 1.0"],
                "© 2020 Ida": ["one 1.0", "two 1.0"],
                "Copyright 2017 Eve\nAll of it.": ["one 1.0", "two 1.0"],
                "Copyright 2018 Dan\n\nAnd this.": ["one 1.0", "two 1.0"],
            },
        )
        names = named(folder)
        expect(
            f"other names were found: {sorted(names)}",
            names
            == {
                "CopyrightText: Hal",
                "Copyright: Jo Moss",
                "© 2020 Ida",
                "Copyright 2020 Ann Maker",
                "Copyright (c) 2021 Bob",
                "Copyright (C) 1999 Cara",
                "Copyright 2018 Dan",
                "from https://example.org/one",
                "from https://example.org/two",
                "from https://example.org/three",
                "github.com/a/b",
                "from Them (MIT-licensed)",
            },
        )

        library = {"name": "lib", "version": "1.0", "source": "a registry", "features": ["more"], "place": "lib"}
        own = {"name": "wrensmith_a", "version": "1.0", "source": None, "features": [], "place": "crates/a"}
        for place in ("lib", "crates/a", "crates/b", "vendor/a"):
            (folder / place).mkdir(parents=True)

        def listed(*packages, least=1):
            """Reads the libraries of a Cargo that knows only these packages."""

            def answer(*words):
                if words[0] == "tree":
                    return "\n\n".join(f"{package['name']} v1.0 (*)" for package in packages)
                place = lambda package: str(folder / package["place"] / "Cargo.toml")
                return json.dumps({"packages": [{**package, "manifest_path": place(package)} for package in packages]})

            return libraries(answer, least, folder / "crates")

        found = listed(library, own)
        expect(f"other libraries were found: {found}", found == ({"lib 1.0": folder / "lib"}, set(), {"lib": {"more"}}))
        stops("only 1 libraries", lambda: listed(library, own, least=2))
        expect("a few libraries are enough", LEAST > 700)
        expect("one with our name was left out", "wrensmith_a 1.0" in listed({**own, "source": "a registry"})[0])
        for copy in (
            {**library, "source": None},
            {**library, "source": None, "place": "crates/b"},
            {**own, "place": "vendor/a"},
            {**own, "name": "wrensmithy"},
        ):
            stops(f"{copy['name']} comes from", lambda: listed(copy))
        stops("the source of lib is not in", lambda: listed({**library, "place": "gone"}))
        stops("has no answer: github.com/a/b", lambda: check({"bevy 1.0": folder}, set(), {}, ""))
        stops("not one notice", lambda: write(folder / "out", {}))
        expect("source outside of src was not read", named(folder / "src/docs") == {"© 2020 Ida"})
    stops("it broke", lambda: cargo("import sys; sys.exit('it broke')", program=(sys.executable, "-c")))
    good = "# text\na | page | a.txt\nb | about | word\nc | off | lib more\nd | link | an idea\n"

    def answers(text, names=("a", "b", "c", "d"), page="see a.txt", texts=("a.txt",), known=("more",)):
        return compare(set(names), text, page, "word", set(texts), {("lib", "built")}, {"lib": set(known)})

    expect("a good list failed", not answers(good))
    for what, wrong in {
        "has no answer: e": answers(good, names="abcde"),
        "gone from the source: d": answers(good, names="abc"),
        "stands twice": answers(good + "d | link | again\n"),
        "The page does not have": answers(good, page=""),
        "There is no site/licences/a.txt": answers(good, texts=()),
        "about.toml does not have": answers(good.replace("word", "other")),
        "There is no feature": answers(good, known=()),
        "is built now": answers(good.replace("more", "built"), known=("built",)),
        "No answer that we know": answers(good.replace("an idea", "")),
        "No answer that we know: d | maybe": answers(good.replace("link", "maybe")),
    }.items():
        expect(f"not told: {what}: {wrong}", len(wrong) == 1 and what in wrong[0])
    print("notices: self-test passed")


words = sys.argv[1:]
if not words:
    check(*libraries(), (ROOT / "scripts/checks/notices.txt").read_text("utf-8"))
elif words == ["--self-test"]:
    self_test()
elif words[0] == "--write" and len(words) == 2:
    write(Path(words[1]), libraries()[0])
else:
    fail(__doc__)
