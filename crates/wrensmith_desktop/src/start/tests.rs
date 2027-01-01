// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use interprocess::local_socket::Stream;
use interprocess::local_socket::traits::Stream as _;
use proptest::prelude::{ProptestConfig, any, prop, prop_assert, prop_assert_eq, proptest};
use wrensmith_project::{Build, FolderError, Folders, Surroundings, System};

use super::address::Address;
use super::message::{self, Answer, read_answer, read_request, write_request};
use super::{First, Incoming, Request, RequestError, Start, StartError, Wish, wire};

type Outcome = Result<(), Box<dyn Error>>;

/// Much longer than anything here takes, so a slow computer does not fail the tests.
const LONG: Duration = Duration::from_secs(20);
const SHORT: Duration = Duration::from_millis(300);

/// Starts as an app does that needs no permission to come to the front.
fn start(
    folders: &Folders,
    request: &Request,
    limit: Duration,
    on_request: impl Fn(Incoming) + Send + Sync + 'static,
) -> Result<Start, StartError> {
    super::start(folders, request, limit, |_| {}, on_request)
}

/// Starts the first app, which takes every request at once.
fn first(folders: &Folders) -> Result<(First, Receiver<Request>), Box<dyn Error>> {
    let (send, requests) = channel();
    let started = start(folders, &Request::default(), LONG, move |incoming| {
        if let Some(request) = incoming.take() {
            drop(send.send(request));
        }
    })?;
    match started {
        Start::First(first) => Ok((first, requests)),
        other => Err(format!("not the first: {other:?}").into()),
    }
}

fn refuse(_: Incoming) {}

/// Finds the folders by the rules of this system.
fn found(build: Build, home: &Path, temporary: &Path) -> Result<Folders, FolderError> {
    let surroundings = Surroundings {
        system: System::current(),
        home: Some(home.to_owned()),
        temporary: temporary.to_owned(),
        variables: BTreeMap::new(),
    };
    Folders::find(build, &surroundings)
}

fn address(folders: &Folders) -> Result<Address, Box<dyn Error>> {
    Ok(Address::read(&folders.data().join("start")).ok_or("no address")?)
}

#[test]
fn a_second_start_hands_over_what_to_open() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let (_first, requests) = first(&folders)?;
    let wanted = Request::open([around.path().join("my game"), PathBuf::from("relative")])?
        .with_activation_token(Some("token".to_owned()));
    let second = start(&folders, &wanted, LONG, refuse)?;
    let handed_over = matches!(
        second,
        Start::HandedOver { process } if process == std::process::id()
    );
    assert!(handed_over);
    let got = requests.recv_timeout(LONG)?;
    assert_eq!(got, wanted);
    let here = std::env::current_dir()?.join("relative");
    assert_eq!(got.paths().last(), Some(here.as_path()));
    assert_eq!(got.activation_token(), Some("token"));
    Ok(())
}

#[test]
fn after_a_clean_end_the_next_start_is_the_first() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    for _ in 0..3 {
        let (first, _requests) = first(&folders)?;
        let socket = address(&folders)?.name;
        drop(first);
        assert!(!PathBuf::from(socket).exists());
        let left: Vec<_> = fs::read_dir(folders.data().join("start"))?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<Result<_, _>>()?;
        assert_eq!(left, ["lock"]);
    }
    Ok(())
}

#[test]
fn a_development_build_and_a_release_run_beside_each_other() -> Outcome {
    let around = tempfile::tempdir()?;
    let release = found(Build::Release, around.path(), around.path())?;
    let development = found(Build::Development, around.path(), around.path())?;
    let (_one, _) = first(&release)?;
    let (_other, _) = first(&development)?;
    assert_ne!(address(&release)?.name, address(&development)?.name);
    Ok(())
}

#[test]
fn an_app_that_does_not_take_the_request_is_no_answer() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let (keep, kept) = channel();
    let first = start(&folders, &Request::default(), LONG, move |incoming| {
        drop(keep.send(incoming));
    })?;
    assert!(matches!(first, Start::First(_)));
    // The first app gives up after 80% of the time, and a slow Mac can wake it much later.
    let second = start(&folders, &Request::default(), SHORT * 10, refuse)?;
    let process = Some(std::process::id());
    assert!(matches!(second, Start::NoAnswer { process: found } if found == process));
    // The user already heard that it failed, so the app must not open it later.
    assert_eq!(kept.recv_timeout(LONG)?.take(), None);
    Ok(())
}

