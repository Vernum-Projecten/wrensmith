// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Makes small apps and packages of the kind that each system has.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const FORMAT: &str = if cfg!(target_os = "macos") {
    "tar.gz"
} else if cfg!(windows) {
    "msi"
} else {
    "appimage"
};

/// The size of an app, so that a copy takes a moment and does not fit on a small disk.
pub(crate) const SIZE: usize = 8 * 1024 * 1024;

/// Bytes that no packer makes smaller. They differ for each version.
fn noise(version: &str) -> Vec<u8> {
    let mut state = version
        .bytes()
        .fold(0x9E37_79B9_7F4A_7C15_u64, |state, byte| {
            state.rotate_left(5) ^ u64::from(byte)
        });
    let mut noise = Vec::with_capacity(SIZE + 8);
    while noise.len() < SIZE {
        // xorshift64, from Marsaglia.
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        noise.extend_from_slice(&state.to_le_bytes());
    }
    noise
}

fn contents(version: &str) -> Vec<u8> {
    let mut contents = format!("{version}\n").into_bytes();
    contents.extend(noise(version));
    contents
}

/// The file inside the app that holds its version and the noise.
fn heart(app: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        app.join("Contents/Resources/heart")
    } else {
        app.to_owned()
    }
}

/// Makes an installed app in a folder.
pub(crate) fn app(folder: &Path, version: &str) -> Result<PathBuf, Box<dyn Error>> {
    let app = folder.join(if cfg!(target_os = "macos") {
        "Wrensmith.app"
    } else if cfg!(windows) {
        "wrensmith.exe"
    } else {
        "Wrensmith.AppImage"
    });
    #[cfg(target_os = "macos")]
    macos::place(&app, version)?;
    #[cfg(not(target_os = "macos"))]
    fs::write(&app, contents(version))?;
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt as _;
        // A disk that keeps no rights can refuse this.
        if fs::metadata(&app)?.permissions().mode() & 0o777 != 0o777 {
            fs::set_permissions(&app, fs::Permissions::from_mode(0o755))?;
        }
    }
    Ok(app)
}

/// Makes a package with an app of this version.
pub(crate) fn package(folder: &Path, version: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    let work = tempfile::tempdir_in(folder)?;
    let packed = app(work.path(), version)?;
    #[cfg(target_os = "macos")]
    return macos::archive(packed.parent().ok_or("no folder")?);
    #[cfg(not(target_os = "macos"))]
    Ok(fs::read(packed)?)
}

/// Returns the version of an app that is whole.
pub(crate) fn version_of(app: &Path) -> Result<String, Box<dyn Error>> {
    let found = fs::read(heart(app))?;
    let end = found
        .iter()
        .position(|byte| *byte == b'\n')
        .ok_or("no version")?;
    let version = String::from_utf8(found.get(..end).ok_or("no version")?.to_vec())?;
    if found != contents(&version) {
        return Err(format!("the app {version} is not whole").into());
    }
    #[cfg(target_os = "macos")]
    macos::check(app)?;
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = fs::metadata(app)?.permissions().mode();
        if mode & 0o500 != 0o500 {
            return Err(format!("nobody can start the app: {mode:o}").into());
        }
    }
    Ok(version)
}

#[cfg(target_os = "macos")]
pub(crate) mod macos {
    use std::error::Error;
    use std::fs;
    use std::path::Path;

    const TICKET: &str = "Contents/CodeResources";

    #[expect(
        clippy::disallowed_types,
        reason = "the test itself makes a package, and is not the app"
    )]
    pub(crate) fn tool(name: &str, words: &[&str]) -> Result<(), Box<dyn Error>> {
        let done = std::process::Command::new(name).args(words).output()?;
        if done.status.success() {
            return Ok(());
        }
        Err(format!(
            "{name} {words:?}: {}",
            String::from_utf8_lossy(&done.stderr)
        )
        .into())
    }

    fn text(path: &Path) -> Result<&str, Box<dyn Error>> {
        Ok(path.to_str().ok_or("no text")?)
    }

    fn frame(app: &Path, version: &str) -> Result<(), Box<dyn Error>> {
        fs::create_dir_all(app.join("Contents/MacOS"))?;
        fs::create_dir_all(app.join("Contents/Resources"))?;
        fs::copy(
            env!("CARGO_BIN_EXE_wrensmith_update_helper"),
            app.join("Contents/MacOS/wrensmith"),
        )?;
        std::os::unix::fs::symlink("heart", app.join("Contents/Resources/link"))?;
        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict>\
             <key>CFBundleExecutable</key><string>wrensmith</string>\
             <key>CFBundleIdentifier</key><string>eu.wrensmith.Test</string>\
             <key>CFBundlePackageType</key><string>APPL</string>\
             <key>CFBundleShortVersionString</key><string>{version}</string></dict></plist>"
        );
        Ok(fs::write(app.join("Contents/Info.plist"), plist)?)
    }

    /// `codesign` seals nothing on FAT and exFAT, so the app gets its seal elsewhere and moves there whole.
    pub(super) fn place(app: &Path, version: &str) -> Result<(), Box<dyn Error>> {
        let work = tempfile::tempdir()?;
        let sealed = work.path().join("Wrensmith.app");
        // As `packaging/macos/package.sh` does it, because Apple allows only three numbers.
        let numbers = version
            .split_once('-')
            .map_or(version, |(numbers, _)| numbers);
        frame(&sealed, numbers)?;
        fs::write(super::heart(&sealed), super::contents(version))?;
        tool("codesign", &["--force", "--sign", "-", text(&sealed)?])?;
        // Here the notary's ticket stands in a real app. The seal does not name it.
        fs::write(sealed.join(TICKET), "ticket")?;
        tool("ditto", &[text(&sealed)?, text(app)?])
    }

    /// Says whether the link, the rights and the ticket came along.
    pub(crate) fn has_all(app: &Path) -> Result<bool, Box<dyn Error>> {
        use std::os::unix::fs::PermissionsExt as _;
        let program = fs::metadata(app.join("Contents/MacOS/wrensmith"))?;
        Ok(program.permissions().mode() & 0o777 == 0o755
            && fs::read_link(app.join("Contents/Resources/link"))? == Path::new("heart")
            && fs::read(app.join(TICKET))? == b"ticket")
    }

    pub(super) fn check(app: &Path) -> Result<(), Box<dyn Error>> {
        tool("codesign", &["--verify", "--deep", "--strict", text(app)?])
    }

    /// Packs everything in this folder.
    pub(crate) fn archive(folder: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
        let result = tempfile::tempdir()?;
        let archive = result.path().join("package.tar.gz");
        let words = ["--no-mac-metadata", "-czf"];
        let mut words: Vec<&str> = words.to_vec();
        words.extend([text(&archive)?, "-C", text(folder)?]);
        let mut names = Vec::new();
        for entry in fs::read_dir(folder)? {
            names.push(
                entry?
                    .file_name()
                    .into_string()
                    .map_err(|name| format!("no text: {}", name.display()))?,
            );
        }
        words.extend(names.iter().map(String::as_str));
        tool("tar", &words)?;
        Ok(fs::read(archive)?)
    }
}
