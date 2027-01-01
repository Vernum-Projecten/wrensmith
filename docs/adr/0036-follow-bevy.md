<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0036: Keep a list of what Bevy has, and move projects along with rules

Status: accepted, 2026-12-29. The part inside the app is decided again when the first real move
works.

## Context

Bevy brings a new version with breaking changes every 3.5 to 5.3 months, and the owner asked how
we notice a change and how a project comes along. The [research](../research.md#how-bevy-changes)
found this about Bevy 0.20.1:

- A saved scene has no version. One type or value with an unknown name makes Bevy refuse the
  whole file. Bevy has no place for old names.
- Nothing in Bevy says what a value is called for people, or its unit.
- Bevy does not list 219 of its public components, and a few of those matter to people, such as the one
  that plays a sound file.
- Between Bevy 0.19.1 and 0.20.1 our tool found 143 changes that can break a project.
  Many come from one move, such as a type with a new name.

## Decision

1. **We keep our own list,** [`data/bevy/parts.toml`](https://github.com/Vernum-Projecten/wrensmith/tree/main/data/bevy). It gives each
   part that a person sees a plain name, a group, a place and the values that show first. What
   Bevy keeps for itself is in the list too, so nothing is left out by accident.
2. **We keep a file for each version** with everything that Bevy has in it. A tool writes it.
3. **A check holds the three together.** It fails on a part without a place, a name that is gone,
   a value that is not there, and a change between two saved versions without a rule. It runs on
   each pull request that touches Bevy or the list, and it fails when the app has another Bevy.
   The tool is built with every feature of Bevy that adds parts for a game. A feature that it does not use
   stands with its reason in `data/bevy/features.toml`, and the check fails on one without. A game may use those as well. Until 2026-12-30
   it used 77 of the 177 features, and nobody noticed that the ready cameras and Solari were missing.
4. **We look ahead every week** at the Bevy that is being made. This blocks nothing. A run
   that cannot build the tool fails, so somebody hears of it.
5. **Every change that breaks something gets a rule** in `data/bevy/moves/<version>.toml`: a new
   name, a value that is gone, another meaning, another start value. A version is ready for
   people when no change is without a rule.
6. **The app uses the same rules** to move a project. It works in a copy and changes the scenes
   before Bevy reads them. A new name is done by itself. When a start value changed, you choose
   between the old look and the new one. Values without a successor stay in the scene.
7. **Parts that Bevy does not list** are added to the list by us when Bevy can read them. For the
   others, such as `Atmosphere`, we write the fields ourselves.
   A part also says which features and which lines of code a game needs for it, and what a computer has to have.
   Two programs hold that against Bevy:
   - `check` reads the features from the source of Bevy, and what each of them asks from a graphics card. It fails
     when a feature or `runs_on` is missing, and when nothing says why a feature is there. For a few parts the
     source does not show it, because they are there without the feature and then do nothing. They stand in
     `does_nothing`, with the feature.
   - `prove` builds a program with each line of code exactly as a person gets it, so a plugin that Bevy does not have
     stops it. Then it starts a small game for each part that a person can add, without a window. There are three
     answers: fine, wrong, or not tried with the reason. A part is only fine when it is still there after 30 pictures,
     the game ends by its own word, the log has no warning or error that the same game without the part does not have,
     and something in Bevy reads the part on that thing. `tools/bevy-values/prove.toml` has what it needs for that: the
     thing that gets each part, a value where Bevy has none for other programs, what Bevy says when nobody did what
     `before` asks, and why a part is not tried. A reason that is no longer true fails too, and so does a part that is
     not tried without standing in `not_tried`. Parts for rays may stay out where a graphics card cannot do it, and not
     in the job at GitHub, whose driver can. A part with lines of code is tried without them as well, and then it
     may not work. Before all that, it starts some games with a mistake, and it has to find each one.
   - Each system tells Bevy what it reads, and `prove` asks for that. Bevy hides it for a system that brings parts to
     the drawing side, and for an observer. For those `prove.toml` names the system in `read_by`, and `prove` only sees
     that Bevy has a system with that name. `beside` names what else the thing has to have. Both come from reading the
     source.

   This cannot see everything. A person has to read the source for these: a unit, a `before` or a line of code about
   which Bevy says nothing when it is missing, and a picture that is wrong. A system can also read a part on a thing
   where a person still sees nothing of it, such as a colour without a shape. On 1 January 2027 we put each part of a
   thing that needs no code on up to four other things, 508 times in all. Of those, 141 still passed, with 45 parts.
   Many of them work anywhere or bring along what they need, such as a lamp. Others are only read there, and a person
   sees nothing. We looked at those by hand and wrote `beside` for the ones that we found. `alone` in `prove.toml` marks the parts that nothing reads in such a game. The tool has every feature on, so
   only `check` sees that one is missing in `needs`. What needs a graphics card that the computer lacks is not tried.
   DLSS is never built, because of its SDK. Both programs run when the list or the version of Bevy changes, and not in
   every pull request.
   For a part without a start value in Bevy, the list says which values the person gives (`choose`) and what the
   app fills in (`start`), and `check` fails when a value has neither. `prove` adds the part with what stands in
   `start`, and with values of its own for `choose`. `app` says it when the app has to add a part in another way.
8. **Code gets help, no promise.** The app shows the text of Bevy's guide beside each place, and
   the names it can change safely. The agent can do the rest, and the build and the pictures
   show the result.

## Consequences

- A new Bevy costs us work before we can offer it: names, rules and a look at old scenes.
- The tool builds Bevy, which takes minutes, so it stands outside the workspace of the app and
  runs only when it has to.
- A part of another library, such as Avian, is not in the list. It gets fields by its type, like
  a component of the game. A list for a library can follow the same form.
- What Bevy does not list comes from its source: the names, the public fields and the code of the
  start value. A component made by a macro is missed. So is a start value that changes in
  another type or function, which the code only names.
- Two types of one crate with the same short name are seen as one when Bevy lists neither. A
  choice with a new name also asks for a rule where it is the start value of another part.
- A change in what Bevy does with the same value is seen by nobody but a person who reads the
  guides, or by comparing pictures of old scenes.
- The app needs scenes from old versions as tests, from the first version on.