/// The first app ends while the second start waits for it, and somebody has to open the project.
#[test]
fn a_start_while_the_first_app_ends_becomes_the_first() -> Outcome {
    for drops_the_request in [true, false] {
        let around = tempfile::tempdir()?;
        let folders = Folders::inside(around.path(), Build::Release);
        let (keep, kept) = channel();
        let first = start(&folders, &Request::default(), LONG, move |incoming| {
            drop(keep.send(incoming));
        })?;
        assert!(matches!(first, Start::First(_)));
        let second = {
            let folders = folders.clone();
            std::thread::spawn(move || {
                // Nobody keeps the later requests, so the thread returns the start itself.
                start(&folders, &Request::default(), LONG, refuse).map(|start| {
                    let is_first = matches!(start, Start::First(_));
                    (is_first, format!("{start:?}"))
                })
            })
        };
        let incoming = kept.recv_timeout(LONG)?;
        if drops_the_request {
            // The interface is gone before the rest of the app.
            drop(incoming);
            drop(kept);
            drop(first);
        } else {
            drop(first);
            assert_eq!(incoming.take(), None);
        }
        let second = second
            .join()
            .map_err(|_panic| "the second start panicked")?;
        let (is_first, second) = second?;
        assert!(is_first, "{second}");
    }
    Ok(())
}

#[test]
fn the_caller_hears_of_the_first_process_before_it_hears_of_us() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let (send, order) = channel();
    let arrived = send.clone();
    let first = start(&folders, &Request::default(), LONG, move |incoming| {
        arrived.send(None).unwrap();
        drop(incoming.take());
    })?;
    assert!(matches!(first, Start::First(_)));
    let allow = |process| {
        // Long enough for a request that was sent too early to arrive.
        assert!(order.recv_timeout(Duration::from_millis(100)).is_err());
        send.send(Some(process)).unwrap();
    };
    let second = super::start(&folders, &Request::default(), LONG, allow, refuse)?;
    assert!(matches!(second, Start::HandedOver { .. }));
    assert_eq!(order.recv_timeout(LONG)?, Some(std::process::id()));
    assert_eq!(order.recv_timeout(LONG)?, None);
    Ok(())
}

#[test]
fn an_address_without_a_listener_is_no_answer_in_time() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let folder = folders.data().join("start");
    let _lock = super::lock(&folder.join("lock"))?.ok_or("locked")?;
    for text in [
        "",
        "{}",
        "{\"version\":1,\"name\":\"/nowhere\",\"process\":5}",
    ] {
        fs::write(folder.join("address.json"), text)?;
        let second = start(&folders, &Request::default(), SHORT, refuse)?;
        assert!(matches!(second, Start::NoAnswer { .. }), "{text}");
    }
    Ok(())
}

/// Sends bytes as they are, and returns the answer when there is one.
fn send_raw(folders: &Folders, bytes: &[u8]) -> Result<Option<Answer>, Box<dyn Error>> {
    let mut stream = Stream::connect(address(folders)?.socket()?)?;
    // The other side may close before it has read everything.
    let sent = stream.write_all(bytes);
    let answer = wire::receive(&mut stream);
    drop(sent);
    Ok(answer
        .ok()
        .and_then(|answer| read_answer(&answer))
        .map(|(answer, _)| answer))
}

fn framed(message: &str) -> Vec<u8> {
    let mut whole = Vec::new();
    wire::send(&mut whole, message.as_bytes()).expect("a short message");
    whole
}

#[test]
fn strange_messages_do_no_harm() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let (_first, requests) = first(&folders)?;
    let too_long = (wire::LARGEST + 1).to_be_bytes();
    assert_eq!(send_raw(&folders, &too_long)?, None);
    let refused = wire::receive(&mut too_long.as_slice()).map_err(|error| error.kind());
    assert_eq!(refused, Err(std::io::ErrorKind::FileTooLarge));
    for (message, answer) in [
        ("not json", Answer::NotUnderstood),
        ("{\"version\":1}", Answer::NotUnderstood),
        ("{\"version\":2,\"new\":true}", Answer::OtherVersion),
        ("{\"version\":0}", Answer::OtherVersion),
    ] {
        let got = send_raw(&folders, &framed(message))?;
        assert_eq!(got, Some(answer), "{message}");
    }
    assert!(requests.try_recv().is_err());
    // It still works afterwards.
    let second = start(&folders, &Request::default(), LONG, refuse)?;
    assert!(matches!(second, Start::HandedOver { .. }));
    Ok(())
}

