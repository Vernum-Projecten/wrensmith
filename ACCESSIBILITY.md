<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Accessibility

Everyone who wants to make a game should be able to use Wrensmith. This page says what we aim
for, what works now and how you can report something that stands in your way.

This page is about version 0.1.0. It was last checked on 1 January 2027.

## What we aim for

- You can do every action with the keyboard.
- Controls have a name and a role for Narrator on Windows, VoiceOver on macOS and Orca on Linux.
- Text has a contrast of at least 4.5 to 1, and 7 to 1 in the themes with strong contrast.
- You can set the size of the interface from 75 to 200 percent, and nothing gets cut off.
- Colour is never the only sign of something.
- The interface can be translated, also to languages that you read from right to left.

These are goals from our [requirements](docs/requirements.md) and
[interface guide](docs/interface.md). Nobody has evaluated Wrensmith against a standard such as
WCAG, so we do not claim that it meets one.

## What works now

Version 0.1.0 has a list of projects, a main window with panels, menus, a command palette, settings and a 3D view. In these:

- the app tells the system the role and name of its controls, through GPUI and
  [AccessKit](https://accesskit.dev);
- automatic tests check names and roles in the main parts, the shortcuts, the contrast of the colours that we use, and that the text
  fits at 200 percent;
- you choose light, dark or strong contrast, and the size, in the View menu.

## What does not work yet

- **Screen readers:** no person has tried the app with one yet. Our tests read what the app offers
  to the system, and cannot prove what Narrator, VoiceOver or Orca says.
- **Contrast on KDE:** the app follows the contrast of macOS, Windows and GNOME. KDE tells no app which contrast it
  has, so choose strong contrast in the View menu there.
- **Pages of the settings:** with the arrow keys you see only the corners of the ring around the page that has the
  focus. Enter or Space opens it, and then its row is filled. This
  [waits for GPUI Kit](https://github.com/Vernum-Projecten/wrensmith/issues/412).
- **A press that comes too early:** a question or a message takes no click, Enter or Space in its first half second,
  so that a press for something else does not answer it. Nothing shows or says that a press was ignored. Press again.
  This counts for a screen reader too.
- **Small text:** a few labels inside components of GPUI Kit are 11 pixels at 100 percent. A larger
  interface size makes them larger too.
- **The 3D view** is a picture, and a screen reader cannot read it. The scene tree and the inspector have to offer the
  same work in text, and they are planned for 0.2.0.

## Report a barrier

Use the
[form for accessibility](https://github.com/Vernum-Projecten/wrensmith/issues/new?template=3-accessibility.yml).
Tell what you wanted to do and what was in the way. You do not have to say anything about
yourself or your health, and you do not need a picture.

A maintainer sets the priority and answers in the issue, also when there is a way around it. When
it is repaired, we ask you to try it if you like. Wrensmith is a small project, so we cannot
promise a time.

Do you want to talk about it first, or improve this page? Use
[Discussions](https://github.com/Vernum-Projecten/wrensmith/discussions) or a pull request.

## When you change the interface

People and AI tools follow the same rules:

- Follow the [interface guide](docs/interface.md) and the
  [accessibility guide of GPUI Kit](https://gpui-kit.com/docs/accessibility/). Give each control a
  keyboard route and a name, and let a test read its role and name.
- Take colours and sizes from the theme. A new pair of text and background goes in the contrast
  test.
- Look at your change at 200 percent and with strong contrast, and say in the pull request what
  you tried. Say it too when you did not try a screen reader.
- Update this page when something on it changes. The maintainers keep it, and check it before
  each release.
