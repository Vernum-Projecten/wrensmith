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
    let program = of_the_system(&path).ok_or(WhyUnknown::DidNotStart(None))?;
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
        Answer::NotFound | Answer::NotSeen | Answer::ChosenDoesNotStart(_) => {
            Err(WhyUnknown::DidNotStart(None))
        }
        Answer::NotStarted(why) => Err(WhyUnknown::DidNotStart(Some(why))),
        Answer::TookTooLong => Err(WhyUnknown::TookTooLong),
    }
}

/// Returns the folder of the SDK of Windows 10 and 11.
fn sdk(places: &Places) -> Option<PathBuf> {
    #[cfg(windows)]
    if let Some(root) = installed_root(windows_registry::LOCAL_MACHINE) {
        return Some(root);
    }
    Some(
        places
            .program_files
            .as_ref()?
            .join("Windows Kits")
            .join("10"),
    )
}

/// Returns the folder that the installer of the SDK wrote in the registry.
#[cfg(windows)]
fn installed_root(registry: &windows_registry::Key) -> Option<PathBuf> {
    [
        r"SOFTWARE\WOW6432Node\Microsoft\Windows Kits\Installed Roots",
        r"SOFTWARE\Microsoft\Windows Kits\Installed Roots",
    ]
    .into_iter()
    .find_map(|path| {
        let key = registry.open(path).ok()?;
        key.get_string("KitsRoot10").ok().map(PathBuf::from)
    })
}

/// Says whether one version of the SDK has the library that every program needs.
fn has_library(kits: &Path, folder: &str) -> bool {
    let versions = kits.join("Lib").read_dir().into_iter().flatten().flatten();
    versions
        .map(|version| version.path().join("um").join(folder).join("kernel32.lib"))
        .any(|library| library.is_file())
}

#[cfg(all(test, windows))]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
mod tests {
    use std::path::PathBuf;

    use windows_registry::{CURRENT_USER, LOCAL_MACHINE};

    use super::{has_library, installed_root};

    /// The computer that builds this test for MSVC has the SDK.
    #[test]
    fn the_registry_of_this_computer_leads_to_the_sdk() {
        let kits = installed_root(LOCAL_MACHINE);
        assert!(
            kits.as_ref().is_some_and(|kits| has_library(kits, "x64")),
            "{kits:?}"
        );
    }

    /// A part of the registry that only this test uses.
    struct Own(String);

    impl Drop for Own {
        fn drop(&mut self) {
            // It is a rest of a few bytes when this fails, and the test has its answer.
            drop(CURRENT_USER.remove_tree(&self.0));
        }
    }

    #[test]
    fn both_places_of_the_registry_count_and_the_one_for_32_bits_comes_first()
    -> windows_registry::Result<()> {
        let own = Own(format!(r"Software\Wrensmith test {}", std::process::id()));
        let registry = CURRENT_USER.create(&own.0)?;
        assert_eq!(installed_root(&registry), None);
        let place = |above: &str| {
            let path = format!(r"SOFTWARE\{above}Microsoft\Windows Kits\Installed Roots");
            registry.create(path)
        };
        let usual = place("")?;
        assert_eq!(installed_root(&registry), None, "it names no folder yet");
        usual.set_string("KitsRoot10", r"D:\Kits\10\")?;
        let found = installed_root(&registry);
        assert_eq!(found, Some(PathBuf::from(r"D:\Kits\10\")));
        place(r"WOW6432Node\")?.set_string("KitsRoot10", r"E:\Kits\10\")?;
        let found = installed_root(&registry);
        assert_eq!(found, Some(PathBuf::from(r"E:\Kits\10\")));
        Ok(())
    }
}
