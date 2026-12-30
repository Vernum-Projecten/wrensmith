// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The system and the graphics card, as a report of a problem names them.

use std::env::consts::{ARCH, OS};

use gpui_kit::{GpuSpecs, SharedString};
use sysinfo::System;

use crate::language::Text;

/// What only the system knows about the computer.
#[derive(Clone, Debug)]
pub(super) struct Computer {
    pub(super) system: SharedString,
    /// Nothing where GPUI tells it.
    pub(super) graphics_card: Option<SharedString>,
}

impl Computer {
    /// Reads files or the registry, and can wake a card that sleeps. Call it away from the
    /// interface.
    pub(super) fn read(compositor: &str) -> Self {
        Self {
            system: system(compositor),
            #[cfg(target_os = "macos")]
            graphics_card: graphics_card_of_a_mac(),
            #[cfg(not(target_os = "macos"))]
            graphics_card: None,
        }
    }
}

/// Returns the system with its version, such as `Ubuntu 26.04, Wayland, x86-64`.
fn system(compositor: &str) -> SharedString {
    named(
        OS,
        System::name().ok().as_deref(),
        System::os_version().ok().as_deref(),
        compositor,
        ARCH,
    )
}

fn named(
    os: &str,
    name: Option<&str>,
    version: Option<&str>,
    compositor: &str,
    processor: &str,
) -> SharedString {
    let name = match os {
        // It calls itself Darwin.
        "macos" => "macOS",
        "windows" => "Windows",
        // Each distribution has a name of its own.
        "linux" => name.and_then(plain).unwrap_or("Linux"),
        other => other,
    };
    let processor = match (os, processor) {
        ("macos", "aarch64") => "Apple Silicon",
        (_, "aarch64") => "ARM64",
        (_, "x86_64") => "x86-64",
        (_, other) => other,
    };
    let name = match version.and_then(plain) {
        // NOTE: sysinfo 0.40.5, `windows/system.rs`: without an answer of the registry it gives
        // `0 ()`, and `11 ()` without the number of the build.
        Some(version) if os == "windows" => match version.trim_end_matches(" ()") {
            version if version == "0" || version.starts_with("0 ") => {
                Text::new("about.version_not_known").with(&[("name", name)])
            }
            version => format!("{name} {version}").into(),
        },
        Some(version) => format!("{name} {version}").into(),
        // Some distributions never have one.
        None => name.to_owned().into(),
    };
    let parts = [name.as_str(), compositor, processor];
    let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    parts.join(", ").into()
}

/// Returns what stands between the quotes of a value in `os-release`, if anything does.
///
/// It is written as in a shell, so both kinds of quotes are right:
/// <https://www.freedesktop.org/software/systemd/man/latest/os-release.html>.
fn plain(value: &str) -> Option<&str> {
    let value = value.trim_matches(['"', '\'', ' ']);
    (!value.is_empty()).then_some(value)
}

/// Returns the graphics card with the way that GPUI draws on it.
pub(super) fn graphics_card(specs: &GpuSpecs) -> Option<SharedString> {
    // NOTE: gpui_renderer_d3d11 0.3.0 draws on Windows. On Linux, wgpu names what it uses there.
    let way = if cfg!(windows) {
        "DirectX 11"
    } else {
        specs.driver_name.as_str()
    };
    card(&specs.device_name, way)
}

fn card(name: &str, way: &str) -> Option<SharedString> {
    match (name, way) {
        ("", _) => None,
        (name, "") => Some(name.to_owned().into()),
        (name, way) => Some(format!("{name}, {way}").into()),
    }
}

/// Returns the graphics card of a Mac, which GPUI does not tell.
#[cfg(target_os = "macos")]
fn graphics_card_of_a_mac() -> Option<SharedString> {
    use objc2::rc::autoreleasepool;
    use objc2_metal::{MTLCopyAllDevices, MTLDevice};

    autoreleasepool(|_| {
        // NOTE: gpui_platform_apple 0.3.0, `MetalRenderer::create_device`: GPUI chooses its card
        // in this way.
        let all = MTLCopyAllDevices();
        let used = all
            .iter()
            .min_by_key(|device| (device.isRemovable(), !device.isLowPower()))?;
        card(&used.name().to_string(), "Metal")
    })
}

#[cfg(test)]
mod tests {
    use super::{card, named, system};

    #[test]
    fn a_system_is_named_as_people_know_it() {
        for (os, name, version, compositor, processor, wanted) in [
            (
                "macos",
                "Darwin",
                "27.2",
                "",
                "aarch64",
                "macOS 27.2, Apple Silicon",
            ),
            (
                "windows",
                "Windows",
                "11 (28000)",
                "",
                "x86_64",
                "Windows 11 (28000), x86-64",
            ),
            (
                "linux",
                "Ubuntu",
                "26.04",
                "Wayland",
                "aarch64",
                "Ubuntu 26.04, Wayland, ARM64",
            ),
        ] {
            let system = named(os, Some(name), Some(version), compositor, processor);
            assert_eq!(system, wanted);
        }
        for (name, version, wanted) in [
            (None, None, "Linux, X11, x86-64"),
            (Some(""), Some("''"), "Linux, X11, x86-64"),
            (Some("'Arch Linux'"), Some(""), "Arch Linux, X11, x86-64"),
            (Some("Debian"), Some("'14'"), "Debian 14, X11, x86-64"),
        ] {
            assert_eq!(named("linux", name, version, "X11", "x86_64"), wanted);
        }
    }

    #[test]
    fn a_windows_that_does_not_tell_its_version_is_not_called_zero() {
        for (version, wanted) in [
            ("0 ()", "Windows (version not known), x86-64"),
            ("0 (28000)", "Windows (version not known), x86-64"),
            ("11 ()", "Windows 11, x86-64"),
            ("10 (19045)", "Windows 10 (19045), x86-64"),
        ] {
            let system = named("windows", Some("Windows"), Some(version), "", "x86_64");
            assert_eq!(system, wanted);
        }
    }

    #[test]
    fn this_system_has_a_version() {
        let system = system("");
        assert!(
            system.contains(|sign: char| sign.is_ascii_digit()),
            "{system}"
        );
    }

    #[test]
    fn a_card_without_a_name_is_not_known() {
        assert_eq!(card("", "Metal"), None);
        assert_eq!(card("Example 9", "").as_deref(), Some("Example 9"));
        assert_eq!(
            card("Example 9", "Metal").as_deref(),
            Some("Example 9, Metal")
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_mac_names_its_card() {
        // A server without a screen can have none.
        if let Some(card) = super::graphics_card_of_a_mac() {
            assert!(card.ends_with(", Metal"), "{card}");
        }
    }
}
