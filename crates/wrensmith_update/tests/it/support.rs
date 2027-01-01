// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::error::Error;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, SystemTime};

use minisign::{KeyAlgorithm, KeyPair};
use serde_json::{Value, json};
use wrensmith_process::{Environment, Programs};
use wrensmith_project::{Build, Folders};
use wrensmith_update::{
    Asked, Keys, Offer, Problem, Setup, Source, State, Step, TRIAL, Trial, Updates, Version,
};

use crate::package;
use crate::server::{File, Server};

pub(crate) type Answer = Result<(), Box<dyn Error>>;

pub(crate) const OLD: Version = Version::new(0, 1, 0);
pub(crate) const NEW: Version = Version::new(0, 2, 0);

/// Longer than a download tries again.
const LIMIT: Duration = Duration::from_secs(90);

/// A key that lives as long as the test.
pub(crate) struct Key(KeyPair);

impl Key {
    pub(crate) fn new() -> Result<Self, Box<dyn Error>> {
        Ok(Self(KeyPair::generate_unencrypted_keypair(
            KeyAlgorithm::Ed25519,
        )?))
    }

    pub(crate) fn sign(&self, bytes: &[u8], comment: &str) -> Result<String, Box<dyn Error>> {
        let signature = minisign::sign(
            Some(&self.0.pk),
            &self.0.sk,
            Cursor::new(bytes),
            Some(comment),
            None,
        )?;
        Ok(signature.into_string())
    }

    pub(crate) fn public(&self) -> Keys {
        Keys {
            key: self.0.pk.to_base64(),
            other: None,
        }
    }
}

/// A computer with the app on it, and a server with a new version.
pub(crate) struct World {
    folder: tempfile::TempDir,
    pub(crate) server: Server,
    pub(crate) packages: Key,
    pub(crate) app: PathBuf,
}

/// The name of the package on the server.
pub(crate) const PACKAGE: &str = "package";

/// The name of its signature there.
pub(crate) const SIGNATURE: &str = "package.minisig";

/// The name of the answer about our releases.
pub(crate) const RELEASES: &str = "releases";

/// The name of the package in a release.
pub(crate) fn name_of(version: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("Wrensmith-{version}-macos-arm64.tar.gz")
    } else if cfg!(windows) {
        format!("Wrensmith-{version}-windows-x86_64.msi")
    } else {
        format!("Wrensmith-{version}-linux-x86_64.AppImage")
    }
}

impl World {
    /// Has version 0.1.0 installed, and nothing on the server.
    pub(crate) fn empty() -> Result<Self, Box<dyn Error>> {
        Self::empty_in(&std::env::temp_dir())
    }

    /// The same in this folder.
    pub(crate) fn empty_in(around: &Path) -> Result<Self, Box<dyn Error>> {
        let folder = tempfile::tempdir_in(around)?;
        let place = folder.path().join("Applications");
        fs::create_dir_all(&place)?;
        Ok(Self {
            app: package::app(&place, "0.1.0")?,
            folder,
            server: Server::new()?,
            packages: Key::new()?,
        })
    }

    /// Has version 0.2.0 on the server.
    pub(crate) fn new() -> Result<Self, Box<dyn Error>> {
        let world = Self::empty()?;
        let package = package::package(world.path(), "0.2.0")?;
        world.offer(package)?;
        Ok(world)
    }

    pub(crate) fn path(&self) -> &Path {
        self.folder.path()
    }

    pub(crate) fn folders(&self) -> Folders {
        Folders::inside(&self.path().join("app"), Build::Release)
    }

    /// Serves this package as version 0.2.0.
    pub(crate) fn offer(&self, package: Vec<u8>) -> Answer {
        self.offer_as("0.2.0", package)
    }

    /// Serves this package as the newest version. The two before 0.2.0 are there without one.
    pub(crate) fn offer_as(&self, version: &str, package: Vec<u8>) -> Answer {
        let comment = format!("version:{version} file:package");
        let signature = self.packages.sign(&package, &comment)?;
        let release = self.release(version, "New", Some(package.len()));
        self.server.serve(PACKAGE, File::Whole(package));
        self.sign(signature);
        self.publish(&[
            self.release("0.1.0", "First", None),
            self.release("0.1.5", "Better", None),
            release,
        ]);
        Ok(())
    }

    pub(crate) fn sign(&self, signature: String) {
        self.server
            .serve(SIGNATURE, File::Whole(signature.into_bytes()));
    }

    /// Returns a release as GitHub tells it, with a package for this computer when that has a size.
    pub(crate) fn release(&self, version: &str, text: &str, size: Option<usize>) -> Value {
        let asset = |name: String, file: &str, size: usize| {
            json!({
                "name": name, "size": size,
                "browser_download_url": format!("{}/{file}", self.server.address),
            })
        };
        let assets = size.map(|size| {
            let name = name_of(version);
            let signature = format!("{name}.minisig");
            [asset(name, PACKAGE, size), asset(signature, SIGNATURE, 300)]
        });
        json!({
            "tag_name": format!("v{version}"), "draft": false, "prerelease": false,
            "published_at": "2027-03-14T12:00:00Z", "html_url": "https://github.com",
            "body": text, "assets": assets.into_iter().flatten().collect::<Vec<_>>(),
        })
    }

    pub(crate) fn publish(&self, releases: &[Value]) {
        let releases = json!(releases).to_string().into_bytes();
        self.server.serve(RELEASES, File::Whole(releases));
    }

    pub(crate) fn source(&self) -> Source {
        Source {
            address: format!("{}/{RELEASES}", self.server.address),
            packages: self.packages.public(),
            has_tests: false,
        }
    }

