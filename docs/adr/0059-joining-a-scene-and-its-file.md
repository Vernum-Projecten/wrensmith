<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0059: A scene and its file are joined by things and values

Status: accepted, 2027-01-02, and built ([#442](https://github.com/Vernum-Projecten/wrensmith/issues/442)). Adds to point 9 of
[ADR 0042](0042-scene-document.md).

## Context

Another program can change the file of an open scene that has unsaved work: a text editor, an AI tool, or Git. So far the
person had to give up one of the two. Most of the time both changed different things, and then both can stay.

Git joins texts by lines. In a scene that gives a wrong answer without a word: two new things at the same place look like
a conflict, and a thing that one renamed and the other points to looks like none. Unity has its Smart Merge for this
reason, which knows scenes. Godot asks whether to read the file again or to keep the scene. The sources are in
[research.md](../research.md#joining-two-changes-of-one-scene).

## Decision

1. **Three versions are compared: the common start, the open scene and the file.** The common start is what the scene last
   read from the file or wrote into it. What differs from it is a change. Without the start nobody can tell a thing that
   one added from a thing that the other deleted.
2. **A change is about a thing, its place, its name, one of its parts or one value.** A position, a rotation and a size
   are one value each, because half of one and half of the other is a place that nobody chose. A value that points to a
   thing means that thing, whatever it is called in each version. Space and the last comma mean nothing. A comment
   beside a part of a thing counts, and the list of differences does not show it.
3. **A person chooses only where both changed the same in another way:** the same value, name or place, two orders of one
   list, a thing that one deleted while the other changed it, wrote a comment in it, put something into it or points to it
   anew, a name that one took away while a new value of the other needs it, and two things that would go into each other. What both did in the same way is no question. A choice counts
   only for the contents that the person saw. When one of them changes, the question comes back. "Use
   the file" and "Save over the file" in the window count in the same way. What one changed inside a thing that the other
   deleted belongs to the question about that thing, because it goes with it.
4. **The joined scene begins with the file, and the changes of the scene go into it.** So the comments of the file stay,
   and its order too unless only the scene changed it. A new thing stays behind the thing that it stood behind. Where two
   things would have one name and a value would find the wrong one, one of them gets a number and its values follow.
5. **Keeping both is one step, and writes nothing.** Undo brings every byte back, and the file counts as changed again. Only
   a save writes. Nothing is joined while a choice is missing.
6. **The common start is what was last read from the file or written to it.** Undo of a step that took the file in leads to
   the start before it, as long as the file still has that step. "Keep both" then brings back what was undone, also edits
   that were saved after it, and the comparison says so. Redo never sets a start that the file does not have. The list of
   undo is only read for this.
7. **Two things of the scene and the file are the same only when that is sure:** the same contents, the same name, or the
   same contents under another name while only one on each side fits. Kinds of parts alone are not enough. A thing without a name is the same when at most
   one of its parts changed and no other one in its list looks as much like it. A thing that another program renamed and changed
   at once counts as deleted and added. Where the person changed that thing, it is a question, and the question names the
   new one. When the person keeps theirs, both are there.

What an agent changes with the commands of Wrensmith is a change of the scene and comes into none of this.

## Consequences

- With 5,000 things, comparing takes 45 to 100 ms and keeping both 45 to 160 ms on a Mac with Apple Silicon, in the thread
  of the desk. While the window is closed, a scene is compared again only after a pause of the person. That holds when the file lost all of them, or has 5,000 other ones, as after a change of branch in Git.
- The recovery data of 5,000 things has 1.07 MB. It leaves the start out while a step leads there. A step of "Keep both"
  keeps the start before it, so that undo can compare again. That adds about the text of the scene, 0.9 MB here, and what
  the file changed. With 5,000 other things in the file it is 4.1 MB.
- A thing without a name is recognised while one of its parts changed, and then a change on both sides is a question as
  for any other. When more of its parts changed, or two of them look alike, it counts as deleted and added. So
  does each one that changed when a list needs more than 250,000 comparisons for it, such as 500 changed ones on each
  side. A person who deleted such a thing then gets the one of the file without a question.
- When both gave one thing a name and the person chooses a name that another thing has, a new value of the other side that
  points to it finds nothing, because Bevy finds a thing only by a name of its own. The question says so.
- A comment beside a list or at the end of one is not compared. The one of the file stays.
- A scene whose steps were damaged has no start any more. Then everything that is not the same in both counts as added by
  each, so nothing is lost and things can be there twice.
- Random edits of both hold five rules: every change of either side is in the joined scene or in a question, the joined
  scene can be read, undo gives the bytes back, the changes of one alone
  stay as they are, and it makes no difference who has the scene open.

## Alternatives

- **Joining the text by lines, as `git merge-file` does:** it exists, and it knows no things.
- **Only two versions:** every difference would be a question.
- **The list of undo in place of a common start:** after a save, undo and a new edit it no longer leads to what the file had.
