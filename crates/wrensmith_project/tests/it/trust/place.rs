// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use wrensmith_project::look::look_at;
use wrensmith_project::trust::{
    AskBecause, GitTrust, OwnFolders, ProgramSetting, SettingKind, Trust, TrustFile, TrustQuestion,
    Trusted,
};
use wrensmith_project::{Build, Folders, PathError};

use crate::write;

pub(crate) const GAME: &str = "[package]\nname = \"game\"\n[dependencies]\nbevy = \"0.20\"\n";

pub(crate) struct Place {
    pub(crate) around: tempfile::TempDir,
    pub(crate) file: TrustFile,
}

impl Place {
    pub(crate) fn new() -> std::io::Result<Self> {
        let around = tempfile::tempdir()?;
        let folders = Folders::inside(&around.path().join("app"), Build::Release);
        write(&around.path().join("game/Cargo.toml"), GAME)?;
        Ok(Self {
            file: TrustFile::new(&folders),
            around,
        })
    }

    pub(crate) fn game(&self) -> PathBuf {
        self.around.path().join("game")
    }

    pub(crate) fn write(&self, file: &str, text: &str) -> std::io::Result<()> {
        write(&self.game().join(file), text)
    }

    /// The folder for tests can lie below a real one with settings, and those are not ours.
    pub(crate) fn question(&self) -> Result<TrustQuestion, PathError> {
        question(&self.game())
    }

    pub(crate) fn look_up(&self) -> Result<Trust, Box<dyn std::error::Error>> {
        Ok(self.file.look_up(&self.question()?)?)
    }

    pub(crate) fn trusted(&self) -> Result<Trusted, Box<dyn std::error::Error>> {
        match self.look_up()? {
            Trust::Trusted(trusted) => Ok(*trusted),
            Trust::Ask(because) => Err(format!("asks because {because:?}").into()),
        }
    }

    pub(crate) fn asks(&self) -> Result<AskBecause, Box<dyn std::error::Error>> {
        match self.look_up()? {
            Trust::Trusted(_) => Err("it is trusted".into()),
            Trust::Ask(because) => Ok(because),
        }
    }
}

/// Says whether the app has to ask about Git before it runs it.
pub(crate) fn asks_for_git(trusted: &Trusted) -> bool {
    !matches!(trusted.git, GitTrust::Trusted(_))
}

pub(crate) fn question(folder: &Path) -> Result<TrustQuestion, PathError> {
    Ok(TrustQuestion::about(
        &look_at(folder)?,
        &OwnFolders::default(),
    ))
}

pub(crate) fn keys(settings: &[ProgramSetting]) -> Vec<(&str, SettingKind)> {
    settings
        .iter()
        .map(|one| (one.key.raw().as_str(), one.kind))
        .collect()
}
