// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::any::Any;
use std::env;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use bevy::render::render_resource::{BufferDescriptor, BufferUsages, COPY_BUFFER_ALIGNMENT};
use bevy::render::renderer::{RenderDevice, initialize_renderer};
use bevy::render::settings::{Dx12Compiler, RenderCreation, RenderResources, WgpuSettings};
use bevy::tasks::block_on;
use tracing::{error, info, warn};
use wgpu::ErrorFilter;
use wgpu::hal::DeviceError;
use wrensmith_link::message::ReasonCode;

use crate::trouble::Trouble;

/// Why nothing draws.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Missing {
    /// This computer has no graphics card and no driver that can.
    Everything,
    /// There is one, and it did not open. The next try can work.
    Answer,
}

impl Missing {
    /// Finds out which of the two made Bevy panic. Only its text tells them apart. An unknown one
    /// means the second, because then somebody tries again.
    fn of(panic: &(dyn Any + Send)) -> Self {
        let text = panic.downcast_ref::<String>().map(String::as_str);
        let text = text.or_else(|| panic.downcast_ref::<&str>().copied());
        match text {
            Some(text) if text.starts_with(NOT_FOUND) => Self::Everything,
            _ => Self::Answer,
        }
    }
}

/// How Bevy 0.20.1 begins `GPU_NOT_FOUND_ERROR_MESSAGE`, which it keeps for itself.
const NOT_FOUND: &str = "Unable to find a GPU";

/// How often the engine tries to open the graphics card before it says that this does not work.
const TRIES: usize = 3;

/// The graphics card, or a driver that draws with the processor.
pub(super) struct Graphics(RenderResources);

impl Graphics {
    /// Finds what can draw, as Bevy does it for every game.
    ///
    /// The variables of Bevy count, such as `WGPU_BACKEND` and `WGPU_FORCE_FALLBACK_ADAPTER`.
    pub(super) fn find() -> Result<Self, Missing> {
        let program = env::current_exe().ok();
        let compiler = find_compiler(program.as_deref().and_then(Path::parent));
        let graphics = open_again(|| match &compiler {
            // Where its library cannot be loaded, the one of Windows is still there.
            Dx12Compiler::DynamicDxc { .. } => {
                Self::find_with(compiler.clone()).or_else(|_| Self::find_with(Dx12Compiler::Fxc))
            }
            compiler => Self::find_with(compiler.clone()),
        })?;
        let card = &graphics.0.2;
        info!(
            name = card.name,
            driver = card.driver,
            version = card.driver_info,
            backend = ?card.backend,
            kind = ?card.device_type,
            "the engine draws with this"
        );
        Ok(graphics)
    }

    fn find_with(compiler: Dx12Compiler) -> Result<Self, Missing> {
        if cfg!(windows) {
            let is_new = matches!(compiler, Dx12Compiler::DynamicDxc { .. });
            info!(is_new, "the compiler for DirectX 12");
        }
        Self::open(&WgpuSettings {
            dx12_shader_compiler: compiler,
            ..WgpuSettings::default()
        })
    }

    fn open(settings: &WgpuSettings) -> Result<Self, Missing> {
        let backends = settings.backends.ok_or(Missing::Everything)?;
        // Bevy panics when it finds nothing. `RenderPlugin` would do the same later, and the app
        // could not tell that from a crash.
        let found = panic::catch_unwind(AssertUnwindSafe(|| {
            block_on(initialize_renderer(backends, None, settings))
        }));
        found.map(Self).map_err(|panic| Missing::of(&*panic))
    }

    pub(super) fn device(&self) -> RenderDevice {
        self.0.0.clone()
    }

    /// The most points that a picture has in a row.
    pub(super) fn longest_side(&self) -> u32 {
        self.0.0.limits().max_texture_dimension_2d
    }

    /// Whether the processor does the drawing.
    pub(super) fn is_software(&self) -> bool {
        // Bevy does not hand on the type of this value.
        format!("{:?}", self.0.2.device_type) == "Cpu"
    }

    pub(super) fn into_creation(self) -> RenderCreation {
        self.0.into()
    }
}

/// Tries again when a card is there and does not open. The compiler of macOS refuses a shader now and
/// then without a reason, also one that wgpu needs to open the card.
fn open_again<T>(mut open: impl FnMut() -> Result<T, Missing>) -> Result<T, Missing> {
    let mut opened = open();
    for tried in 1..TRIES {
        if !matches!(opened, Err(Missing::Answer)) {
            break;
        }
        warn!(tried, "the graphics card did not open");
        opened = open();
    }
    opened
}

