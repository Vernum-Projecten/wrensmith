// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::error::Error;
use std::fs;
use std::io::{BufRead as _, BufReader};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::Sender;
use std::sync::mpsc::channel;

use minisign::{KeyAlgorithm, KeyPair};
use semver::Version;
use sha2::{Digest as _, Sha256};
use wrensmith_project::{Build, Folders};

use super::*;
use crate::Keys;
use crate::downloads::Downloads;

const SIZE: usize = 3_000_000;

/// A busy computer can take a while, and then an answer would go to the wrong question.
const QUICK: Patience = Patience {
    silent: Duration::from_secs(10),
    tries: 3,
    pause: Duration::ZERO,
};

/// What the server does with one question. The number says how many bytes come before the connection breaks.
#[derive(Clone, Copy)]
enum Answer {
    /// The whole file, with this tag.
    File(&'static str, usize),
    /// What was asked for, of the file with this tag.
    Rest(&'static str, usize),
    /// The rest, but from another place.
    WrongRest,
    /// Nothing, and the connection stays.
    Silent,
    /// The file until here, and the connection stays.
    SilentAfter(usize),
    /// Far more than the file, and no word about how much comes.
    TooMuch,
    /// Only a head with this first line and these fields.
    Head(&'static str),
}

struct World {
    around: tempfile::TempDir,
    folder: OpenDownloads,
    at: std::path::PathBuf,
    bytes: Vec<u8>,
    package: Package,
    seal: Seal,
    /// The range and the tag that each question has.
    asked: Receiver<(Option<usize>, Option<String>)>,
}

fn answer(
    mut stream: TcpStream,
    answer: Answer,
    bytes: &[u8],
    asked: &Sender<(Option<usize>, Option<String>)>,
) -> std::io::Result<()> {
    let (mut range, mut tag) = (None, None);
    for line in BufReader::new(stream.try_clone()?).lines() {
        let line = line?;
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(": ").unwrap_or_default();
        match name.to_ascii_lowercase().as_str() {
            "range" => {
                let from = value.trim_start_matches("bytes=").trim_end_matches('-');
                range = from.parse().ok();
            }
            "if-range" => tag = Some(value.to_owned()),
            _ => {}
        }
    }
    let _heard = asked.send((range, tag));
    let from = range.unwrap_or(0);
    let last = bytes.len().saturating_sub(1);
    let (head, tag, from, length) = match answer {
        Answer::File(tag, length) => ("200 OK".to_owned(), tag, 0, length),
        Answer::Rest(tag, length) => {
            let head = format!("206 Partial\r\ncontent-range: bytes {from}-{last}/{SIZE}");
            (head, tag, from, length)
        }
        Answer::WrongRest => {
            let head = format!("206 Partial\r\ncontent-range: bytes 1-{last}/{SIZE}");
            (head, "\"a\"", 1, SIZE)
        }
        Answer::Silent => {
            thread::sleep(Duration::from_mins(1));
            return Ok(());
        }
        Answer::SilentAfter(length) => {
            write!(stream, "HTTP/1.1 200 OK\r\ncontent-length: {SIZE}\r\n\r\n")?;
            stream.write_all(bytes.get(..length).unwrap_or(bytes))?;
            thread::sleep(Duration::from_mins(1));
            return Ok(());
        }
        Answer::TooMuch => {
            write!(stream, "HTTP/1.1 200 OK\r\n\r\n")?;
            stream.write_all(&vec![1; 3 * SIZE])?;
            return Ok(());
        }
        Answer::Head(head) => {
            // Without this word the next question can come on the same connection, just before it closes.
            return write!(
                stream,
                "HTTP/1.1 {head}\r\nconnection: close\r\ncontent-length: 0\r\n\r\n"
            );
        }
    };
    let rest = bytes.get(from..).unwrap_or_default();
    write!(
        stream,
        "HTTP/1.1 {head}\r\netag: {tag}\r\ncontent-length: {}\r\n\r\n",
        rest.len()
    )?;
    stream.write_all(rest.get(..length).unwrap_or(rest))
}

impl World {
    /// Gives these answers, one after the other.
    fn new(answers: Vec<Answer>) -> Result<Self, Box<dyn Error>> {
        let bytes: Vec<u8> = (0..=250).cycle().take(SIZE).collect();
        Self::serving(answers, bytes.clone(), bytes)
    }

    fn serving(
        answers: Vec<Answer>,
        served: Vec<u8>,
        bytes: Vec<u8>,
    ) -> Result<Self, Box<dyn Error>> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let pair = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519)?;
        let words = Some("version:0.2.0 file:one");
        let signature = minisign::sign(Some(&pair.pk), &pair.sk, &*bytes, words, None)?;
        let package = Package {
            url: format!("http://{}/one", listener.local_addr()?),
            size: u64::try_from(bytes.len())?,
            sha256: Sha256::digest(&bytes)[..].try_into()?,
            signature: signature.into_string(),
        };
        let keys = Keys {
            key: pair.pk.to_base64(),
            other: None,
        };
        let seal = Seal::of(&package, &Version::new(0, 2, 0), &keys)?;
        let (sender, asked) = channel();
        // It ends with the program of the test.
        thread::spawn(move || {
            for (stream, now) in listener.incoming().flatten().zip(answers) {
                let (served, sender) = (served.clone(), sender.clone());
                thread::spawn(move || drop(answer(stream, now, &served, &sender)));
            }
        });
        let around = tempfile::tempdir()?;
        let folders = Folders::inside(around.path(), Build::Release);
        Ok(Self {
            folder: Downloads::of(&folders)
                .make()
                .map_err(|problem| problem.whole())?,
            at: folders.cache().join("update"),
            around,
            bytes,
            package,
            seal,
            asked,
        })
    }

    fn file(&self) -> std::path::PathBuf {
        self.at.join(PACKAGE)
    }

    fn fetch(&self, stop: &Stop, report: impl FnMut(u64)) -> Result<End, Problem> {
        self.fetch_from(QUICK.silent, stop, report)
    }

    fn fetch_from(
        &self,
        silent: Duration,
        stop: &Stop,
        report: impl FnMut(u64),
    ) -> Result<End, Problem> {
        let agent = web::for_large_files(true, silent);
        // A download that never ends is stopped, and then it has another end than the test wants.
        let (done, waits) = channel::<()>();
        let late = stop.clone();
        thread::spawn(move || {
            if waits.recv_timeout(Duration::from_secs(60)) == Err(RecvTimeoutError::Timeout) {
                late.stop();
            }
        });
        let end = fetch(
            &self.package,
            &self.seal,
            &self.folder,
            &agent,
            QUICK,
            stop,
            report,
        );
        drop(done);
        end
    }

    /// Fetches it well, and returns from where each question asked.
    fn whole(&self) -> Result<Vec<Option<usize>>, Box<dyn Error>> {
        let end = self
            .fetch(&Stop::default(), |_| {})
            .map_err(|problem| problem.whole())?;
        if end != End::Whole || fs::read(self.file())? != self.bytes {
            return Err("it is not the file".into());
        }
        self.only(1)?;
        Ok(self.asked.try_iter().map(|(from, _)| from).collect())
    }

    /// Says whether the folder has so many files.
    fn only(&self, files: usize) -> Result<(), Box<dyn Error>> {
        let found = fs::read_dir(&self.at)?.count();
        if found == files {
            Ok(())
        } else {
            Err(format!("{found} files, and not {files}").into())
        }
    }
}

type Tried = Result<(), Box<dyn Error>>;

/// Says an error when it is not so. An assertion cannot stand beside `?`.
fn so(is_so: bool, what: &str) -> Tried {
    if is_so { Ok(()) } else { Err(what.into()) }
}

#[test]
fn it_goes_on_only_in_the_same_file() -> Tried {
    use Answer::{File, Head, Rest, WrongRest};
    let half = 1_500_000;
    let all = File("\"a\"", SIZE);
    for (what, answers, asked) in [
        ("at once", vec![all], vec![None]),
        (
            "from the middle",
            vec![File("\"a\"", half), Rest("\"a\"", SIZE)],
            vec![None, Some(half)],
        ),
        (
            "the server has a new file",
            vec![File("\"a\"", half), all],
            vec![None, Some(half)],
        ),
        (
            "without a tag that promises the same bytes",
            vec![File("W/\"a\"", half), all],
            vec![None, None],
        ),
        (
            "another part than asked for",
            vec![File("\"a\"", half), WrongRest, all],
            vec![None, Some(half), None],
        ),
        (
            "no such part",
            vec![File("\"a\"", half), Head("416 Range Not Satisfiable"), all],
            vec![None, Some(half), None],
        ),
        (
            "a server that is busy",
            vec![Head("503 Busy"), all],
            vec![None, None],
        ),
    ] {
        let found = World::new(answers)?
            .whole()
            .map_err(|error| format!("{what}: {error}"))?;
        so(found == asked, &format!("{what}: {found:?}"))?;
    }
    Ok(())
}

/// A killed app leaves it, and somebody else can still have it open.
#[test]
fn half_a_file_from_before_is_not_written_to() -> Tried {
    let world = World::new(vec![Answer::File("\"a\"", SIZE)])?;
    let (part, other) = (world.at.join(PART), world.around.path().join("other"));
    fs::write(&part, "half")?;
    fs::hard_link(&part, &other)?;
    world.fetch(&Stop::default(), |_| {})?;
    so(fs::read(&other)? == b"half", "it wrote to the old one")?;
    so(fs::read(world.file())? == world.bytes, "not the file")
}

#[test]
fn it_asks_for_the_file_by_its_tag() -> Tried {
    let world = World::new(vec![
        Answer::File("\"a\"", 1_500_000),
        Answer::Rest("\"a\"", SIZE),
    ])?;
    world.fetch(&Stop::default(), |_| {})?;
    let tags: Vec<_> = world.asked.try_iter().map(|(_, tag)| tag).collect();
    so(
        tags == [None, Some("\"a\"".to_owned())],
        &format!("{tags:?}"),
    )
}

#[test]
fn a_server_that_is_silent_or_says_no_is_no_answer() -> Tried {
    for (what, answers, asked) in [
        ("silent", vec![Answer::Silent; 3], 3),
        ("not there", vec![Answer::Head("404 Not Found")], 1),
        ("silent in the middle", vec![Answer::SilentAfter(9); 3], 3),
        // Who follows it gets the file.
        (
            "a redirect of a server on this computer",
            vec![
                Answer::Head("302 Found\r\nlocation: /two"),
                Answer::File("\"a\"", SIZE),
            ],
            1,
        ),
        ("never further", vec![Answer::File("W/\"a\"", 9); 3], 3),
    ] {
        let world = World::new(answers)?;
        // Only the silent ones are waited for.
        let silent = if what.starts_with("silent") { 1 } else { 10 };
        let begin = Instant::now();
        let end = world.fetch_from(Duration::from_secs(silent), &Stop::default(), |_| {});
        so(
            matches!(end, Err(Problem::NoAnswer(_))),
            &format!("{what}: {end:?}"),
        )?;
        so(world.asked.try_iter().count() == asked, what)?;
        so(begin.elapsed() < Duration::from_secs(30), what)?;
        world.only(0)?;
    }
    Ok(())
}

/// A connection that breaks often is slow, and it is none that comes no further.
#[test]
fn each_try_that_comes_further_gives_new_ones() -> Tried {
    let first = Answer::File("\"a\"", 9);
    let more = [Answer::Rest("\"a\"", 9); 8];
    let last = Answer::Rest("\"a\"", SIZE);
    let answers = [&[first], &more[..], &[last]].concat();
    let asked = World::new(answers)?.whole()?;
    let from = |tries: usize| (tries > 0).then_some(tries * 9);
    let wanted: Vec<_> = (0..10).map(from).collect();
    so(asked == wanted, &format!("{asked:?}"))
}

#[test]
fn a_server_that_gives_too_much_is_stopped_at_the_size() -> Tried {
    let world = World::new(vec![Answer::TooMuch])?;
    let mut most = 0;
    let end = world.fetch(&Stop::default(), |done| most = most.max(done));
    so(
        matches!(&end, Err(Problem::NotTrusted(_))),
        &format!("{end:?}"),
    )?;
    so(most <= world.package.size, &format!("{most} bytes"))?;
    world.only(0)
}

#[test]
fn a_file_that_is_another_one_goes_away() -> Tried {
    let right: Vec<u8> = vec![1; SIZE];
    let mut changed = right.clone();
    changed[SIZE - 1] = 2;
    for (what, served) in [
        ("one byte", changed),
        ("too short", vec![1; SIZE - 1]),
        ("too long", vec![1; SIZE + 1]),
    ] {
        let world = World::serving(vec![Answer::File("\"a\"", SIZE + 1)], served, right.clone())?;
        let end = world.fetch(&Stop::default(), |_| {});
        so(
            matches!(end, Err(Problem::NotTrusted(_))),
            &format!("{what}: {end:?}"),
        )?;
        world.only(0)?;
    }
    Ok(())
}

#[test]
fn a_stop_is_heard_while_the_server_is_silent() -> Tried {
    let world = World::new(vec![Answer::Silent])?;
    let stop = Stop::default();
    let other = stop.clone();
    let begin = Instant::now();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(50));
        other.stop();
    });
    let agent = web::for_large_files(true, Duration::from_secs(20));
    let end = fetch(
        &world.package,
        &world.seal,
        &world.folder,
        &agent,
        Patience::USUAL,
        &stop,
        |_| {},
    )?;
    so(end == End::Stopped, "it did not stop")?;
    so(begin.elapsed() < Duration::from_secs(5), "it took long")?;
    world.only(0)
}

#[test]
fn a_whole_file_is_not_fetched_again_and_a_wrong_one_is() -> Tried {
    let world = World::new(vec![Answer::File("\"a\"", SIZE)])?;
    fs::write(world.file(), "wrong")?;
    so(world.whole()?.len() == 1, "nobody asked")?;
    let mut said = 0;
    let end = world.fetch(&Stop::default(), |done| said = done)?;
    so(end == End::Whole && said == world.package.size, "not whole")?;
    so(world.asked.try_iter().count() == 0, "it asked again")
}
