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

#![expect(clippy::print_stdout, reason = "it shows its results")]

use std::env;
use std::error::Error;
use std::io::stdin;
use std::pin::pin;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use wrensmith_link::Invitation;
use wrensmith_link::app::{Door, Engine, Expected, Pulse};
use wrensmith_link::engine::{Abilities, Drawing, FromApp, Introduction, Link, PixelFormat};
use wrensmith_link::message::{
    Asked, CloseProject, Done, Input, InputNumber, PixelSize, Text, ViewSize,
};
use wrensmith_project::{Build, Folders};

type Outcome = Result<(), Box<dyn Error>>;

const PART: &str = "WRENSMITH_SPEED_PART";
const LIMIT: Duration = Duration::from_secs(30);

fn main() -> Outcome {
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
    for _ in 0..20_000 {
        let start = Instant::now();
        engine.ask(CloseProject {}, LIMIT).wait()?;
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
                let picture = block_on(engine.next_picture()).ok_or("the engine is gone")?;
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

/// Lets the engine draw by itself for some time, and looks at what arrives.
fn rates(engine: &Engine, size: ViewSize, rate: u32, duration: Duration) -> Outcome {
    engine.input(Input::View { size });
    let text = Text::new(rate.to_string())?;
    let number = engine.input(Input::Text { text });
    let (mut times, mut arrived, mut first) = (Vec::new(), 0_u32, None);
    let mut start = Instant::now();
    let last = loop {
        let picture = block_on(engine.next_picture()).ok_or("the engine is gone")?;
        let now = now();
        if picture.input() < number || picture.size() != size.pixels() {
            start = Instant::now();
            continue;
        }
        let (stamp, rest) = picture
            .pixels()
            .split_first_chunk::<8>()
            .ok_or("a picture is empty")?;
        // Reading all of it would measure the reading.
        if rest.last() != Some(&PAINT) {
            return Err("a picture is damaged".into());
        }
        times.push(now.saturating_sub(Duration::from_nanos(u64::from_le_bytes(*stamp))));
        arrived += 1;
        first.get_or_insert(picture.number());
        if start.elapsed() >= duration {
            break picture.number();
        }
    };
    let made = last.saturating_sub(first.unwrap_or(last)).saturating_add(1);
    let (width, height) = (size.pixels().width(), size.pixels().height());
    println!(
        "{width}x{height} at {rate:3} a second: made {made}, arrived {arrived} in {:.1} s, {}",
        start.elapsed().as_secs_f32(),
        spread(&mut times)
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
        format!("{:.3}", time.unwrap_or_default().as_secs_f64() * 1000.0)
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

const PAINT: u8 = 0x5a;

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
    fn paint(&self, link: &Link, size: PixelSize, input: InputNumber) -> Outcome {
        let step = usize::try_from(size.width())?.saturating_mul(4);
        let bytes = step.saturating_mul(usize::try_from(size.height())?);
        let mut pixels = self.free.try_recv().unwrap_or_default();
        pixels.resize(bytes, PAINT);
        let nanoseconds = u64::try_from(now().as_nanos())?;
        if let Some(stamp) = pixels.first_chunk_mut::<8>() {
            *stamp = nanoseconds.to_le_bytes();
        }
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
                    Input::Text { text } => {
                        let rate: u32 = text.as_str().parse()?;
                        pause = Duration::from_secs(1).checked_div(rate);
                        next = Instant::now();
                    }
                    _ => painter.paint(&link, size, shown)?,
                }
            }
            Some(FromApp::Gone(_)) => return Ok(()),
            None if pause.is_some() => painter.paint(&link, size, shown)?,
            Some(_) | None => {}
        }
        if let Some(pause) = pause
            && next <= Instant::now()
        {
            next = next.checked_add(pause).unwrap_or(next);
        }
    }
}

fn block_on<T>(wait: impl Future<Output = T>) -> T {
    struct Unpark(Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(Unpark(thread::current())));
    let mut wait = pin!(wait);
    loop {
        match wait.as_mut().poll(&mut Context::from_waker(&waker)) {
            Poll::Ready(value) => return value,
            Poll::Pending => thread::park(),
        }
    }
}
