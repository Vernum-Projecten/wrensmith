<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Interface code

`docs/interface.md` is the design. GPUI Kit's own guides are the reference for
code: <https://gpui-kit.com/docs/coding-guides/> and
<https://gpui-kit.com/docs/design-guides/>. Read the page for the component you
use.

Use the skill `/new-screen` for a new screen or panel, and for a large change of one.

## Structure

- Code is grouped by capability. A feature keeps its model, commands, views and dialogs
  together. There are no global `models`, `views`, `dialogs` or `commands` folders.
- A feature starts as a module of `wrensmith`. It becomes a crate `wrensmith_ui_<feature>`
  when it has its own state, lifecycle and public boundary (ADR 0031).
- The shell puts features together and holds almost no logic. A feature never depends on
  the shell or on the private parts of another feature.
- Another feature gets a small handle, an id, a command or an event. The model and its
  fields stay private.
- State of one project lives in an `Entity` of that project. A `Global` is only for what
  the whole app has once.

## State and drawing

- Depend on `gpui-kit`, which pins the GPUI version that belongs to it. Do not add
  `gpui` separately. Open windows with `gpui_kit::open_window`.
- Use a GPUI Kit component before making one. Make one only for new behaviour.
- `RenderOnce` for small reusable pieces. An `Entity` only for something with its
  own state and lifetime.
- `render` describes the screen. It never reads files, starts work, asks for focus or
  calls `notify` without a condition.
- Text that stays on screen is a `SharedString`.
- A child refers to its parent with `WeakEntity`. Keep subscriptions and tasks in
  a field of their owner, so they stop with it.
- A closure that a GPUI part keeps holds that part only weakly, or the part never goes. `WeakEntity::assert_released`
  finds it in a test, with `set_reduce_motion(true)`.
- A cached panel does not notice a change elsewhere. It observes what it shows, and
  notifies itself.
- A slow result can arrive after the project or selection changed. Give work a revision,
  and drop the result when it is old.
- An `ElementId` comes from the id of the thing. Never from its position, its label or
  chance.
- Long lists are virtual. A scroll area has one owner, and its flexible child gets
  `min_w_0()` or `min_h_0()`.

## Commands, keys and focus

- Every command is one GPUI action with a name. Menus, shortcuts, buttons and the command
  palette use that one action, with the same words and the same rule for when it is
  available.
- `docs/menus.md` is the plan for all menus. A feature that adds a command adds it there and
  to the app in the same pull request. An item without a working feature is not in the app.
- Names of actions, key contexts and panels end up in files of the user. From 1.0.0 on, a new name keeps the old one
  (`deprecated_aliases` for actions). Before that, just change it
  (ADR 0058).
- Shortcuts are made with `KeyBinding::load`, always with a key context. Shortcuts come
  before `set_menus`, and the menus are set again when shortcuts or the language change.
  `clear_key_bindings` also removes the keys of GPUI Kit, so a reload adds those again.
- A right-click menu is a `NativeMenu` made from the same `gpui_kit::Menu` items as the menu
  bar. It is the system's own menu on macOS and Windows, and drawn by GPUI on Linux, where it
  stays inside the window. A menu that opens from a button is a `DropdownMenu`.
- Focus the thing that was clicked before a `NativeMenu` opens. Its action goes to the focus.
- Call `set_window_menu` after every `set_menus`. macOS finds the Window menu by its English
  name only, so a translation would lose it.
- When the focused part disappears, the shortcuts of its window stop working. Each window
  watches `on_focus_lost` and gives the focus to `focus_lost_restore_target`.
- `remove_window()` closes without a question. Anything that closes a window with work in it
  asks first, and `on_window_should_close` asks for the close button of the system.
- A dialog with its own buttons gives the focus to its primary button, or to the first one without it, and Enter presses
  it. So a button that loses work is `danger` and never `primary`. Set the focus on the safe button and test it.
- `Tree::set_items` clears the selection. Put it back by id.
- A field that changes the project sends its command when the person is done (Enter, leaving
  the field, letting go of a slider), so that one change is one step to undo.
- An overlay takes the focus and gives it back. Escape closes the top one.

## Look and words

- Colours come from `cx.theme()`. Spacing and sizes come from the rem helpers (`p_4`,
  `gap_2`, `text_sm`), so the whole app follows the text size. Clippy refuses `px`, `rgb`,
  `rgba` and `hsla`. An exception is a real pixel edge, with the reason in `#[expect]`.
- Use the start and end helpers (`ps`, `pe`, `ms`, `me`) for left and right, so languages
  from right to left work.
- One primary button in a place where someone decides: the one that Enter presses. A
  `Link` only opens something outside the app.
- A tooltip with keys gets the plain name of a part, such as `SceneView`. With a condition such as
  `SceneView && !Input`, GPUI 0.3.0 calls itself until the app is gone.
- A test rests the pointer on each button of a new screen, also with a scene open (`show_each_tip`).
- Show what is selected with the fill of the item itself, never with a bar at its side.
- No action is only visible while the mouse is over it.
- Every button with only an icon has an `accessibility_label`, and every field has its own
  name. A tooltip or a label beside it is no name.
- A result that appears without moving the focus is a `LiveRegion`, so that a screen reader
  says it.
- `readonly` on an input does not stop a screen reader from changing it. The model refuses
  the change too.
- User-facing text comes from the translation files, one whole sentence per key. The key
  names the purpose, such as `dialog.delete_project.title`.
- A text in code is `Text::new("the.key")`, with `with` for names in it and `count` for a
  number. Keep the `Text` and make the words while drawing, so a change of language shows at
  once. A window with a translated title uses `follow_language`.
- A GPUI Kit button keeps its label on one line and cuts it off. Try each screen in the test
  language `en-XA` at the smallest window and 200% text.
- Sentence case. `…` when a command needs another step first. "Cancel" leaves without a
  change. A dialog names the thing and the result: "Delete “Roadmap”?" with "Delete".
- Copying or adapting code from Zed itself is not allowed. Much of it is GPL.

## Read the page before you build the part

GPUI Kit documents each subject at `https://gpui-kit.com/docs/<page>/`. Where a page and
the source of the pinned version differ, follow the source. `data/gpui-kit/pages.txt` has every
page with our choice. Search it for each part you build. A line with `look` names something that
may save you work.

| You build | Read |
|---|---|
| Any screen | `design-guides`, `coding-guides`, `accessibility`, `style`, `render-once`, `element_id` |
| State and work in the background | `entity`, `context`, `task`, `global` |
| Menus, shortcuts and commands | `action`, `keybinding`, `focus`, `event`, `native-extension` |
| Windows and dialogs | `window`, `multi-window` |
| Texts in the interface | `i18n`, `fonts`, `text-system`, `shared-string` |
| Icons and pictures | `assets`, `image` |
| The 3D view and other own drawing | `paint`, `element`, `geometry`, `native-extension` |
| Something that has to be fast | `fps`, `view-cache`, `animation` |
| Messages outside the window | `system-notification` |
| Tests | `test`, `driver` |
| Installers and updates | `packaging`, `auto-update` |
