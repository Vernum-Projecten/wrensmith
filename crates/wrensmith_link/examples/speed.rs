// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measures the way between an app and an engine that only copies pictures.
//!
//! ```text
//! cargo run --release -p wrensmith_link --example speed -- [seconds for each line]
//! ```
//!
//! It checks every picture, and fails when one is damaged or none arrives. The numbers belong
//! to the computer, so it does not judge them.
//!
//! The engine makes a picture when it is due, and leaves out the ones that it is too late for.
//! So a picture that was made and did not arrive was replaced by a newer one, because the way
//! or one of the processes was slower than the pictures. The longest pause says how long the
//! system let a process stand still.

#![expect(clippy::print_stdout, reason = "it shows its results")]

use std::env;
use std::error::Error;
use std::io::stdin;
use std::pin::pin;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use wrensmith_link::Invitation;
use wrensmith_link::app::{Door, Engine, Expected, Picture, Pulse};
use wrensmith_link::engine::{Abilities, Drawing, FromApp, Introduction, Link, PixelFormat};
use wrensmith_link::message::{
    Asked, CloseProject, Done, Input, InputNumber, PixelSize, Text, ViewSize,
};
use wrensmith_project::{Build, Folders};

type Outcome = Result<(), Box<dyn Error>>;

const PART: &str = "WRENSMITH_SPEED_PART";
const LIMIT: Duration = Duration::from_secs(30);

fn main() -> Outcome {
    watch_for_pauses();
    if env::var_os(PART).is_some() {
        return be_the_engine();
    }
    let seconds = env::args().nth(1).map_or(Ok(3), |text| text.parse())?;
    let around = tempfile::tempdir()?;
    let door = Door::open(&Folders::inside(around.path(), Build::Release))?;
    #[expect(clippy::disallowed_types, reason = "a measurement starts itself again")]
    let mut engine_process = std::process::Command::new(env::current_exe()?)
        .env(PART, "engine")
        .stdin(Stdio::piped())
        .spawn()?;
    let input = engine_process.stdin.take().ok_or("the input")?;
    door.invitation().give(input)?;
    let expected = Expected {
        app: "0.1.0".parse()?,
        bevy: "0.20.1".parse()?,
        pulse: Pulse::default(),
    };
    let result = door
        .wait(&expected, LIMIT)
        .map_err(Into::into)
        .and_then(|engine| measure(&engine, Duration::from_secs(seconds)));
    drop(engine_process.kill());
    engine_process.wait()?;
    result
}

fn measure(engine: &Engine, duration: Duration) -> Outcome {
    let mut times = Vec::new();
    // The engine prints these itself. The picture says that it is ready.
    let text = Text::new(WAITS)?;
    let number = engine.input(Input::Text { text });
    while next_picture(engine)?.input() < number {}
    for _ in 0..20_000 {
        let start = Instant::now();
        engine.ask(CloseProject::default(), LIMIT).wait()?;
        times.push(start.elapsed());
    }
    println!("a question and its answer        {}", spread(&mut times));
    let view = |width, height| -> Result<ViewSize, &'static str> {
        let pixels = PixelSize::new(width, height).ok_or("a size")?;
        ViewSize::new(pixels, 1.0).ok_or("a scale")
    };
    for (width, height) in [(1, 1), (1280, 800), (3200, 2000)] {
        let size = view(width, height)?;
        engine.input(Input::View { size });
        times.clear();
        for _ in 0..200 {
            let start = Instant::now();
            let number = engine.input(Input::PointerLeft {});
            loop {
                let picture = next_picture(engine)?;
                if picture.input() == number {
                    break;
                }
            }
            times.push(start.elapsed());
        }
        println!(
            "an input and its picture {width:4}x{height:<4} {}",
            spread(&mut times)
        );
    }
    for (width, height) in [(1280, 800), (3200, 2000)] {
        for rate in [60_u32, 120] {
            rates(engine, view(width, height)?, rate, duration)?;
        }
    }
    Ok(())
}

fn next_picture(engine: &Engine) -> Result<Picture, &'static str> {
    within(LIMIT, engine.next_picture())
        .ok_or("no picture came")?
        .ok_or("the engine is gone")
}

