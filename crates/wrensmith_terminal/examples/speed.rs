// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measures the terminal in a window without a screen: how fast a program can write, how many
//! frames come meanwhile and how long one takes, how soon Ctrl+C works, and what a terminal at rest costs.
//!
//! ```sh
//! cargo run -p wrensmith_terminal --release --example speed
//! ```

#![expect(clippy::print_stdout, reason = "the numbers are what this is for")]

mod look;

use std::cell::Cell;
use std::error::Error;
use std::io::{self, Write as _};

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::assets::Assets;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, Focusable as _, HeadlessAppContext, Pixels,
    WindowOptions, platform, size,
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use wrensmith_process::{Environment, Folder, Program, Programs, Setup, Start, Word};
use wrensmith_terminal::{Run, State, TerminalPanel};

use look::Contrast;

/// The arguments that make this program the one in the terminal.
const FLOOD: &str = "--flood";
const REST: &str = "--rest";

/// How much the program writes, in megabytes.
const AMOUNT: u32 = 200;
/// How long a frame may take at 120 frames in a second.
const FRAME: Duration = Duration::from_micros(8_333);

fn main() -> Result<(), Box<dyn Error>> {
    if wrensmith_process::guard::stand_when_asked(std::env::args_os()) {
        return Ok(());
    }
    let mut arguments = std::env::args().skip(1);
    match arguments.next().as_deref() {
        Some(FLOOD) => {
            // One that is stopped cannot write any more, and that is all right.
            drop(flood(
                arguments.next().and_then(|amount| amount.parse().ok()),
            ));
            return Ok(());
        }
        Some(REST) => {
            println!("at rest");
            return Ok(io::stdin().read_line(&mut String::new()).map(drop)?);
        }
        _ => {}
    }
    let own = tempfile::tempdir()?;
    let environment: Environment = std::env::vars_os().collect();
    let app = std::env::current_exe()?;
    let setup = Setup::new(environment, app.clone(), own.path().join("records"));
    let programs = Arc::new(Programs::open(setup)?);
    let start = |task: &'static str| -> Result<Start, Box<dyn Error>> {
        Ok(Start::new(
            Program::of_the_system(&app)?,
            Folder::elsewhere(own.path())?,
        )
        .argument(Word::fixed(task)))
    };

    let mut stage = Stage::new()?;
    let before = memory()?;
    let ends = start(FLOOD)?.argument(Word::number(AMOUNT.into()));
    let terminal = stage.open(ends, &programs)?;
    let begun = Instant::now();
    let frames = stage.draw_until(&terminal, |state| matches!(state, State::Ended(_)))?;
    let took = begun.elapsed();
    report(&frames, terminal.shown.get(), took);
    println!(
        "{:.0} MB of text in a second",
        f64::from(AMOUNT) / took.as_secs_f64()
    );
    println!(
        "{} MB more memory than before",
        memory()?.saturating_sub(before) >> 20
    );
    stage.close(&terminal)?;

    let terminal = stage.open(start(FLOOD)?, &programs)?;
    let begun = Instant::now();
    stage.draw_until(&terminal, |_| begun.elapsed() > Duration::from_secs(3))?;
    let pressed = Instant::now();
    let window = terminal.window;
    stage
        .cx
        .update_window(window, |_, window, cx| window.press("ctrl-c", cx))?;
    stage.draw_until(&terminal, |state| matches!(state, State::Ended(_)))?;
    println!("Ctrl+C ended it after {:?}", pressed.elapsed());
    stage.close(&terminal)?;

    let terminal = stage.open(start(REST)?, &programs)?;
    let begun = Instant::now();
    stage.draw_until(&terminal, |_| begun.elapsed() > Duration::from_secs(2))?;
    let used = processor()?;
    let mut drawn = 0_usize;
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(500));
        drawn = drawn.saturating_add(stage.draw_until(&terminal, |_| true)?.len());
    }
    // The look at all processes every 5 seconds is in it (`wrensmith_process`).
    println!(
        "{} ms of the processor in 10 seconds at rest, with {drawn} frames",
        processor()?.saturating_sub(used)
    );
    stage.close(&terminal)?;
    programs.end_all(Duration::ZERO)?;
    Ok(())
}

/// Writes lines as fast as it can, and stops after so many megabytes.
fn flood(amount: Option<u32>) -> io::Result<()> {
    let line = "\x1b[32mthe same line\x1b[0m again and again, with \x1b[1mbold\x1b[0m text\r\n";
    let many = line.repeat(1_000);
    let mut out = io::stdout().lock();
    let mut left = amount.map(|amount| usize::try_from(amount).unwrap_or(usize::MAX) << 20);
    while left != Some(0) {
        out.write_all(many.as_bytes())?;
        left = left.map(|left| left.saturating_sub(many.len()));
    }
    out.flush()
}

