// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use wrensmith_process::Programs;

use super::{Answer, Places, State, WhyUnknown, ask_there, compiler, first_version, of_the_system};

/// Microsoft keeps `vswhere.exe` here. <https://github.com/microsoft/vswhere>
const VSWHERE: &str = r"Microsoft Visual Studio\Installer\vswhere.exe";

/// Looks for the linker and the libraries that `rustup` names for Windows.
///
/// <https://rust-lang.github.io/rustup/installation/windows-msvc.html>
// NOTE: `find-msvc-tools` of the Rust project finds the same, and starts `vswhere` itself. Only
// `wrensmith_process` may start programs, so it is not used.
pub(super) fn tools(programs: &Programs, places: &Places) -> State {
    let host = compiler(programs, places).map(|compiler| compiler.host);
    if host.as_ref().is_ok_and(|host| !host.ends_with("-msvc")) {
        return State::NotUsed;
    }
    // Without Rust the usual computer counts.
    let is_arm = host.is_ok_and(|host| host.starts_with("aarch64"));
    let (compiler, folder) = if is_arm {
        ("Microsoft.VisualStudio.Component.VC.Tools.ARM64", "arm64")
    } else {
        ("Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "x64")
    };
    let mut missing = Vec::new();
    let mut version = None;
    match visual_studio(programs, places, compiler) {
        Ok(Some(found)) => version = Some(found),
        Ok(None) => missing.push("msvc".to_owned()),
        Err(why) => return State::Unknown(why),
    }
    if !sdk(places).is_some_and(|kits| has_library(&kits, folder)) {
        missing.push("windows-sdk".to_owned());
    }
    if missing.is_empty() {
        State::Found(version)
    } else {
        State::Missing(missing)
    }
}

/// Returns the version of the newest Visual Studio with this component, or nothing.
fn visual_studio(
    programs: &Programs,
    places: &Places,
    component: &'static str,
) -> Result<Option<String>, WhyUnknown> {
    let path = places.program_files.as_ref().map(|folder| {
        // The parts one by one, so that the tests can run on another system.
        VSWHERE
            .split('\\')
            .fold(folder.clone(), |path, name| path.join(name))
    });
    // It comes with the installer of Visual Studio, so without it there is no Visual Studio.
    let Some(path) = path.filter(|path| path.is_file()) else {
        return Ok(None);
    };
    let program = of_the_system(&path).ok_or(WhyUnknown::DidNotStart)?;
    let arguments = [
        "-latest",
        "-products",
        "*",
        "-requires",
        component,
        "-property",
        "installationVersion",
        "-utf8",
    ];
    match ask_there(programs, places, program, &arguments) {
        Answer::Said { ended, text, .. } if ended.went_well() => match text.trim() {
            "" => Ok(None),
            line => first_version(line)
                .map(Some)
                .ok_or(WhyUnknown::StrangeAnswer),
        },
        Answer::Said { .. } => Err(WhyUnknown::StrangeAnswer),
        Answer::NotFound | Answer::NotStarted => Err(WhyUnknown::DidNotStart),
        Answer::TookTooLong => Err(WhyUnknown::TookTooLong),
    }
}

/// Returns the folder of the SDK of Windows 10 and 11.
fn sdk(places: &Places) -> Option<PathBuf> {
    #[cfg(windows)]
    for path in [
        r"SOFTWARE\WOW6432Node\Microsoft\Windows Kits\Installed Roots",
        r"SOFTWARE\Microsoft\Windows Kits\Installed Roots",
    ] {
        let root = windows_registry::LOCAL_MACHINE
            .open(path)
            .and_then(|key| key.get_string("KitsRoot10"));
        if let Ok(root) = root {
            return Some(root.into());
        }
    }
    Some(
        places
            .program_files
            .as_ref()?
            .join("Windows Kits")
            .join("10"),
    )
}

/// Says whether one version of the SDK has the library that every program needs.
fn has_library(kits: &Path, folder: &str) -> bool {
    let versions = kits.join("Lib").read_dir().into_iter().flatten().flatten();
    versions
        .map(|version| version.path().join("um").join(folder).join("kernel32.lib"))
        .any(|library| library.is_file())
}
