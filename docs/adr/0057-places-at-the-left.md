<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0057: Each kind of work has its own place, in a bar at the left

Status: accepted, 2027-01-01. Replaces points 1, 3 and 6 of [ADR 0033](0033-open-what-you-change.md), and the mixer in
its point 4. Its point 10 replaces the message box of [ADR 0017](0017-full-editor.md) and
[ADR 0018](0018-code-editor.md).

## Context

ADR 0033 has two places at the top, Scene and Code, and opens everything else in a tab beside the scene. The owner
expects that this gets crowded: the top says "Scene" while you work on a material, the tools for moving things stand
above it, and tabs of every kind share one row.

The owner compared four ways on 1 January 2027, with our own screens:

| Way | Good | Not good |
| --- | --- | --- |
| Two places, as in ADR 0033 | Little to learn | What the top says is often not what you do |
| All places at the top | Known from Blender and Godot | Seven words push Play aside and do not fit in a small window. Nothing leads you back |
| One thing at a time | The calmest | Slow for someone who goes from a material to code and back all day |
| Places at the left | Calm and quick, and opening a thing leads you there and back | Someone new has to learn the icons, or show their names |

Renzora, an editor that is also made with Bevy, has five such places. Opening a document brings its place there
([sources](../research.md#where-other-editors-put-their-tools)).

## Decision

1. **A bar at the left has the places:** Scene, Materials, Effects, Animation, Menus, Sound, Code and
   Git. A thin line stands above Git, because you make the game in the places above it, and Git is apart from them.
2. **Something gets a place when you work on it apart from the scene and it has tools of its own.** Ground, light,
   paths and physics stay in Scene, because they need the world around them. A cutscene belongs to Animation, a template
   to Scene and the mixer to Sound. Git fits this rule too. The project settings do not, and stay a page without a place.
3. **A place appears in the release that builds it.** Nobody sees an empty one.
4. **Opening a thing brings its place.** "Back" returns to the same thing in the same scene. You still open it in the
   ways of ADR 0033: a double-click or Enter in the assets, or the button beside its name in the inspector.
5. **Each place keeps its own tabs, tools, panels and their sizes,** for each project. Undo changes what is open in the
   place. The inspector and the agent are the same two panels everywhere.
6. **The bar shows icons, and each has its name in a tip.** "Show names" puts the names below them, and is off at
   first. Only the person changes the width of the bar.
7. **The panels at the bottom open from the lower end of the same bar,** and the inspector and the agent from a narrow
   bar at the right. So the bottom has no row of tabs, and a hidden panel leaves no empty strip. They are Assets,
   Terminal, Console and Problems, and a place can add one. The terminal is the person's own shell. A panel hides with a
   minus, because nothing of it ends. An x ends or closes something.
8. **Home, the project and its branch stand at the top left,** in this order. The branch leaves the bar at the bottom.
   A cog at the far top right has a menu with the settings, the look, the text size and the layout.
9. **In a window that is too narrow** the bars give way to one button at the top with the name of the place. Its menu
   has all of them. When only the height is too small, the last places go behind "…" in the bar.
10. **Wrensmith has no text field of its own for an AI.** The Agent panel is the real terminal of the unmodified tool
    ([ADR 0003](0003-run-vendor-clis.md)), with nothing of ours in it. A button that asks says "Ask about this…". It
    puts a prepared text with the place or the problem into the prompt of the tool and shows the panel, and the person
    reads it, goes on typing and presses Enter. Without a tool on the computer such a button is not there. One line
    above the terminal says what goes along with the prompt, and has a button that leaves it out.

## Consequences

- The message box beside a selection, the window to make a model, and every button that wrote or answered for the
  person are gone. They would have been a second way to talk to a tool, without its commands, history and permission
  questions.

- Terrain as a tool of the 3D view, Create, Add and the command palette stay as ADR 0033 says.
- The app keeps one layout for each project now. It needs one for each place in it. A layout that an older
  version kept is not read, so such a project opens with the usual layout of each place
  ([ADR 0058](0058-no-old-versions-before-stable.md)).
- The bottom goes from the bar at the left to the inspector
  ([#166](https://github.com/Vernum-Projecten/wrensmith/issues/166)). `DockArea` of GPUI Kit 1.2.0 cannot do that.
  The owner's change to it ([longbridge/gpui-kit#5343](https://github.com/longbridge/gpui-kit/pull/5343)) was merged on
  31 December 2026 and has `LeftAndCenter` for it. The owner decided on 2 January 2027 to take it
  from [one commit](../engineering.md#gpui-kit-from-one-commit) of their `main` until the release that has it. People can also choose the two other ways.
- `Sidebar` of GPUI Kit 1.2.0 folds to 48 pixels at every text size and cuts its icons at 200%
  ([components](../components.md)). We use it when a release repairs that. Otherwise the bar is a column of its buttons.
- The names are hidden at the first start too, which the owner decided on 1 January 2027. So a beginner learns an icon
  from its tip, from the list of places with their names in the View menu and the command palette, and by opening things
  from the scene. A screen reader always says the name.
