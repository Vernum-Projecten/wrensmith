#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# /// script
# requires-python = ">=3.12"
# dependencies = ["pillow==12.3.0"]
# ///
"""Makes the boards of the design and their pictures in docs/design. README.md beside this file says how."""

import argparse
import base64
import hashlib
import html.parser
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
PAGES = ROOT / "target" / "design"
PICTURES = ROOT / "docs" / "design"

ICON = (
    '<svg aria-hidden="true" width="{size}" height="{size}" viewBox="0 0 24 24" fill="none" stroke="{color}"'
    ' stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" style="flex: none">{drawing}</svg>'
)
RUNTIME = '<script src="./support.js"></script>\n'
VOID = {"img", "input", "meta", "link", "path", "circle", "rect", "br", "ellipse"}


def read(path):
    return path.read_text(encoding="utf-8")


def icons():
    """Every drawing by its name, and for each kind of thing also where its drawing comes from."""
    text = "".join(read(HERE / f"icons{which}.html") for which in ("", "-lucide", "-kinds"))
    found = re.findall(r'<icon name="([\w-]+)"(?: from="([^"]+)")?>(.*?)</icon>\n', text, re.S)
    return {name: drawing for name, _, drawing in found} | {f"from {name}": place for name, place, _ in found}


def whole(name, icon, used=None):
    """A board with its parts and icons put in, and the name of its picture."""

    def part(match):
        if used is not None:
            used.add(match[1])
        return fill(read(HERE / "parts" / f"{match[1]}.html").removesuffix("\n"))

    def fill(text):
        text = re.sub(r"\n\t+", "", text)
        text = re.sub(r'<part name="([\w-]+)"/>', part, text)
        text = re.sub(r'<from icon="([\w-]+)"/>', lambda m: icon[f"from {m[1]}"], text)
        return re.sub(
            r'<icon name="([\w-]+)" size="([\d.]+)" color="([^"]+)"/>',
            lambda m: ICON.format(size=m[2], color=m[3], drawing=icon[m[1]].replace("currentColor", m[3])),
            text,
        )

    source = read(HERE / "boards" / f"{name}.html")
    title, picture, body = re.fullmatch(
        r'<title>(.*?)</title>\n(?:<meta name="picture" content="([\w-]+)">\n)?(.*)', source, re.S
    ).groups()
    page = (
        '<!doctype html>\n<html lang="en">\n<head>\n<meta charset="utf-8">\n'
        f'<title>{title}</title>\n{RUNTIME}</head>\n<body>\n{fill(body)}</body>\n</html>\n'
    )
    return page, picture


def still(page):
    """The board as Claude Design shows it at first, without the script that makes it react."""
    state = re.search(r"right: '(\w+)', bottom: '(\w+)', v: (\{.*?\}) \}", page)
    values, on = json.loads(state[3]), {state[1], state[2]}
    colour = {
        end: re.search(rf"\+ '{end}'\] = on \? '([^']+)' : '([^']+)'", page).groups() for end in ("Bg", "Fg")
    }

    def value(match):
        key = match[1]
        if key in values:
            return values[key]
        if key == "yes":
            return "checked"
        if key[-2:] in colour:
            return colour[key[-2:]][key[:-2] not in on]
        return ""

    page = page.replace(RUNTIME, "").partition("</x-dc>")[0] + "</body>\n</html>\n"
    page = re.sub(
        r'<sc-if value="\{\{ (\w+)On \}\}"[^>]*>(.*?)</sc-if>',
        lambda m: m[2] if m[1] in on else "",
        page,
        flags=re.S,
    )
    page = re.sub(r' on\w+="\{\{ \w+ \}\}"', "", page)
    page = re.sub(r"\{\{ (\w+) \}\}", value, page)
    page = page.replace("pictures/", (HERE / "pictures").as_uri() + "/")
    return re.sub(r"</?(x-dc|helmet)>", "", page)


def browser():
    places = [
        os.environ.get("CHROME"),
        *map(shutil.which, ("google-chrome", "google-chrome-stable", "chromium", "chromium-browser")),
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    ]
    found = next((place for place in places if place and Path(place).exists()), None)
    return found or sys.exit("Google Chrome is missing. Install it, or set CHROME to the path of the program.")


def draw(chrome, name, page, picture):
    PAGES.mkdir(parents=True, exist_ok=True)
    file = PAGES / f"{name}.html"
    file.write_text(still(page), encoding="utf-8", newline="\n")
    out = PICTURES / f"{picture}.jpg" if picture else PAGES / f"{name}.jpg"
    # Without the outer line of the window.
    return shoot(chrome, name, file, out, "1600,1100", (2, 2, 1600, 1000), 70)


def social(chrome):
    out = PICTURES / "brand" / "social-preview.jpg"
    return shoot(chrome, "social", HERE / "social.html", out, "1290,760", (1, 1, 1281, 641), 88)


def shoot(chrome, name, file, out, window, part, quality):
    """Draws a page in the browser and keeps this part of it."""
    from PIL import Image

    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        shot = Path(folder) / "shot.png"
        command = [chrome, "--headless=new", "--hide-scrollbars", "--allow-file-access-from-files"]
        command += [f"--user-data-dir={folder}/profile", f"--window-size={window}", "--virtual-time-budget=3000"]
        command += [f"--screenshot={shot}", file.as_uri()]
        try:
            subprocess.run(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=120, check=False)
        except subprocess.TimeoutExpired:
            sys.exit(f"{name}: the browser did not finish within two minutes")
        if not shot.exists():
            sys.exit(f"{name}: the browser made no picture")
        Image.open(shot).convert("RGB").crop(part).save(out, quality=quality)
    return f"{name}: {out.relative_to(ROOT)}"


