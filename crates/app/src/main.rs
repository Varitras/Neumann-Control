// Release builds are GUI-subsystem so no console window opens next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::error::Error;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use eframe::egui::ViewportBuilder;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup};
use eframe::wgpu;
use neumann_control_app::app::NeumannApp;
use neumann_control_app::desktop_entry;
use neumann_control_app::log_detail;
use neumann_control_app::single_instance::{self, Claim};
use neumann_control_app::spawner::CoreSpawner;
use neumann_control_app::system_audio::CoreAudio;
use neumann_control_app::system_language;
use neumann_control_app::texts;
use neumann_control_app::window_placement::{
    first_window_size, min_size, place_fitted_window, place_window,
};
use neumann_control_core::settings::{self, LOG_FILE, SETTINGS_FILE};
use simplelog::{ConfigBuilder, LevelFilter, WriteLogger};

// Our crates only: wgpu logs the graphics adapters with their bus ids at info level.
const LOG_TARGET_PREFIX: &str = "neumann_control";

/// eframe's default (vsync via Fifo, two queued frames) waits on the remote display's vblank under
/// Remote Desktop, which ticks at 10-30 Hz there; Mailbox never tears and does not wait. DX12 is
/// pinned because it always offers Mailbox (wgpu-hal), and egui-wgpu does not check the mode.
#[cfg(windows)]
fn wgpu_options() -> WgpuConfiguration {
    use eframe::egui_wgpu::SurfaceConfig;

    let mut options = WgpuConfiguration {
        surface: SurfaceConfig {
            present_mode: wgpu::PresentMode::Mailbox,
            desired_maximum_frame_latency: Some(1),
        },
        ..WgpuConfiguration::default()
    };
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_setup {
        setup.instance_descriptor.backends = wgpu::Backends::DX12;
    }
    with_small_memory_blocks(options)
}

/// Linux drivers need not offer Mailbox, and egui-wgpu would ask for it unchecked: wgpu's own
/// choice of backend (Vulkan, else GL) with vsync.
#[cfg(target_os = "linux")]
fn wgpu_options() -> WgpuConfiguration {
    with_small_memory_blocks(WgpuConfiguration::default())
}

/// wgpu's default reserves graphics memory in blocks of at least 128 MB, made for games. This
/// window needs a few MB: smaller blocks took it from 285 to 105 MB on Windows, as fast as before.
fn with_small_memory_blocks(mut options: WgpuConfiguration) -> WgpuConfiguration {
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_setup {
        let describe = Arc::clone(&setup.device_descriptor);
        setup.device_descriptor = Arc::new(move |adapter| wgpu::DeviceDescriptor {
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..describe(adapter)
        });
    }
    options
}

fn window_icon() -> Result<eframe::egui::IconData, Box<dyn Error>> {
    Ok(eframe::icon_data::from_png_bytes(desktop_entry::ICON_PNG)?)
}

/// The app still runs without a log, e.g. from a read-only folder.
fn start_log(directory: &Path) {
    let Ok(file) = File::create(directory.join(LOG_FILE)) else {
        return;
    };
    let configuration = ConfigBuilder::new()
        .add_filter_allow_str(LOG_TARGET_PREFIX)
        .build();
    // Up to debug: `main` lowers the level to info unless the detailed log is on.
    let _ = WriteLogger::init(LevelFilter::Debug, configuration, file);
    log::info!("neumann-control {} started", env!("APP_VERSION"));
    // A window app has no console: a crash would leave no trace but in the log.
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("crashed: {info}");
        report(info);
    }));
}

fn main() -> Result<(), Box<dyn Error>> {
    let executable = std::env::current_exe()?;
    let directory = executable
        .parent()
        .ok_or("the executable has no parent folder")?;
    // Before the log is started: it would empty the running app's log.
    let lock = single_instance::claim(directory);
    if let Claim::Taken = lock {
        single_instance::show_running(texts::WINDOW_TITLE);
        return Ok(());
    }
    // Without the lock another app may be writing the same log and settings.
    let may_write = lock.may_write();
    if may_write {
        start_log(directory);
    }
    if let Claim::Unlockable(error) = &lock {
        log::warn!("the instance lock is not supported here ({})", error.kind());
    }
    let settings_path = directory.join(SETTINGS_FILE);
    let saved = if may_write {
        settings::load_checked(&settings_path)
    } else {
        settings::load_untouched(&settings_path)
    };
    // Before the window is placed, which logs where it goes.
    log_detail::apply(saved.settings.desk.detailed_log);
    let saved_window = saved.settings.window_of_mode();
    let saved_place = saved.settings.place_of_mode();
    let compact = saved.settings.desk.compact;
    let design = saved.settings.desk.design;
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_app_id(desktop_entry::APP_ID)
            .with_title(texts::WINDOW_TITLE)
            .with_icon(Arc::new(window_icon().inspect_err(log_start_failure)?))
            .with_inner_size(first_window_size(compact))
            .with_min_inner_size(min_size(compact, design)),
        centered: true,
        wgpu_options: wgpu_options(),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        texts::WINDOW_TITLE,
        options,
        Box::new(move |creation_context| {
            let window = creation_context.winit_window();
            match (window, saved_window, saved_place) {
                (Some(window), Some(saved), _) => place_window(window, saved, compact, design),
                (Some(window), None, Some(place)) => {
                    place_fitted_window(window, place, compact, design)
                }
                _ => {}
            }
            let context = creation_context.egui_ctx.clone();
            let spawner = Box::new(CoreSpawner::new(context.clone()));
            let language = system_language::detect();
            let audio = Box::new(CoreAudio::new());
            let mut app =
                NeumannApp::with_settings(&context, settings_path, saved, spawner, audio, language);
            if !may_write {
                app.save_nothing();
            }
            app.limit_frame_rate();
            Ok(Box::new(app))
        }),
    )
    .inspect_err(log_start_failure)?;
    Ok(())
}

/// A window app has no console: an error returned from `main` would leave no trace but here
/// (no graphics adapter, a broken driver).
fn log_start_failure(error: &impl std::fmt::Display) {
    log::error!("could not start: {error}");
}
