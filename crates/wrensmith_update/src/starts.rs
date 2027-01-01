// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Counts the starts that never showed a window, and then helps with a message of the system.

use std::path::Path;
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, SystemTime};
use std::{fs, io};

use semver::Version;
use serde::{Deserialize, Serialize};
use wrensmith_process::Programs;
use wrensmith_project::{Access, save};

use crate::keeper::Keeper;
use crate::problem::Cause;
use crate::{Source, system, versions};

/// The message comes after so many starts without a window.
const ENOUGH: u32 = 2;

/// So long the message waits for the name of the newest version.
const PATIENCE: Duration = Duration::from_secs(8);

/// Behind it stands a version, because the newest release can be one that is older.
const RELEASES: &str = "https://github.com/Vernum-Projecten/wrensmith/releases/tag/v";

const TITLE: &str = "Wrensmith";

/// Counts the starts of this version that showed no window.
#[derive(Debug)]
#[must_use = "the count only goes back when `Starts::opened` is called"]
pub struct Starts {
    file: std::path::PathBuf,
    version: Version,
    /// Those before this one.
    before: u32,
}

/// Says what to do after the message.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Help {
    /// The app starts as always.
    Start,
    /// The person wanted the page with the downloads, and it is open. So the app ends.
    End,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Count {
    version: Option<Version>,
    without_a_window: u32,
}

impl Starts {
    /// Counts this start, with the folder of the app for its data. Call it as soon as it is known that no other app
    /// runs or starts, and before anything that can fail.
    ///
    /// A person who starts a slow app three times has three starts, and only the first one opens a window.
    pub fn begin(data: &Path, version: Version) -> Self {
        let file = data.join("starts.json");
        // NOTE: our own design; a count that is lost only makes the message come later.
        let count = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Count>(&bytes).ok())
            .filter(|count| count.version.as_ref() == Some(&version))
            .unwrap_or_default();
        let starts = Self {
            file,
            version,
            before: count.without_a_window,
        };
        starts.write(starts.before.saturating_add(1));
        starts
    }

    /// Sets the count back. Call it when a window shows.
    pub fn opened(&self) {
        self.write(0);
    }

    /// Says whether the last starts showed no window, so that the person needs help.
    #[must_use]
    pub const fn need_help(&self) -> bool {
        self.before >= ENOUGH
    }

    /// Shows a message of the system, and opens the page with the downloads when the person wants that. It
    /// waits for the person.
    ///
    /// It never keeps anybody out. When nobody can be asked, the page opens and the app starts. After
    /// [`Help::End`] the next start begins to count again, because the person may have repaired the app.
    ///
    /// The message names the newest version when `source` is given, which a person can turn off (Q-7).
    #[must_use]
    pub fn help(&self, source: Option<Source>, programs: &Programs) -> Help {
        let newer = source.and_then(|source| self.newer(source, programs));
        let page = format!("{RELEASES}{}", newer.as_ref().unwrap_or(&self.version));
        let answer = ask(&self.text(newer.as_ref(), &page), programs);
        if matches!(answer, Ok(false)) {
            return Help::Start;
        }
        if let Err(error) = open_page(&page, programs) {
            tracing::warn!(error, "the page with the downloads did not open");
            return Help::Start;
        }
        if let Err(error) = answer {
            tracing::warn!(error, "nobody could be asked about the starts");
            return Help::Start;
        }
        self.write(0);
        Help::End
    }

    /// Returns a newer version that can start on this system.
    fn newer(&self, source: Source, programs: &Programs) -> Option<Version> {
        let (sender, answer) = channel();
        thread::Builder::new()
            .name("newest".into())
            .spawn(move || {
                let newest = versions::newest(&source, Keeper::App, SystemTime::now());
                drop(sender.send(newest));
            })
            .ok()?;
        let (newest, _) = answer.recv_timeout(PATIENCE).ok()?.ok()?;
        let fits = system::fits(newest.oldest.as_deref(), programs);
        (newest.version > self.version && newest.package.is_some() && !fits.is_no())
            .then_some(newest.version)
    }

    fn text(&self, newer: Option<&Version>, page: &str) -> String {
        let offer = newer.map_or_else(
            || format!("You can install version {} again.", self.version),
            |version| format!("Version {version} is newer and may work."),
        );
        format!(
            "Wrensmith showed no window the last times that it started. {offer} \
             Your projects and settings stay as they are.\n\nOpen the page with the downloads?\n{page}"
        )
    }

    fn write(&self, without_a_window: u32) {
        let count = Count {
            version: Some(self.version.clone()),
            without_a_window,
        };
        let saved = serde_json::to_vec(&count)
            .map_err(io::Error::from)
            .and_then(|bytes| save(&self.file, &bytes, Access::OnlyUser).map_err(io::Error::other));
        if let Err(error) = saved {
            tracing::warn!(%error, "this start is not counted");
        }
    }
}

/// Asks with a dialog of Windows: <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-messageboxw>
#[cfg(windows)]
fn ask(text: &str, _programs: &Programs) -> Result<bool, Cause> {
    use winsafe::prelude::*;
    use winsafe::{HWND, co};
    let flags = co::MB::YESNO | co::MB::ICONWARNING | co::MB::SETFOREGROUND;
    let answer = HWND::NULL.MessageBox(text, TITLE, flags)?;
    Ok(answer == co::DLGID::YES)
}