/// Lets the engine draw by itself for some time, and looks at what arrives.
fn rates(engine: &Engine, size: ViewSize, rate: u32, duration: Duration) -> Outcome {
    engine.input(Input::View { size });
    let text = Text::new(rate.to_string())?;
    let number = engine.input(Input::Text { text });
    // The first one shows that the engine has begun, and counts for nothing else.
    let first = loop {
        let picture = next_picture(engine)?;
        if picture.input() >= number && picture.size() == size.pixels() {
            break picture;
        }
    };
    let (mut times, mut gaps, mut late) = (Vec::new(), Vec::new(), Vec::new());
    let start = Instant::now();
    let (mut before, mut pause) = (start, Duration::ZERO);
    LONGEST_PAUSE.store(0, Ordering::Relaxed);
    let last = loop {
        let picture = next_picture(engine)?;
        let (arrived, now) = (Instant::now(), now());
        let stamp = Stamp::read(picture.pixels()).ok_or("a picture is damaged")?;
        times.push(now.saturating_sub(stamp.made));
        gaps.push(arrived.saturating_duration_since(before));
        before = arrived;
        late.push(stamp.late);
        pause = pause.max(stamp.pause);
        if start.elapsed() >= duration {
            break picture.number();
        }
    };
    let made = last.saturating_sub(first.number());
    let (width, height) = (size.pixels().width(), size.pixels().height());
    println!(
        "{width}x{height}, {rate} a second for {:.1} s: made {made}, arrived {}",
        start.elapsed().as_secs_f32(),
        times.len(),
    );
    println!("  time on the way               {}", spread(&mut times));
    println!("  gap between two that arrived  {}", spread(&mut gaps));
    println!("  the engine woke up late by    {}", spread(&mut late));
    println!(
        "  longest pause of a process    app {} ms, engine {} ms",
        milliseconds(longest_pause()),
        milliseconds(pause)
    );
    let text = Text::new("0")?;
    engine.input(Input::Text { text });
    Ok(())
}

fn spread(times: &mut [Duration]) -> String {
    times.sort();
    let at = |part: usize| -> String {
        let index = times.len().saturating_mul(part).div_euclid(100);
        let time = times.get(index).or(times.last()).copied();
        milliseconds(time.unwrap_or_default())
    };
    format!(
        "middle {} ms, 95% {} ms, slowest {} ms",
        at(50),
        at(95),
        at(100)
    )
}

fn now() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

fn milliseconds(time: Duration) -> String {
    format!("{:.3}", time.as_secs_f64() * 1000.0)
}

/// How long the system let this process stand still at most, in nanoseconds.
static LONGEST_PAUSE: AtomicU64 = AtomicU64::new(0);

fn longest_pause() -> Duration {
    Duration::from_nanos(LONGEST_PAUSE.load(Ordering::Relaxed))
}

/// Sleeps for a moment again and again, and notes how much later it wakes.
fn watch_for_pauses() {
    const MOMENT: Duration = Duration::from_millis(1);
    thread::spawn(|| {
        loop {
            let start = Instant::now();
            thread::sleep(MOMENT);
            let late = start.elapsed().saturating_sub(MOMENT).as_nanos();
            LONGEST_PAUSE.fetch_max(u64::try_from(late).unwrap_or(u64::MAX), Ordering::Relaxed);
        }
    });
}

const PAINT: u8 = 0x5a;

/// Asks the engine to measure its waits.
const WAITS: &str = "waits";

/// What the engine writes into the first pixels.
struct Stamp {
    made: Duration,
    /// How much later than due.
    late: Duration,
    /// The longest pause of the engine until then.
    pause: Duration,
}

impl Stamp {
    fn write(&self, pixels: &mut [u8]) -> Outcome {
        let times = [self.made, self.late, self.pause];
        for (time, place) in times.into_iter().zip(pixels.as_chunks_mut::<8>().0) {
            *place = u64::try_from(time.as_nanos())?.to_le_bytes();
        }
        Ok(())
    }

    /// Reads it from a whole picture. Looking at every pixel would measure the looking.
    fn read(pixels: &[u8]) -> Option<Self> {
        let (made, rest) = pixels.split_first_chunk::<8>()?;
        let (late, rest) = rest.split_first_chunk::<8>()?;
        let (pause, rest) = rest.split_first_chunk::<8>()?;
        (rest.last() == Some(&PAINT)).then(|| Self {
            made: Duration::from_nanos(u64::from_le_bytes(*made)),
            late: Duration::from_nanos(u64::from_le_bytes(*late)),
            pause: Duration::from_nanos(u64::from_le_bytes(*pause)),
        })
    }
}

/// Memory for a picture that comes back when it was sent, as from a graphics card.
struct Lent {
    pixels: Vec<u8>,
    back: SyncSender<Vec<u8>>,
}

impl AsRef<[u8]> for Lent {
    fn as_ref(&self) -> &[u8] {
        &self.pixels
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        drop(self.back.try_send(std::mem::take(&mut self.pixels)));
    }
}