/// Finds what compiles shaders for DirectX 12: the library of Microsoft beside this program, or
/// the old and slow compiler that is part of Windows.
///
/// Bevy looks for the library in the current folder. That can be a project from somebody else,
/// whose library would then run inside the engine, so only the whole path of ours counts. The
/// variable `WGPU_DX12_COMPILER` stands above it, as in every Bevy game.
fn find_compiler(folder: Option<&Path>) -> Dx12Compiler {
    if let Some(compiler) = Dx12Compiler::from_env() {
        return compiler;
    }
    let library = folder.map(|folder| folder.join("dxcompiler.dll"));
    library
        .filter(|library| library.is_absolute() && library.is_file())
        .and_then(|library| library.into_os_string().into_string().ok())
        .map_or(Dx12Compiler::Fxc, |dxc_path| Dx12Compiler::DynamicDxc {
            dxc_path,
        })
}

/// Knows whether the graphics card is still there, and whether it takes what it gets.
#[derive(Clone)]
pub(crate) struct CardWatch {
    device: RenderDevice,
    /// Why wgpu gave the card up.
    lost: Arc<OnceLock<ReasonCode>>,
    refused: Arc<OnceLock<ReasonCode>>,
}

impl CardWatch {
    pub(super) fn new(device: RenderDevice) -> Self {
        let (lost, refused) = (Arc::default(), Arc::default());
        Self {
            device,
            lost,
            refused,
        }
    }

    /// Starts to listen. Call it when the Bevy app is ready.
    ///
    /// This takes the place of what Bevy does with the news. Most work on a card that is gone
    /// panics before Bevy looks, and then nobody would know why. It also looks only when it draws
    /// the next picture, and a view where nothing moves has none.
    pub(super) fn start(&self, wake: impl Fn() + Send + Sync + 'static) {
        let news = News(Arc::clone(&self.lost));
        let device = self.device.wgpu_device();
        device.set_device_lost_callback(move |why, text| {
            let code = reason_of(&text);
            let is_full = code == ReasonCode::GraphicsMemoryFull;
            error!(?why, is_full, "the graphics card is gone");
            news.arrives(code);
        });
        let refused = Arc::clone(&self.refused);
        device.on_uncaptured_error(Arc::new(move |why| {
            let code = code_of(&why);
            if let wgpu::Error::Internal { source, .. } = &why {
                // This is the call and the name of the shader, which nothing else tells.
                error!(what = %source, "the driver of the graphics card built no shader");
            } else {
                // The text of the others can name things of the project.
                error!(?code, "the graphics card refused something");
            }
            refused.get_or_init(|| code);
            wake();
        }));
    }

    /// Returns what to tell the user when the card is gone, or did not take something.
    ///
    /// A full card counts first. wgpu can refuse something because of it and give the card up in any
    /// order, and only this reason names the scene that filled it.
    pub(crate) fn trouble(&self) -> Option<Trouble> {
        let codes = [self.lost.get(), self.refused.get()];
        let mut codes = codes.into_iter().flatten().copied();
        let full = ReasonCode::GraphicsMemoryFull;
        let first = codes.next()?;
        Some(explain(if codes.any(|code| code == full) {
            full
        } else {
            first
        }))
    }

    /// Finds out what is wrong with the card, also before the news about it arrives.
    ///
    /// The news that it is gone comes when somebody asks the device, together with other news. Bevy
    /// works on those with locks that a thread that just panicked can hold. A small buffer needs
    /// none of that.
    pub(super) fn find_trouble(&self) -> Option<Trouble> {
        self.trouble().or_else(|| {
            // What broke can break this question too.
            let answer = panic::catch_unwind(AssertUnwindSafe(|| self.ask_for_buffer()));
            // The question itself can bring the news.
            self.trouble().or_else(|| answer.unwrap_or_default())
        })
    }

