// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Gives the fonts of the app a family name that no other font has, and lets their letters keep their form.
//!
//! On Linux, GPUI puts our fonts in one list with the installed ones. An installed font with
//! the same name comes first there, so another version of it would draw the app. The files in
//! `fonts/` stay as their makers published them, and the program gets a renamed copy.
//!
//! The files hold instructions of an autohinter, which move each letter to whole pixels. At 13 pixels, our normal
//! text, that makes the letters a pixel too tall on Windows and Linux. macOS never uses them.
//!
//! The form of a font file: <https://learn.microsoft.com/typography/opentype/spec/otff>.

use std::error::Error;
use std::path::Path;
use std::{env, fs};

/// The family in the file, our family, and the files.
const FAMILIES: [(&str, &str, [&str; 4]); 2] = [
    (
        "Inter",
        "Wrensmith Sans",
        [
            "Inter-Regular",
            "Inter-Medium",
            "Inter-SemiBold",
            "Inter-Italic",
        ],
    ),
    (
        "JetBrains Mono",
        "Wrensmith Mono",
        [
            "JetBrainsMono-Regular",
            "JetBrainsMono-Bold",
            "JetBrainsMono-Italic",
            "JetBrainsMono-BoldItalic",
        ],
    ),
];

/// The names that a system finds a font by: family, unique name, full name, name for
/// PostScript, typographic family, and the family that Windows can group the weights by.
/// The copyright, the licence and the trademark stay.
const NAMES: [u16; 6] = [1, 3, 4, POSTSCRIPT, 16, 21];

/// This name has no spaces. <https://learn.microsoft.com/typography/opentype/spec/name#name-ids>
const POSTSCRIPT: u16 = 6;

/// The size of the start of the file, and of what it says about each table.
const HEADER: usize = 12;
const ENTRY: usize = 16;

/// The sum of a whole file, less the number that makes it so.
const WHOLE_FILE: u32 = 0xB1B0_AFBA;

/// Tells the system to leave the instructions of every letter out: `PUSHB[1] 1 1`, `INSTCTRL`.
/// <https://learn.microsoft.com/typography/opentype/spec/tt_instructions>
const NO_INSTRUCTIONS: [u8; 4] = [0xB1, 1, 1, 0x8E];

/// Asks Windows for smooth letters at every size, and for none that is moved to whole pixels.
/// <https://learn.microsoft.com/typography/opentype/spec/gasp>
const SMOOTH: [u8; 8] = [0, 1, 0, 1, 0xFF, 0xFF, 0, 0x0A];

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Writes the renamed fonts to the folder of the build.
pub(crate) fn write() -> Result<()> {
    println!("cargo::rerun-if-changed=fonts");
    let folder = env::var("OUT_DIR")?;
    for (family, ours, files) in FAMILIES {
        for file in files {
            let font = fs::read(format!("fonts/{file}.ttf"))?;
            let font = renamed(&font, family, ours).map_err(|error| format!("{file}: {error}"))?;
            fs::write(Path::new(&folder).join(format!("{file}.ttf")), font)?;
        }
    }
    Ok(())
}

fn renamed(font: &[u8], family: &str, ours: &str) -> Result<Vec<u8>> {
    let count = number(font, 4)?;
    let mut start = part(font, 0, HEADER + count * ENTRY)?.to_vec();
    let mut tables = Vec::new();
    let mut head = None;
    for entry in (0..count).map(|index| HEADER + index * ENTRY) {
        let tag = part(font, entry, 4)?;
        let table = part(font, long(font, entry + 8)?, long(font, entry + 12)?)?;
        let mut table = match tag {
            b"name" => names(table, family, ours)?,
            b"prep" => NO_INSTRUCTIONS.to_vec(),
            b"gasp" => SMOOTH.to_vec(),
            _ => table.to_vec(),
        };
        let place = start.len() + tables.len();
        if tag == b"head" {
            // The number for the whole file counts as zero until the file is there.
            put(&mut table, 8, 0)?;
            head = Some(place);
        }
        let length = table.len();
        table.resize(length.next_multiple_of(4), 0);
        put(&mut start, entry + 4, sum(&table))?;
        put(&mut start, entry + 8, u32::try_from(place)?)?;
        put(&mut start, entry + 12, u32::try_from(length)?)?;
        tables.extend(table);
    }
    start.extend(tables);
    let whole = WHOLE_FILE.wrapping_sub(sum(&start));
    put(&mut start, head.ok_or("no head table")? + 8, whole)?;
    Ok(start)
}

