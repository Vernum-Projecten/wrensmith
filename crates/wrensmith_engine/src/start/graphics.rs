// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::env;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use bevy::render::render_resource::{BufferDescriptor, BufferUsages, COPY_BUFFER_ALIGNMENT};
use bevy::render::renderer::{RenderDevice, initialize_renderer};
use bevy::render::settings::{Dx12Compiler, RenderCreation, RenderResources, WgpuSettings};
use bevy::tasks::block_on;
use tracing::{error, info};
use wgpu::ErrorFilter;
use wrensmith_link::engine::Handle;
use wrensmith_link::message::ReasonCode;

use crate::trouble::Trouble;

/// The graphics card, or a driver that draws with the processor.
pub(super) struct Graphics(RenderResources);

impl Graphics {
    /// Finds what can draw, as Bevy does it for every game.
    ///
    /// The variables of Bevy count, such as `WGPU_BACKEND` and `WGPU_FORCE_FALLBACK_ADAPTER`.
    pub(super) fn find() -> Option<Self> {
        let program = env::current_exe().ok();
        let compiler = find_compiler(program.as_deref().and_then(Path::parent));
        let graphics = match compiler {
            // Where its library cannot be loaded, the one of Windows is still there.
            Dx12Compiler::DynamicDxc { .. } => {
                Self::find_with(compiler).or_else(|| Self::find_with(Dx12Compiler::Fxc))
            }
            compiler => Self::find_with(compiler),
        }?;
        let card = &graphics.0.2;
        info!(
            name = card.name,
            driver = card.driver,
            version = card.driver_info,
            backend = ?card.backend,
            kind = ?card.device_type,
            "the engine draws with this"
        );
        Some(graphics)
    }

    fn find_with(compiler: Dx12Compiler) -> Option<Self> {
        if cfg!(windows) {
            let is_new = matches!(compiler, Dx12Compiler::DynamicDxc { .. });
            info!(is_new, "the compiler for DirectX 12");
        }
        let settings = WgpuSettings {
            dx12_shader_compiler: compiler,
            ..WgpuSettings::default()
        };
        let backends = settings.backends?;
        // Bevy panics when it finds nothing. `RenderPlugin` would do the same later, and the app
        // could not tell that from a crash.
        let found = panic::catch_unwind(AssertUnwindSafe(|| {
            block_on(initialize_renderer(backends, None, &settings))
        }));
        found.ok().map(Self)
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
    lost: Arc<AtomicBool>,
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
    pub(super) fn start(&self, main_loop: Handle) {
        let news = News(Arc::clone(&self.lost));
        let device = self.device.wgpu_device();
        device.set_device_lost_callback(move |why, _| {
            error!(?why, "the graphics card is gone");
            news.arrives();
        });
        let refused = Arc::clone(&self.refused);
        device.on_uncaptured_error(Arc::new(move |why| {
            // Its text can name things of the project, so it stays out of the log.
            let is_full = matches!(why, wgpu::Error::OutOfMemory { .. });
            error!(is_full, "the graphics card refused something");
            refused.get_or_init(|| {
                if is_full {
                    ReasonCode::GraphicsMemoryFull
                } else {
                    ReasonCode::GraphicsFailed
                }
            });
            main_loop.wake();
        }));
    }

    /// Returns what to tell the user when the card is gone, or did not take something.
    pub(crate) fn trouble(&self) -> Option<Trouble> {
        self.lost()
            .or_else(|| self.refused.get().copied().map(explain_refusal))
    }

    fn lost(&self) -> Option<Trouble> {
        self.lost.load(Ordering::Acquire).then(explain_loss)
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
            return Some(explain_refusal(ReasonCode::GraphicsMemoryFull));
        }
        (!has_memory && other.is_none()).then(explain_loss)
    }
}

fn explain_loss() -> Trouble {
    Trouble::new(
        ReasonCode::GraphicsLost,
        "The connection to the graphics card was lost, so the view stopped.",
    )
}

/// Says why the engine cannot draw any more.
pub(crate) fn explain_refusal(code: ReasonCode) -> Trouble {
    let text = if code == ReasonCode::GraphicsMemoryFull {
        "The graphics card has no memory left for this scene, so the view stopped."
    } else {
        "The graphics card refused to draw this scene, so the view stopped."
    };
    Trouble::new(code, text)
}

/// The news that the card is gone.
///
/// wgpu can hand it out together with other news. When one of those panics, wgpu drops this one
/// unread. The watch keeps the device, so while the engine works nothing else drops it.
struct News(Arc<AtomicBool>);

impl News {
    fn arrives(&self) {
        self.0.store(true, Ordering::Release);
    }
}

impl Drop for News {
    fn drop(&mut self) {
        self.arrives();
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::{Dx12Compiler, find_compiler};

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
