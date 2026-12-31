// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::env::consts::{ARCH, OS};
use std::error::Error;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, SystemTime};

use minisign::{KeyAlgorithm, KeyPair};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use wrensmith_process::{Environment, Programs};
use wrensmith_project::{Build, Folders};
use wrensmith_update::{
    Asked, Keys, Offer, Problem, Setup, Source, State, Step, TRIAL, Trial, Updates, Version,
};

use crate::package::{self, FORMAT};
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
    pub(crate) versions: Key,
    pub(crate) packages: Key,
    pub(crate) app: PathBuf,
}

/// The name of the package on the server.
pub(crate) const PACKAGE: &str = "package";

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
            versions: Key::new()?,
            packages: Key::new()?,
        })
    }

    /// Has version 0.2.0 on the server.
    pub(crate) fn new() -> Result<Self, Box<dyn Error>> {
        let world = Self::empty()?;
        let package = package::package(world.path(), "0.2.0")?;
        world.offer(package, &json!({}))?;
        Ok(world)
    }

    pub(crate) fn path(&self) -> &Path {
        self.folder.path()
    }

    pub(crate) fn folders(&self) -> Folders {
        Folders::inside(&self.path().join("app"), Build::Release)
    }

    /// Serves this package as version 0.2.0, with these changes in the file about versions.
    pub(crate) fn offer(&self, package: Vec<u8>, change: &Value) -> Answer {
        self.offer_as("0.2.0", package, change)
    }

    pub(crate) fn offer_as(&self, version: &str, package: Vec<u8>, change: &Value) -> Answer {
        let comment = format!("version:{version} file:package");
        let signature = self.packages.sign(&package, &comment)?;
        let asset = json!({
            "name": format!("Wrensmith-{version}.{FORMAT}"),
            "url": format!("{}/{PACKAGE}", self.server.address),
            "os": OS, "arch": ARCH, "format": FORMAT, "size": package.len(),
            "sha256": hex(&package), "signature": signature,
        });
        self.server.serve(PACKAGE, File::Whole(package));
        self.publish(&asset, change)
    }

    pub(crate) fn publish(&self, asset: &Value, change: &Value) -> Answer {
        let end = jiff::Timestamp::now().checked_add(jiff::SignedDuration::from_hours(24 * 30))?;
        let mut file = json!({
            "schema_version": 1, "app_id": "eu.wrensmith.Test", "channel": "0.x",
            "version": "0.2.0", "expires": end.to_string(),
            "published_at": "2027-03-14T12:00:00Z",
            "notes": "# 0.2.0, 14 March 2027\nNew\n# 0.1.5\nBetter\n# 0.1.0\nFirst\n",
            "assets": [asset],
        });
        if let (Some(file), Some(change)) = (file.as_object_mut(), change.as_object()) {
            file.extend(change.clone());
        }
        self.tell(&file)
    }

    /// Serves this as the file about versions, with our signature.
    pub(crate) fn tell(&self, file: &Value) -> Answer {
        let file = file.to_string().into_bytes();
        let signature = self.versions.sign(&file, "file:versions.json")?;
        self.server.serve("versions.json", File::Whole(file));
        self.server
            .serve("versions.json.minisig", File::Whole(signature.into_bytes()));
        Ok(())
    }

    pub(crate) fn source(&self) -> Source {
        Source {
            address: format!("{}/versions.json", self.server.address),
            versions: self.versions.public(),
            packages: self.packages.public(),
            app: "eu.wrensmith.Test".into(),
            line: "0.x".into(),
        }
    }

    /// Says everything that another program needs to be the app here.
    pub(crate) fn description(&self) -> String {
        let source = self.source();
        [
            source.address,
            source.versions.key,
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

pub(crate) fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |hex, byte| format!("{hex}{byte:02x}"))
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
        let [address, versions, packages, folder, installed] = lines[..] else {
            return Err("no world".into());
        };
        let keys = |key: &str| Keys {
            key: key.into(),
            other: None,
        };
        let source = Source {
            address: address.into(),
            versions: keys(versions),
            packages: keys(packages),
            app: "eu.wrensmith.Test".into(),
            line: "0.x".into(),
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