    /// A card that is full says so. One that is gone gives nothing and says nothing.
    ///
    /// With Vulkan a card that just went away can still give a buffer, out of memory that wgpu holds
    /// already. Then nobody knows it here, because the questions that would tell need the locks from
    /// above. `docs/research.md` says more.
    fn ask_for_buffer(&self) -> Option<Trouble> {
        let device = self.device.wgpu_device();
        // The scopes keep an answer to this question away from the news about the scene.
        let full = device.push_error_scope(ErrorFilter::OutOfMemory);
        let wrong = device.push_error_scope(ErrorFilter::Validation);
        let broken = device.push_error_scope(ErrorFilter::Internal);
        let buffer = self.device.create_buffer(&BufferDescriptor {
            label: Some("is the card there"),
            size: COPY_BUFFER_ALIGNMENT,
            usage: BufferUsages::MAP_WRITE,
            mapped_at_creation: true,
        });
        let has_memory = buffer.slice(..).get_mapped_range().is_ok();
        let other = block_on(broken.pop()).or(block_on(wrong.pop()));
        if block_on(full.pop()).is_some() {
            return Some(explain(ReasonCode::GraphicsMemoryFull));
        }
        let is_gone = !has_memory && other.is_none();
        is_gone.then(|| explain(ReasonCode::GraphicsLost))
    }
}

/// Finds out what an error of wgpu says about the scene.
fn code_of(why: &wgpu::Error) -> ReasonCode {
    match why {
        wgpu::Error::OutOfMemory { .. } => ReasonCode::GraphicsMemoryFull,
        wgpu::Error::Validation { .. } => ReasonCode::GraphicsFailed,
        // wgpu found no fault in the shader, and what builds it for the card failed.
        wgpu::Error::Internal { .. } => ReasonCode::ShaderRefused,
    }
}

/// Finds out why wgpu gave the card up. It does that too when the memory is full, and its text is
/// all that tells the two apart.
fn reason_of(text: &str) -> ReasonCode {
    if text == DeviceError::OutOfMemory.to_string() {
        ReasonCode::GraphicsMemoryFull
    } else {
        ReasonCode::GraphicsLost
    }
}

/// Says why the engine cannot draw any more.
pub(crate) fn explain(code: ReasonCode) -> Trouble {
    let text = match code {
        ReasonCode::GraphicsLost => {
            "The connection to the graphics card was lost, so the view stopped."
        }
        ReasonCode::GraphicsNotOpened => {
            "The graphics card did not open. Close other programs that use it, update its driver, \
             and start the 3D view again."
        }
        ReasonCode::GraphicsMemoryFull => {
            "The graphics card has no memory left for this scene, so the view stopped."
        }
        ReasonCode::ShaderRefused => {
            "The driver of the graphics card could not prepare a part of the view, so it stopped."
        }
        _ => "The graphics card refused to draw this scene, so the view stopped.",
    };
    Trouble::new(code, text)
}

/// The news that the card is gone.
///
/// wgpu can hand it out together with other news. When one of those panics, wgpu drops this one
/// unread. The watch keeps the device, so while the engine works nothing else drops it.
struct News(Arc<OnceLock<ReasonCode>>);

impl News {
    fn arrives(&self, why: ReasonCode) {
        self.0.get_or_init(|| why);
    }
}

