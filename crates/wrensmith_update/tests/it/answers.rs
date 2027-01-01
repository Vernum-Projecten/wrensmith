// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app says about the answer of GitHub.

use std::net::TcpListener;
use std::time::SystemTime;

use wrensmith_update::{Asked, Keeper, Problem, State, Step, Version};

use crate::server::File;
use crate::support::{
    Answer, App, Key, NEW, OLD, PACKAGE, RELEASES, SIGNATURE, World, failed, offered, setup,
};

fn world() -> Result<World, Box<dyn std::error::Error>> {
    let world = World::empty()?;
    world.offer(b"package".to_vec())?;
    Ok(world)
}

#[test]
fn a_new_version_comes_with_every_change_since_ours() -> Answer {
    let world = world()?;
    let app = world.start(OLD)?;
    assert_eq!(app.updates.keeper(), Keeper::App);
    let offer = offered(app.check(Asked::ByPerson)?)?;
    assert_eq!((&offer.version, offer.size), (&NEW, Some(7)));
    assert!(offer.released.is_some());
    let changes: Vec<_> = offer
        .changes
        .iter()
        .map(|change| (change.version.to_string(), &*change.text))
        .collect();
    assert_eq!(
        changes,
        [("0.2.0".to_owned(), "New"), ("0.1.5".to_owned(), "Better")]
    );
    assert_eq!(world.server.asked_for(PACKAGE), 0);
    Ok(())
}

#[test]
fn nothing_newer_is_an_answer_too() -> Answer {
    let world = world()?;
    for version in [NEW, Version::new(0, 3, 0)] {
        let app = world.start(version)?;
        assert!(matches!(app.check(Asked::ByPerson)?, State::Newest { .. }));
        assert!(app.updates.last_checked().is_some());
        assert!(!app.updates.is_due(SystemTime::now()));
    }
    world.publish(&[]);
    let app = world.start(OLD)?;
    assert!(matches!(app.check(Asked::ByPerson)?, State::Newest { .. }));
    Ok(())
}

#[test]
fn without_a_connection_a_person_hears_it_and_the_app_itself_is_quiet() -> Answer {
    let world = World::empty()?;
    // Nobody listens at this address any more.
    let address = TcpListener::bind("127.0.0.1:0")?.local_addr()?;
    let mut source = world.source();
    source.address = format!("http://{address}/{RELEASES}");
    let app = App::open(setup(OLD, source, world.folders(), world.app.clone())?);
    assert!(matches!(app.check(Asked::ByApp)?, State::Unknown));
    let (step, problem) = failed(app.check(Asked::ByPerson)?)?;
    assert_eq!(step, Step::Check);
    assert!(matches!(*problem, Problem::NoAnswer(_)), "{problem:?}");
    assert!(app.updates.is_due(SystemTime::now()));
    Ok(())
}

/// <https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api>
#[test]
fn each_refusal_says_what_it_is() -> Answer {
    let world = world()?;
    let app = world.start(OLD)?;
    let refused = |file: File| -> Result<_, Box<dyn std::error::Error>> {
        world.server.serve(RELEASES, file);
        Ok(failed(app.check(Asked::ByPerson)?)?.1)
    };
    for how in [
        "403 Forbidden\r\nx-ratelimit-remaining: 0",
        "429 Too Many Requests\r\nx-ratelimit-remaining: 0",
        "429 Too Many Requests\r\nretry-after: 60",
    ] {
        let problem = refused(File::Refused(how))?;
        assert!(matches!(*problem, Problem::TooManyQuestions), "{problem:?}");
    }
    // A proxy of a company says the same number.
    for how in ["403 Forbidden", "404 Not Found", "500 Broken"] {
        let problem = refused(File::Refused(how))?;
        assert!(matches!(*problem, Problem::NoAnswer(_)), "{problem:?}");
    }
    for text in ["", "<html>", "{}", r#"[{"tag_name": "v9.0.0"}]"#] {
        let problem = refused(File::Whole(text.as_bytes().to_vec()))?;
        assert!(matches!(*problem, Problem::NotReadable(_)), "{problem:?}");
    }
    let problem = refused(File::Whole(vec![b' '; 17 * 1024 * 1024]))?;
    assert!(matches!(*problem, Problem::NoAnswer(_)), "{problem:?}");
    Ok(())
}

#[test]
fn a_signature_that_does_not_come_is_no_answer() -> Answer {
    let world = world()?;
    world.server.remove(SIGNATURE);
    let (_, problem) = failed(world.start(OLD)?.check(Asked::ByPerson)?)?;
    assert!(matches!(*problem, Problem::NoAnswer(_)), "{problem:?}");
    Ok(())
}

#[test]
fn only_our_keys_count_and_an_empty_one_trusts_nobody() -> Answer {
    let world = World::new()?;
    let ours = world.source().packages.key;
    for (key, other, is_ours) in [
        (String::new(), None, false),
        (Key::new()?.public().key, None, false),
        // While we change from one key to another.
        (Key::new()?.public().key, Some(ours), true),
    ] {
        let mut source = world.source();
        source.packages.key = key;
        source.packages.other = other;
        let app = App::open(setup(OLD, source, world.folders(), world.app.clone())?);
        let state = app.fetch()?;
        if is_ours {
            assert!(matches!(state, State::Ready(_)), "{state:?}");
        } else {
            let (_, problem) = failed(state)?;
            assert!(matches!(*problem, Problem::NotTrusted(_)), "{problem:?}");
        }
    }
    Ok(())
}

#[test]
fn two_checks_at_once_are_one() -> Answer {
    let world = world()?;
    let (held, gate) = File::held(b"[]".to_vec());
    world.server.serve(RELEASES, held);
    let app = world.start(OLD)?;
    app.updates.check(Asked::ByApp, SystemTime::now());
    app.until(|state| matches!(state, State::Checking { .. }))?;
    app.updates.check(Asked::ByPerson, SystemTime::now());
    app.updates.download();
    drop(gate);
    let (_, more) = app.until(|state| !state.is_busy())?;
    assert!(more.is_empty(), "{more:?}");
    assert_eq!(world.server.asked_for(RELEASES), 1);
    Ok(())
}
