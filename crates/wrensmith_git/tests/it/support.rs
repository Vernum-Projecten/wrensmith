// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An app, a person and a repository in folders of their own.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use wrensmith_build::computer::Places;
use wrensmith_git::ask::{Begin, Question, Ready, answer_for_git};
use wrensmith_git::{
    Change, ChangedFile, Choice, GitError, GitProgram, HeldBy, InCheckpoint, Leaving, NamedCommit,
    NewCommit, News, Problem, Progress, Repository, Setup, State, Watch,
};
use wrensmith_process::{Environment, Programs};
use wrensmith_project::look::look_at;
use wrensmith_project::trust::{GitTrust, OwnFolders, TrustFile, TrustQuestion, TrustedGit};
use wrensmith_project::{Build, Folders};

/// So long a test with programs tries random input, whatever number of cases is asked for.
///
/// `PROPTEST_CASES` is stronger than the number that a test gives. At night that is 10,240 cases, and a
/// test may take five minutes. So this leaves room for the last case and for making a finding smaller.
/// `wrensmith_project` has the same. <https://docs.rs/proptest/1.12.0/proptest/test_runner/struct.Config.html>
const LOOKS_FOR: Duration = Duration::from_mins(2);

/// Whether a random test tried for long enough. `cargo nextest` gives each test its own process.
pub(crate) fn time_is_over() -> bool {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed() > LOOKS_FOR
}

pub(crate) type Answer = Result<(), Box<dyn Error>>;

