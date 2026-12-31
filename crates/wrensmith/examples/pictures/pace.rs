// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Times the 3D view with the real engine: from the pointer through the app and the engine, and back
//! until GPUI has drawn the window with the new picture.
//!
//! There is no screen here, so nothing waits for one. What a screen adds is not in these numbers.

use std::collections::BTreeMap;
use std::error::Error;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use gpui_kit::test::{TestEventExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, MouseButton, Pixels, Point, point, px, size};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

use super::projects::{Made, Scene};
use super::{resize, sample, scenes};

/// How long each part takes.
const LONG: Duration = Duration::from_secs(8);
/// A good mouse tells its place this often.
const STEP: Duration = Duration::from_micros(8_333);
const SHORT: Duration = Duration::from_micros(200);

/// What the app does with the pictures, as it says in its log.
enum Told {
    Sent(u64),
    Came(u64),
}

struct Listener(Sender<Told>);

#[derive(Default)]
struct Read {
    number: Option<u64>,
    words: String,
}

impl Visit for Read {
    fn record_u64(&mut self, field: &Field, value: u64) {
        if field.name() == "number" {
            self.number = Some(value);
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.words = format!("{value:?}");
        }
    }
}

impl<S: Subscriber> Layer<S> for Listener {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        if *event.metadata().level() != Level::TRACE {
            return;
        }
        let mut read = Read::default();
        event.record(&mut read);
        let told = match (read.number, read.words.as_str()) {
            (Some(number), "an input goes to the engine") => Told::Sent(number),
            (Some(number), "a picture came with this input") => Told::Came(number),
            _ => return,
        };
        // Nobody listens any more at the end.
        drop(self.0.send(told));
    }
}

/// What the app has to do beside the view.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Work {
    Nothing,
    /// Something keeps the thread of the window for 100 ms, twice a second.
    Blocks,
}

/// What one part found.
#[derive(Default)]
struct Found {
    waits: Vec<Duration>,
    turns: Vec<Duration>,
    pictures: u32,
}

#[expect(clippy::print_stdout, reason = "a person reads the numbers")]
pub(crate) fn measure() -> Made {
    let (tells, told) = channel();
    let listener = tracing_subscriber::registry().with(Listener(tells));
    tracing::subscriber::set_global_default(listener)?;
    let cubes = sample::deep_scene(400)?;
    let (desk, folder) = scenes::game("wrensmith_engine", &[("cubes.bsn", cubes.as_str())])?;
    std::fs::create_dir_all(folder.join("assets/models"))?;
    sample::write_cube(&folder.join("assets"), [0.3, 0.6, 0.2])?;
    let mut scene = scenes::open(desk, &folder)?;
    scenes::show(&mut scene, "cubes.bsn")?;
    scenes::wait_for_the_picture(&mut scene)?;
    let window = scene.window().ok_or("no window")?;
    #[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
    let sizes = [
        (1.0, size(px(1800.), px(1100.))),
        (2.0, size(px(2100.), px(1300.))),
    ];
    for (scale, of) in sizes {
        scene.cx.simulate_window_scale_factor_change(window, scale);
        resize(&mut scene.cx, window, of)?;
        // The engine draws the new size, and then the view rests.
        run(&mut scene, window, &told, None, Work::Nothing)?;
        let place = place(&mut scene, window)?;
        println!(
            "a view of {:.0} x {:.0} pixels",
            f32::from(place.1.x) * scale,
            f32::from(place.1.y) * scale
        );
        let rests = run(&mut scene, window, &told, None, Work::Nothing)?;
        report("rests", &rests);
        for (name, work) in [
            ("moves", Work::Nothing),
            ("moves, the app is busy", Work::Blocks),
        ] {
            let found = run(&mut scene, window, &told, Some(place.0), work)?;
            report(name, &found);
        }
    }
    Ok(())
}

/// Returns the middle of the view and its size.
fn place(
    scene: &mut Scene,
    window: AnyWindowHandle,
) -> Result<(Point<Pixels>, Point<Pixels>), Box<dyn Error>> {
    let bounds = scene.cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find("view").bounds()
    })?;
    Ok((
        bounds.center(),
        point(bounds.size.width, bounds.size.height),
    ))
}

#[expect(clippy::disallowed_methods, reason = "a pointer moves by pixels")]
fn beside(middle: Point<Pixels>, steps: u16) -> Point<Pixels> {
    middle + point(px(f32::from(steps % 200)), px(0.))
}

/// Turns the camera around with the right button, or leaves it, and times every picture.
fn run(
    scene: &mut Scene,
    window: AnyWindowHandle,
    told: &Receiver<Told>,
    middle: Option<Point<Pixels>>,
    work: Work,
) -> Result<Found, Box<dyn Error>> {
    let mut found = Found::default();
    let mut sent = BTreeMap::new();
    let press = |scene: &mut Scene, down: bool| {
        let Some(at) = middle else { return Ok(()) };
        scene.cx.update_window(window, |_, window, cx| {
            if down {
                window.pointer_down(at, MouseButton::Right, cx);
            } else {
                window.pointer_up(at, MouseButton::Right, cx);
            }
        })
    };
    press(scene, true)?;
    while told.try_recv().is_ok() {}
    let start = Instant::now();
    let (mut next, mut blocks, mut before) = (start, start, start);
    let mut steps = 0_u16;
    while start.elapsed() < LONG {
        let now = Instant::now();
        if let Some(middle) = middle
            && now >= next
        {
            next += STEP;
            steps = steps.wrapping_add(1);
            let at = beside(middle, steps);
            scene.cx.update_window(window, |_, window, cx| {
                window.pointer_move(at, Some(MouseButton::Right), cx);
            })?;
        }
        if work == Work::Blocks && now >= blocks {
            blocks += Duration::from_millis(500);
            scene
                .cx
                .update(|_| thread::sleep(Duration::from_millis(100)));
        }
        let turn = Instant::now();
        scene.cx.advance_clock(turn.duration_since(before));
        before = turn;
        // GPUI draws the window here when a picture came.
        scene.cx.run_until_parked();
        let drawn = Instant::now();
        found.turns.push(drawn.duration_since(turn));
        for told in told.try_iter() {
            match told {
                Told::Sent(number) => drop(sent.insert(number, now)),
                Told::Came(number) => {
                    found.pictures += 1;
                    if let Some(sent) = sent.get(&number) {
                        found.waits.push(drawn.duration_since(*sent));
                    }
                }
            }
        }
        thread::sleep(SHORT);
    }
    press(scene, false)?;
    scene.cx.run_until_parked();
    Ok(found)
}

#[expect(clippy::print_stdout, reason = "a person reads the numbers")]
fn report(name: &str, found: &Found) {
    let every = f64::from(found.pictures) / LONG.as_secs_f64();
    println!("  {name}: {every:.1} pictures a second");
    for (what, times) in [
        ("from the pointer to the drawn window", &found.waits),
        ("the app works in one go", &found.turns),
    ] {
        let mut times = times.clone();
        times.sort_unstable();
        let at = |hundredth: usize| {
            let place = (times.len() * hundredth).div_ceil(100).max(1) - 1;
            times
                .get(place)
                .map_or(f64::NAN, |time| time.as_secs_f64() * 1_000.0)
        };
        if !times.is_empty() {
            println!(
                "    {what}: middle {:.1} ms, 95% {:.1} ms, longest {:.1} ms",
                at(50),
                at(95),
                at(100)
            );
        }
    }
}
