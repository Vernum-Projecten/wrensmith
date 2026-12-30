// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The real tools around Git: a signature, SSH with a key and a server on this computer, and Git LFS. All
//! keys are made for the test, and `~/.ssh` of the person is not read.

use std::path::{Path, PathBuf};

use crate::support::{Answer, App, file, new_commit, quiet, throw, told, whole};
use crate::throwing::Everything;
use wrensmith_git::Content;

/// Makes a key in a folder of the test.
#[expect(
    clippy::disallowed_types,
    reason = "the test itself makes a key, and is not the app"
)]
fn key(app: &App, name: &str, passphrase: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let file = app.path(name);
    let made = std::process::Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-C", "ann", "-N", passphrase, "-f"])
        .arg(&file)
        .output()?;
    if made.status.success() {
        Ok(file)
    } else {
        Err(String::from_utf8_lossy(&made.stderr).into())
    }
}

/// Git on Windows takes `/` too, and `\` is a sign of its own in the settings.
fn in_settings(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

#[test]
fn a_commit_is_signed_with_the_key_of_the_person() -> Answer {
    let app = App::new()?;
    let key = key(&app, "key", "")?;
    let public = std::fs::read_to_string(key.with_extension("pub"))?;
    app.write("signers", format!("ann@example.org {public}"))?;
    app.settings(&format!(
        "[commit]\n\tgpgSign = true\n[gpg]\n\tformat = ssh\n[user]\n\tsigningKey = \"{}\"\n\
         [gpg \"ssh\"]\n\tallowedSignersFile = \"{}\"",
        in_settings(&key),
        in_settings(&app.path("signers"))
    ))?;
    let game = app.game()?;
    game.write("mine", "x")?;
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["mine"])?;
    let committed = repository.commit(&new_commit("Signed", what), &quiet());
    let committed = committed.map_err(|error| told(&error))?;
    let look = ["log", "-1", "--format=%H %G? %GS"];
    let expected = format!("{} G ann@example.org", committed.commit);
    assert_eq!(game.git(&look)?, expected);
    Ok(())
}

/// The folder of the real Git LFS stands in `WRENSMITH_GIT_LFS`. Run it with `--run-ignored only`.
#[test]
#[ignore = "it needs Git LFS, which not every computer has"]
fn files_of_the_real_git_lfs_are_shown_committed_and_thrown_away() -> Answer {
    let mut app = App::new()?;
    let tools = std::env::var_os("WRENSMITH_GIT_LFS").ok_or("WRENSMITH_GIT_LFS names no folder")?;
    let path = std::env::var_os("PATH").ok_or("no PATH")?;
    let folders = std::iter::once(PathBuf::from(tools)).chain(std::env::split_paths(&path));
    app.set("PATH", std::env::join_paths(folders)?);
    let game = app.game()?;
    game.git(&["lfs", "install", "--skip-repo"])?;
    game.git(&["lfs", "track", "*.glb"])?;
    game.write("assets/rock.glb", "a".repeat(100_000))?;
    game.save("Use LFS")?;
    assert!(
        game.committed("assets/rock.glb")?
            .starts_with("version https://git-lfs")
    );
    let repository = game.open()?;
    assert_eq!(repository.state(&quiet())?.files, []);

    game.write("assets/rock.glb", "b".repeat(200_000))?;
    let state = repository.state(&quiet())?;
    let rock = file(&state, "assets/rock.glb")?;
    let changes = repository.changes(&rock, &quiet());
    let Content::Lfs { old, new } = changes.map_err(|error| told(&error))?.content else {
        return Err("it is a file of LFS".into());
    };
    let sizes = [old, new].map(|note| note.map(|note| note.bytes));
    assert_eq!(sizes, [Some(100_000), Some(200_000)]);
    let rock = whole(&state, &["assets/rock.glb"])?;
    throw(&repository, &rock, false, &Everything).map_err(|error| told(&error))?;
    assert_eq!(game.read("assets/rock.glb")?, "a".repeat(100_000));
    assert_eq!(repository.state(&quiet())?.files, []);

    game.write("assets/rock.glb", "c".repeat(300_000))?;
    let committed = repository.commit(&new_commit("Larger", rock), &quiet());
    committed.map_err(|error| told(&error))?;
    assert!(game.committed("assets/rock.glb")?.ends_with("size 300000"));
    assert_eq!(repository.state(&quiet())?.files, []);
    Ok(())
}

