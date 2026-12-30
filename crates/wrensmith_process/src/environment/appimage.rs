// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStringExt as _;
use std::path::{Path, PathBuf};

use super::Environment;

/// The variables that the runtime of an `AppImage` sets for the program inside it.
///
/// <https://docs.appimage.org/packaging-guide/environment-variables.html>
const OF_THE_RUNTIME: [&str; 4] = ["APPIMAGE", "APPDIR", "OWD", "ARGV0"];

/// Takes out everything that an `AppImage` added for the program inside it.
///
/// `AppRun` puts folders of the image in front of lists such as `PATH`, `LD_LIBRARY_PATH` and
/// `XDG_DATA_DIRS`. Every entry inside the image goes, in whichever variable it stands, and
/// what the user had stays.
///
/// `home` is the home folder that the system knows. An `AppImage` with a folder for its own
/// settings beside it gets another `HOME`, and the tools of the user would not find theirs.
pub(super) fn clean(environment: &mut Environment, home: Option<&Path>) {
    let image = environment.get("APPIMAGE").map(OsStr::to_os_string);
    let folder = environment
        .get("APPDIR")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute() && folder.components().count() > 2);
    if let Some(folder) = &folder {
        remove_entries_inside(environment, folder);
    }
    if let Some(image) = image {
        let beside = |ending: &str| {
            let mut path = image.clone();
            path.push(ending);
            path
        };
        if environment.get("HOME") == Some(beside(".home").as_os_str()) {
            match home {
                Some(home) => environment.set("HOME", home),
                None => environment.remove("HOME"),
            }
        }
        if environment.get("XDG_CONFIG_HOME") == Some(beside(".config").as_os_str()) {
            environment.remove("XDG_CONFIG_HOME");
        }
    }
    if folder.is_some() || environment.get("APPIMAGE").is_some() {
        for name in OF_THE_RUNTIME {
            environment.remove(name);
        }
    }
}

fn remove_entries_inside(environment: &mut Environment, folder: &Path) {
    let changed: Vec<(OsString, Option<OsString>)> = environment
        .iter()
        .filter_map(|(name, value)| {
            let entries: Vec<&[u8]> = value.as_encoded_bytes().split(|b| *b == b':').collect();
            let inside = |entry: &[u8]| is_inside(entry, folder);
            if !entries.iter().any(|entry| inside(entry)) {
                return None;
            }
            // `AppRun` leaves an empty entry when the user had none. In a list of libraries
            // that means the current folder, so it goes as well.
            let kept: Vec<&[u8]> = entries
                .into_iter()
                .filter(|entry| !entry.is_empty() && !inside(entry))
                .collect();
            let value = (!kept.is_empty()).then(|| joined(&kept));
            Some((name.to_os_string(), value))
        })
        .collect();
    for (name, value) in changed {
        match value {
            Some(value) => environment.set(name, value),
            None => environment.remove(name),
        }
    }
}

fn is_inside(entry: &[u8], folder: &Path) -> bool {
    let folder = folder.as_os_str().as_encoded_bytes();
    let folder = folder.strip_suffix(b"/").unwrap_or(folder);
    entry
        .strip_prefix(folder)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(b"/"))
}

fn joined(entries: &[&[u8]]) -> OsString {
    OsString::from_vec(entries.join(&b':'))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const IMAGE: &str = "/tmp/.mount_WrensmAbCdEf";

    fn environment(variables: &[(&str, &str)]) -> Environment {
        variables
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
            .collect()
    }

    #[test]
    fn what_the_image_added_is_gone_and_what_the_user_had_stays() {
        let mut inside = environment(&[
            ("APPIMAGE", "/home/me/Wrensmith.AppImage"),
            ("APPDIR", IMAGE),
            ("OWD", "/home/me"),
            ("ARGV0", "./Wrensmith.AppImage"),
            (
                "PATH",
                "/tmp/.mount_WrensmAbCdEf/usr/bin/:/tmp/.mount_WrensmAbCdEf/bin/:/usr/bin:/home/me/bin",
            ),
            ("LD_LIBRARY_PATH", "/tmp/.mount_WrensmAbCdEf/usr/lib/:"),
            (
                "XDG_DATA_DIRS",
                "/tmp/.mount_WrensmAbCdEf/usr/share/:/usr/share",
            ),
            ("PYTHONHOME", "/tmp/.mount_WrensmAbCdEf/usr/"),
            ("LANG", "nl_NL.UTF-8"),
        ]);
        clean(&mut inside, None);
        let outside = environment(&[
            ("PATH", "/usr/bin:/home/me/bin"),
            ("XDG_DATA_DIRS", "/usr/share"),
            ("LANG", "nl_NL.UTF-8"),
        ]);
        assert_eq!(inside, outside);
    }

    #[test]
    fn libraries_that_the_user_set_stay() {
        let mut inside = environment(&[
            ("APPDIR", IMAGE),
            (
                "LD_LIBRARY_PATH",
                "/tmp/.mount_WrensmAbCdEf/usr/lib:/opt/cuda/lib",
            ),
        ]);
        clean(&mut inside, None);
        assert_eq!(inside, environment(&[("LD_LIBRARY_PATH", "/opt/cuda/lib")]));
    }

    #[test]
    fn a_folder_that_only_looks_like_the_image_stays() {
        let near = environment(&[("PATH", "/tmp/.mount_WrensmAbCdEfg/bin")]);
        let mut inside = near.clone();
        inside.set("APPDIR", IMAGE);
        clean(&mut inside, None);
        assert_eq!(inside, near);
    }

    #[test]
    fn a_wrong_folder_of_the_image_cannot_empty_the_path() {
        for wrong in ["/", "", "relative", "/usr"] {
            let mut inside = environment(&[("APPDIR", wrong), ("PATH", "/usr/bin:/bin")]);
            clean(&mut inside, None);
            assert_eq!(inside.get("PATH"), Some(OsStr::new("/usr/bin:/bin")));
        }
    }

    #[test]
    fn a_home_folder_of_the_image_becomes_the_one_of_the_user() {
        let mut inside = environment(&[
            ("APPIMAGE", "/opt/W.AppImage"),
            ("HOME", "/opt/W.AppImage.home"),
            ("XDG_CONFIG_HOME", "/opt/W.AppImage.config"),
        ]);
        clean(&mut inside, Some(Path::new("/home/me")));
        assert_eq!(inside, environment(&[("HOME", "/home/me")]));
    }

    #[test]
    fn without_an_image_nothing_changes() {
        let before = environment(&[("PATH", "/usr/bin::/bin"), ("LD_LIBRARY_PATH", "/opt/lib")]);
        let mut after = before.clone();
        clean(&mut after, Some(Path::new("/home/me")));
        assert_eq!(before, after);
    }

    proptest! {
        #[test]
        fn no_entry_of_the_image_is_ever_left(
            entries in prop::collection::vec("(/tmp/\\.mount_WrensmAbCdEf)?(/[a-z]{1,4}){0,3}/?", 0..8),
        ) {
            let mut inside = environment(&[("APPDIR", IMAGE), ("LIST", &entries.join(":"))]);
            clean(&mut inside, None);
            let left = inside.get("LIST").map(|list| list.to_string_lossy().into_owned());
            prop_assert!(!left.unwrap_or_default().contains(IMAGE));
        }
    }
}
