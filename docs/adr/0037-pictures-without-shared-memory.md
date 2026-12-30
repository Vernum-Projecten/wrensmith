<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0037: Pictures go over a socket of their own, and messages are MessagePack

Status: accepted, 2026-12-30, on measurements on macOS, Linux and Windows. It fills in
[ADR 0012](0012-process-protocol.md).

## Context

ADR 0012 left two things open: how pictures reach the app in the finished product, and how
messages are written. Spike S1 used three pictures in shared memory and plain JSON.

Shared memory needs `unsafe` code, and [ADR 0011](0011-engineering-standards.md) keeps that out
of our crates. `memmap2` says why its functions are `unsafe`: another process can change or
shorten the memory while we read it. No check on our side can rule that out, because the engine
is that other process. So this record looks for a way without it first.

## Pictures

Two processes on one Apple M5 Pro, each line 4 seconds, with 25.6 MB for each picture of 3200
by 2000. The time runs from the start of sending until the app has the pixels in memory of its
own, which GPUI needs. It is in milliseconds, for the middle one and for the slowest 5%.

| Way | `unsafe` | macOS, 60 a second | macOS, 120 | Linux, 60 | Linux, 120 |
| --- | --- | --- | --- | --- | --- |
| Unix socket with room for 1 MiB | No | 1.7, 2.4 | 1.5, 2.4 | 3.8, 4.3 | 3.8, 5.4 |
| Unix socket as macOS gives it, 8 KiB | No | 15, 28, and only 55 arrive | 16, 33, and only 55 arrive | 6.4, 11 | 7.4, 15 |
| `ipc-channel` 0.23.2, new shared memory for each picture | In the library | 6.1, 15 | 5.3, 9.6 | 9.2, 22 | 13, 17, and only 93 arrive |
| `iceoryx2` 0.11.0 | In the library | 0.9, 1.1 | 0.9, 1.2 | 2.0, 4.5 | 1.7, 2.3 |
| Three pictures in a mapped file, as in S1 | In ours | 0.9, 1.1 | 0.9, 1.0 | 1.5, 3.0 | 2.6, 4.4 |
| `memfd` with ordinary reads and writes | No | not there | not there | 7.8, 12 | 7.0, 9.3 |

Pictures of 1280 by 800 took 0.3 ms over the socket on macOS and 0.7 ms on Linux, at both
rates. Linux ran in a virtual machine on the same computer, with 8 processors.

**We use the socket, and a named pipe on Windows.** The middle picture takes 0.6 to 0.8 ms longer
than with `iceoryx2` or a mapped file on macOS, and 1.2 to 2.3 ms longer on Linux. From an input
to its picture, S1 measured 16 ms. For that we get:

- The engine can never change memory that the app is reading.
- A picture says its own size, so nothing has to be agreed on when the view changes.
- The system throws away what was on its way when a process dies. No memory stays behind.
- The pictures have the same rights as the messages. There is no second name to protect.

It costs more of the processor: at 120 pictures a second of the large size, the app side used
about 20% of one core on macOS and 43% on Linux, where shared memory used 9% and 18%.

What we did not choose:

- **`iceoryx2`** is safe to call and nearly as fast. It keeps lists of its own in memory that
  both processes write to, so an engine that goes wild can damage the app. It also writes files in
  one place for all programs, and brings 69 packages.
- **A small crate of our own with `unsafe`** would be allowed by ADR 0011. It is the next step
  if Windows or a slow computer needs it. Only `picture/send.rs` and `picture/receive.rs` would
  change.
- **Sharing on the graphics card** needs support in GPUI, which has it on macOS only.

## Messages

Measured with a message for one move of the pointer, and with a scene of 5,000 things that each
have a place, a name and two components. Release build, same Mac.

| Encoding | Move | Scene | Write, read the scene | Old and new versions together | Hostile depth |
| --- | --- | --- | --- | --- | --- |
| `serde_json` 1.0.157 | 55 B | 2.1 MB | 2.1 ms, 3.8 ms | Yes | Refused |
| **`rmp-serde` 1.3.1, with names** | 41 B | 1.5 MB | 1.1 ms, 2.4 ms | Yes | Refused |
| `ciborium` 0.2.2 | 39 B | 1.5 MB | 1.2 ms, 5.5 ms | Yes | Refused |
| `prost` 0.14.6 | 16 B | 1.1 MB | 1.0 ms, 2.5 ms | Yes | Refused |
| `minicbor` 2.3.1 | 18 B | 1.1 MB | 1.0 ms, 2.1 ms | Yes, by its design | **Ends the process** |
| `postcard` 1.2.0 | 12 B | 0.9 MB | 0.3 ms, 1.3 ms | **No** | **Ends the process** |
| `bitcode` 0.6.9 | 14 B | 0.8 MB | 0.5 ms, 1.1 ms | **No** | **Ends the process** |

"Old and new versions together" means that an old reader takes a message with a new field, and a
new reader takes one without it. "Hostile depth" is 4 MB of values that lie in each other. A
library without a limit fills the stack, and that ends the whole process.

- **We use MessagePack with names, through `rmp-serde`.** One app works with engines of several
  ages, so the first three columns only count among those that pass the last two.
