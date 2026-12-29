---
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
paths: ["crates/wrensmith/**", "crates/wrensmith_terminal/**"]
---

# Interface code

`docs/interface.md` is the design. GPUI Kit's own guides are the reference for
code: <https://gpui-kit.com/docs/coding-guides/> and
<https://gpui-kit.com/docs/design-guides/>. Read the page for the component you
use.

- Depend on `gpui-kit`, which pins the GPUI version that belongs to it. Do not add
  `gpui` separately.
- Use a GPUI Kit component before making one. Make one only for new behaviour.
- `RenderOnce` for small reusable pieces. An `Entity` only for something with its
  own state and lifetime.
- `render` describes the screen. It never reads files, starts work or calls
  `notify` without a condition.
- Text that stays on screen is a `SharedString`.
- A child refers to its parent with `WeakEntity`. Keep subscriptions and tasks in
  a field of their owner, so they stop with it.
- Every action is a GPUI action with a name. Menus, shortcuts, buttons and the
  command palette use that one action.
- Colours, spacing and type come from the theme. No fixed values in views.
- Long lists are virtual.
- User-facing text comes from the translation files.
- Copying or adapting code from Zed itself is not allowed. Much of it is GPL.

## Read the page before you build the part

GPUI Kit documents each subject at `https://gpui-kit.com/docs/<page>/`. Where a page and
the source of the pinned version differ, follow the source.

| You build | Read |
|---|---|
| Any screen | `design-guides`, `coding-guides`, `accessibility` |
| State and work in the background | `entity`, `context`, `task`, `global` |
| Menus, shortcuts and commands | `action`, `keybinding`, `focus`, `event` |
| Windows and dialogs | `window`, `multi-window` |
| Texts in the interface | `i18n`, `fonts`, `text-system`, `shared-string` |
| Icons and pictures | `assets`, `image` |
| The 3D view and other own drawing | `paint`, `element`, `geometry`, `native-extension` |
| Something that has to be fast | `fps`, `view-cache`, `animation` |
| Messages outside the window | `system-notification` |
| Tests | `test`, `driver` |
| Installers and updates | `packaging`, `auto-update` |
