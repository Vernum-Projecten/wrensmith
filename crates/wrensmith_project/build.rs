// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Puts every file in `templates/` into the library, so the app needs no folder beside it.

use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() -> Result<(), Box<dyn Error>> {
    let folder = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").ok_or("no folder")?);
    let templates = folder.join("templates");
    let mut files = Vec::new();
    gather(&templates, &mut files)?;
    files.sort();
    let mut code = String::from("pub(super) static FILES: &[(&str, &[u8])] = &[\n");
    for file in &files {
        let name = file.strip_prefix(&templates)?;
        let name = name.to_str().ok_or("a name that is no text")?;
        let file = file.to_str().ok_or("a folder that is no text")?;
        writeln!(
            code,
            "    ({:?}, include_bytes!({file:?})),",
            name.replace('\\', "/")
        )?;
    }
    code.push_str("];\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("no folder for the result")?);
    fs::write(out.join("templates.rs"), code)?;
    Ok(())
}

fn gather(folder: &Path, files: &mut Vec<PathBuf>) -> Result<(), Box<dyn Error>> {
    // Cargo looks at a folder itself for new and removed files.
    println!("cargo::rerun-if-changed={}", folder.display());
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            gather(&path, files)?;
        } else if path.file_name().is_some_and(|name| name != ".DS_Store") {
            files.push(path);
        }
    }
    Ok(())
}
