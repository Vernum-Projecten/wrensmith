<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0026: Working together through Git first, live sessions later

Status: accepted, 2026-12-29. Point 4 is a sketch, and gets its own record if testers ask
for live sessions.

## Context

The owner asked whether people should be able to edit one project together live, without
a server of ours. Other tools do it in different ways, see the
[research](../research.md#working-together).

- Unreal has it built in. One computer runs a small server for the local network or a
  private network. The changes stay in the session until someone saves them.
- For Unity and Godot, add-ons do it, mostly with one person as the host.
- JetBrains is ending Code With Me. It says the demand has moved elsewhere and the
  upkeep takes ongoing work.

Most work on a game happens at different times. Two people changing the same scene in
Git, and getting it back together, is the more common problem.

## Decision

1. Git is the way to work together. A scene is merged thing by thing, so two people can
   change different things in one scene (GIT-3). This is part of the first public release.
   For that, every thing in a scene file has a name or id that stays the same and that a
   person can read.
2. No live sessions are built before the public release.
3. We run no server and have no accounts. That stays true for live sessions.
4. If testers show a need, a live session works like this:
   - One person is the host, with the real project on their computer. The host invites
     others with a code and lets each person in.
   - Every edit is already a command ([ADR 0020](0020-commands-and-undo.md)). Guests send
     commands to the host, who puts them in order and sends them to everyone.
   - The thing you have selected is locked for others. You see their selection and view.
   - Only the host saves. The others get the result through Git.
   - Each person uses their own AI tool and subscription.
5. The computers connect directly and encrypted. `iroh` is the first library to test.

## Consequences

- Commands carry their author and stable names for things from the start. That costs
  little and keeps this possible.
- A direct connection fails on some networks. Then a relay passes on the encrypted data.
  That relay is a server of someone: public ones, or one that a team runs. We tell the
  user when it is used.
- When the host leaves, the session ends.
- Building a project runs its code, so joining a session needs the same trust as opening
  someone's project. Changed code from a guest is shown to the host before it is built.