#[cfg(unix)]
mod ssh {
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::process::{Child, Stdio};
    use std::time::Duration;

    use super::*;
    use crate::support::{Ears, problem};
    use wrensmith_git::ask::{Question, Secret};
    use wrensmith_git::{Address, NewCopy, Problem, Watch};

    /// The server of the test. It ends with it.
    struct Server(Child);

    impl Drop for Server {
        fn drop(&mut self) {
            drop(self.0.kill());
            drop(self.0.wait());
        }
    }

    /// Starts a server of OpenSSH that only this computer reaches, with keys of its own.
    #[expect(
        clippy::disallowed_types,
        reason = "the test itself starts a server, and is not the app"
    )]
    fn serve(app: &App, key: &Path) -> Result<(Server, u16), Box<dyn std::error::Error>> {
        let of_server = super::key(app, "server-key", "")?;
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
            .local_addr()?
            .port();
        app.write(
            "sshd_config",
            format!(
                "ListenAddress 127.0.0.1:{port}\nHostKey \"{}\"\nAuthorizedKeysFile \"{}\"\n\
                 PidFile none\nStrictModes no\nUsePAM no\nPasswordAuthentication no\n\
                 KbdInteractiveAuthentication no\n",
                of_server.display(),
                key.with_extension("pub").display()
            ),
        )?;
        let child = std::process::Command::new("/usr/sbin/sshd")
            .args(["-D", "-e", "-f"])
            .arg(app.path("sshd_config"))
            .stderr(Stdio::null())
            .spawn()?;
        let server = Server(child);
        for _ in 0..200 {
            if TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_ok() {
                return Ok((server, port));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Err("the server did not start".into())
    }

    /// The person has a key with a passphrase and does not know the server yet.
    #[test]
    #[ignore = "it needs the server of OpenSSH and an account that may sign in"]
    fn a_project_comes_over_the_real_ssh_with_a_key() -> Answer {
        use std::os::unix::fs::PermissionsExt as _;
        let mut app = App::new()?;
        let from = app.game()?.with_server()?.display().to_string();
        let key = key(&app, "key", "open sesame")?;
        let (_server, port) = serve(&app, &key)?;
        // SSH takes the home folder from the system and not from `HOME`, so everything is named here.
        app.write(
            "ssh",
            format!(
                "#!/bin/sh\nexec /usr/bin/ssh -F none -o IdentityAgent=none -o IdentitiesOnly=yes \
                 -o GlobalKnownHostsFile=none -o 'UserKnownHostsFile=\"{}\"' -i '{}' \"$@\"\n",
                app.path("known").display(),
                key.display()
            ),
        )?;
        std::fs::set_permissions(app.path("ssh"), std::fs::Permissions::from_mode(0o755))?;
        app.set("GIT_SSH", app.path("ssh"));
        let program = app.program()?;
        let person = std::env::var("USER")?;
        let from = from.replace(' ', "%20").replace('ü', "%C3%BC");
        let address = Address::typed(&format!("ssh://{person}@127.0.0.1:{port}{from}"))?;
        let new = NewCopy {
            address: address.clone(),
            folder: app.path("games/island"),
            branch: None,
            newest: None,
        };
        let with = |words: &'static str| {
            move |question: Question| {
                if question.is_yes_or_no() {
                    question.agree();
                } else {
                    question.answer(Secret::typed(words.into()));
                }
            }
        };

        let wrong = with("wrong words");
        let ears = Ears::new(&wrong);
        let hear = |news| ears.hear(news);
        let looked = program.look_at(&address, &Watch::new(&hear, &|| true));
        assert!(matches!(problem(looked)?, Problem::SignIn));
        let questions = ears.questions.take();
        assert!(questions[0].starts_with("NewServer") && questions[0].contains("SHA256:"));
        assert!(questions[1].starts_with("Passphrase"), "{questions:?}");

        let right = with("open sesame");
        let ears = Ears::new(&right);
        let hear = |news| ears.hear(news);
        let folder = program.copy(&new, &Watch::new(&hear, &|| true));
        let folder = folder.map_err(|error| told(&error))?;
        assert!(folder.join("src/main.rs").is_file());
        // The server is known now, so only the passphrase is asked for.
        let questions = ears.questions.take();
        assert!(
            questions
                .iter()
                .all(|asked| asked.starts_with("Passphrase")),
            "{questions:?}"
        );
        Ok(())
    }
}