/// Returns the table with the names of the font, with our family in place of its own.
fn names(table: &[u8], family: &str, ours: &str) -> Result<Vec<u8>> {
    const RECORD: usize = 12;
    if number(table, 0)? != 0 {
        return Err("a form of the names that this does not know".into());
    }
    let count = number(table, 2)?;
    let texts = number(table, 4)?;
    let mut start = part(table, 0, 6 + count * RECORD)?.to_vec();
    let mut all = Vec::new();
    let mut found = false;
    for record in (0..count).map(|index| 6 + index * RECORD) {
        let text = part(
            table,
            texts + number(table, record + 10)?,
            number(table, record + 8)?,
        )?;
        // Only the old names for a Mac have one byte for a letter.
        let wide = number(table, record)? != 1;
        let name = u16::try_from(number(table, record + 6)?)?;
        let mut text = text.to_vec();
        if NAMES.contains(&name) {
            let form = |name: &str| -> Vec<u8> {
                if wide {
                    name.encode_utf16().flat_map(u16::to_be_bytes).collect()
                } else {
                    name.as_bytes().to_vec()
                }
            };
            let short = (family.replace(' ', ""), ours.replace(' ', ""));
            let is_short = name == POSTSCRIPT || !replace(&mut text, &form(family), &form(ours));
            found |= !is_short || replace(&mut text, &form(&short.0), &form(&short.1));
        }
        put_number(&mut start, record + 8, text.len())?;
        put_number(&mut start, record + 10, all.len())?;
        all.extend(text);
    }
    if !found {
        return Err(format!("no name with {family}").into());
    }
    let place = start.len();
    put_number(&mut start, 4, place)?;
    start.extend(all);
    Ok(start)
}

/// Replaces the first place where `from` stands, and returns whether there was one.
fn replace(text: &mut Vec<u8>, from: &[u8], to: &[u8]) -> bool {
    let place = text.windows(from.len()).position(|part| part == from);
    if let Some(place) = place {
        text.splice(place..place + from.len(), to.iter().copied());
    }
    place.is_some()
}

fn part(data: &[u8], start: usize, length: usize) -> Result<&[u8]> {
    let end = start.checked_add(length).ok_or("a part that is too long")?;
    Ok(data.get(start..end).ok_or("the file is too short")?)
}

fn number(data: &[u8], place: usize) -> Result<usize> {
    Ok(u16::from_be_bytes(part(data, place, 2)?.try_into()?).into())
}

fn long(data: &[u8], place: usize) -> Result<usize> {
    let long = u32::from_be_bytes(part(data, place, 4)?.try_into()?);
    Ok(usize::try_from(long)?)
}

fn put_number(data: &mut [u8], place: usize, value: usize) -> Result<()> {
    write_at(data, place, &u16::try_from(value)?.to_be_bytes())
}

fn put(data: &mut [u8], place: usize, value: u32) -> Result<()> {
    write_at(data, place, &value.to_be_bytes())
}

fn write_at(data: &mut [u8], place: usize, bytes: &[u8]) -> Result<()> {
    let to = data.get_mut(place..place + bytes.len());
    to.ok_or("the file is too short")?.copy_from_slice(bytes);
    Ok(())
}

/// Returns the sum that a font file keeps for a table. The length is a multiple of four.
fn sum(data: &[u8]) -> u32 {
    let longs = data.as_chunks::<4>().0.iter();
    longs.fold(0, |sum, long| sum.wrapping_add(u32::from_be_bytes(*long)))
}