#[test]
fn silent_programs_do_not_block_the_next_start() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let (_first, _requests) = first(&folders)?;
    let silent: Vec<_> = (0..10)
        .map(|_| Stream::connect(address(&folders)?.socket()?).map_err(Into::into))
        .collect::<Result<_, Box<dyn Error>>>()?;
    let second = start(&folders, &Request::default(), LONG, refuse)?;
    assert!(matches!(second, Start::HandedOver { .. }));
    drop(silent);
    Ok(())
}

#[cfg(unix)]
#[test]
fn only_the_user_can_reach_the_socket() -> Outcome {
    use std::os::unix::fs::PermissionsExt as _;
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    // An older or changed folder could be open to others.
    let folder = folders.data().join("start");
    fs::create_dir_all(&folder)?;
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755))?;
    let (_first, _requests) = first(&folders)?;
    let mode = |path| fs::metadata(path).map(|found| found.permissions().mode() & 0o777);
    let socket = PathBuf::from(address(&folders)?.name);
    assert_eq!(mode(socket.parent().ok_or("no folder")?.to_owned())?, 0o700);
    assert_eq!(mode(folder.join("address.json"))?, 0o600);
    Ok(())
}

/// The path of a socket has room for about 100 bytes.
#[test]
fn a_long_home_folder_works() -> Outcome {
    let around = tempfile::tempdir()?;
    let long = around.path().join("a".repeat(120));
    let folders = found(Build::Release, &long, around.path())?;
    let (first, _requests) = first(&folders)?;
    let second = start(&folders, &Request::default(), LONG, refuse)?;
    assert!(matches!(second, Start::HandedOver { .. }));
    let socket = PathBuf::from(address(&folders)?.name);
    drop(first);
    assert!(!socket.exists());
    if cfg!(unix) {
        assert!(!socket.parent().ok_or("no folder")?.exists());
    }
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn a_name_that_is_no_unicode_arrives() -> Outcome {
    use std::os::unix::ffi::OsStrExt as _;
    let name = std::ffi::OsStr::from_bytes(b"/home/\xff\xfe");
    let request = Request::open([PathBuf::from(name)])?;
    let sent = write_request(&request, SHORT)?;
    assert_eq!(read_request(&sent), Ok((request, SHORT)));
    Ok(())
}

#[test]
fn a_request_has_limits() -> Outcome {
    let many = |count: usize| Request::open((0..count).map(|n| PathBuf::from(n.to_string())));
    let request = many(64)?;
    assert!(many(65).is_err());
    assert!(Request::open([PathBuf::new()]).is_err());
    let long = "x".repeat(2000);
    let request = request.with_activation_token(Some(long.clone()));
    assert_eq!(request.activation_token(), None);

    // Another program could send what our own would not.
    let sent = String::from_utf8(write_request(&request, SHORT)?)?;
    assert!(read_request(sent.as_bytes()).is_ok());
    let token = sent.replace("null", &format!("{long:?}"));
    let relative = write_request(&Request::default(), SHORT)?;
    let system = if cfg!(windows) { "Windows" } else { "Unix" };
    let relative = String::from_utf8(relative)?
        .replace("\"open\":[]", &format!("\"open\":[{{\"{system}\":[97]}}]"));
    for message in [token, relative] {
        assert_eq!(
            read_request(message.as_bytes()),
            Err(Answer::NotUnderstood),
            "{message}"
        );
    }
    Ok(())
}

/// Folders that are deeper than most people have them, and one that no message can hold.
#[test]
fn a_request_that_is_too_large_is_refused_when_it_is_made() -> Outcome {
    let deep = |folders: usize| {
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        PathBuf::from(format!("{root}{}", "d/".repeat(folders)))
    };
    // What the documentation promises for 64 paths.
    let many = Request::open((0..64).map(|_| deep(if cfg!(windows) { 1300 } else { 1995 })))?
        .with_activation_token(Some("\u{1}".repeat(1024)));
    let mut wire = Vec::new();
    wire::send(&mut wire, &write_request(&many, Duration::MAX)?)?;
    let much = Request::open((0..64).map(|_| deep(4000)));
    assert!(matches!(much, Err(RequestError::TooLong)));
    Ok(())
}

/// A later version can add answers, and this one has to stay right about them.
#[test]
fn an_answer_of_a_later_version_never_means_success() {
    let message = b"{\"version\":1,\"answer\":\"asks_first\",\"process\":7,\"new\":[1]}";
    assert_eq!(read_answer(message), Some((Answer::Unknown, 7)));
    for (name, answer) in [
        ("taken", Answer::Taken),
        ("not_taken", Answer::NotTaken),
        ("ending", Answer::Ending),
        ("other_version", Answer::OtherVersion),
        ("not_understood", Answer::NotUnderstood),
    ] {
        let message = format!("{{\"version\":1,\"answer\":\"{name}\",\"process\":7}}");
        assert_eq!(read_answer(message.as_bytes()), Some((answer, 7)));
    }
}

#[test]
fn a_wish_arrives_and_an_unknown_one_only_brings_the_app_forward() -> Outcome {
    for (wish, name) in [
        (Wish::NewProject, "new_project"),
        (Wish::OpenProject, "open_project"),
    ] {
        let sent = write_request(&Request::begin_with(wish), SHORT)?;
        assert!(String::from_utf8_lossy(&sent).contains(&format!("\"wish\":\"{name}\"")));
        let (request, _) = read_request(&sent).map_err(|answer| format!("{answer:?}"))?;
        assert_eq!(request.wish(), Some(wish));
    }
    let later = "{\"version\":1,\"wait_milliseconds\":1,\"open\":[],\"wish\":\"paint\",\"activation_token\":null}";
    let (request, _) = read_request(later.as_bytes()).map_err(|answer| format!("{answer:?}"))?;
    assert_eq!(request.wish(), Some(Wish::Unknown));
    Ok(())
}

/// What an app of version 1 sends and understands. Never change these texts.
#[test]
fn the_messages_of_the_first_version_stay() -> Outcome {
    let request =
        "{\"version\":1,\"wait_milliseconds\":4000,\"open\":[],\"activation_token\":null}";
    let sent = write_request(&Request::default(), Duration::from_secs(4))?;
    assert_eq!(String::from_utf8(sent)?, request);
    let answer = message::write_answer(Answer::NotTaken, 7)?;
    assert_eq!(
        String::from_utf8(answer)?,
        "{\"version\":1,\"answer\":\"not_taken\",\"process\":7}"
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn no_bytes_break_the_reader(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        let received = wire::receive(&mut bytes.as_slice());
        if let Ok(message) = received {
            prop_assert!(message.len() + 4 <= bytes.len());
            prop_assert!(read_request(&message).is_err());
        }
        prop_assert!(read_request(&bytes).is_err());
    }

    #[test]
    fn a_message_arrives_whole(message in prop::collection::vec(any::<u8>(), 0..5000), more in any::<u8>()) {
        let mut wire = Vec::new();
        wire::send(&mut wire, &message).expect("a short message");
        wire.push(more);
        let mut rest = wire.as_slice();
        prop_assert_eq!(wire::receive(&mut rest).expect("a message"), message);
        let mut left = Vec::new();
        rest.read_to_end(&mut left).expect("the rest");
        prop_assert_eq!(left, vec![more]);
    }

    // Windows refuses a name that is only spaces, and cuts a space at the end.
    #[test]
    fn a_request_arrives_as_it_was(names in prop::collection::vec("[a-zA-Z0-9 é]{0,19}[a-zA-Z0-9é]", 0..5), token in prop::option::of("[!-~]{0,40}")) {
        let request = Request::open(names.into_iter().map(PathBuf::from))
            .expect("good names")
            .with_activation_token(token);
        let sent = write_request(&request, LONG).expect("a message");
        prop_assert_eq!(read_request(&sent), Ok((request, LONG)));
    }
}