#[cfg(windows)]
#[expect(
    clippy::disallowed_methods,
    reason = "GPUI does not run yet, and the browser has to outlive the app"
)]
fn open_page(page: &str, _programs: &Programs) -> Result<(), Cause> {
    use winsafe::prelude::*;
    use winsafe::{HWND, co};
    HWND::NULL.ShellExecute("open", page, None, None, co::SW::SHOWNORMAL)?;
    Ok(())
}

#[cfg(unix)]
use unix::{ask, open_page};

#[cfg(unix)]
mod unix {
    use std::path::Path;
    use std::time::Duration;

    use wrensmith_process::{Ended, Folder, Program, Programs, Start, Word};
    use wrensmith_project::Foreign;

    use super::{Cause, TITLE};
    use crate::trial::Trouble;

    /// A person may be away. After this the app starts as always.
    const LIMIT: Duration = Duration::from_hours(12);

    const OPENING: Duration = Duration::from_secs(20);

    fn at_the_root(program: Program) -> Result<Start, Cause> {
        Ok(Start::new(program, Folder::elsewhere(Path::new("/"))?))
    }

    fn word(page: &str) -> Result<Word, Cause> {
        Ok(Word::name(&Foreign::from(page.to_owned()))?)
    }

    /// Starts a tool that shows a question. It ends well after a yes, and `is_no` knows a no from its end and
    /// its errors. Anything else means that nobody saw the question.
    fn answer(
        programs: &Programs,
        start: Start,
        is_no: impl Fn(Ended, &str) -> bool,
    ) -> Result<bool, Cause> {
        match crate::trial::run(programs, start, LIMIT) {
            Ok(_) => Ok(true),
            Err(Trouble::Ended { how, errors }) if is_no(how, &errors) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    /// The button "Not now" cancels, and then `osascript` ends with the error -128:
    /// <https://developer.apple.com/library/archive/documentation/LanguagesUtilities/Conceptual/MacAutomationScriptingGuide/DisplayDialogsandAlerts.html>
    #[cfg(target_os = "macos")]
    pub(super) fn ask(text: &str, programs: &Programs) -> Result<bool, Cause> {
        const SCRIPT: [&str; 3] = [
            "on run texts",
            "display dialog (item 1 of texts) with title (item 2 of texts) with icon caution \
             buttons {\"Not now\", \"Open the page\"} default button 2 cancel button 1",
            "end run",
        ];
        let mut words = Vec::new();
        for line in SCRIPT {
            words.extend([Word::fixed("-e"), Word::fixed(line)]);
        }
        words.push(Word::name(&Foreign::from(text.to_owned()))?);
        words.push(Word::fixed(TITLE));
        let tool = Program::of_the_system(Path::new("/usr/bin/osascript"))?;
        let start = at_the_root(tool)?.arguments(words);
        answer(programs, start, |_, errors| errors.contains("(-128)"))
    }

    #[cfg(target_os = "macos")]
    pub(super) fn open_page(page: &str, programs: &Programs) -> Result<(), Cause> {
        let tool = Program::of_the_system(Path::new("/usr/bin/open"))?;
        let start = at_the_root(tool)?.argument(word(page)?);
        crate::trial::run(programs, start, OPENING)?;
        Ok(())
    }

    /// No tool for a question belongs to every Linux. GNOME has the first, and KDE the second.
    #[cfg(not(target_os = "macos"))]
    pub(super) fn ask(text: &str, programs: &Programs) -> Result<bool, Cause> {
        let text = Foreign::from(text.to_owned());
        // Without a screen `zenity` ends with 1, as after a no. So a no gets a number of its own:
        // <https://gitlab.gnome.org/GNOME/zenity/-/blob/4.0.1/src/util.c>
        let zenity = at_the_root(Program::named("zenity"))?
            .set("ZENITY_CANCEL", Word::fixed("5"))
            .set("ZENITY_ESC", Word::fixed("5"))
            .arguments(["--question", "--no-markup", "--width=420"].map(Word::fixed))
            .argument(Word::joined("--title=", &Word::fixed(TITLE)))
            .argument(Word::behind("--text=", &text));
        if programs.find(&Program::named("zenity"), None).is_ok() {
            return answer(programs, zenity, |how, _| how == Ended::Code(5));
        }
        let kdialog = at_the_root(Program::named("kdialog"))?
            .arguments(["--title", TITLE, "--yesno"].map(Word::fixed))
            .argument(Word::name(&text)?);
        if programs.find(&Program::named("kdialog"), None).is_ok() {
            return answer(programs, kdialog, |how, _| how == Ended::Code(1));
        }
        Err("this desktop has neither zenity nor kdialog".into())
    }

    /// Asks the desktop to open it. A browser that `xdg-open` starts would end with our programs:
    /// <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.OpenURI.html>
    #[cfg(not(target_os = "macos"))]
    pub(super) fn open_page(page: &str, programs: &Programs) -> Result<(), Cause> {
        let words = [
            "--user",
            "call",
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.OpenURI",
            "OpenURI",
            "ssa{sv}",
            "",
        ];
        let start = at_the_root(Program::named("busctl"))?
            .arguments(words.map(Word::fixed))
            .arguments([word(page)?, Word::fixed("0")]);
        crate::trial::run(programs, start, OPENING)?;
        Ok(())
    }
}