- JSON has no infinity and no "not a number", and a `f64` of the scene came back slightly
  different without a further setting. Values of a component can hold all of that.
- `prost` is as fast and smaller. It needs a second set of types in which every value can be
  missing, and code to change between the two. `bincode` was left out, because its
  page says that nobody develops it any more.
- `rmp-serde` contains no `unsafe`. Its two makers last released in December 2025, so its upkeep
  is worth watching. Replacing it means changing `wire/body.rs` and a new version of the
  protocol.

## What one input costs

Measured with `cargo run --release -p wrensmith_link --example speed`, which anybody can run:

| | macOS | Linux |
| --- | --- | --- |
| A question and its answer | 0.028 ms | 0.27 ms |
| An input and its picture, 1280 by 800 | 0.23 ms | 0.53 ms |
| An input and its picture, 3200 by 2000 | 2.1 ms | 3.5 ms |

- So one input takes about 0.014 ms from one side to the other on macOS. The time that Bevy needs
  to draw is not in here.
- An input takes no memory from the system on either side. A test counts it.
- A picture takes its own size once, in the app. The system copies it twice: out of the memory
  of the engine, and into that of the app. When the graphics card puts space between the rows, the
  engine packs them first, which is a third copy in pieces of 1 MiB.

## What a person sees

A person sees the gaps between the pictures, so the program measures them too. In CI up to two
thirds of the pictures were missing, and those that came were fast. The same happens on this Mac
in a process that macOS slows down with `taskpolicy -b`: 125 made, 23 arrived. The system wakes
the measuring engine too late there. It then made several pictures at once to catch up, and only
the newest of them is shown. Now it leaves out what it is too late for, and every picture that it
makes arrives. The program prints how late the engine woke up, so CI shows its own reason.

Systems also wake a waiting thread too late, and `Link::next_within` makes up for that, so the
engine does not have to know:

- **macOS** woke a thread on this Mac half of its waiting time too late, so 16 ms became up to
  24. The wait now goes in parts that become shorter. For large pictures at 60 a second the
  slowest 5% of the gaps went from 22.4 to 17.2 ms. On the slow runner of GitHub a wait took more
  than twice its time. Parts of 60% were too long there, so each is 30% of what is left.
- **Windows** ends a wait with a time limit at a step of its clock, and those are 15.6 ms apart.
  So 129 pictures were made in 2 seconds, where 240 were asked for. A sleep of the standard
  library uses a better clock. One more thread in the engine sleeps until the picture is due and
  then wakes the one that waits, which a message also does at once. That thread stands still
  when nobody waits.
- **Linux** was 0.07 ms late, and waits once.

We did not choose these for Windows:

- `timeBeginPeriod` makes the steps shorter for the whole process. It needs `unsafe`, it costs
  power, and Windows 11 may ignore it for a program that nobody sees.
- `CreateWaitableTimerExW` with the high resolution is what the standard library uses inside.
  Calling it ourselves would end a wait without a second thread, and needs `unsafe`.

## On the computers of GitHub

Measured in CI on 2026-12-30, run 52659287378, release build, before the repair of the waits for
Windows. Every picture that was made arrived. In milliseconds, for the middle one and the
slowest 5%:

| | `windows-latest`, Windows Server 2025 | `ubuntu-latest` |
| --- | --- | --- |
| A question and its answer | 0.10, 0.14 | 0.02, 0.07 |
| An input and its picture, 1280 by 800 | 1.1, 1.1 | 0.9, 1.2 |
| An input and its picture, 3200 by 2000 | 6.9, 7.6 | 5.0, 7.5 |
| On the way, 1280 by 800, 120 a second | 1.1, 1.2 | 0.7, 0.9 |
| On the way, 3200 by 2000, 120 a second | 5.9, 6.7 | 3.9, 4.4 |
| Gap between two, 1280 by 800, 120 a second | 15.6, 16.5 | 8.3, 8.4 |

The gap on Windows came from the clock. After the repair, in run 52663960679 of the same day, the
engine woke up 0.4 ms late there and made every picture that was asked for:

| `windows-latest`, asked for in 2 seconds | Made | Arrived | Gap, middle and slowest 5% |
| --- | --- | --- | --- |
| 1280 by 800, 60 a second: 120 | 121 | 121 | 16.6, 17.1 |
| 1280 by 800, 120 a second: 240 | 241 | 241 | 8.3, 8.9 |
| 3200 by 2000, 60 a second: 120 | 120 | 120 | 16.7, 17.8 |
| 3200 by 2000, 120 a second: 240 | 240 | 137 | 14.6, 15.7 |

The runner of that day was slower than the one before: one large picture took 14.6 ms with
nothing else to do, and 6.9 ms on the other. So the pipe is fast enough for 60 a second in every
size that we measured. Large pictures at 120 a second depend on the computer, and #83 measures
them on a real one with Windows. A view that is too large for the computer shows fewer pictures,
and always the newest.

## Consequences

- Threat T-13 is now about a socket, and the memory of the pictures is nobody else's.
- Each side has some threads that wait: four in the app and three in the engine. On
  Windows the engine has a fourth, for the clock.
- A Linux that allows less room for a socket than 1 MiB is still fast enough. With 256 KiB, all
  120 large pictures a second arrived on both systems too, a little later at worst.