def online(name, page, uploaded):
    """The board as it stands in Claude Design: with its name there, and pictures that were uploaded or go along."""

    def picture(match):
        if match[1] in uploaded:
            return "/_blob/" + uploaded[match[1]]
        kind = "png" if match[1].endswith(".png") else "jpeg"
        return f"data:image/{kind};base64," + base64.b64encode((HERE / "pictures" / match[1]).read_bytes()).decode()

    page = re.sub(r"pictures/([\w-]+\.(?:jpg|png))", picture, page)
    return re.sub(r'href="(\w+)\.dc\.html"', lambda m: f'href="{there(m[1])}"', page)


def there(name):
    return f"{name}.dc.html" if name == "Logo" else f"{name}V2.dc.html"


def doubles(things):
    return {thing for thing, times in Counter(things).items() if times > 1}


class Tags(html.parser.HTMLParser):
    def __init__(self):
        super().__init__()
        self.open, self.wrong = [], False
        self.ids, self.twice = [], set()

    def handle_starttag(self, tag, attrs):
        self.handle_startendtag(tag, attrs)
        if tag not in VOID:
            self.open.append(tag)

    def handle_startendtag(self, tag, attrs):
        attrs = dict(attrs)
        self.ids += [attrs["id"]] if "id" in attrs else []
        styles = [line.partition(":")[0].strip() for line in attrs.get("style", "").split(";") if line.strip()]
        self.twice |= doubles(styles)

    def handle_endtag(self, tag):
        if tag not in VOID and (not self.open or self.open.pop() != tag):
            self.wrong = True


def check(names, icon):
    wrong, used = [], set()
    canvas = json.loads(read(HERE / "canvas.json"))["boards"]
    for name in names:
        page, _ = whole(name, icon, used)
        tags = Tags()
        tags.feed(page)
        if tags.open or tags.wrong:
            wrong.append(f"{name}: a tag is not closed")
        wrong += [f"{name}: the id {one} stands there twice" for one in sorted(doubles(tags.ids))]
        wrong += [f"{name}: one style has {style} twice" for style in sorted(tags.twice)]
        for link in set(re.findall(r'href="(\w+)\.dc\.html"', page)) - set(names):
            wrong.append(f"{name}: links to {link}, which is no board")
        for file in set(re.findall(r"pictures/([\w.-]+)", page)):
            if not (HERE / "pictures" / file).exists():
                wrong.append(f"{name}: the picture {file} is missing")
        if re.search("[\u2014\u2013\u00b7]", page):
            wrong.append(f"{name}: has a long dash or a middle dot")
        if re.search(r'aria-(?:selected|checked|pressed|expanded|disabled)="[01]"', page):
            wrong.append(f"{name}: an aria state is 0 or 1, and has to be true or false")
        if there(name) not in canvas:
            wrong.append(f"{name}: has no place in canvas.json")
    wrong += [f"parts/{p.name}: no board uses it" for p in (HERE / "parts").iterdir() if p.stem not in used]
    print("\n".join([*wrong, f"{len(names)} boards, {len(wrong)} faults"]))
    return bool(wrong)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("names", nargs="*", help="boards to draw, such as Main")
    parser.add_argument("--all", action="store_true", help="draw every board that has a picture in docs/design")
    parser.add_argument("--social", action="store_true", help="draw the picture for links to the project")
    parser.add_argument("--check", action="store_true", help="look for faults in all boards")
    parser.add_argument("--online", type=Path, metavar="FOLDER", help="write all boards as Claude Design holds them")
    asked = parser.parse_args()
    names, icon = sorted(p.stem for p in (HERE / "boards").glob("*.html")), icons()
    if unknown := set(asked.names) - set(names):
        parser.error(f"no such board: {', '.join(sorted(unknown))}")
    if asked.check:
        sys.exit(check(names, icon))
    if asked.online:
        uploaded, lines = json.loads(read(HERE / "pictures.json")), []
        files = {there(n): online(n, whole(n, icon)[0], uploaded) for n in names}
        files["canvas.json"] = json.dumps(json.loads(read(HERE / "canvas.json")), ensure_ascii=False)
        (asked.online / "project").mkdir(parents=True, exist_ok=True)
        for name, text in sorted(files.items()):
            (asked.online / "project" / name).write_bytes(text.encode())
            lines.append(f"{hashlib.sha256(text.encode()).hexdigest()}  project/{name}\n")
        (asked.online / "sha256.txt").write_text("".join(lines), encoding="utf-8", newline="\n")
        return
    if asked.social:
        print(social(browser()))
        return
    if not asked.names and not asked.all:
        parser.error("name a board, such as Main")
    boards = {n: whole(n, icon) for n in (names if asked.all else asked.names)}
    chrome = browser()
    with ThreadPoolExecutor(4) as pool:
        for line in pool.map(
            lambda n: draw(chrome, n, *boards[n]), [n for n in boards if asked.names or boards[n][1]]
        ):
            print(line)


if __name__ == "__main__":
    main()