struct Painter {
    back: SyncSender<Vec<u8>>,
    free: Receiver<Vec<u8>>,
}

impl Painter {
    fn paint(&self, link: &Link, size: PixelSize, input: InputNumber, late: Duration) -> Outcome {
        let step = usize::try_from(size.width())?.saturating_mul(4);
        let bytes = step.saturating_mul(usize::try_from(size.height())?);
        let mut pixels = self.free.try_recv().unwrap_or_default();
        pixels.resize(bytes, PAINT);
        let (made, pause) = (now(), longest_pause());
        Stamp { made, late, pause }.write(&mut pixels)?;
        let back = self.back.clone();
        let lent = Lent { pixels, back };
        link.show(Drawing::new(
            size,
            PixelFormat::Bgra8Srgb,
            step,
            lent,
            input,
        )?);
        Ok(())
    }
}

/// Shows how late the wait for the next picture ends, and how late the system ends a sleep.
fn compare_waits(link: &Link) -> Outcome {
    const TIMES: u32 = 100;
    let step = |rate| Duration::from_secs(1).div_f64(rate);
    for wait in [Duration::from_millis(1), step(120.0), step(60.0)] {
        let (mut sleeps, mut waits) = (Vec::new(), Vec::new());
        for _ in 0..TIMES {
            let start = Instant::now();
            thread::sleep(wait);
            sleeps.push(start.elapsed().saturating_sub(wait));
            let start = Instant::now();
            if link.next_within(wait).is_some() {
                return Err("a message in between".into());
            }
            waits.push(start.elapsed().saturating_sub(wait));
        }
        let time = milliseconds(wait);
        println!("a sleep of {time:>6} ms is late by {}", spread(&mut sleeps));
        println!("a wait  of {time:>6} ms is late by {}", spread(&mut waits));
    }
    Ok(())
}

fn be_the_engine() -> Outcome {
    let introduction = Introduction {
        engine: "0.1.0".parse()?,
        bevy: "0.20.1".parse()?,
        abilities: Abilities::all(),
    };
    let link = Link::join(Invitation::get(stdin().lock())?, introduction, LIMIT)?;
    let (back, free) = sync_channel(4);
    let painter = Painter { back, free };
    let mut size = PixelSize::new(1, 1).ok_or("a size")?;
    let mut shown = InputNumber::default();
    let mut pause: Option<Duration> = None;
    let mut next = Instant::now();
    loop {
        let wait = pause.map_or(LIMIT, |_| next.saturating_duration_since(Instant::now()));
        match link.next_within(wait) {
            Some(FromApp::Asked(Asked::CloseProject(_, reply))) => reply.give(Done::new()),
            Some(FromApp::Input { number, input }) => {
                shown = number;
                match input {
                    Input::View { size: view } => size = view.pixels(),
                    Input::Text { text } if text.as_str() == WAITS => {
                        compare_waits(&link)?;
                        painter.paint(&link, size, shown, Duration::ZERO)?;
                    }
                    Input::Text { text } => {
                        let rate: u32 = text.as_str().parse()?;
                        pause = Duration::from_secs(1).checked_div(rate);
                        next = Instant::now();
                        LONGEST_PAUSE.store(0, Ordering::Relaxed);
                    }
                    _ => painter.paint(&link, size, shown, Duration::ZERO)?,
                }
            }
            Some(FromApp::Gone(_)) => return Ok(()),
            None if pause.is_some() => painter.paint(&link, size, shown, next.elapsed())?,
            Some(_) | None => {}
        }
        let now = Instant::now();
        if let Some(pause) = pause
            && next <= now
        {
            // One that is more than half a step late takes the place of the next. Making up for
            // it would give two pictures at once, and nobody sees the first of them.
            let due = next.checked_add(pause).unwrap_or(next);
            let soonest = now.checked_add(pause.div_f32(2.0)).unwrap_or(now);
            next = if due < soonest {
                now.checked_add(pause).unwrap_or(now)
            } else {
                due
            };
        }
    }
}

/// Waits for something at most this long.
fn within<T>(limit: Duration, wait: impl Future<Output = T>) -> Option<T> {
    struct Unpark(Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(Unpark(thread::current())));
    let mut wait = pin!(wait);
    let start = Instant::now();
    loop {
        if let Poll::Ready(value) = wait.as_mut().poll(&mut Context::from_waker(&waker)) {
            return Some(value);
        }
        thread::park_timeout(limit.checked_sub(start.elapsed())?);
    }
}