/// Waits until the Git that holds a lock is gone, after the app was killed.
///
/// Its number can go to a Git of another test in the meantime, and then this waits for that one too.
pub(crate) fn until_git_is_gone(repository: &Repository) -> Answer {
    let begun = Instant::now();
    loop {
        let locks = repository.locks()?;
        if !locks
            .iter()
            .any(|lock| matches!(lock.held_by, HeldBy::Git { .. }))
        {
            return Ok(());
        }
        if begun.elapsed() > Duration::from_secs(30) {
            return Err(format!("a Git went on after the app: {locks:?}").into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Removes what a Git left behind that was ended hard, as a person does who agrees.
///
/// A Git of another test can get the number of the one that is gone between two looks. Then the app keeps the lock,
/// as it has to, and the person looks again.
pub(crate) fn remove_locks(repository: &Repository) -> Answer {
    let begun = Instant::now();
    loop {
        let locks = repository.locks()?;
        if locks.is_empty() {
            return Ok(());
        }
        for lock in locks {
            // A Git that was ended before it wrote its number leaves a lock of nobody known, and then a minute has
            // to go by.
            let file = fs::File::options().write(true).open(&lock.file)?;
            file.set_modified(lock.since - Duration::from_mins(2))?;
        }
        for lock in repository.locks()? {
            match repository.remove_lock(&lock) {
                Err(error) if matches!(error.problem(), Problem::Locked) => {
                    if begun.elapsed() > Duration::from_secs(30) {
                        let now = repository.locks()?;
                        return Err(format!("{lock:?} stays: {}, now {now:?}", told(&error)).into());
                    }
                }
                removed => removed.map_err(|error| format!("{lock:?}: {}", told(&error)))?,
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Hears nothing, says no to each question, and never stops.
pub(crate) fn quiet() -> Watch<'static> {
    Watch::new(&|_news| {}, &|| true)
}

pub(crate) struct App {
    folder: PathBuf,
    /// Deletes it at the end. Another program that uses the same computer has none.
    temporary: Option<tempfile::TempDir>,
    variables: BTreeMap<OsString, OsString>,
}

impl App {
    /// Makes a computer with a person called Ann, who has no other settings of Git.
    pub(crate) fn new() -> std::io::Result<Self> {
        let temporary = tempfile::Builder::new().prefix("git ünit ").tempdir()?;
        let mut app = Self::again(temporary.path().to_owned());
        app.temporary = Some(temporary);
        fs::create_dir_all(app.path("home"))?;
        app.write(
            "home/.gitconfig",
            "[user]\n\tname = Ann\n\temail = ann@example.org\n[init]\n\tdefaultBranch = main\n\
             [core]\n\tautocrlf = false\n[gc]\n\tauto = 0\n",
        )?;
        Ok(app)
    }

    /// Uses a computer that is there already.
    pub(crate) fn again(folder: PathBuf) -> Self {
        let mut app = Self {
            folder,
            temporary: None,
            variables: BTreeMap::new(),
        };
        for name in [
            "PATH",
            "SystemRoot",
            "PATHEXT",
            "ComSpec",
            "TEMP",
            "TMP",
            "SystemDrive",
            "ProgramFiles",
            "ProgramData",
        ] {
            if let Some(value) = std::env::var_os(name) {
                app.set(name, value);
            }
        }
        app.set("HOME", app.path("home"));
        app.set("USERPROFILE", app.path("home"));
        app.set("XDG_CONFIG_HOME", app.path("home/.config"));
        app.set("GIT_CONFIG_NOSYSTEM", "1");
        app.set("GIT_CONFIG_GLOBAL", app.path("home/.gitconfig"));
        app
    }

    pub(crate) fn set(&mut self, name: &str, value: impl Into<OsString>) {
        self.variables.insert(name.into(), value.into());
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    pub(crate) fn write(&self, name: &str, text: impl AsRef<[u8]>) -> std::io::Result<()> {
        let file = self.path(name);
        fs::create_dir_all(file.parent().unwrap_or(&file))?;
        fs::write(file, text)
    }

    /// Adds settings of the person.
    pub(crate) fn settings(&self, text: &str) -> std::io::Result<()> {
        let file = self.path("home/.gitconfig");
        let before = fs::read_to_string(&file)?;
        fs::write(file, format!("{before}{text}\n"))
    }

    /// Returns a command for a shell that notes that it ran. Git for Windows has a shell too.
    pub(crate) fn alarm(&self) -> String {
        let file = self.path("alarm").display().to_string();
        format!("echo ran >> '{}'", file.replace('\\', "/"))
    }

    pub(crate) fn alarm_rang(&self) -> bool {
        self.path("alarm").exists()
    }

    /// Counts the folders in projects that the app remembers.
    pub(crate) fn notes(&self) -> std::io::Result<usize> {
        match self.folders().data().join("thrown-away").read_dir() {
            Ok(notes) => Ok(notes.count()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(0),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn folders(&self) -> Folders {
        Folders::inside(&self.path("app"), Build::Release)
    }

    /// Puts a shell script in the place of Git for the app. It gets the real one as `$git`.
    #[cfg(unix)]
    pub(crate) fn between(&mut self, script: &str) -> Answer {
        use std::os::unix::fs::PermissionsExt as _;
        let path = std::env::var_os("PATH").ok_or("no PATH")?;
        let git = std::env::split_paths(&path).map(|folder| folder.join("git"));
        let git = git.into_iter().find(|git| git.is_file()).ok_or("no Git")?;
        let script = format!(
            "#!/bin/sh\ngit='{}'\n{script}\nexec \"$git\" \"$@\"\n",
            git.display()
        );
        self.write("between/git", script)?;
        fs::set_permissions(self.path("between/git"), fs::Permissions::from_mode(0o755))?;
        let mut folders = vec![self.path("between")];
        folders.extend(std::env::split_paths(&path));
        self.set("PATH", std::env::join_paths(folders)?);
        Ok(())
    }

    /// Runs Git as a person in a terminal does.
    #[expect(
        clippy::disallowed_types,
        reason = "the test itself prepares a repository, and is not the app"
    )]
    pub(crate) fn git(&self, folder: &Path, arguments: &[&str]) -> Result<String, Box<dyn Error>> {
        let output = std::process::Command::new("git")
            .args(arguments)
            .current_dir(folder)
            .env_clear()
            .envs(&self.variables)
            .env("LC_ALL", "C")
            .env("GIT_EDITOR", ":")
            .output()?;
        let said = String::from_utf8_lossy(&output.stdout).into_owned();
        if output.status.success() {
            Ok(said.trim_end().to_owned())
        } else {
            let errors = String::from_utf8_lossy(&output.stderr);
            Err(format!("git {arguments:?}: {}: {said}{errors}", output.status).into())
        }
    }

    /// Opens Git for the app, with only the variables of this test.
    pub(crate) fn program(&self) -> Result<GitProgram, Box<dyn Error>> {
        Ok(GitProgram::open(self.setup()?)?)
    }

    pub(crate) fn variables(&self) -> Environment {
        let variables = self.variables.iter();
        let variables = variables.map(|(name, value)| (name.clone(), value.clone()));
        variables.collect()
    }

    pub(crate) fn setup(&self) -> Result<Setup, Box<dyn Error>> {
        let environment = self.variables();
        let helper = PathBuf::from(env!("CARGO_BIN_EXE_wrensmith_git_helper"));
        let mut setup =
            wrensmith_process::Setup::new(environment, helper.clone(), self.path("app/records"));
        setup.asks_the_system = false;
        Ok(Setup {
            programs: Arc::new(Programs::open(setup)?),
            places: Places::usual(self.path("home")),
            folders: self.folders(),
            app: helper,
            ready: ready()?,
        })
    }

    /// Trusts a project with its Git, as somebody who pressed the button.
    pub(crate) fn trust(&self, folder: &Path) -> Result<TrustedGit, Box<dyn Error>> {
        let own = OwnFolders::default().with_settings_of_git(vec![self.path("home/.gitconfig")]);
        let question = TrustQuestion::about(&look_at(folder)?, &own);
        match TrustFile::new(&self.folders()).user_trusts(&question)?.git {
            GitTrust::Trusted(git) => Ok(*git),
            other => Err(format!("{other:?}: {question:?}").into()),
        }
    }

    /// Makes a repository with one commit of a few files, and opens it.
    pub(crate) fn game(&self) -> Result<Game<'_>, Box<dyn Error>> {
        let folder = self.path("game");
        fs::create_dir_all(&folder)?;
        self.git(&folder, &["init", "--quiet"])?;
        let game = Game { app: self, folder };
        game.write("src/main.rs", "fn main() {\n    run();\n}\n")?;
        game.write("wrensmith.toml", "name = \"island\"\n")?;
        game.write("assets/rock.glb", b"glTF\0\x01\x02")?;
        game.save("The start")?;
        Ok(game)
    }
}

/// The test itself is the app, and its helper answers for Git.
fn ready() -> Result<Ready, Box<dyn Error>> {
    match answer_for_git(std::env::args_os(), None) {
        Begin::AsTheApp(ready) => Ok(ready),
        Begin::End(_) => Err("nobody asked".into()),
    }
}

/// A repository of the person.
pub(crate) struct Game<'a> {
    pub(crate) app: &'a App,
    pub(crate) folder: PathBuf,
}

impl Game<'_> {
    pub(crate) fn git(&self, arguments: &[&str]) -> Result<String, Box<dyn Error>> {
        self.app.git(&self.folder, arguments)
    }

    pub(crate) fn write(
        &self,
        name: impl AsRef<OsStr>,
        text: impl AsRef<[u8]>,
    ) -> std::io::Result<()> {
        let file = self.folder.join(name.as_ref());
        fs::create_dir_all(file.parent().unwrap_or(&file))?;
        fs::write(file, text)
    }

    pub(crate) fn read(&self, name: &str) -> std::io::Result<String> {
        fs::read_to_string(self.folder.join(name))
    }

    /// Commits everything in a terminal.
    pub(crate) fn save(&self, message: &str) -> Answer {
        self.git(&["add", "--all"])?;
        self.git(&["commit", "--quiet", "--allow-empty", "--message", message])?;
        Ok(())
    }

    /// Writes a hook. Git for Windows runs it with its own shell.
    pub(crate) fn hook(&self, name: &str, text: &str) -> std::io::Result<()> {
        self.write(format!(".git/hooks/{name}"), format!("#!/bin/sh\n{text}\n"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let file = self.folder.join(".git/hooks").join(name);
            fs::set_permissions(file, fs::Permissions::from_mode(0o755))?;
        }
        Ok(())
    }

    /// Trusts it as it is now, and opens it in the app.
    pub(crate) fn open(&self) -> Result<Repository, Box<dyn Error>> {
        Ok(self
            .app
            .program()?
            .repository(&self.app.trust(&self.folder)?)?)
    }

    /// Returns a file of the last commit.
    pub(crate) fn committed(&self, name: &str) -> Result<String, Box<dyn Error>> {
        self.git(&["show", &format!("HEAD:{name}")])
    }

    /// Makes a server in a folder, and gives everything to it.
    pub(crate) fn with_server(&self) -> Result<PathBuf, Box<dyn Error>> {
        let server = self.app.path("server.git");
        self.app.git(
            &self.app.path(""),
            &["init", "--quiet", "--bare", "server.git"],
        )?;
        let address = server.display().to_string();
        self.git(&["remote", "add", "origin", &address])?;
        self.git(&["push", "--quiet", "--set-upstream", "origin", "main"])?;
        Ok(server)
    }

    /// Somebody else commits a file on the server.
    pub(crate) fn somebody_pushes(&self, name: &str, text: &str) -> Answer {
        let other = tempfile::tempdir_in(self.app.path(""))?;
        let server = self.app.path("server.git").display().to_string();
        self.app
            .git(other.path(), &["clone", "--quiet", &server, "copy"])?;
        let copy = Game {
            app: self.app,
            folder: other.path().join("copy"),
        };
        copy.write(name, text)?;
        copy.save("From somebody else")?;
        copy.git(&["push", "--quiet"])?;
        Ok(())
    }
}

/// Returns one line for each changed file, so that a failure shows all of it.
pub(crate) fn listed(state: &State) -> Vec<String> {
    let line = |file: &ChangedFile| match &file.change {
        Change::Moved { from } => format!("{} moved from {from}", file.path),
        change => format!("{} {change:?}", file.path),
    };
    state.files.iter().map(line).collect()
}

/// Returns the changed file with this name.
pub(crate) fn file(state: &State, name: &str) -> Result<ChangedFile, Box<dyn Error>> {
    let found = state
        .files
        .iter()
        .find(|file| *file.path.foreign() == Path::new(name));
    Ok(found
        .ok_or_else(|| format!("no {name} in {:?}", listed(state)))?
        .clone())
}

/// Chooses whole files.
pub(crate) fn whole(state: &State, names: &[&str]) -> Result<Vec<Choice>, Box<dyn Error>> {
    let choice = |name: &&str| Ok(Choice::Whole(file(state, name)?.path));
    names.iter().map(choice).collect()
}

pub(crate) fn new_commit(message: &str, what: Vec<Choice>) -> NewCommit {
    NewCommit {
        message: message.to_owned(),
        what,
        replaces: None,
        index_can_go: false,
        marks_can_stay: false,
    }
}

/// Returns the problem, or what went well although it should not.
pub(crate) fn problem<T: std::fmt::Debug>(
    result: Result<T, GitError>,
) -> Result<Problem, Box<dyn Error>> {
    match result {
        Ok(value) => Err(format!("it went well: {value:?}").into()),
        Err(error) => Ok(error.into_problem()),
    }
}

/// Says a failure with the words of Git, for the runs on other systems.
pub(crate) fn told(error: &GitError) -> String {
    format!("{error}: {error:?}\n{}", error.words().shown())
}

/// Hears what a command tells, and answers its questions.
pub(crate) struct Ears<'a> {
    pub(crate) questions: RefCell<Vec<String>>,
    pub(crate) progress: RefCell<Vec<Progress>>,
    answer: &'a dyn Fn(Question),
}

impl<'a> Ears<'a> {
    pub(crate) fn new(answer: &'a dyn Fn(Question)) -> Self {
        Self {
            questions: RefCell::default(),
            progress: RefCell::default(),
            answer,
        }
    }

    pub(crate) fn hear(&self, news: News) {
        match news {
            News::Question(question) => {
                self.questions.borrow_mut().push(format!(
                    "{:?}: {}",
                    question.about(),
                    question.words()
                ));
                (self.answer)(question);
            }
            News::Progress(progress) => self.progress.borrow_mut().push(progress),
            other => self.questions.borrow_mut().push(format!("{other:?}")),
        }
    }
}

/// Throws changes away after a yes to everything that goes.
pub(crate) fn throw(
    repository: &Repository,
    what: &[Choice],
    index_can_go: bool,
    checkpoint: &impl InCheckpoint,
) -> Result<(), GitError> {
    let what = repository.to_throw_away(what.to_vec(), index_can_go, &quiet())?;
    repository.throw_away(&what, checkpoint, &quiet())
}

/// Goes back to where it was, after a yes to everything that goes.
pub(crate) fn leave(
    repository: &Repository,
    index_can_go: bool,
    checkpoint: &impl InCheckpoint,
) -> Result<Vec<NamedCommit>, GitError> {
    let what = repository.to_leave(Leaving::GoBack, index_can_go, &quiet())?;
    repository.leave(&what, checkpoint, &quiet())
}
