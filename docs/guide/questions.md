<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Questions and answers

## Can I download it?

No, not yet. The first parts of the app are built, and you can start them from the source code.
The [README](../../README.md#where-it-stands) says what works, and the [roadmap](../roadmap.md)
what follows. There are no dates.

## What will it cost?

Nothing. Wrensmith is open source under MIT or Apache-2.0, at your choice. An AI tool can cost
money. You pay its maker directly.

## Who owns the game I make?

You do. Your game is a normal Rust project, and it builds without Wrensmith.

## Do I need AI?

No. The editor is complete without it.

## Which systems does it run on?

Windows, macOS and Linux, all three from the first release. Each change is
checked on all three. The 3D view and the terminal were tried on macOS only so far.

On Linux you need Ubuntu 22.04 or newer, or another Linux of that age. We build the packages on 22.04,
because a program that was built on an older Linux also runs on newer ones. Each package is tried on
Ubuntu 22.04, 24.04 and 26.04. On 22.04 without a graphics card the window can stay black, and we
[work on that](https://github.com/Vernum-Projecten/wrensmith/issues/260).

## Can I make games for phones or consoles?

Wrensmith itself builds for Windows, macOS and Linux. Your game is a Bevy project, so you can
build it for other systems outside Wrensmith.

## Can I program without writing code?

You can build scenes without code. The rules of a game are Rust code, written by you or by an
AI tool. A visual programming language is not planned.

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
