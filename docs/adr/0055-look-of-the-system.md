<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0055: The look follows the system, and says where the system does not tell

Status: accepted, 2027-01-01.

## Context

People turn on more contrast, larger text or less motion for their whole computer, because they cannot use it well
without. An app that ignores this is hard or impossible to use for them (Q-18). GPUI 0.3.0 and GPUI Kit 1.2.0
read a part of it.

## Decision

1. **We take what GPUI and GPUI Kit know, and read only the rest.** `look` in `wrensmith_desktop` is the one
   place for that. It says `None` where they know it.

   | | Windows | macOS | GNOME | KDE |
   | --- | --- | --- | --- | --- |
   | Light or dark | GPUI, and ours | ours | GPUI | GPUI |
   | Contrast | ours | ours | ours | nobody can |
   | Text size | ours | no such setting for other apps | GPUI, on Wayland | GPUI, on Wayland |
   | Motion | GPUI Kit | GPUI Kit | GPUI Kit, and ours for older versions | GPUI Kit, from Plasma 6.6 |

2. **"Unknown" is a value of its own.** KDE does not tell apps which contrast it has, also in Plasma 6.7. Then
   the settings say so in plain words, and the person turns it on in Wrensmith. We read no names of colour files
   of KDE, because a name says nothing for sure.
3. **On Windows the colours of the contrast theme come too.** Somebody who chose yellow on black needs these
   colours, and Microsoft asks apps to use them. There are eight, in pairs: background with text, links and what
   is off, a selection with its text, and a button with its text. Only the two of a pair are sure to be readable
   together.
4. **On macOS we ask for the nearest of light and dark**, as Apple says. GPUI compares names, and takes each one
   that it does not know as light. More contrast has appearances of its own.
5. **The size of the text is the size of the person times the size of the system.** At 125% in Wrensmith and
   150% in Windows it is 188%. Both count, because the one is for the whole computer and the other for this app.
   Together they are never less than 75% or more than 225%. That is the most that Windows has, so nobody gets
   less than they asked their system for. The setting in Wrensmith alone still goes to 200%.
6. **A change counts while the app runs.** Windows and the desktops of Linux tell it. On macOS GPUI tells that the
   look of a window changed. The app also asks again when a window comes to the front, because Windows and macOS
   do not tell everything.
7. **The start waits for nothing.** On Linux the desktop answers over D-Bus. A thread of its own listens, and the
   app begins without strong contrast until there is an answer.
8. **The person has the last word.** "Contrast" in the settings is "As the system", "Normal" or "Strong". A file that
   says "normal" or "strong" keeps its meaning. One that says nothing follows the system now.
9. **In a contrast theme only its colours are used.**
   - A chosen row has an edge and the normal text, because GPUI Kit has one colour for links, and it would not be
     readable on the selection. GPUI Kit draws such an edge for tables only, so our lists draw it themselves, all
     with `edge_of_choice`.
   - The main button and the chosen page at the side are filled with the pair of the selection.
   - A button without a fill has the normal text, and one with a fill has the text of a button. A person can have
     made these two different.
   - What the mouse is on gets seven parts of the background and one part of the text. An item of a menu and a
     button that is on get as much of the text as still lets the text be read, up to 3 to 1. They cannot have the
     pair of the selection, because GPUI Kit draws the keys of an item in the normal text, and they have no edge. In our
     own four themes an item of a menu has the blue of a chosen row (2027-01-01, #433).
   - When the selection is hard to see on the background, as in an older theme of Windows, lines and switches have
     the colour of the text.
   - What is off is faded to half, as everywhere in GPUI Kit. It does not take the colour that the person has for
     it.
10. **With strong contrast a line says which tab is open.** All tabs have the same background then. GPUI Kit draws
   the line, and then the sign that closes a tab is readable too.
11. **The focus has a colour of its own, and it says only where the keyboard is.** GPUI Kit draws its ring with half
   of that colour, which no theme can change (`FOCUS_RING_OPACITY`). So the colour is stronger than our blue: `#93c5fd`
   in the dark look and `#111c44` in both light ones. The ring then has 3 to 1 on everything that a control stands on,
   as WCAG 2.2 asks (1.4.11). In a contrast theme it is the colour of the selection, made stronger until the ring has
   3 to 1. The chosen card in a list of cards keeps our blue.
   - We keep the ring of 3 pixels. `Theme::focus_ring` can turn it into a line of 1 pixel that nothing cuts off, and
     every button and field would be harder to see.
   - A tab has a line of 1 pixel in both cases. It has enough contrast and misses the 2 pixels of the highest level
     of WCAG 2.2 (2.4.13). The buttons in the bar at the bottom have such a line too, because the bar has no room for
     a ring.

## What we looked at

- **`AccessibilitySettings.HighContrastChanged`** of Windows fails in an app like ours ("Element not found"). A
  contrast theme changes the colours, and the event for those works.
- **`SystemParametersInfo` with `SPI_GETHIGHCONTRAST`** says the same as `AccessibilitySettings`, and needs `unsafe`.
- **`GetSysColor`** gives the same eight colours. Its page is the one that says which colours still count in
  Windows 10 and 11. `UISettings` has them beside the rest.
- **`NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification`** of macOS needs `unsafe`, and GPUI hears the
  same change already.

## Consequences

- `wrensmith_windows` also holds safe calls to Windows now ([ADR 0044](0044-one-crate-with-unsafe.md)), with the
  crate `windows` that GPUI uses.
- A test holds the contrast themes of Windows Server 2025 and 2022, read from their files, and asks the same contrast
  of them as of our own.
- **Some grey stays that nobody chose.** In a dark look GPUI Kit 1.2.0 fills fields with 30% of the colour of their
  edge. `Theme::input_background` (`src/theme/mod.rs`, line 547) works it out, and no colour of the theme changes it.
  Our fields and lists have a fill of their own. The search field of the settings, check boxes, round marks and the
  outlined buttons in the question about a folder keep the grey. Their text has more than 4.5 to 1. The edge of a menu is
  10% of the text (`POPOVER_RING_INK` in `src/styled.rs`), so it is hardly there in a contrast theme.
