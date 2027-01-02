<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# The boards of the design

A board is the drawing of one screen. Each picture in [docs/design](../../docs/design/README.md) is made from a board
in this folder.

## Change a board

You need [Google Chrome](https://www.google.com/chrome/), [pipx](https://pipx.pypa.io/stable/)
and a connection, because the letters come from Google Fonts.

1. Find the board of a picture. This one is for `safe-to-close.jpg`:

   ```sh
   grep -rl 'content="safe-to-close"' scripts/design/boards
   ```

2. Change the file, for example `scripts/design/boards/SafeStates.html`.
3. Make the picture, and look for faults in all boards:

   ```sh
   pipx run scripts/design/board.py SafeStates
   pipx run scripts/design/board.py --check
   ```

The picture goes to `docs/design/`, and the page itself to `target/design/SafeStates.html`, which you can open in a
browser. A board without a `picture` line gets its picture in `target/design/` too. When you change a part, every board
with that part changes: `--all` draws all pictures, and then you keep the ones that look different.

Set `CHROME` to the path of the program when the script does not find the browser.

## What is here

| Name | What it holds |
|---|---|
| `boards/` | One file for each screen. |
| `parts/` | Pieces that stand in several boards, such as the bar at the left. `<part name="..."/>` puts one in. |
| `icons.html`, `icons-lucide.html` | The icons. `<icon name="save" size="15" color="#a8a8a8"/>` puts one in. |
| `icons-kinds.html` | One icon for each kind of file, code and thing, for every list. `<icon name="kind-model" …/>` puts one in, and `from` says which one of Lucide it is, or `ours` with its name. |
| `pictures/` | The 3D views, drawings and thumbnails inside the boards. |
| `canvas.json` | The place and the title of each board in Claude Design. |
| `pictures.json` | The names that the pictures have in Claude Design. |
| `scene.html` | Draws the island of the 3D views. |
| `social.html` | The picture for links to the project, `docs/design/brand/social-preview.jpg`. `board.py --social` draws it, with `scene.jpg` inside. |

A line break followed by tabs is only there for the reader. The script takes it out, so it never adds a space to a
screen. A space at the end of a line counts.

A new board needs its file, a place in `canvas.json` (with `V2` behind its name) and the `picture` line when its
picture belongs in `docs/design/`.

`<label>` stands only around a real `<input>`, `<select>` or `<textarea>`. For a drawn value take `<span>`, because
SonarQube counts a label without a field as a fault.

## Where the pictures come from

We made all of them ourselves, with no model, texture or picture of somebody else.

- The island, the creatures, the thumbnails and the views in other weather are drawn by the code in
  `scene.html`. `before` and `after` come from its first version.
- The flat ones, `flat-*.png`, are shapes that a small script of ours drew. The script is not here,
  because any drawing program can make a new one.

A new picture goes in `pictures/` only when a board uses it.

## A new view of the island

Open `scene.html` in Chrome with the view behind it, and save a picture of the window:
`scene.html?v=edit&m=edit&w=2020&h=1200`.

| Value of `v` | What it shows |
|---|---|
| `edit`, `play`, `terrain`, `rig` | The scene while you edit, play, shape the ground or move bones. |
| `wide`, `top`, `third` | The whole island, from above, and behind the creature. |
| `empty`, `model`, `mat`, `fire` | An empty scene, one model, one material and an effect. |

`m` adds the marks of a kind of work or the weather: `edit`, `terrain`, `rig`, `phys`, `nav`, `brain`, `multi`,
`night`, `snow`, `desert`, `dusk`. The views `empty`, `model`, `mat` and `fire` need the same word in `m`. For the
thumbnails use `m=thumbs` alone.

## Claude Design

The same boards stand in Claude Design, where the owner looks at them. You do not need access to it: change the sources
here, and somebody with access brings them over. This command writes all boards in the form they have there, with their
SHA-256 in `sha256.txt`:

```sh
pipx run scripts/design/board.py --online target/design-online
```

[working.md](../../.claude/rules/working.md) has the steps.

## Work of others

- `icons-lucide.html` and most of `icons-kinds.html`: icons of [Lucide](https://lucide.dev), from `gpui-kit-assets` 1.2.0. The
  [licence](../../LICENSES/ISC.txt) is ISC.
- [three.js](https://threejs.org) 0.170.0 draws `scene.html`. The page loads it from jsDelivr.
- [Inter](https://rsms.me/inter/) and [JetBrains Mono](https://www.jetbrains.com/lp/mono/) come from Google Fonts.
- [Pillow](https://pypi.org/project/pillow/) 12.3.0 writes the pictures. pipx gets it.
- The logos of GitHub, GitLab and the Model Context Protocol belong to their owners.