impl Drop for News {
    fn drop(&mut self) {
        self.arrives(ReasonCode::GraphicsLost);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::sync::Arc;

    use bevy::render::renderer::initialize_renderer;
    use bevy::render::settings::{Backends, WgpuFeatures, WgpuSettings};
    use bevy::tasks::block_on;
    use wgpu::hal::DeviceError;
    use wgpu::{Backend, MemoryBudgetThresholds, PollType};
    use wrensmith_link::message::ReasonCode;

    use super::{
        CardWatch, Dx12Compiler, Graphics, Missing, News, code_of, explain, find_compiler,
        open_again, reason_of,
    };

    const FULL: ReasonCode = ReasonCode::GraphicsMemoryFull;
    const LOST: ReasonCode = ReasonCode::GraphicsLost;

    #[test]
    fn a_full_card_is_told_apart_from_one_that_is_gone() {
        // When a new wgpu says it with other words, look whether it still says it at all.
        assert_eq!(DeviceError::OutOfMemory.to_string(), "Out of memory");
        assert_eq!(reason_of("Out of memory"), FULL);
        for other in [DeviceError::Lost, DeviceError::Unexpected] {
            assert_eq!(reason_of(&other.to_string()), LOST);
        }
        assert_eq!(reason_of(""), LOST);
    }

    #[test]
    fn a_driver_that_builds_no_shader_blames_no_scene() {
        let source = || "In Device::create_compute_pipeline, label = 'a name'".into();
        let description = String::new;
        for (why, code) in [
            (wgpu::Error::OutOfMemory { source: source() }, FULL),
            (
                wgpu::Error::Validation {
                    source: source(),
                    description: description(),
                },
                ReasonCode::GraphicsFailed,
            ),
            (
                wgpu::Error::Internal {
                    source: source(),
                    description: description(),
                },
                ReasonCode::ShaderRefused,
            ),
        ] {
            assert_eq!(code_of(&why), code, "{why:?}");
        }
    }

    /// This also fails when Bevy says it with other words.
    #[test]
    fn a_card_that_does_not_open_is_no_missing_card() {
        let nothing = WgpuSettings {
            // The engine is built without this one.
            backends: Some(Backends::GL),
            ..WgpuSettings::default()
        };
        assert_eq!(Graphics::open(&nothing).err(), Some(Missing::Everything));
        let too_much = WgpuSettings {
            // No card has every feature, so wgpu refuses to open it.
            features: WgpuFeatures::all(),
            ..WgpuSettings::default()
        };
        assert_eq!(Graphics::open(&too_much).err(), Some(Missing::Answer));
    }

    #[test]
    fn a_card_that_does_not_open_gets_more_tries() {
        let count = |answers: &[Result<(), Missing>]| {
            let mut all = answers.iter().copied();
            let opened = open_again(|| all.next().expect("no more tries"));
            (opened, answers.len() - all.len())
        };
        let (none, shut) = (Err(Missing::Everything), Err(Missing::Answer));
        assert_eq!(count(&[Ok(()), shut]), (Ok(()), 1));
        assert_eq!(count(&[shut, Ok(()), shut]), (Ok(()), 2));
        assert_eq!(count(&[shut, shut, shut, shut]), (shut, 3));
        assert_eq!(
            count(&[none, shut]),
            (none, 1),
            "it does not come by itself"
        );
    }

    /// Finds a card that wgpu gives up when so much of its memory is in use, in percent.
    fn card(limit: Option<u8>) -> (CardWatch, Backend) {
        let settings = WgpuSettings {
            instance_memory_budget_thresholds: MemoryBudgetThresholds {
                for_device_loss: limit,
                ..MemoryBudgetThresholds::default()
            },
            ..WgpuSettings::default()
        };
        let backends = settings.backends.expect("something that draws");
        let found = block_on(initialize_renderer(backends, None, &settings));
        let backend = found.2.backend;
        let card = CardWatch::new(found.0);
        card.start(|| {});
        (card, backend)
    }

    /// wgpu itself gives the card up here, as it does when a scene fills it.
    #[test]
    fn the_scene_is_named_when_wgpu_gives_a_full_card_up() {
        let (card, backend) = card(Some(0));
        drop(card.device.wgpu_device().poll(PollType::Poll));
        let trouble = card.trouble();
        println!("{backend:?}: {trouble:?}");
        // wgpu 30 has such a limit for DirectX, and for Vulkan where the driver tells how much is in
        // use. It has none for Metal.
        if backend == Backend::Dx12 || trouble.is_some() {
            assert_eq!(trouble, Some(explain(FULL)));
        }
    }

    #[test]
    fn a_full_card_counts_before_everything_else() {
        let (card, _) = card(None);
        assert_eq!(card.trouble(), None);
        let failed = ReasonCode::GraphicsFailed;
        for (lost, refused, told) in [
            (LOST, FULL, FULL),
            (FULL, failed, FULL),
            (FULL, FULL, FULL),
            (LOST, failed, LOST),
        ] {
            let watch = CardWatch {
                lost: Arc::new(lost.into()),
                refused: Arc::new(refused.into()),
                ..card.clone()
            };
            assert_eq!(watch.trouble(), Some(explain(told)), "{lost:?} {refused:?}");
        }
    }

    #[test]
    fn news_that_is_dropped_unread_means_that_the_card_is_gone() {
        let why = Arc::default();
        drop(News(Arc::clone(&why)));
        assert_eq!(why.get(), Some(&LOST));
        let why = Arc::default();
        let news = News(Arc::clone(&why));
        news.arrives(FULL);
        drop(news);
        assert_eq!(why.get(), Some(&FULL));
    }

    #[test]
    fn the_compiler_comes_from_the_folder_of_the_program_and_no_other() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let find = |folder| match find_compiler(folder) {
            Dx12Compiler::DynamicDxc { dxc_path } => Some(dxc_path),
            _ => None,
        };
        assert_eq!(find(Some(folder.path())), None);
        assert_eq!(find(None), None);
        let library = folder.path().join("dxcompiler.dll");
        fs::write(&library, "")?;
        assert_eq!(find(Some(folder.path())).as_deref(), library.to_str());
        // Windows would look for it in several folders, the one of a project among them.
        assert_eq!(find(Some(Path::new(""))), None);
        Ok(())
    }
}
