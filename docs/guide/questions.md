<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Questions and answers

## Can I download it?

Yes. [Install Wrensmith](install.md) says how, on each system, and what the system can warn about. Version 0.1.0
shows the scenes of your project and plays your game. The [README](../../README.md#where-it-stands) says what works, and the
[roadmap](../roadmap.md) what follows. There are no dates.

## What will it cost?

Nothing. Wrensmith is open source under MIT or Apache-2.0, at your choice. An AI tool can cost
money. You pay its maker directly.

## Who owns the game I make?

You do. Your game is a normal Rust project, and it builds without Wrensmith.

## Do I need AI?

No. The editor is complete without it.

## Which systems does it run on?

Windows, macOS and Linux, all three from the first release. Each change is
checked on all three by computers of GitHub. A person tried version 0.1.0 on macOS only. On a real Windows or Linux
computer [your help is welcome](https://github.com/Vernum-Projecten/wrensmith/issues/83).

On Linux you need Ubuntu 24.04 or newer, or another Linux with glibc 2.39 or newer, such as Debian 13,
Linux Mint 22, Fedora or openSUSE Leap 16. Ubuntu 22.04, Linux Mint 21, Debian 12 and openSUSE Leap 15.6
are too old, and the download says so there. Each package is tried on Ubuntu 24.04 and 26.04.

It runs on Macs with Apple Silicon, and on Windows and Linux with an Intel or AMD processor (x86-64). Versions for
Windows and Linux on ARM are planned for 0.17.0. Macs with Intel and a Raspberry Pi are not supported.

## Can I use the terminal with a screen reader?

Yes, as soon as the app has the terminal, which is planned for 0.5.0. It says what a program answers. We
tried it with NVDA on Windows and with Orca on Linux. Nobody has tried VoiceOver or Narrator yet.

NVDA does not say the keys that you type in the terminal. To hear them, choose "Always" for "Speak typed
characters" in the keyboard settings of NVDA. NVDA then also says a password letter by letter while you
type it, so use headphones or switch it off before.

A password that the program hides is never said. When a program shows it in its answer, such as
"Password: hunter2", the screen reader says that line.

## Can I make games for phones or consoles?

Phones are planned. After games for Windows, macOS and Linux come the browser, then Android, then iPhone and
iPad. Bevy has some faults on new phones, so we try real ones first, and the plan can change. For iPhone
and iPad you need a Mac, or a Mac that GitHub lends you. The [roadmap](../roadmap.md) has the order.

Your game is a Bevy project, so you can already build it for these systems outside Wrensmith.

Consoles, Apple TV and visionOS are not planned. Bevy does not support them.

## Can I program without writing code?

You can build scenes without code. The rules of a game are Rust code, written by you or by an
AI tool. A visual programming language is not planned.

## Does my running game show a scene that I save?

Yes, at once, when Wrensmith started the game. A start from Wrensmith saves your open scenes first. Models and pictures do the same. When you start the game in a terminal, use
`WRENSMITH_FOLLOW=1 cargo run`, or `$env:WRENSMITH_FOLLOW = 1; cargo run` in PowerShell. Nothing is built again for it.

## How is it different from Unreal Engine, Unity or Godot?

The [comparison](../comparison.md) puts them side by side, including what Wrensmith will not
have.

## Is Wrensmith part of Bevy?

No. It is a separate project that uses Bevy.

## Was this written by AI?

Much of it, under a person's direction. Each change names the model that was used. See the
[AI policy](../../AI_POLICY.md).

## How can I help?

Tell us in the [discussions](https://github.com/Vernum-Projecten/wrensmith/discussions) what
you miss when you make games with Bevy. [Contributing](../../CONTRIBUTING.md) explains the
rest.