fn report(frames: &[Duration], shown: usize, took: Duration) {
    let mut sorted = frames.to_vec();
    sorted.sort_unstable();
    let place = |hundredth: usize| {
        let place = sorted.len().saturating_mul(hundredth).div_euclid(100);
        sorted.get(place).copied().unwrap_or_default()
    };
    println!("the panel showed {shown} new frames in {took:?}");
    println!(
        "drawing one takes {:?} in the middle, {:?} at the 95th of 100 and {:?} at most",
        place(50),
        place(95),
        sorted.last().copied().unwrap_or_default()
    );
}

struct Terminal {
    window: AnyWindowHandle,
    panel: Entity<TerminalPanel>,
    /// The panel has something new to draw.
    is_new: Rc<Cell<bool>>,
    /// How often it had. The windows of a test draw as often as they are asked to.
    shown: Rc<Cell<usize>>,
}

struct Stage {
    cx: HeadlessAppContext,
}

impl Stage {
    fn new() -> Result<Self, Box<dyn Error>> {
        let text = platform::current_platform(true).text_system();
        let mut cx = HeadlessAppContext::with_platform(
            text,
            Arc::new(Assets),
            platform::current_headless_renderer,
        );
        cx.update(|cx| {
            gpui_kit::init(cx);
            wrensmith_terminal::init(cx);
            look::add_fonts(cx)?;
            look::show(true, Contrast::Normal, 100, cx);
            Ok::<_, Box<dyn Error>>(())
        })?;
        Ok(Self { cx })
    }

    fn open(&mut self, start: Start, programs: &Arc<Programs>) -> Result<Terminal, Box<dyn Error>> {
        let run = Run::new(Arc::clone(programs), "Terminal", move || start.clone());
        let made = Rc::new(std::cell::RefCell::new(None));
        let panel = Rc::clone(&made);
        self.cx.update(|cx| {
            gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
                let view = cx.new(|cx| TerminalPanel::new(run, window, cx));
                window.focus(&view.focus_handle(cx), cx);
                *panel.borrow_mut() = Some(view.clone());
                view
            })
            .detach();
        });
        self.cx.run_until_parked();
        let windows = self.cx.update(|cx| cx.windows());
        let window = *windows.last().ok_or("no window")?;
        let panel: Entity<TerminalPanel> = made.take().ok_or("no panel")?;
        let is_new = Rc::new(Cell::new(true));
        let seen = Rc::clone(&is_new);
        let shown = Rc::new(Cell::new(0_usize));
        let count = Rc::clone(&shown);
        self.cx.update(|cx| {
            cx.observe(&panel, move |_, _| {
                seen.set(true);
                count.set(count.get().saturating_add(1));
            })
            .detach();
        });
        // About 190 columns and 50 lines.
        self.cx.update_window(window, |_, window, cx| {
            window.resize(size(Pixels::from(1_500.), Pixels::from(900.)));
            window.bounds_changed(cx);
        })?;
        Ok(Terminal {
            window,
            panel,
            is_new,
            shown,
        })
    }

    /// Looks 120 times in a second whether something is new, and draws it. Returns how long each
    /// drawing took.
    fn draw_until(
        &mut self,
        terminal: &Terminal,
        is_done: impl Fn(&State) -> bool,
    ) -> Result<Vec<Duration>, Box<dyn Error>> {
        let mut frames = Vec::new();
        loop {
            let begun = Instant::now();
            self.cx.run_until_parked();
            if terminal.is_new.take() {
                let begun = Instant::now();
                self.cx.update_window(terminal.window, |_, window, cx| {
                    window.draw(cx).clear(cx);
                })?;
                frames.push(begun.elapsed());
            }
            let state = self.cx.update(|cx| terminal.panel.read(cx).state().clone());
            if is_done(&state) {
                return Ok(frames);
            }
            std::thread::sleep(FRAME.saturating_sub(begun.elapsed()));
        }
    }

    fn close(&mut self, terminal: &Terminal) -> Result<(), Box<dyn Error>> {
        self.cx
            .update_window(terminal.window, |_, window, _| window.remove_window())?;
        self.cx.run_until_parked();
        Ok(())
    }
}

/// Returns the memory of this process, without the program in the terminal.
fn memory() -> Result<u64, Box<dyn Error>> {
    ask(sysinfo::Process::memory)
}

/// Returns how many milliseconds of the processor this process has used.
fn processor() -> Result<u64, Box<dyn Error>> {
    ask(sysinfo::Process::accumulated_cpu_time)
}

fn ask(what: impl Fn(&sysinfo::Process) -> u64) -> Result<u64, Box<dyn Error>> {
    let own = Pid::from_u32(std::process::id());
    let mut system = System::new()?;
    let kind = ProcessRefreshKind::nothing().with_cpu().with_memory();
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&[own]), true, kind);
    let process = system.process(own).ok_or("the system hides this process")?;
    Ok(what(process))
}
