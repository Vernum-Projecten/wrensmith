<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0052: Games for the browser and for phones, with the tools of each platform

Status: accepted, 2026-12-31. The owner chose the platforms, their order and the start of a game. Points 6 to 9 are a plan until a game ran on
real phones ([#328](https://github.com/Vernum-Projecten/wrensmith/issues/328),
[#329](https://github.com/Vernum-Projecten/wrensmith/issues/329)). Changes the number of releases in
[ADR 0045](0045-many-small-releases.md).

## Context

The owner asked whether people can make games for phones from our interface. Until now the plan had Windows, macOS and Linux only.

Bevy 0.20.1 supports the web, Android and iOS, and has an example for each. It has no settings for them, and no tool that makes a
package for a store. Several new phones have open graphics faults. The keyboard on the screen, controllers, safe areas and saved settings are missing
on phones. The makers of consoles give their tools only under a confidential contract. The
[research](../research.md#games-for-the-web-phones-and-headsets) has the sources. Nothing was tried on a device yet.

Two of our rules count here. A person can build a game without Wrensmith, and a project holds only its own code. And a signing key is as
private as the sign-in of an AI tool ([ADR 0004](0004-no-credentials.md)).

## Decision

1. **The browser comes first, then Android, then iPhone and iPad.** Each is a release of its own after the finished game for Windows, macOS and
   Linux: 0.13.0, 0.14.0 and 0.15.0. The browser is first because it needs no account, no key and no special computer.
2. **When real phones show faults of Bevy that we cannot avoid, that release moves behind 1.0.0.** 1.0.0 does not wait for it.
3. **Headsets come after 1.0.0,** through an add-on for Bevy.
4. **Consoles, Apple TV and visionOS are left out.** The [comparison](../comparison.md) and the questions in the guide say so.
5. **A game starts in `src/lib.rs`,** in a function `main` with `#[bevy_main]`. `src/main.rs` only calls it. A phone starts a game from its
   library. New projects have this from now on ([#327](https://github.com/Vernum-Projecten/wrensmith/issues/327)). The call of
   [ADR 0046](0046-engine-with-the-game.md) stands at the beginning of that function. A project that has only `main.rs` still opens, builds and plays.
6. **The official tools do the work:** Cargo, `wasm-bindgen`, `cargo-ndk`, Gradle, `adb` and Xcode. We have no fork of Bevy and no build server.
   iOS is built on a Mac, of the person or of GitHub, because Apple's agreement allows Xcode on no other computer.
7. **`platforms/android` and `platforms/ios` belong to the game and stand in its Git.** They hold settings, and no code of ours. The app makes them when a
   person switches the platform on, and shows them first. A later change, such as a new rule of a store, comes as a proposal with a
   comparison, as in [ADR 0036](0036-follow-bevy.md). The official commands in a terminal always build the game.
8. **Wrensmith never asks for a key or a password, and never opens a key file.** It makes a package without a signature. Signing runs in the terminal,
   in Xcode or in the person's own GitHub. An agent can build and play, and never sign or upload.
9. **Each platform has its own processed pictures and sounds,** because Bevy chooses one kind of compression for a whole run.

## Consequences

- "Work together" becomes 0.16.0 and "Ready for everyone" 0.17.0. There are eighteen releases up to 1.0.0, so 1.0.0 comes later.
- The stores change their rules each year. This work never ends.
- We need real phones and people who try games on them. A simulator is not enough: Bevy draws differently there.
- What Bevy lacks on phones waits for Bevy or for an add-on, and the app says so before a build.
- Of ours, a finished game still has at most `wrensmith_loader` and `wrensmith_bsn`. The check has to look at the target of the build.
- The settings of a game, the quality of assets and the controls have a place for platforms and for touch from their first version.

## Alternatives

- **Make the folders for Android and iOS again for each build, outside Git,** as Expo does. Then nobody could build the game without Wrensmith.
- **`cargo-mobile2`.** Its makers support it for Tauri only.
- **`cargo-apk`.** Bevy calls it deprecated, and it cannot use `GameActivity`, which Bevy advises.
- **`xtool`,** which builds iOS apps on Linux and Windows. By our reading it goes against Apple's agreement. An AI read that and is no lawyer.
- **Leave phones out.** People would have to leave the editor for the last step of their game.
