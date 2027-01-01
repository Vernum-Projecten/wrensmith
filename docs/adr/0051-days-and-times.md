<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0051: The system says how a day is written, and the app says in which language

Status: accepted, 2026-12-31.

## Context

The app writes when something was: when a project was opened, when it looked for a new version, the day of a
release. It wrote 2026-12-30, and it took the day in universal time, so that could be the day before.

People have settings for this on their computer. The language of the app is another choice: we have texts in
few languages, and a person in the Netherlands can use the app in English.

## Decision

### What comes from the system

1. **The region, the clock of 12 or 24 hours, and the calendar.** `Wishes` in `wrensmith_moment` is the one
   place that reads them.

   | | Region | Clock | Calendar |
   | --- | --- | --- | --- |
   | macOS | `NSLocale` | `NSDateFormatter`, with the template `j` | `NSLocale` |
   | Windows | `GetLocaleInfoEx`, the regional format | the short time there | the calendar there |
   | Linux | `LC_ALL`, `LC_TIME`, `LANG`, the first with a value | on GNOME `clock-format`, elsewhere as the region has it | as the region has it |

2. **The app asks again when a window comes to the front**, because a person can change these at any time.
3. **The interface waits for none of this.** macOS loads a part of itself at the first question, which took from
   4 to 221 ms. GNOME answers over D-Bus. So the app asks in another thread. On GNOME it begins with the clock
   of the region, and stops to wait for the desktop after a second. It asks only on GNOME: the portal can give
   the values of GNOME on another desktop too, where nobody chose them.
4. **The time zone.** `jiff` asks the system again after five minutes at most. The app writes the words again
   each minute, so another zone or clock shows by itself.

### What we decide

5. **The language is the one of the app**, so a day fits in the text around it. With the region it makes a
   form such as English in the Netherlands: "30 January 2027" and "14:05". Without a region, English has the
   American order, as the Unicode project has it.
6. **`icu_datetime` of the Unicode project writes it**, with the calendar of the person. In a Thai region the
   year 2027 is 2570, as in the rest of that computer.
7. **The words get longer with the time:** "Just now", "5 minutes ago", "Today at 14:05", "Yesterday at 09:12",
   "12 December", "30 January 2026". A day has its year when that is another one than now, in the calendar of
   the person. The day of a release and the one in the About window always have it.
8. **Days are those of the calendar and not 24 hours.** Less than an hour ago stays "5 minutes ago", also when
   midnight passed.
9. **A moment that did not come yet gets its day and time.** It is there because a clock was wrong. "In 5 minutes"
   helps nobody who asks for something of the past. Up to a minute counts as "Just now".
10. **The full day and time is always there too,** such as "30 January 2027 at 14:05", for a screen reader and
    for a tip that the keyboard reaches.
11. **Digits are 1234 in every language,** as in the rest of the app.
12. **What somebody copies for a report keeps 2026-12-30**, so that a report reads the same everywhere.
    Files and logs do too.

## What it costs

`icu_datetime` brings ten crates, all of the Unicode project, and makes a small program 970 kB larger, or 175 kB
packed. With the Gregorian calendar only it is 384 kB, or 91 kB packed. The data has every language. We could
make data for our own languages alone, but then each new language needs a step in the build.

## What we looked at

- **GPUI Kit** has a calendar and a field for a time, and leaves writing them to the app.
- **The formatters of each system** would give the forms of the system, and need three pieces of code, two of them
  with `unsafe`. Linux has none that knows the language of the app.
- **`icu_host_info`** of the Unicode project reads what `Wishes` reads. It is not published.
- **`icu_experimental`** writes "5 minutes ago". Its own page calls all of it unstable. Our texts have the forms
  for one and many already.
- **`GlobalizationPreferences.Clocks`** of Windows needs no `unsafe`. Its page does not say whether it follows a
  time format that the person changed.

## Consequences

- A year before 1 is written as -3761-06-30 in every language. `icu_datetime` 2.4.0 cannot write all of them.
- `wrensmith_windows` gets a module for the regional format ([ADR 0044](0044-one-crate-with-unsafe.md)).
- English in a region without an English of its own, such as Brazil, has the American order from the Unicode
  project. The clock is still the one of the person.
- A calendar that the Unicode project does not write, such as the one of Korea on Windows, gives the usual one of
  the region.