    /// Says everything that another program needs to be the app here.
    pub(crate) fn description(&self) -> String {
        let source = self.source();
        [
            source.address,
            source.packages.key,
            self.path().join("app").display().to_string(),
            self.app.display().to_string(),
        ]
        .join("\n")
    }

    /// Opens the app in this version.
    pub(crate) fn start(&self, version: Version) -> Result<App, Box<dyn Error>> {
        Ok(App::open(setup(
            version,
            self.source(),
            self.folders(),
            self.app.clone(),
        )?))
    }

    /// Says which version is installed, after a look at every byte of it.
    pub(crate) fn installed(&self) -> Result<String, Box<dyn Error>> {
        package::version_of(&self.app)
    }

    /// Everything beside the app, which has to be nothing.
    pub(crate) fn beside(&self) -> Result<Vec<String>, Box<dyn Error>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(self.app.parent().ok_or("no folder")?)? {
            let entry = entry?;
            let path = entry.path();
            // macOS keeps attributes in a `._` file where the disk has no place for them.
            let attributes = entry.file_name().to_string_lossy().starts_with("._");
            if path != self.app && !attributes {
                found.push(path.display().to_string());
            }
        }
        Ok(found)
    }
}

pub(crate) fn setup(
    version: Version,
    source: Source,
    folders: Folders,
    installed: PathBuf,
) -> Result<Setup, Box<dyn Error>> {
    let environment = std::env::vars_os().collect();
    setup_with(environment, version, source, folders, installed)
}

pub(crate) fn setup_with(
    environment: Environment,
    version: Version,
    source: Source,
    folders: Folders,
    installed: PathBuf,
) -> Result<Setup, Box<dyn Error>> {
    let helper = PathBuf::from(env!("CARGO_BIN_EXE_wrensmith_update_helper"));
    let records = folders.data().join("records");
    let mut programs = wrensmith_process::Setup::new(environment, helper, records);
    programs.asks_the_system = false;
    Ok(Setup {
        version,
        source,
        folders,
        installed: Some(installed),
        team: None,
        trial: Trial::Skipped,
        programs: Arc::new(Programs::open(programs)?),
    })
}

/// The app while it runs.
pub(crate) struct App {
    pub(crate) updates: Updates,
    states: Receiver<State>,
}

impl App {
    pub(crate) fn open(setup: Setup) -> Self {
        let (sender, states) = channel();
        let updates = Updates::open(setup, move |state| drop(sender.send(state.clone())));
        Self { updates, states }
    }

    /// Is version 0.1.0 in the world of another program.
    pub(crate) fn described(world: &str) -> Result<Self, Box<dyn Error>> {
        let lines: Vec<&str> = world.lines().collect();
        let [address, packages, folder, installed] = lines[..] else {
            return Err("no world".into());
        };
        let source = Source {
            address: address.into(),
            packages: Keys {
                key: packages.into(),
                other: None,
            },
            has_tests: false,
        };
        let folders = Folders::inside(Path::new(folder), Build::Release);
        let mut setup = setup(OLD, source, folders, installed.into())?;
        // Only the real packages of Windows have a program in them.
        if std::env::var_os("WRENSMITH_PACKAGE").is_some() {
            setup.trial = TRIAL;
        }
        if let Ok(seconds) = std::env::var("WRENSMITH_TRIAL") {
            setup.trial = Trial::Within(Duration::from_secs(seconds.parse()?));
        }
        Ok(Self::open(setup))
    }

    /// Waits for a state, and returns it with all that came before.
    pub(crate) fn until(
        &self,
        wanted: impl Fn(&State) -> bool,
    ) -> Result<(State, Vec<State>), Box<dyn Error>> {
        let mut before = Vec::new();
        loop {
            match self.states.recv_timeout(LIMIT) {
                Ok(state) if wanted(&state) => return Ok((state, before)),
                Ok(state) => before.push(state),
                Err(error) => return Err(format!("{error}, after {before:?}").into()),
            }
        }
    }

    /// Waits until no work goes on.
    pub(crate) fn rest(&self) -> Result<State, Box<dyn Error>> {
        Ok(self.until(|state| !state.is_busy())?.0)
    }

    pub(crate) fn check(&self, asked: Asked) -> Result<State, Box<dyn Error>> {
        self.updates.check(asked, SystemTime::now());
        self.rest()
    }

    /// Asks and downloads, and returns the last state.
    pub(crate) fn fetch(&self) -> Result<State, Box<dyn Error>> {
        let state = self.check(Asked::ByPerson)?;
        if !matches!(state, State::Offered(_)) {
            return Err(format!("{state:?}").into());
        }
        self.updates.download();
        self.rest()
    }

    /// Goes the whole way.
    pub(crate) fn update(
        &self,
        next: wrensmith_update::Next,
    ) -> Result<Option<PathBuf>, Box<dyn Error>> {
        match self.fetch()? {
            State::Ready(_) => self
                .updates
                .put_in_place(next)
                .map_err(|problem| problem.whole().into()),
            other => Err(format!("{other:?}").into()),
        }
    }
}

/// Returns the step and the problem of a state that failed.
pub(crate) fn failed(state: State) -> Result<(Step, Arc<Problem>), Box<dyn Error>> {
    match state {
        State::Failed { step, problem, .. } => Ok((step, problem)),
        other => Err(format!("it did not fail: {other:?}").into()),
    }
}

pub(crate) fn offered(state: State) -> Result<Arc<Offer>, Box<dyn Error>> {
    match state {
        State::Offered(offer) => Ok(offer),
        other => Err(format!("no offer: {other:?}").into()),
    }
}
